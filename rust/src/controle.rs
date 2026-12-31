//! Um controle ligado = uma thread, que dorme até chegar algo: report do aparelho,
//! vibração do jogo, ordem da janela ou um prazo. Só ela mexe no aparelho e no
//! controle virtual dele, então não existe trava nem corrida.

use crate::atalhos::{Atalho, Detector};
use crate::avisos;
use crate::entrada::{Entrada, Tipo, copiar_ds4};
use crate::hid::{self, Aparelho};
use crate::registro;
use crate::saida::{self, Cor, Motores, Pedido};
use crate::util::{Alca, Assincrona, Fila};
use crate::vigem::{Perfil, Retorno, Virtual};
use crate::vigia::{Msg, VIGIA};
use crate::{hidhide, radio};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU32, Ordering::Relaxed};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::*;

/// O que a janela mostra de um controle. Sobrevive a trocas de cabo e de emulação.
pub struct Painel {
    pub serial: String,
    pub tipo: Tipo,
    pub bt: AtomicBool,
    pub emulando: AtomicBool,
    pub ds4: AtomicBool,
    pub luz_do_jogo: AtomicBool,
    /// 0-100; -1 = desconhecida.
    pub bateria: AtomicI8,
    pub carregando: AtomicBool,
    pub cor: AtomicU32,
    /// Bit 31 = dedo no touchpad; X nos bits 0-11, Y nos 12-23.
    pub toque: AtomicU32,
    /// Segundos de uso no perfil atual que o vigia ainda não contou.
    pub uso: AtomicU32,
}

impl Painel {
    pub fn novo(serial: &str, tipo: Tipo) -> Painel {
        Painel {
            serial: serial.into(),
            tipo,
            bt: AtomicBool::new(false),
            emulando: AtomicBool::new(false),
            ds4: AtomicBool::new(false),
            luz_do_jogo: AtomicBool::new(false),
            bateria: AtomicI8::new(-1),
            carregando: AtomicBool::new(false),
            cor: AtomicU32::new(0),
            toque: AtomicU32::new(0),
            uso: AtomicU32::new(0),
        }
    }
    pub fn perfil(&self) -> Perfil {
        if self.ds4.load(Relaxed) { Perfil::Ds4 } else { Perfil::Xbox }
    }
}

