//! Quem decide: que controles existem, por qual caminho (o cabo tem prioridade) e se
//! cada um é emulado ou só escutado. Guarda o que muda e devolve tudo ao sair.
//!
//! Em vez de reagir a cada evento, compara o que ESTÁ ligado com o que DEVERIA estar
//! rodando (`rever`): evento repetido, fora de ordem ou perdido dá no mesmo lugar.

use crate::ajustes::Perfis;
use crate::avisos;
use crate::controle::{self, Motivo, Ordem, Painel};
use crate::habitos::Habitos;
use crate::hid::{self, Aparelho};
use crate::programa::Programa;
#[cfg(not(test))]
use crate::programa::em_frente;
use crate::registro;
use crate::util::{Fila, linha, pasta_dados};
use crate::vigem::Perfil;
use crate::{hidhide, radio};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
#[cfg(test)]
use teste::em_frente;

pub enum Msg {
    /// Drivers prontos: pode assumir os controles.
    Comecar,
    /// O Windows avisou que algum aparelho chegou ou saiu.
    Aparelhos,
    /// Outro programa veio para a frente (ou a opção foi ligada).
    Frente,
    /// None = alternar.
    Perfil(String, Option<Perfil>),
    Luz(String, bool),
    /// (controle, ligar?, já neste perfil)
    Emular(String, bool, Option<Perfil>),
    Desligar(String),
    PerfilMudou(String, Perfil),
    LuzMudou(String, bool),
    Fim(u32, Motivo),
    Sair,
}

/// A caixa de entrada do vigia. A thread dele só existe enquanto há o que fazer: chega um
/// recado, ela nasce, resolve e some (parada, uma thread custa uns 50 KB).
pub struct Caixa {
    dentro: Mutex<Dentro>,
    mudou: Condvar,
}

struct Dentro {
    fila: VecDeque<Msg>,
    /// Guardado aqui entre um serviço e outro.
    vigia: Option<Vigia>,
    rodando: bool,
    acabou: bool,
}

pub static VIGIA: Caixa =
    Caixa { dentro: Mutex::new(Dentro { fila: VecDeque::new(), vigia: None, rodando: false, acabou: false }), mudou: Condvar::new() };

impl Caixa {
    pub fn por(&'static self, m: Msg) {
        let mut d = self.dentro.lock().unwrap();
        if d.acabou {
            return;
        }
        d.fila.push_back(m);
        if std::mem::replace(&mut d.rodando, true) {
            self.mudou.notify_all();
            return;
        }
        let vigia = d.vigia.take().unwrap_or_else(Vigia::novo);
        linha("vigia", move || self.servir(vigia));
    }

    /// Devolve os controles ao Windows e só volta quando terminou.
    pub fn encerrar(&'static self) {
        self.por(Msg::Sair);
        drop(self.mudou.wait_while(self.dentro.lock().unwrap(), |d| d.rodando).unwrap());
    }

    fn servir(&self, mut v: Vigia) {
        let mut d = self.dentro.lock().unwrap();
        loop {
            let m = d.fila.pop_front();
            if m.is_none() {
                match v.quanto_dormir() {
                    None => {
                        d.vigia = Some(v);
                        break;
                    }
                    Some(t) if !t.is_zero() => {
                        d = self.mudou.wait_timeout(d, t).unwrap().0;
                        continue;
                    }
                    Some(_) => {}
                }
            }
            drop(d);
            let sair = matches!(m, Some(Msg::Sair));
            match m {
                Some(Msg::Sair) => v.encerrar_tudo(),
                Some(m) => v.tratar(m),
                None => v.vencidos(),
            }
            d = self.dentro.lock().unwrap();
            if sair {
                d.acabou = true;
                break;
            }
        }
        d.rodando = false;
        self.mudou.notify_all();
    }
}
/// Os controles que a janela mostra, na ordem em que chegaram.
pub static PAINEIS: Mutex<Vec<Arc<Painel>>> = Mutex::new(Vec::new());

/// A opção "perfil por programa".
pub static POR_PROGRAMA: AtomicBool = AtomicBool::new(false);

/// Sem controle ligado, trocar de programa não acorda ninguém.
pub fn quer_programa() -> bool {
    POR_PROGRAMA.load(Relaxed) && !PAINEIS.lock().unwrap().is_empty()
}