pub enum Ordem {
    /// None = alternar.
    Perfil(Option<Perfil>),
    /// true = o jogo escolhe a cor.
    Luz(bool),
    Desligar,
    /// `mudo`: o mesmo controle segue por outro caminho, sem apagar as luzes.
    Encerrar {
        mudo: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motivo {
    Falhou,
    Encerrado,
    Desligou,
    Caiu,
}

const MS: u64 = 1000;
const OCIOSO: u64 = 10 * 60 * 1000 * MS;
/// Parado por mais que isto (cena, menu, café) não conta como uso.
const PAUSA: u64 = 30 * 1000 * MS;
const PISCAR: u64 = 500 * MS;
const BATERIA_BAIXA: i8 = 10;

struct Ator {
    ap: Aparelho,
    painel: Arc<Painel>,
    ordens: Arc<Fila<Ordem>>,
    h: Alca,
    leitura: Assincrona,
    escrita: Assincrona,
    /// None = emulação desativada: só escuta os atalhos e a bateria.
    virt: Option<Virtual>,
    detector: Detector,
    antes: Option<Entrada>,
    t0: Instant,
    ultima_atividade: u64,
    ultimo_uso: u64,
    /// Uso ainda não publicado no painel (menos de 1 s).
    uso: u64,
    falhas_leitura: u8,
    reler_em: Option<u64>,

    // Saída: guarda o estado DESEJADO e envia quando o canal está livre. Assim um
    // Bluetooth lento nunca acumula fila: vale sempre o valor mais novo.
    cor: Cor,
    motores_jogo: Motores,
    pulsos: VecDeque<(Motores, u64)>,
    pulso_ate: Option<u64>,
    pisca: Option<(bool, u64)>,
    falta: Falta,
    em_voo: Falta,
    falhas_escrita: u8,
    escrever_em: Option<u64>,
    seq: u8,
}

#[derive(Clone, Copy, Default)]
struct Falta {
    apagar: bool,
    luz: bool,
    motores: bool,
}

/// Corpo da thread.
pub fn rodar(ap: Aparelho, painel: Arc<Painel>, ordens: Arc<Fila<Ordem>>, emular: bool, id: u32) {
    // O atraso do controle não pode depender de quanto o jogo ocupa a CPU.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    let nome = ap.tipo.nome();
    let motivo = match Ator::nascer(ap, painel, ordens, emular) {
        Ok(mut a) => a.laco(),
        Err(e) => {
            registro!("[controle] {nome}: não consegui assumir (emular={emular}): erro {e}");
            Motivo::Falhou
        }
    };
    registro!("[controle] {nome} encerrado: {motivo:?}");
    VIGIA.por(Msg::Fim(id, motivo));
}

impl Ator {
    fn nascer(ap: Aparelho, painel: Arc<Painel>, ordens: Arc<Fila<Ordem>>, emular: bool) -> Result<Ator, u32> {
        if emular {
            hidhide::esconder(&ap.caminho);
        }
        let h = hid::abrir(&ap.caminho)?;
        let perfil = painel.perfil();
        let virt = if emular { Some(Virtual::criar(perfil)?) } else { None };
        if !emular && ap.bt {
            // Por BT o report completo (bateria, todos os botões) só vem depois de o PC
            // pedir a calibração; emulando, a escrita da luz já faz esse papel.
            let id = if ap.tipo == Tipo::Ds4 { 0x02 } else { 0x05 };
            if let Err(e) = hid::recurso(h.0, id, ap.tam_recurso.max(64)) {
                registro!("[controle] não consegui pedir o report completo: erro {e}");
            }
        }
        registro!("[controle] {} via {} (emular={emular}, {})", ap.tipo.nome(), if ap.bt { "BT" } else { "USB" }, perfil.nome());
        let cor = perfil.cor();
        painel.cor.store(em_u32(cor), Relaxed);
        Ok(Ator {
            leitura: Assincrona::nova(ap.tam_entrada.max(64) as usize),
            escrita: Assincrona::nova(ap.tam_saida as usize),
            falta: Falta { apagar: emular && ap.tipo == Tipo::DualSense, luz: emular, motores: false },
            ap,
            painel,
            ordens,
            h,
            virt,
            cor,
            detector: Detector::default(),
            antes: None,
            t0: Instant::now(),
            ultima_atividade: 0,
            ultimo_uso: 0,
            uso: 0,
            falhas_leitura: 0,
            reler_em: None,
            motores_jogo: Motores::default(),
            pulsos: VecDeque::new(),
            pulso_ate: None,
            pisca: None,
            em_voo: Falta::default(),
            falhas_escrita: 0,
            escrever_em: None,
            seq: 0,
        })
    }

    fn agora(&self) -> u64 {
        self.t0.elapsed().as_micros() as u64
    }

    fn laco(&mut self) -> Motivo {
        if let Some(m) = self.pedir_leitura() {
            return m;
        }
        let motivo = loop {
            let agora = self.agora();
            if let Some(m) = self.prazos(agora) {
                break m;
            }
            self.escrever(agora);

            let mut alcas = [self.ordens.evento.0; 4];
            let mut quem = [0u8; 4];
            let mut n = 1;
            let mut mais = |h: HANDLE, q: u8| {
                alcas[n] = h;
                quem[n] = q;
                n += 1;
            };
            if self.escrita.pendente {
                mais(self.escrita.evento.0, 1);
            }
            if let Some(v) = self.virt.as_ref().filter(|v| v.retorno.pendente) {
                mais(v.retorno.evento.0, 2);
            }
            if self.leitura.pendente {
                mais(self.leitura.evento.0, 3);
            }
            let r = unsafe { WaitForMultipleObjects(n as u32, alcas.as_ptr(), 0, self.quanto_dormir(agora)) };
            if r == WAIT_FAILED {
                break Motivo::Caiu;
            }
            let fim = match quem.get(r.wrapping_sub(WAIT_OBJECT_0) as usize) {
                Some(0) => self.cumprir_ordens(),
                Some(1) => {
                    self.escrita_terminou();
                    None
                }
                Some(2) => {
                    self.retorno_do_jogo();
                    None
                }
                Some(_) => self.leitura_terminou(),
                None => None, // venceu um prazo
            };
            if let Some(m) = fim {
                break m;
            }
        };
        if motivo != Motivo::Encerrado {
            // Já não há para quem mandar a despedida (ou ela já foi).
            self.leitura.cancelar(&self.h);
            self.escrita.cancelar(&self.h);
        }
        motivo
    }

    fn quanto_dormir(&self, agora: u64) -> u32 {
        let prazos =
            [self.pulso_ate, self.pisca.map(|p| p.1), self.escrever_em, self.reler_em, self.dorme_ocioso().then(|| self.ultima_atividade + OCIOSO)];
        match prazos.into_iter().flatten().min() {
            Some(p) => p.saturating_sub(agora).div_ceil(MS) as u32,
            None => INFINITE,
        }
    }

    /// Só Bluetooth: no cabo o USB alimenta o controle.
    fn dorme_ocioso(&self) -> bool {
        self.ap.bt && self.virt.is_some()
    }

    fn prazos(&mut self, agora: u64) -> Option<Motivo> {
        let venceu = |p: Option<u64>| p.is_some_and(|p| agora >= p);
        if venceu(self.pulso_ate) {
            self.pulsos.pop_front();
            self.pulso_ate = self.pulsos.front().map(|p| agora + p.1);
            self.falta.motores = true;
        }
        if venceu(self.pisca.map(|p| p.1)) {
            let aceso = self.pisca.is_some_and(|p| p.0);
            self.pisca = Some((!aceso, agora + PISCAR));
            self.falta.luz = true;
        }
        if venceu(self.escrever_em) {
            self.escrever_em = None;
        }
        if venceu(self.reler_em) {
            self.reler_em = None;
            if let Some(m) = self.pedir_leitura() {
                return Some(m);
            }
        }
        if self.dorme_ocioso() && agora >= self.ultima_atividade + OCIOSO {
            registro!("[controle] {} parado há 10 minutos: desligando", self.ap.tipo.nome());
            self.ultima_atividade = agora;
            return self.desligar();
        }
        None
    }

    // ---- entrada ----

    fn pedir_leitura(&mut self) -> Option<Motivo> {
        let r = self.leitura.ler(&self.h);
        r.err().and_then(|e| self.leitura_falhou(e))
    }

    fn leitura_falhou(&mut self, e: u32) -> Option<Motivo> {
        self.falhas_leitura += 1;
        let sumiu = matches!(
            e,
            ERROR_DEVICE_NOT_CONNECTED
                | ERROR_NO_SUCH_DEVICE
                | ERROR_GEN_FAILURE
                | ERROR_INVALID_HANDLE
                | ERROR_OPERATION_ABORTED
                | ERROR_DEVICE_REMOVED
        );
        registro!("[controle] leitura de {} falhou: erro {e}", self.ap.tipo.nome());
        if sumiu || self.falhas_leitura >= 10 {
            return Some(Motivo::Caiu);
        }
        self.reler_em = Some(self.agora() + 500 * MS);
        None
    }

    fn leitura_terminou(&mut self) -> Option<Motivo> {
        let n = match self.leitura.concluir(&self.h) {
            Ok(n) => n,
            Err(ERROR_IO_INCOMPLETE) => return None,
            Err(e) => return self.leitura_falhou(e),
        };
        self.falhas_leitura = 0;
        let fim = self.processar(n);
        if fim.is_some() {
            return fim;
        }
        self.pedir_leitura()
    }

    fn processar(&mut self, n: usize) -> Option<Motivo> {
        let (tipo, bt) = (self.ap.tipo, self.ap.bt);
        let r = &self.leitura.buf[..n];
        if r.first() != Some(&tipo.id_completo(bt)) {
            return None;
        }
        let e = Entrada::ler(tipo, bt, r)?;
        let agora = self.t0.elapsed().as_micros() as u64;
        if let Some(v) = &mut self.virt {
            let ok = match (v.perfil, tipo) {
                (Perfil::Xbox, _) => v.enviar_xbox(&e),
                (Perfil::Ds4, Tipo::Ds4) => v.enviar_ds4(&copiar_ds4(bt, r)),
                (Perfil::Ds4, Tipo::DualSense) => {
                    let pacote = v.proximo_pacote();
                    v.enviar_ds4(&e.para_ds4((agora * 3 / 16) as u16, pacote))
                }
            };
            if let Err(e) = ok {
                registro!("[controle] o controle virtual recusou um report: erro {e}");
            }
            if e.em_uso(self.antes.as_ref()) {
                self.ultima_atividade = agora;
                let passou = agora - std::mem::replace(&mut self.ultimo_uso, agora);
                self.uso += if passou < PAUSA { passou } else { 0 };
                if self.uso >= 1000 * MS {
                    self.painel.uso.fetch_add((self.uso / (1000 * MS)) as u32, Relaxed);
                    self.uso %= 1000 * MS;
                }
            }
        }
        let antes = self.antes.replace(e);
        self.publicar(&e, antes.as_ref());

        let mut atalhos = [None; 4];
        let mut n = 0;
        self.detector.passo(&e, agora, |a| {
            atalhos[n] = Some(a);
            n += 1;
        });
        atalhos.into_iter().flatten().find_map(|a| self.atalho(a))
    }

    /// Bateria e dedo, só quando mudam.
    fn publicar(&mut self, e: &Entrada, antes: Option<&Entrada>) {
        let p = &self.painel;
        if e.toque || antes.is_some_and(|a| a.toque) {
            let t = (e.toque as u32) << 31 | (e.toque_y as u32) << 12 | e.toque_x as u32;
            if p.toque.swap(t, Relaxed) != t {
                avisos::toque();
            }
        }
        if antes.is_some_and(|a| a.bateria_crua == e.bateria_crua) {
            return;
        }
        registro!(
            "[bateria] {}: byte 0x{:02X} = {}%{}",
            self.ap.tipo.nome(),
            e.bateria_crua,
            e.bateria,
            if e.carregando { " carregando" } else { "" }
        );
        p.bateria.store(e.bateria, Relaxed);
        p.carregando.store(e.carregando, Relaxed);
        avisos::mudou();
        let baixa = self.virt.is_some() && (0..=BATERIA_BAIXA).contains(&e.bateria) && !e.carregando;
        if baixa != self.pisca.is_some() {
            self.pisca = baixa.then_some((false, 0));
            self.falta.luz = true;
        }
    }

    // ---- atalhos e ordens ----

    fn atalho(&mut self, a: Atalho) -> Option<Motivo> {
        let serial = self.ap.serial.clone();
        let emulando = self.virt.is_some();
        registro!("[controle] atalho {a:?} (emulando={emulando})");
        match a {
            // Tato bem fraco: "chegou em meio segundo, solte para alternar a emulação".
            Atalho::AvisoPs => self.pulsar(&[(1, 1, 55)]),
            Atalho::Desligar => {
                if self.ap.bt {
                    return self.desligar();
                }
            }
            Atalho::AlternarEmulacao => VIGIA.por(Msg::Emular(serial, !emulando, None)),
            Atalho::PerfilPs | Atalho::PerfilXbox => {
                let p = if a == Atalho::PerfilPs { Perfil::Ds4 } else { Perfil::Xbox };
                if emulando {
                    return self.trocar_perfil(p);
                }
                // Desativada: grave subindo em degraus e volta já nesse perfil.
                self.pulsar(&[(60, 0, 60), (130, 0, 60), (200, 0, 90)]);
                self.esvaziar_pulsos();
                VIGIA.por(Msg::Emular(serial, true, Some(p)));
            }
            Atalho::AlternarLuz => {
                if emulando {
                    let jogo = !self.painel.luz_do_jogo.load(Relaxed);
                    self.definir_luz(jogo);
                    self.pulsar(&[(0, 190, 60), (0, 0, 70), (0, 190, 60)]);
                }
            }
        }
        None
    }

    fn cumprir_ordens(&mut self) -> Option<Motivo> {
        while let Some(o) = self.ordens.tirar() {
            let fim = match o {
                Ordem::Perfil(p) => {
                    // "O outro" é o oposto do que existe, não do que a tela já prometeu.
                    let atual = self.virt.as_ref().map(|v| v.perfil);
                    atual.and_then(|a| self.trocar_perfil(p.unwrap_or(a.outro())))
                }
                Ordem::Luz(jogo) => {
                    self.definir_luz(jogo);
                    None
                }
                Ordem::Desligar => self.desligar(),
                Ordem::Encerrar { mudo } => {
                    self.despedida(mudo);
                    Some(Motivo::Encerrado)
                }
            };
            if fim.is_some() {
                return fim;
            }
        }
        None
    }

    /// Se o Windows não derrubar a conexão, o controle segue emulado.
    fn desligar(&mut self) -> Option<Motivo> {
        if self.ap.bt && radio::desligar(&self.ap.serial) {
            return Some(Motivo::Desligou);
        }
        registro!("[controle] o Windows não desligou o controle");
        None
    }

    fn definir_luz(&mut self, jogo: bool) {
        self.painel.luz_do_jogo.store(jogo, Relaxed);
        if !jogo {
            self.pintar(self.painel.perfil().cor());
            self.falta.luz = true;
        }
        VIGIA.por(Msg::LuzMudou(self.ap.serial.clone(), jogo));
        avisos::mudou();
    }

    fn trocar_perfil(&mut self, novo: Perfil) -> Option<Motivo> {
        let velho = self.virt.as_ref()?.perfil;
        if velho == novo {
            return None;
        }
        self.motores_jogo = Motores::default();
        self.falta.motores = true;
        self.virt = None; // solta o antigo antes: nunca dois virtuais ao mesmo tempo
        self.virt = Virtual::criar(novo).or_else(|_| Virtual::criar(velho)).ok();
        let Some(v) = &self.virt else { return Some(Motivo::Falhou) };
        let p = v.perfil;
        self.painel.ds4.store(p == Perfil::Ds4, Relaxed);
        if !self.painel.luz_do_jogo.load(Relaxed) {
            self.pintar(p.cor());
        }
        VIGIA.por(Msg::PerfilMudou(self.ap.serial.clone(), p));
        avisos::mudou();
        None
    }

    fn retorno_do_jogo(&mut self) {
        let Some(r) = self.virt.as_mut().and_then(Virtual::ler_retorno) else { return };
        let (m, cor) = match r {
            Retorno::Vibrar { forte, fraco } => (Motores { forte, fraco }, None),
            Retorno::VibrarECor { forte, fraco, cor } => (Motores { forte, fraco }, Some(cor)),
        };
        if m != self.motores_jogo {
            self.motores_jogo = m;
            self.falta.motores = true;
            if m != Motores::default() {
                self.ultima_atividade = self.agora();
            }
        }
        // Só cor NOVA conta como uso: jogo parado repetindo a mesma não segura o
        // controle ligado para sempre.
        if let Some(c) = cor.filter(|&c| c != self.cor && self.painel.luz_do_jogo.load(Relaxed)) {
            self.pintar(c);
            self.ultima_atividade = self.agora();
        }
    }

    // ---- saída ----

    fn pintar(&mut self, cor: Cor) {
        self.cor = cor;
        self.falta.luz = true;
        self.painel.cor.store(em_u32(cor), Relaxed);
        avisos::mudou();
    }

    fn pulsar(&mut self, passos: &[(u8, u8, u64)]) {
        self.pulsos = passos.iter().map(|&(forte, fraco, ms)| (Motores { forte, fraco }, ms * MS)).collect();
        self.pulso_ate = self.pulsos.front().map(|p| self.agora() + p.1);
        self.falta.motores = true;
    }

    /// Toca os pulsos até o fim aqui mesmo: em seguida esta thread vai encerrar.
    fn esvaziar_pulsos(&mut self) {
        while let Some(ate) = self.pulso_ate {
            let agora = self.agora();
            self.escrever(agora);
            if self.escrita.pendente {
                let r = self.escrita.esperar(&self.h, 200);
                self.escrita_resultado(r.map(drop));
            }
            let agora = self.agora();
            std::thread::sleep(std::time::Duration::from_micros(ate.saturating_sub(agora)));
            self.prazos(ate.max(agora));
        }
        let agora = self.agora();
        self.escrever(agora);
    }

    fn escrever(&mut self, agora: u64) {
        let f = self.falta;
        if self.escrita.pendente || self.escrever_em.is_some() || !(f.apagar || f.luz || f.motores) {
            return;
        }
        let motores = self.pulsos.front().map_or(self.motores_jogo, |p| p.0);
        let pedido = if f.apagar {
            self.em_voo = Falta { apagar: true, ..Falta::default() };
            self.falta.apagar = false;
            Pedido::Apagar
        } else {
            self.em_voo = f;
            self.falta = Falta::default();
            if self.virt.is_none() {
                Pedido::Vibrar(motores)
            } else {
                let cor = match self.pisca {
                    Some((aceso, _)) => (if aceso { 64 } else { 0 }, 0, 0),
                    None => self.cor,
                };
                Pedido::Luz { cor, motores, motores_valem: f.motores }
            }
        };
        self.preparar(pedido);
        if let Err(e) = self.escrita.escrever(&self.h) {
            self.escrita_falhou(e, agora);
        }
    }

    fn preparar(&mut self, p: Pedido) {
        let r = saida::montar(self.ap.tipo, self.ap.bt, self.seq, p);
        self.seq = self.seq.wrapping_add(1);
        let n = r.n.min(self.escrita.buf.len());
        self.escrita.buf.fill(0);
        self.escrita.buf[..n].copy_from_slice(&r.b[..n]);
    }

    fn escrita_terminou(&mut self) {
        match self.escrita.concluir(&self.h) {
            Err(ERROR_IO_INCOMPLETE) => {}
            r => self.escrita_resultado(r.map(drop)),
        }
    }

    fn escrita_resultado(&mut self, r: Result<(), u32>) {
        match r {
            Ok(()) => self.falhas_escrita = 0,
            Err(e) => {
                let agora = self.agora();
                self.escrita_falhou(e, agora);
            }
        }
    }

    /// Logo depois de conectar o controle às vezes recusa: insiste um pouco e desiste.
    fn escrita_falhou(&mut self, e: u32, agora: u64) {
        self.falhas_escrita += 1;
        if self.falhas_escrita >= 5 {
            registro!("[controle] {} não aceita luz/vibração: erro {e}", self.ap.tipo.nome());
            self.falhas_escrita = 0;
            return;
        }
        self.falta.apagar |= self.em_voo.apagar;
        self.falta.luz |= self.em_voo.luz;
        self.falta.motores |= self.em_voo.motores;
        self.escrever_em = Some(agora + 150 * MS * self.falhas_escrita as u64);
    }

    /// Motores parados sempre; no DualSense, também as luzes que nós acendemos.
    fn despedida(&mut self, mudo: bool) {
        self.leitura.cancelar(&self.h);
        if self.escrita.pendente {
            let _ = self.escrita.esperar(&self.h, 300);
        }
        let vibrando = self.motores_jogo != Motores::default() || !self.pulsos.is_empty();
        let zero = Motores::default();
        let p = match (self.virt.is_some(), self.ap.tipo) {
            (true, Tipo::DualSense) if !mudo => Pedido::Apagar,
            (true, _) if vibrando => Pedido::Luz { cor: self.cor, motores: zero, motores_valem: true },
            (false, _) if vibrando => Pedido::Vibrar(zero),
            _ => return,
        };
        self.preparar(p);
        if self.escrita.escrever(&self.h).is_ok() {
            let _ = self.escrita.esperar(&self.h, 500);
        }
    }
}

fn em_u32(c: Cor) -> u32 {
    (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}