pub fn paineis() -> Vec<Arc<Painel>> {
    PAINEIS.lock().unwrap().clone()
}

/// O controle virtual leva um instante para sumir do Windows. Devolver o físico antes
/// disso fazia a Steam contar os dois e dar a ele um número de jogador mais alto.
const DEVOLVER: Duration = Duration::from_millis(400);
/// A escuta (emulação desativada) só começa depois disso.
const ESCUTAR: Duration = Duration::from_millis(700);
/// Junta os avisos de uma mesma conexão num só.
const ASSENTAR: Duration = Duration::from_millis(100);
/// O aviso não diz qual aparelho foi nem se ele já terminou de subir: olha outra vez.
const CONFERIR: Duration = Duration::from_millis(1200);

/// Passar por uma janela com Alt+Tab não é usá-la.
const FIRMAR: Duration = Duration::from_millis(400);
/// O programa que saiu da frente pode estar fechando: olha outra vez.
const FECHAR: Duration = Duration::from_secs(3);

struct Vivo {
    id: u32,
    ap: Aparelho,
    emula: bool,
    ordens: Arc<Fila<Ordem>>,
    linha: Option<JoinHandle<()>>,
    desde: Instant,
    /// O perfil que está no ar (o painel já mostra o prometido).
    perfil: Perfil,
    /// Troca pedida pelo DSE, não pela pessoa.
    pedido: Option<Perfil>,
    /// O perfil no ar é o deste programa; quando ele fechar, volta o de antes.
    emprestado: Option<Programa>,
}

/// Um caminho que o Windows lista agora.
struct Presente {
    caminho: String,
    ap: Option<Aparelho>,
    tentativas: u8,
    /// Não mexer até ele sair e voltar (desligado pelo atalho, ou não abriu).
    gasto: bool,
    quedas: u8,
    livre_em: Instant,
}

struct Vigia {
    perfis: Perfis,
    comecou: bool,
    presentes: Vec<Presente>,
    vivos: Vec<Vivo>,
    paineis: BTreeMap<String, Arc<Painel>>,
    devolver: Vec<(Instant, String)>,
    rever_em: Option<Instant>,
    conferir_em: Option<Instant>,
    proximo_id: u32,
    habitos: Habitos,
    /// O último programa de verdade que esteve na frente.
    frente: Option<Programa>,
    olhar_em: Option<Instant>,
    reolhar_em: Option<Instant>,
}

impl Vigia {
    fn novo() -> Vigia {
        Vigia {
            perfis: Perfis::abrir(pasta_dados()),
            comecou: false,
            presentes: vec![],
            vivos: vec![],
            paineis: BTreeMap::new(),
            devolver: vec![],
            rever_em: None,
            conferir_em: None,
            proximo_id: 0,
            habitos: Habitos::abrir(pasta_dados()),
            frente: None,
            olhar_em: None,
            reolhar_em: None,
        }
    }

    /// Faz o que estava marcado para agora.
    fn vencidos(&mut self) {
        let agora = Instant::now();
        self.devolver.retain(|(quando, caminho)| {
            let espera = *quando > agora;
            if !espera {
                hidhide::mostrar(caminho);
            }
            espera
        });
        let venceu = |t: &mut Option<Instant>| t.take_if(|t| *t <= agora).is_some();
        if venceu(&mut self.rever_em) | venceu(&mut self.conferir_em) {
            self.rever();
        }
        if venceu(&mut self.olhar_em) | venceu(&mut self.reolhar_em) {
            self.na_frente(em_frente());
        }
    }

    /// None = nada marcado.
    fn quanto_dormir(&self) -> Option<Duration> {
        let prazo = self.devolver.iter().map(|d| d.0).chain(self.rever_em).chain(self.conferir_em).chain(self.olhar_em).chain(self.reolhar_em).min();
        prazo.map(|t| t.saturating_duration_since(Instant::now()))
    }

    fn rever_ate(&mut self, quando: Instant) {
        self.rever_em = Some(self.rever_em.map_or(quando, |t| t.min(quando)));
    }

    fn vivo(&self, serial: &str) -> Option<&Vivo> {
        self.vivos.iter().find(|v| v.ap.serial == serial)
    }

    fn tratar(&mut self, m: Msg) {
        match m {
            Msg::Comecar if !self.comecou => {
                self.comecou = true;
                if crate::teste().is_none() {
                    hidhide::autorizar(true);
                }
                self.rever();
            }
            Msg::Comecar | Msg::Sair => {}
            Msg::Aparelhos => {
                self.rever_ate(Instant::now() + ASSENTAR);
                self.conferir_em = Some(Instant::now() + CONFERIR);
            }
            Msg::Frente => {
                self.olhar_em = Some(Instant::now() + FIRMAR);
                self.reolhar_em = Some(Instant::now() + FECHAR);
            }
            Msg::Perfil(s, p) => match self.vivo(&s) {
                Some(v) if v.emula => v.ordens.por(Ordem::Perfil(p)),
                _ => {
                    let p = p.unwrap_or(self.perfis.perfil(&s).outro());
                    self.escolheu(&s, p);
                }
            },
            Msg::PerfilMudou(s, p) => self.perfil_mudou(&s, p),
            Msg::Luz(s, jogo) => {
                if let Some(v) = self.vivo(&s).filter(|v| v.emula) {
                    v.ordens.por(Ordem::Luz(jogo));
                }
            }
            Msg::LuzMudou(s, jogo) => self.perfis.definir_luz(&s, jogo),
            Msg::Desligar(s) => {
                if let Some(v) = self.vivo(&s) {
                    v.ordens.por(Ordem::Desligar);
                }
            }
            Msg::Emular(s, ligar, perfil) => {
                if let Some(p) = perfil {
                    self.escolheu(&s, p);
                }
                if self.perfis.desativado(&s) == ligar {
                    registro!("[vigia] emulação {}", if ligar { "ligada" } else { "desligada" });
                    self.perfis.definir_desativado(&s, !ligar);
                    // Mexer na chave é pedir para tentar de novo um que não abriu.
                    for p in &mut self.presentes {
                        if p.ap.as_ref().is_some_and(|a| a.serial == s) {
                            p.gasto = false;
                            p.quedas = 0;
                        }
                    }
                    self.rever();
                }
            }
            Msg::Fim(id, motivo) => self.acabou(id, motivo),
        }
    }

    // ---- perfil por programa ----

    /// Passa para os hábitos o uso desde a última vez.
    fn contar(&mut self) {
        for v in self.vivos.iter().filter(|v| v.emula) {
            let uso = self.paineis.get(&v.ap.serial).map_or(0, |p| p.uso.swap(0, Relaxed));
            let Some(p) = self.frente.as_ref().filter(|_| uso > 0 && POR_PROGRAMA.load(Relaxed)) else { continue };
            if self.habitos.somar(&v.ap.serial, p, v.perfil, uso) {
                registro!("[vigia] novo perfil favorito num programa: {}", v.perfil.nome());
            }
        }
    }

    fn na_frente(&mut self, p: Option<Programa>) {
        self.contar();
        if !POR_PROGRAMA.load(Relaxed) {
            return;
        }
        self.trocar_frente(p);
        for i in 0..self.vivos.len() {
            let v = &self.vivos[i];
            if !v.emula {
                continue;
            }
            let (alvo, emprestado) = self.perfil_certo(&v.ap.serial, v.emprestado.clone());
            let v = &mut self.vivos[i];
            v.emprestado = emprestado;
            if let Some(p) = alvo.filter(|&p| p != v.pedido.unwrap_or(v.perfil)) {
                registro!("[vigia] perfil do programa: {}", p.nome());
                v.pedido = Some(p);
                v.ordens.por(Ordem::Perfil(Some(p)));
            }
        }
    }

    /// None (área de trabalho, o próprio DSE) = continua valendo o anterior, se ainda aberto.
    fn trocar_frente(&mut self, p: Option<Programa>) {
        self.frente = p.or(self.frente.take().filter(Programa::aberto));
    }

    /// (perfil que deveria estar no ar, None = não mexer; o programa que o emprestou)
    fn perfil_certo(&self, serial: &str, emprestado: Option<Programa>) -> (Option<Perfil>, Option<Programa>) {
        match self.frente.as_ref().and_then(|f| Some((f, self.habitos.perfil(serial, f)?))) {
            Some((f, (p, true))) => (Some(p), Some(f.clone())),
            Some((_, (p, false))) => (Some(p), None),
            // Um programa sem favorito não mexe em nada enquanto o jogo segue aberto atrás dele.
            None if emprestado.as_ref().is_some_and(Programa::aberto) => (None, emprestado),
            None => (emprestado.map(|_| self.perfis.perfil(serial)), None),
        }
    }

    fn perfil_mudou(&mut self, serial: &str, p: Perfil) {
        self.contar(); // o uso até aqui foi no perfil anterior
        let Some(v) = self.vivos.iter_mut().find(|v| v.ap.serial == serial && v.emula) else { return self.escolheu(serial, p) };
        let automatica = v.pedido.take() == Some(p);
        if std::mem::replace(&mut v.perfil, p) != p && !automatica {
            self.escolheu(serial, p);
        }
    }

    /// A pessoa trocou. Num programa com favorito a escolha é só dele; fora, vira o perfil do controle.
    fn escolheu(&mut self, serial: &str, p: Perfil) {
        self.contar();
        self.trocar_frente(em_frente());
        if POR_PROGRAMA.load(Relaxed)
            && let Some(f) = self.frente.clone().filter(Programa::aberto)
            && self.habitos.escolheu(serial, &f, p)
        {
            if let Some(v) = self.vivos.iter_mut().find(|v| v.ap.serial == serial) {
                v.emprestado = Some(f);
            }
            if let Some(painel) = self.paineis.get(serial) {
                painel.ds4.store(p == Perfil::Ds4, Relaxed);
                avisos::mudou();
            }
            return;
        }
        self.guardar_perfil(serial, p);
    }

    fn guardar_perfil(&mut self, serial: &str, p: Perfil) {
        self.perfis.definir_perfil(serial, p);
        if let Some(painel) = self.paineis.get(serial) {
            painel.ds4.store(p == Perfil::Ds4, Relaxed);
            avisos::mudou();
        }
    }

    /// Uma thread terminou por conta própria.
    fn acabou(&mut self, id: u32, motivo: Motivo) {
        let Some(i) = self.vivos.iter().position(|v| v.id == id) else { return };
        self.contar();
        let v = self.vivos.remove(i);
        self.recolher(v, motivo);
        // Se caiu e ainda aparece na lista, talvez volte: confere com calma.
        self.rever_ate(Instant::now() + if motivo == Motivo::Caiu { Duration::from_secs(1) } else { ASSENTAR });
        self.publicar();
    }

    fn recolher(&mut self, mut v: Vivo, motivo: Motivo) {
        if let Some(l) = v.linha.take() {
            let _ = l.join();
        }
        let agora = Instant::now();
        if v.emula {
            self.devolver.push((agora + DEVOLVER, v.ap.caminho.clone()));
        }
        if let Some(p) = self.presentes.iter_mut().find(|p| p.caminho == v.ap.caminho) {
            p.livre_em = agora + ESCUTAR;
            p.quedas = if motivo == Motivo::Caiu && v.desde.elapsed() < Duration::from_secs(5) { p.quedas + 1 } else { 0 };
            p.gasto |= matches!(motivo, Motivo::Desligou | Motivo::Falhou) || p.quedas >= 3;
        }
    }

    fn encerrar(&mut self, serial: &str, mudo: bool) {
        self.contar();
        while let Some(i) = self.vivos.iter().position(|v| v.ap.serial == serial) {
            let v = self.vivos.remove(i);
            v.ordens.por(Ordem::Encerrar { mudo });
            self.recolher(v, Motivo::Encerrado);
        }
    }

    fn rever(&mut self) {
        if !self.comecou {
            return;
        }
        self.listar();
        // Threads de quem saiu da lista (ou mudou de caminho).
        let sairam: Vec<String> =
            self.vivos.iter().filter(|v| !self.presentes.iter().any(|p| p.caminho == v.ap.caminho)).map(|v| v.ap.serial.clone()).collect();
        for s in sairam {
            let mudo = self.presentes.iter().any(|p| p.ap.as_ref().is_some_and(|a| a.serial == s));
            self.encerrar(&s, mudo);
        }

        let mut seriais: Vec<String> = vec![];
        for a in self.presentes.iter().filter(|p| !p.gasto).filter_map(|p| p.ap.as_ref()) {
            if !seriais.contains(&a.serial) {
                seriais.push(a.serial.clone());
            }
        }
        for s in seriais {
            self.acertar(&s);
        }
        self.publicar();
    }

    /// Atualiza `presentes` com o que o Windows lista agora.
    fn listar(&mut self) {
        // A cópia de teste não encosta em controle de verdade: outro DSE pode estar com ele.
        let caminhos = if crate::teste().is_some() { vec![] } else { hid::caminhos() };
        self.presentes.retain(|p| caminhos.contains(&p.caminho));
        let agora = Instant::now();
        for c in caminhos {
            if !self.presentes.iter().any(|p| p.caminho == c) {
                self.presentes.push(Presente { caminho: c, ap: None, tentativas: 0, gasto: false, quedas: 0, livre_em: agora + ESCUTAR });
            }
        }
        let mut de_novo = false;
        for p in self.presentes.iter_mut().filter(|p| p.ap.is_none() && p.tentativas < 3) {
            // Pode ser cedo demais para o aparelho responder; ou não é um controle.
            p.ap = hid::identificar(&p.caminho);
            p.tentativas += 1;
            match &p.ap {
                Some(a) => registro!(
                    "[vigia] chegou {} via {} (id {})",
                    a.tipo.nome(),
                    if a.bt { "BT" } else { "USB" },
                    if hid::mac(&a.serial).is_some() { "MAC" } else { "caminho" }
                ),
                None => de_novo |= p.tentativas < 3,
            }
        }
        if de_novo {
            self.rever_ate(agora + Duration::from_millis(500));
        }
    }

    /// Deixa UM controle do jeito que deveria estar.
    fn acertar(&mut self, serial: &str) {
        let do_controle = |p: &&Presente| !p.gasto && p.ap.as_ref().is_some_and(|a| a.serial == serial);
        let Some(melhor) = self.presentes.iter().filter(do_controle).min_by_key(|p| p.ap.as_ref().map(|a| a.bt)) else { return };
        let (ap, livre_em) = (melhor.ap.clone().unwrap(), melhor.livre_em);
        let emula = !self.perfis.desativado(serial);

        // Um controle no cabo não pode ter também o Bluetooth vivo: os jogos veriam dois.
        if !ap.bt {
            let bt: Vec<String> =
                self.presentes.iter().filter(do_controle).filter(|p| p.ap.as_ref().is_some_and(|a| a.bt)).map(|p| p.caminho.clone()).collect();
            if !bt.is_empty() {
                let saiu = radio::desligar(serial);
                registro!("[vigia] o cabo assumiu; Bluetooth derrubado: {saiu}");
                if self.vivo(serial).is_some_and(|v| v.ap.bt) {
                    self.encerrar(serial, true);
                }
                for c in bt {
                    if !saiu {
                        self.devolver.retain(|d| d.1 != c);
                        hidhide::esconder(&c);
                    }
                    if let Some(p) = self.presentes.iter_mut().find(|p| p.caminho == c) {
                        p.gasto = true;
                    }
                }
            }
        }

        if let Some(v) = self.vivo(serial) {
            if v.ap.caminho == ap.caminho && v.emula == emula {
                return;
            }
            let mudo = v.ap.caminho != ap.caminho;
            self.encerrar(serial, mudo);
        }
        let livre_em = self.presentes.iter().find(|p| p.caminho == ap.caminho).map_or(livre_em, |p| p.livre_em);
        if !emula && livre_em > Instant::now() {
            return self.rever_ate(livre_em);
        }
        self.assumir(ap, emula);
    }

    fn assumir(&mut self, ap: Aparelho, emula: bool) {
        if emula {
            // Estava para ser devolvido ao Windows: agora continua escondido.
            self.devolver.retain(|d| d.1 != ap.caminho);
        }
        let painel = self.painel(&ap);
        painel.uso.store(0, Relaxed);
        let (mut perfil, mut emprestado) = (painel.perfil(), None);
        if emula && POR_PROGRAMA.load(Relaxed) {
            // Já nasce no perfil do programa em uso, sem uma troca logo depois.
            self.contar();
            self.trocar_frente(em_frente());
            let (certo, de) = self.perfil_certo(&ap.serial, None);
            (perfil, emprestado) = (certo.unwrap_or(self.perfis.perfil(&ap.serial)), de);
            painel.ds4.store(perfil == Perfil::Ds4, Relaxed);
        }
        let ordens = Arc::new(Fila::nova());
        self.proximo_id += 1;
        let id = self.proximo_id;
        let (a, o) = (ap.clone(), ordens.clone());
        let linha = linha("controle", move || controle::rodar(a, painel, o, emula, id));
        self.vivos.push(Vivo { id, ap, emula, ordens, linha: Some(linha), desde: Instant::now(), perfil, pedido: None, emprestado });
    }

    fn painel(&mut self, ap: &Aparelho) -> Arc<Painel> {
        let perfis = &self.perfis;
        let criar = || {
            let p = Painel::novo(&ap.serial, ap.tipo);
            p.ds4.store(perfis.perfil(&ap.serial) == Perfil::Ds4, Relaxed);
            p.luz_do_jogo.store(perfis.luz_do_jogo(&ap.serial), Relaxed);
            Arc::new(p)
        };
        self.paineis.entry(ap.serial.clone()).or_insert_with(criar).clone()
    }

    /// Lista da janela: quem está ligado e com thread, ou desativado (esperando a escuta).
    fn publicar(&mut self) {
        let mut lista: Vec<Arc<Painel>> = PAINEIS.lock().unwrap().clone();
        let antes: Vec<String> = lista.iter().map(|p| p.serial.clone()).collect();
        let mut agora: Vec<Aparelho> = self.vivos.iter().map(|v| v.ap.clone()).collect();
        for a in self.presentes.iter().filter(|p| !p.gasto).filter_map(|p| p.ap.as_ref()) {
            if self.perfis.desativado(&a.serial) && !agora.iter().any(|x| x.serial == a.serial) {
                agora.push(a.clone());
            }
        }
        lista.retain(|p| agora.iter().any(|a| a.serial == p.serial));
        self.paineis.retain(|s, _| agora.iter().any(|a| &a.serial == s));
        for a in &agora {
            let emula = self.vivo(&a.serial).is_some_and(|v| v.emula);
            let p = self.painel(a);
            p.bt.store(a.bt, Relaxed);
            p.emulando.store(emula, Relaxed);
            if !lista.iter().any(|x| x.serial == a.serial) {
                lista.push(p);
            }
        }
        if lista.iter().map(|p| &p.serial).ne(antes.iter()) {
            registro!("[vigia] {} controle(s) na janela", lista.len());
        }
        *PAINEIS.lock().unwrap() = lista;
        avisos::mudou();
    }

    fn encerrar_tudo(&mut self) {
        self.contar();
        for v in &self.vivos {
            v.ordens.por(Ordem::Encerrar { mudo: false }); // todos de uma vez
        }
        for mut v in std::mem::take(&mut self.vivos) {
            if let Some(l) = v.linha.take() {
                let _ = l.join();
            }
        }
        hidhide::devolver_tudo();
        if self.comecou && crate::teste().is_none() {
            hidhide::autorizar(false);
        }
    }
}

#[cfg(test)]
mod teste {
    use super::*;
    use crate::entrada::Tipo;
    use std::process::{Child, Command};

    static FRENTE: Mutex<Option<Programa>> = Mutex::new(None);
    pub fn em_frente() -> Option<Programa> {
        FRENTE.lock().unwrap().clone()
    }

    /// Um programa de verdade (cópia do ping), sem janela.
    struct Aberto(Child, Programa);
    impl Aberto {
        fn novo(nome: &str) -> Aberto {
            let arq = std::env::temp_dir().join(format!("dse-teste-{}-{nome}.exe", std::process::id()));
            if !arq.exists() {
                std::fs::copy(r"C:\Windows\System32\ping.exe", &arq).unwrap();
            }
            let mut c = Command::new(&arq);
            let c = c.args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
            let p = Programa { exe: crate::programa::chave(&arq.to_string_lossy()), pid: c.id() };
            assert!(p.aberto());
            Aberto(c, p)
        }
    }
    impl Drop for Aberto {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Vigia {
        fn frente_de_teste(&mut self, p: Option<&Aberto>) {
            *FRENTE.lock().unwrap() = p.map(|a| a.1.clone());
            self.na_frente(em_frente());
            self.obedecer();
        }
        /// Faz o papel da thread do controle: cumpre a troca e confirma.
        fn obedecer(&mut self) {
            while let Some(o) = self.vivos[0].ordens.tirar() {
                let Ordem::Perfil(Some(p)) = o else { panic!("ordem inesperada") };
                self.perfil_mudou("c1", p);
            }
        }
        fn jogar(&mut self, segundos: u32) {
            self.paineis["c1"].uso.fetch_add(segundos, Relaxed);
        }
        fn no_ar(&self) -> Perfil {
            self.vivos[0].perfil
        }
    }

    #[test]
    fn troca_sozinho_por_programa() {
        use Perfil::{Ds4, Xbox};
        let dir = std::env::temp_dir().join(format!("dse-teste-vigia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        POR_PROGRAMA.store(true, Relaxed);
        let mut v = Vigia::novo();
        v.perfis = Perfis::abrir(dir.clone());
        v.habitos = Habitos::abrir(dir.clone());
        let ap = Aparelho { caminho: "x".into(), tipo: Tipo::Ds4, bt: false, serial: "c1".into(), tam_entrada: 64, tam_saida: 32, tam_recurso: 64 };
        v.painel(&ap);
        v.vivos.push(Vivo {
            id: 1,
            ap,
            emula: true,
            ordens: Arc::new(Fila::nova()),
            linha: None,
            desde: Instant::now(),
            perfil: Xbox,
            pedido: None,
            emprestado: None,
        });

        // Aprende: a pessoa põe DS4 no jogo e joga 6 minutos.
        let jogo = Aberto::novo("jogo");
        v.frente_de_teste(Some(&jogo));
        assert_eq!(v.no_ar(), Xbox, "ainda não sabe nada");
        v.perfil_mudou("c1", Ds4);
        v.jogar(360);
        v.frente_de_teste(None);
        drop(jogo);
        // Fora dali a pessoa prefere Xbox.
        v.perfil_mudou("c1", Xbox);
        assert_eq!(v.perfis.perfil("c1"), Xbox);

        // Da próxima vez troca sozinho, sem mudar o perfil do controle.
        let (jogo, outro) = (Aberto::novo("jogo"), Aberto::novo("outro"));
        v.frente_de_teste(Some(&jogo));
        assert_eq!((v.no_ar(), v.perfis.perfil("c1")), (Ds4, Xbox));
        // Alt+Tab: com o jogo aberto, nada muda.
        v.frente_de_teste(Some(&outro));
        assert_eq!(v.no_ar(), Ds4);
        // Trocou à mão: vale até fechar, mesmo saindo e voltando.
        v.frente_de_teste(Some(&jogo));
        v.perfil_mudou("c1", Xbox);
        v.jogar(40);
        v.frente_de_teste(Some(&outro));
        v.frente_de_teste(Some(&jogo));
        assert_eq!(v.no_ar(), Xbox);
        drop(jogo);

        // Troca rápida não conta. Mas uma só, mantida por um minuto, muda o favorito,
        // mesmo depois de muito tempo no antigo.
        let jogo = Aberto::novo("jogo");
        v.frente_de_teste(Some(&jogo));
        assert_eq!(v.no_ar(), Ds4);
        v.jogar(3600);
        v.perfil_mudou("c1", Xbox);
        v.jogar(90);
        v.frente_de_teste(None);
        assert_eq!(v.habitos.habito("c1", &jogo.1).favorito, Some(Xbox));
        drop(jogo);

        // Fechou o jogo: volta o perfil de antes.
        v.guardar_perfil("c1", Ds4);
        v.frente_de_teste(Some(&outro));
        assert_eq!(v.no_ar(), Ds4);
        let jogo = Aberto::novo("jogo");
        v.frente_de_teste(Some(&jogo));
        assert_eq!(v.no_ar(), Xbox);
        drop(jogo);
        v.frente_de_teste(Some(&outro));
        assert_eq!(v.no_ar(), Ds4);

        // Desligada, não aprende nem troca.
        POR_PROGRAMA.store(false, Relaxed);
        let antes = v.habitos.habito("c1", &outro.1);
        v.jogar(999);
        let jogo = Aberto::novo("jogo");
        v.frente_de_teste(Some(&jogo));
        assert_eq!((v.no_ar(), v.habitos.habito("c1", &outro.1)), (Ds4, antes));
        drop((jogo, outro));
        let _ = std::fs::remove_dir_all(&dir);
        for n in ["jogo", "outro"] {
            let _ = std::fs::remove_file(std::env::temp_dir().join(format!("dse-teste-{}-{n}.exe", std::process::id())));
        }
    }
}
