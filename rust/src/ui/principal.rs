//! A janela principal: estado, mensagens do Windows e o que cada clique faz.
//!
//! O estado mora numa célula da thread da janela. Nada que rode um laço próprio
//! (menu, caixa de mensagem, mostrar janela) pode ser chamado com ele emprestado.

use super::desenho::*;
use super::popup::{self, Item, Onde};
use super::telas::{ALTURA, LARGURA, PRAZOS, cor_da_bateria, nome_de, sim};
use super::{CASA, Id, Janela, assistente, bandeja, cantos, escala, modulo, registrar_classe, teclas};
use crate::ajustes::{Ajustes, Teclas};
use crate::atualiza::{self, Novidade, VERSAO};
use crate::avisos::*;
use crate::controle::Painel;
use crate::entrada::Tipo;
use crate::relogio::Local;
use crate::util::{linha, soltar_dll, w};
use crate::vigem::Perfil;
use crate::vigia::{Msg, VIGIA};
use crate::{deps, inicio, processo, programa, registro, vigia};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pagina {
    Inicio,
    Opcoes,
    Ajuda,
}

#[derive(Clone, Copy)]
pub enum Rol {
    Lista,
    Opcoes,
    Ajuda,
}

pub struct App {
    pub j: Janela,
    pub ajustes: Ajustes,
    pub pagina: Pagina,
    pub faltam_drivers: bool,
    pub borda_propria: bool,
    pub selecionado: Option<String>,
    pub imagens: Option<(Tipo, Vec<Imagem>)>,
    pub area_da_imagem: Ret,
    pub rolagem: [f32; 3],
    pub areas: [(Ret, f32); 3],
    pub altura_ajuda: f32,
    /// Chaves das opções: (ligada, posição da bolinha 0-1).
    pub chaves: [(bool, f32); 4],
    pub ocupada: [bool; 4],
    animando: Option<(usize, Instant)>,
    arrastando: Option<(usize, f32, f32)>,
    /// 0 = não; até 1 = o vermelho do X crescendo.
    pub segurando: f32,
    apertou_x: Option<Instant>,
    pub falhas: Vec<&'static str>,
    /// Ação esperando as teclas, e o texto do botão dela.
    pub capturando: Option<(&'static str, String)>,
    pub nova: Option<Novidade>,
    pub mostra_nova: bool,
    pub andamento: String,
    pub procurando: bool,
    perdeu_foco: Option<Instant>,
    clique_bandeja: Option<Instant>,
    ignorar_bandeja: Option<Instant>,
    /// Clicar no balão atualiza (só no aviso de versão nova).
    balao_atualiza: bool,
    pub teste: Option<Vec<Arc<Painel>>>,
    vigia_ligada: bool,
    saindo: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn com<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}
fn janela() -> HWND {
    JANELA.load(Acquire)
}

const T_DICA: usize = 1;
const T_SEGURAR: usize = 2;
const T_CHAVE: usize = 3;
const T_TOQUE: usize = 4;
const T_RECUSA: usize = 5;
const T_CLIQUE: usize = 6;
const T_ATUALIZA: usize = 7;
const T_CAPTURA: usize = 8;
const T_ENXUGAR: usize = 9;

fn relogio(id: usize, ms: u32) {
    unsafe { SetTimer(janela(), id, ms, None) };
}
fn parar(id: usize) {
    unsafe { KillTimer(janela(), id) };
}

/// Entrega `f` à thread da janela.
pub fn na_janela(f: impl FnOnce() + Send + 'static) {
    let c: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    let p = Box::into_raw(c);
    if !avisar(WM_TAREFA, 0, p as isize) {
        drop(unsafe { Box::from_raw(p) });
    }
}

/// Trabalho demorado fora da janela; `depois` roda nela, com o resultado.
static FUNDO: AtomicU32 = AtomicU32::new(0);

pub fn em_fundo<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, depois: impl FnOnce(T) + Send + 'static) {
    FUNDO.fetch_add(1, AcqRel);
    linha("fundo", move || {
        let r = f();
        na_janela(move || {
            FUNDO.fetch_sub(1, AcqRel);
            depois(r);
            soltar_dlls();
        });
    });
}

pub fn caixa(dona: HWND, texto: &str, titulo: &str, tipo: u32) -> i32 {
    unsafe { MessageBoxW(dona, w(texto).as_ptr(), w(titulo).as_ptr(), tipo) }
}

impl App {
    pub fn novo(h: HWND, ajustes: Ajustes, faltam_drivers: bool) -> App {
        let minimizado = !ajustes.abrir_janela;
        let por_programa = ajustes.por_programa;
        App {
            j: Janela::nova(h),
            ajustes,
            pagina: Pagina::Inicio,
            faltam_drivers,
            borda_propria: false,
            selecionado: None,
            imagens: None,
            area_da_imagem: Ret::default(),
            rolagem: [0.0; 3],
            areas: [(Ret::default(), 0.0); 3],
            altura_ajuda: 0.0,
            chaves: [(false, 0.0), (false, 0.0), (minimizado, minimizado as u8 as f32), (por_programa, por_programa as u8 as f32)],
            ocupada: [false; 4],
            animando: None,
            arrastando: None,
            segurando: 0.0,
            apertou_x: None,
            falhas: vec![],
            capturando: None,
            nova: None,
            mostra_nova: false,
            andamento: String::new(),
            procurando: false,
            perdeu_foco: None,
            clique_bandeja: None,
            ignorar_bandeja: None,
            balao_atualiza: false,
            teste: None,
            vigia_ligada: false,
            saindo: false,
        }
    }

    pub fn paineis(&self) -> Vec<Arc<Painel>> {
        self.teste.clone().unwrap_or_else(vigia::paineis)
    }
    pub fn indice_selecionado(&self, ps: &[Arc<Painel>]) -> Option<usize> {
        let i = ps.iter().position(|p| Some(&p.serial) == self.selecionado.as_ref());
        i.or((!ps.is_empty()).then_some(0))
    }
    fn alvo(&self) -> Option<Arc<Painel>> {
        let ps = self.paineis();
        self.indice_selecionado(&ps).map(|i| ps[i].clone())
    }

    /// O ícone já existe no .exe; desenha direto no tamanho certo.
    pub fn icone_do_programa(&self, t: &mut Tela, x: f32, y: f32, lado: f32) {
        let px = |v: f32| (v * t.esc).round() as i32;
        unsafe {
            let i = LoadImageW(modulo(), 1 as _, IMAGE_ICON, px(lado), px(lado), 0);
            DrawIconEx(t.dc(), px(x), px(y), i, px(lado), px(lado), 0, null_mut(), DI_NORMAL);
            DestroyIcon(i);
        }
    }

    // ---- perfil, emulação e luz ----
    // A tela muda na hora; a thread do controle confirma em seguida.

    fn escolher_perfil(&mut self, p: Perfil) {
        let Some(c) = self.alvo() else { return };
        if sim(&c.emulando) {
            VIGIA.por(Msg::Perfil(c.serial.clone(), Some(p)));
        } else {
            VIGIA.por(Msg::Emular(c.serial.clone(), true, Some(p)));
            c.emulando.store(true, Relaxed);
        }
        c.ds4.store(p == Perfil::Ds4, Relaxed);
        repintar(self.j.h);
    }

    fn desativar(&mut self) {
        let Some(c) = self.alvo().filter(|c| sim(&c.emulando)) else { return };
        c.emulando.store(false, Relaxed);
        VIGIA.por(Msg::Emular(c.serial.clone(), false, None));
        repintar(self.j.h);
    }

    fn alternar_emulacao(&mut self) {
        let Some(c) = self.alvo() else { return };
        if sim(&c.emulando) {
            return self.desativar();
        }
        // Só liga: não é uma escolha de perfil.
        c.emulando.store(true, Relaxed);
        VIGIA.por(Msg::Emular(c.serial.clone(), true, None));
        repintar(self.j.h);
    }

    fn escolher_luz(&mut self, jogo: bool) {
        let Some(c) = self.alvo().filter(|c| sim(&c.emulando)) else { return };
        c.luz_do_jogo.store(jogo, Relaxed);
        VIGIA.por(Msg::Luz(c.serial.clone(), jogo));
        repintar(self.j.h);
    }

    fn selecionar(&mut self, i: usize) {
        if let Some(p) = self.paineis().get(i) {
            self.selecionado = Some(p.serial.clone());
            repintar(self.j.h);
        }
    }

    // ---- páginas ----

    pub fn ir(&mut self, p: Pagina) {
        self.cancelar_captura();
        self.pagina = p;
        self.j.foco = None;
        if p == Pagina::Opcoes {
            // O Agendador responde em ~50 ms: pergunta fora daqui.
            em_fundo(inicio::estado, |(win, rapido)| {
                com(|a| {
                    a.chaves[0] = (win, win as u8 as f32);
                    a.chaves[1] = (rapido, rapido as u8 as f32);
                    repintar(a.j.h);
                });
            });
        }
        repintar(self.j.h);
    }

    // ---- captura de teclas ----

    fn capturar(&mut self, acao: &'static str) {
        self.cancelar_captura();
        self.capturando = Some((acao, "aperte as teclas…".into()));
        teclas::soltar(self.j.h); // a combinação já registrada não pode roubar a tecla
        repintar(self.j.h);
    }

    fn cancelar_captura(&mut self) {
        let Some((acao, _)) = self.capturando.take() else { return };
        parar(T_RECUSA);
        if self.ajustes.atalho(acao).is_some_and(|t| t.vk == 0) {
            self.ajustes.definir_atalho(acao, None); // novo sem teclas não fica
        }
        self.gravar_atalhos();
    }

    fn gravar_atalhos(&mut self) {
        self.ajustes.salvar();
        self.falhas = teclas::aplicar(self.j.h, &self.ajustes);
        repintar(self.j.h);
    }

    fn tecla_capturada(&mut self, vk: u32) {
        let Some((acao, _)) = self.capturando else { return };
        let vk16 = vk as u16;
        if vk16 == VK_ESCAPE {
            return self.cancelar_captura();
        }
        if matches!(vk16, VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN | VK_LCONTROL..=VK_RMENU | VK_LSHIFT | VK_RSHIFT) {
            return;
        }
        let ap = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
        let mut mods = 0;
        for (sim, bit) in [(ap(VK_CONTROL), MOD_CONTROL), (ap(VK_MENU), MOD_ALT), (ap(VK_SHIFT), MOD_SHIFT), (ap(VK_LWIN) || ap(VK_RWIN), MOD_WIN)] {
            mods |= if sim { bit } else { 0 };
        }
        let novo = Teclas { mods, vk };
        let recusa = if mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
            Some("use Ctrl/Alt/Win + tecla".to_string())
        } else {
            self.ajustes.atalhos.iter().find(|a| a.0 != acao && a.1 == novo).map(|a| format!("já usado: {}", teclas::rotulo(&a.0)))
        };
        if let Some(motivo) = recusa {
            self.capturando = Some((acao, motivo));
            relogio(T_RECUSA, 1500);
            return repintar(self.j.h);
        }
        self.capturando = None;
        parar(T_RECUSA);
        self.ajustes.definir_atalho(acao, Some(novo));
        self.gravar_atalhos();
    }

    // ---- rolagem ----

    fn rolar_em(&mut self, x: f32, y: f32, passos: f32) {
        let i = match self.pagina {
            Pagina::Inicio => Rol::Lista,
            Pagina::Opcoes => Rol::Opcoes,
            Pagina::Ajuda => Rol::Ajuda,
        } as usize;
        let (area, total) = self.areas[i];
        if area.tem(x, y) && total > area.a {
            self.rolagem[i] = (self.rolagem[i] - passos * 48.0).clamp(0.0, total - area.a);
            repintar(self.j.h);
        }
    }

    /// Navegando por Tab: traz para dentro da área o que está fora dela.
    fn mostrar_foco(&mut self) {
        let i = match self.pagina {
            Pagina::Opcoes => Rol::Opcoes as usize,
            _ => return,
        };
        let (area, total) = self.areas[i];
        let Some(z) = self.j.foco.and_then(|f| self.j.zona(f)) else { return };
        if z.r.y < area.y {
            return;
        }
        if z.r.a < 21.0 {
            let fim = z.r.y >= area.fim_y() - 21.0;
            self.rolagem[i] = if fim { total - area.a } else { 0.0 };
        }
    }

    // ---- mouse ----

    fn mover(&mut self, l: LPARAM) {
        let (x, y) = self.j.ponto(l);
        if let Some((i, y0, rol0)) = self.arrastando {
            let (area, total) = self.areas[i];
            let thumb = (area.a * area.a / total).max(16.0);
            self.rolagem[i] = rol0 + (y - y0) * (total - area.a) / (area.a - thumb).max(1.0);
            return repintar(self.j.h);
        }
        if self.j.mouse(x, y) {
            popup::sair_do_mouse(self.j.h);
            parar(T_DICA);
            if self.j.em(x, y).is_some_and(|z| !z.dica.is_empty()) && self.j.apertado.is_none() {
                relogio(T_DICA, 1000);
            }
        }
    }

    fn apertar(&mut self, l: LPARAM) {
        let (x, y) = self.j.ponto(l);
        self.j.mouse(x, y);
        parar(T_DICA);
        self.j.mostra_foco = false;
        self.j.apertado = self.j.sobre;
        self.j.foco = self.j.sobre.filter(|i| self.j.zona(*i).is_some_and(|z| z.foco));
        match self.j.sobre {
            Some(Id::Rolagem(i)) => self.arrastando = Some((i as usize, y, self.rolagem[i as usize])),
            Some(Id::Fechar) => {
                self.apertou_x = Some(Instant::now());
                relogio(T_SEGURAR, 15);
            }
            _ => {}
        }
        unsafe { SetCapture(self.j.h) };
    }

    /// Devolve o que foi clicado.
    fn soltar(&mut self, l: LPARAM) -> Option<Id> {
        let (x, y) = self.j.ponto(l);
        let apertado = self.j.apertado.take();
        self.arrastando = None;
        self.largar_x();
        let agora = self.j.em(x, y).map(|z| z.id);
        apertado.filter(|a| Some(*a) == agora)
    }

    fn largar_x(&mut self) {
        if self.apertou_x.take().is_some() {
            parar(T_SEGURAR);
            self.segurando = 0.0;
            self.j.sujar(Some(Id::Fechar));
        }
    }

    // ---- posição ----

    fn guardar_posicao(&mut self) {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.j.h, &mut r) };
        let e = escala(self.j.h) as f64;
        self.ajustes.janela = Some((r.left as f64 / e, r.top as f64 / e));
        self.ajustes.salvar();
    }

    /// Escondida: devolve ao Windows tudo o que só serve para desenhar.
    fn esvaziar(&mut self) {
        self.imagens = None;
        self.j.sobre = None;
        self.j.zonas = vec![];
    }

    /// Informação dos controles e, embaixo, as ações.
    pub fn itens_da_bandeja(&self) -> Vec<Item> {
        let ps = self.paineis();
        let info = |s: String| Item::Info(s, String::new(), TEXTO_2);
        let mut v = vec![];
        if self.faltam_drivers {
            v.push(info("Faltam drivers: abra o DSE".into()));
        } else if ps.is_empty() {
            v.push(info("Nenhum controle conectado".into()));
        }
        for (i, c) in ps.iter().enumerate() {
            let nome = format!("{} · {}", nome_de(&ps, i), if sim(&c.bt) { "Bluetooth" } else { "USB" });
            let pct = c.bateria.load(Relaxed);
            let mut d = vec![];
            if pct >= 0 {
                d.push(format!("{pct}%"));
                if sim(&c.carregando) {
                    d.push("carregando".into());
                }
            }
            if !sim(&c.emulando) {
                d.push("sem emulação".into());
            }
            v.push(Item::Info(nome, d.join(" · "), if pct >= 0 { cor_da_bateria(pct) } else { TEXTO_2 }));
        }
        v.push(Item::Separador);
        v.push(Item::Acao("Opções".into()));
        v.push(Item::Acao(match &self.nova {
            Some(n) => format!("Atualizar para a versão {}", n.versao),
            None => "Procurar atualização".into(),
        }));
        v.push(Item::Separador);
        v.push(Item::Acao("Fechar o DSE".into()));
        v
    }
}

// ===================================================================
// Ações: rodam sem o App emprestado
// ===================================================================

fn executar(id: Id) {
    match id {
        Id::Minimizar => unsafe {
            ShowWindow(janela(), SW_MINIMIZE);
        },
        Id::Fechar => esconder(),
        Id::Ajuda | Id::Opcoes => {
            _ = com(|a| {
                let p = if id == Id::Ajuda { Pagina::Ajuda } else { Pagina::Opcoes };
                a.ir(if a.pagina == p { Pagina::Inicio } else { p });
            })
        }
        Id::Voltar => _ = com(|a| a.ir(Pagina::Inicio)),
        Id::Perfil(p) => _ = com(|a| a.escolher_perfil(p)),
        Id::Desativar => _ = com(|a| a.desativar()),
        Id::Luz(j) => _ = com(|a| a.escolher_luz(j)),
        Id::Corpo => _ = com(|a| a.alternar_emulacao()),
        Id::Touchpad => {
            _ = com(|a| match a.alvo() {
                Some(c) if sim(&c.emulando) => a.escolher_luz(!sim(&c.luz_do_jogo)),
                _ => a.alternar_emulacao(),
            })
        }
        Id::Controle(i) => _ = com(|a| a.selecionar(i as usize)),
        Id::Desligar(i) => {
            _ = com(|a| {
                if let Some(c) = a.paineis().get(i as usize) {
                    VIGIA.por(Msg::Desligar(c.serial.clone()));
                }
            })
        }
        Id::Dica => {
            if com(|a| a.faltam_drivers) == Some(true) {
                assistente::abrir()
            } else {
                _ = processo::no_navegador("ms-settings:bluetooth")
            }
        }
        Id::Atualizar => atualizar_agora(),
        Id::Procurar => procurar(true),
        Id::Chave(i) => mudar_chave(i as usize),
        Id::Prazo => menu_do_prazo(),
        Id::NovoAtalho => menu_novo_atalho(),
        Id::Teclas(i) => _ = com(|a| a.capturar(teclas::ACOES[i as usize].0)),
        Id::Tirar(i) => {
            _ = com(|a| {
                a.cancelar_captura();
                a.ajustes.definir_atalho(teclas::ACOES[i as usize].0, None);
                a.gravar_atalhos();
            })
        }
        Id::Rolagem(_) | Id::Instalar(_) | Id::InstalarTudo | Id::Verificar => {}
    }
}

fn usar_por_programa(sim: bool) {
    vigia::POR_PROGRAMA.store(sim, Relaxed);
    if vigia::quer_programa() {
        VIGIA.por(Msg::Frente);
    }
}

/// Muda na hora e ESCUTA o Windows: se ele recusar, volta.
fn mudar_chave(i: usize) {
    fn por(a: &mut App, i: usize, ligada: bool) {
        a.chaves[i].0 = ligada;
        a.animando = Some((i, Instant::now()));
        relogio(T_CHAVE, 15);
        repintar(a.j.h);
    }
    let Some(v) = com(|a| {
        let v = !a.chaves[i].0;
        por(a, i, v);
        if i >= 2 {
            if i == 2 {
                a.ajustes.abrir_janela = !v;
            } else {
                a.ajustes.por_programa = v;
                usar_por_programa(v);
            }
            a.ajustes.salvar();
        } else {
            a.ocupada[i] = true;
        }
        v
    }) else {
        return;
    };
    if i >= 2 {
        return;
    }
    em_fundo(
        move || if i == 0 { inicio::definir(v) } else { inicio::definir_rapido(v) },
        move |ok| {
            com(|a| {
                a.ocupada[i] = false;
                if !ok {
                    return por(a, i, !v);
                }
                if i == 0 {
                    a.ajustes.com_windows = v;
                    a.ajustes.salvar();
                    if !v {
                        a.chaves[1] = (false, 0.0);
                    }
                }
                repintar(a.j.h);
            });
        },
    );
}

fn sob(id: Id) -> Option<Onde> {
    com(|a| {
        let r = a.j.zona(id)?.r;
        let e = a.j.esc();
        let mut p = POINT::default();
        unsafe { ClientToScreen(a.j.h, &mut p) };
        let (x, y) = (|v: f32| p.x + (v * e) as i32, |v: f32| p.y + (v * e) as i32);
        Some(Onde::Sob(RECT { left: x(r.x), top: y(r.y), right: x(r.fim_x()), bottom: y(r.fim_y()) }))
    })?
}

fn menu_do_prazo() {
    let Some(onde) = sob(Id::Prazo) else { return };
    let itens = PRAZOS.iter().map(|p| Item::Acao(p.1.into())).collect();
    if let Some(i) = popup::menu(janela(), itens, onde) {
        com(|a| {
            a.ajustes.procurar = PRAZOS[i].0.into();
            a.ajustes.salvar();
            a.marcar_procura(60_000);
            repintar(a.j.h);
        });
    }
}

fn menu_novo_atalho() {
    let livres = com(|a| teclas::ACOES.iter().filter(|x| a.ajustes.atalho(x.0).is_none()).collect::<Vec<_>>()).unwrap_or_default();
    let Some(onde) = sob(Id::NovoAtalho).filter(|_| !livres.is_empty()) else { return };
    if let Some(i) = popup::menu(janela(), livres.iter().map(|x| Item::Acao(x.1.into())).collect(), onde) {
        com(|a| {
            // Atalho novo já entra pedindo as teclas.
            a.ajustes.definir_atalho(livres[i].0, Some(Teclas::default()));
            a.capturar(livres[i].0);
            a.rolagem[Rol::Opcoes as usize] = f32::MAX;
        });
        unsafe { SetForegroundWindow(janela()) };
    }
}

fn menu_da_bandeja() {
    parar(T_CLIQUE);
    let Some(itens) = com(|a| {
        a.clique_bandeja = None;
        a.itens_da_bandeja()
    }) else {
        return;
    };
    let acoes: Vec<usize> = (0..itens.len()).filter(|&i| matches!(itens[i], Item::Acao(_))).collect();
    let r = popup::menu(janela(), itens, Onde::Cursor);
    match r.and_then(|r| acoes.iter().position(|&a| a == r)) {
        Some(0) => {
            mostrar();
            com(|a| {
                if a.pagina != Pagina::Opcoes {
                    a.ir(Pagina::Opcoes);
                }
            });
        }
        Some(1) if com(|a| a.nova.is_some()) == Some(true) => atualizar_agora(),
        Some(1) => procurar(true),
        Some(_) => sair(),
        None => {}
    }
    if !VISIVEL.load(Relaxed) {
        enxugar();
    }
}

fn atalho_global(i: usize) {
    let Some((acao, _)) = teclas::ACOES.get(i) else { return };
    if *acao == "janela" {
        return alternar(None);
    }
    com(|a| {
        let ps = a.paineis();
        let algum = ps.iter().any(|c| sim(&c.emulando));
        for c in ps.iter() {
            let s = c.serial.clone();
            let emulando = sim(&c.emulando);
            match *acao {
                "perfil" if emulando => VIGIA.por(Msg::Perfil(s, None)),
                "emulacao" if emulando == algum => {
                    c.emulando.store(!algum, Relaxed);
                    VIGIA.por(Msg::Emular(s, !algum, None));
                }
                "desligar" if sim(&c.bt) => VIGIA.por(Msg::Desligar(s)),
                _ => {}
            }
        }
        repintar(a.j.h);
    });
}

// ---- mostrar, esconder e sair ----

pub fn mostrar() {
    let h = janela();
    unsafe {
        VISIVEL.store(true, Release);
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        repintar(h);
        SetForegroundWindow(h);
    }
}

fn esconder() {
    popup::fechar_dica();
    com(|a| a.cancelar_captura());
    VISIVEL.store(false, Release);
    unsafe { ShowWindow(janela(), SW_HIDE) };
    com(|a| a.esvaziar());
    enxugar();
}

/// Só para pedir o administrador, em tarefas de fundo.
fn soltar_dlls() {
    if FUNDO.load(Acquire) == 0 {
        soltar_dll(c"shell32.dll");
    }
}

/// Solta o que ficou à toa. As páginas de memória vão depois: o Windows mantém por um minuto
/// as threads com que carrega DLLs, e enxugar antes disso as deixa para sempre.
pub fn enxugar() {
    soltar_dlls();
    compactar();
    unsafe { SetCoalescableTimer(janela(), T_ENXUGAR, 75_000, None, 10_000) };
}

fn compactar() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};
    unsafe { HeapCompact(GetProcessHeap(), 0) };
}

/// `clique` na bandeja já tirou o foco da janela: "estava na frente" vale se ela o
/// perdeu nesse mesmo clique.
fn alternar(clique: Option<Instant>) {
    let h = janela();
    let na_frente = unsafe { GetForegroundWindow() } == h
        || clique.is_some_and(|c| com(|a| a.perdeu_foco).flatten().is_some_and(|p| p + std::time::Duration::from_millis(700) >= c));
    if unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 } && na_frente { esconder() } else { mostrar() }
}

/// Fecha de vez: a janela some já; os controles são devolvidos antes de o processo sair.
pub fn sair() {
    if com(|a| std::mem::replace(&mut a.saindo, true)) != Some(false) {
        return;
    }
    popup::fechar_dica();
    assistente::fechar();
    unsafe {
        ShowWindow(janela(), SW_HIDE);
        PostQuitMessage(0);
    }
}

/// Os drivers estão prontos: assume os controles e passa a procurar atualização.
pub fn comecar() {
    VIGIA.por(Msg::Comecar);
    com(|a| {
        if !std::mem::replace(&mut a.vigia_ligada, true) {
            a.marcar_procura(60_000); // a abertura primeiro; internet sem pressa
        }
    });
}

pub fn assistente_fechou() {
    if com(|a| a.saindo) != Some(false) {
        return;
    }
    let ok = deps::tudo_certo();
    com(|a| a.faltam_drivers = !ok);
    if ok {
        comecar();
    }
    repintar(janela());
}

// ---- atualização ----

impl App {
    /// Dorme até a próxima procura (no máximo 6 h, para o relógio do PC poder mudar).
    fn marcar_procura(&mut self, minimo: i64) {
        let dias = PRAZOS.iter().find(|p| p.0 == self.ajustes.procurar).map_or(0, |p| p.2);
        if dias == 0 {
            return parar(T_ATUALIZA);
        }
        let passou = self.ajustes.ultima_procura.map_or(i64::MAX, |u| Local::agora().segundos() - u.segundos());
        let falta = (dias * 86_400).saturating_sub(passou).saturating_mul(1000);
        let ms = falta.clamp(minimo, 6 * 3_600_000) as u32;
        // Folga grande: o Windows junta este despertar com outro qualquer.
        unsafe { SetCoalescableTimer(self.j.h, T_ATUALIZA, ms, None, 60_000) };
    }

    fn andar(&mut self, texto: impl Into<String>) {
        self.andamento = texto.into();
        repintar(self.j.h);
    }
}

fn procurar(manual: bool) {
    let livre = com(|a| {
        if std::mem::replace(&mut a.procurando, true) {
            return false;
        }
        a.ajustes.ultima_procura = Some(Local::agora());
        a.ajustes.salvar();
        if manual {
            a.andar("procurando…");
        }
        true
    });
    if livre != Some(true) {
        return;
    }
    em_fundo(atualiza::ultima, move |r| {
        com(|a| a.procurando = false);
        match r {
            Err(e) => _ = com(|a| a.andar(format!("não deu para procurar ({e})"))),
            Ok(n) if !atualiza::mais_nova(&n.versao) => {
                com(|a| a.andar("em dia"));
                if manual && !VISIVEL.load(Relaxed) {
                    balao(&format!("O DSE {VERSAO} é a versão mais nova."), false);
                }
            }
            Ok(n) => {
                let pulada = com(|a| {
                    let pulada = a.ajustes.pular.as_ref() == Some(&n.versao);
                    a.andar(format!("versão {} disponível", n.versao));
                    a.nova = Some(n.clone());
                    a.mostra_nova |= !pulada;
                    pulada
                });
                if manual {
                    atualizar_agora();
                } else if pulada == Some(false) {
                    // Sem abrir pergunta: roubaria o foco do jogo.
                    balao(&format!("Saiu a versão {}. Clique para atualizar.", n.versao), true);
                }
            }
        }
        if !VISIVEL.load(Relaxed) {
            enxugar();
        }
    });
}

fn balao(texto: &str, atualiza: bool) {
    com(|a| a.balao_atualiza = atualiza);
    bandeja::balao(janela(), texto);
}

fn atualizar_agora() {
    let Some(Some(n)) = com(|a| a.nova.clone().filter(|_| !a.procurando)) else { return };
    let v = &n.versao;
    if !atualiza::eh_o_instalado() {
        com(|a| a.andar(format!("versão {v} disponível (só atualiza o .exe)")));
        return;
    }
    let Some(zip) = n.zip.clone() else {
        processo::no_navegador(&n.pagina);
        com(|a| a.andar(format!("versão {v} disponível (baixe pela página)")));
        return;
    };
    com(|a| a.procurando = true);
    mostrar();
    let texto = format!(
        "Saiu o DSE {v} (você tem o {VERSAO}).\n\nAtualizar agora? O DSE fecha, o Windows pede permissão de administrador e ele \
         abre sozinho na versão nova. Seus perfis, luzes, atalhos e opções ficam como estão."
    );
    if caixa(janela(), &texto, "DSE — atualização", MB_YESNO | MB_ICONQUESTION) != IDYES {
        com(|a| {
            a.procurando = false;
            a.mostra_nova = false;
            a.ajustes.pular = Some(v.clone());
            a.ajustes.salvar();
            a.andar(format!("versão {v} disponível"));
        });
        return;
    }
    com(|a| a.andar("baixando…"));
    let progresso = |b: u64, t: u64| {
        let texto = (b * 100).checked_div(t).map_or("baixando…".into(), |p| format!("baixando… {p}%"));
        na_janela(move || _ = com(|a| a.andar(texto)));
    };
    em_fundo(
        move || {
            let pasta = atualiza::trazer(&zip, progresso).map_err(|e| (false, e))?;
            na_janela(|| _ = com(|a| a.andar("pedindo permissão…")));
            atualiza::trocar(&pasta).map_err(|e| (true, e))
        },
        |r| {
            com(|a| a.procurando = false);
            match r {
                Ok(()) => {
                    com(|a| {
                        a.ajustes.pular = None;
                        a.ajustes.salvar();
                    });
                    sair();
                }
                Err((_, e)) if e.starts_with("a permissão") => _ = com(|a| a.andar("atualização cancelada")),
                Err((trocando, e)) => {
                    com(|a| a.andar(format!("falhou: {e}")));
                    if !trocando {
                        caixa(janela(), &format!("A atualização não deu certo: {e}."), "DSE", MB_ICONWARNING);
                    }
                }
            }
        },
    );
}

fn avisar_atualizacao_feita() {
    match atualiza::resultado() {
        None => {}
        Some(Ok(())) => balao(&format!("DSE atualizado para a versão {VERSAO}."), false),
        Some(Err(e)) => {
            _ = caixa(null_mut(), &format!("A atualização do DSE não terminou: {e}.\n\nO DSE segue na versão {VERSAO}."), "DSE", MB_ICONWARNING)
        }
    }
}

// ===================================================================
// Janela
// ===================================================================

pub fn tamanho(esc_dpi: f32) -> (i32, i32) {
    ((LARGURA * CASA * esc_dpi).round() as i32, (ALTURA * CASA * esc_dpi).round() as i32)
}

pub fn criar(ajustes: Ajustes, na_bandeja: bool) {
    registrar_classe("DSE.Janela", Some(proc));
    let faltam = !deps::tudo_certo();
    let canto = ajustes.janela;
    unsafe {
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            w("DSE.Janela").as_ptr(),
            w("DSE").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            modulo(),
            null(),
        );
        // Cria no monitor certo antes de medir: cada um tem a sua escala.
        if let Some((x, y)) = canto {
            let e = escala(h) as f64;
            SetWindowPos(h, null_mut(), (x * e) as i32, (y * e) as i32, 10, 10, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let (l, a) = tamanho(escala(h));
        let m = |i| GetSystemMetrics(i);
        let (x, y) = match canto {
            Some((x, y)) => {
                // Limitada à área de todos os monitores: um monitor desligado não a esconde.
                let e = escala(h) as f64;
                let (vx, vy) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN));
                let prende = |v: f64, ini: i32, fim: i32| ((v * e) as i32).min(fim).max(ini);
                (prende(x, vx, vx + m(SM_CXVIRTUALSCREEN) - l), prende(y, vy, vy + m(SM_CYVIRTUALSCREEN) - a))
            }
            None => {
                let mut t = RECT::default();
                SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut t).cast(), 0);
                ((t.left + t.right - l) / 2, (t.top + t.bottom - a) / 2)
            }
        };
        SetWindowPos(h, null_mut(), x, y, l, a, SWP_NOZORDER | SWP_NOACTIVATE);
        usar_por_programa(ajustes.por_programa);
        programa::escutar();
        let mut app = App::novo(h, ajustes, faltam);
        app.borda_propria = !cantos(h, false);
        app.falhas = teclas::aplicar(h, &app.ajustes);
        APP.set(Some(app));
        JANELA.store(h, Release);
        bandeja::por(h);
    }
    if !faltam {
        comecar();
    }
    avisar_atualizacao_feita();
    if !na_bandeja || faltam {
        mostrar();
    } else {
        enxugar();
    }
    if faltam {
        assistente::abrir();
    }
    soltar_dlls();
}

pub fn encerrar() {
    let h = janela();
    teclas::soltar(h);
    bandeja::tirar(h);
}

fn bandeja_mandou(l: LPARAM) {
    let agora = Instant::now();
    let duplo = unsafe { GetDoubleClickTime() }.clamp(200, 900);
    enum O {
        Nada,
        Abrir,
        Menu,
        Atualizar,
    }
    let o = com(|a| {
        let ignorar = a.ignorar_bandeja.is_some_and(|t| agora < t);
        match l as u32 {
            WM_LBUTTONUP if !ignorar && a.clique_bandeja.is_none() => {
                // Espera para saber se é duplo.
                a.clique_bandeja = Some(agora);
                relogio(T_CLIQUE, duplo);
                O::Nada
            }
            WM_LBUTTONUP | WM_LBUTTONDBLCLK if !ignorar => {
                parar(T_CLIQUE);
                a.clique_bandeja = None;
                a.ignorar_bandeja = Some(agora + std::time::Duration::from_millis(duplo as u64));
                O::Abrir
            }
            WM_RBUTTONUP => O::Menu,
            NIN_BALLOONUSERCLICK if a.balao_atualiza => O::Atualizar,
            _ => O::Nada,
        }
    });
    match o {
        Some(O::Abrir) => mostrar(),
        Some(O::Menu) => menu_da_bandeja(),
        Some(O::Atualizar) => atualizar_agora(),
        _ => {}
    }
}

fn venceu(id: usize) {
    match id {
        T_DICA => {
            parar(id);
            let texto = com(|a| {
                let mut p = POINT::default();
                unsafe {
                    GetCursorPos(&mut p);
                    ScreenToClient(a.j.h, &mut p);
                }
                let e = a.j.esc();
                a.j.em(p.x as f32 / e, p.y as f32 / e).map(|z| z.dica.to_string())
            });
            if let Some(t) = texto.flatten().filter(|t| !t.is_empty()) {
                popup::dica(janela(), &t);
            }
        }
        T_SEGURAR => {
            let fim = com(|a| {
                let s = a.apertou_x?.elapsed().as_secs_f32();
                if s >= 0.15 {
                    a.segurando = s.min(1.0); // clique rápido não pisca
                    a.j.sujar(Some(Id::Fechar));
                }
                (s >= 1.0).then(|| parar(T_SEGURAR))
            });
            if fim.flatten().is_some() {
                sair();
            }
        }
        T_CHAVE => {
            _ = com(|a| {
                let Some((i, t)) = a.animando else { return parar(T_CHAVE) };
                let k = (t.elapsed().as_secs_f32() / 0.15).min(1.0);
                let suave = 1.0 - (1.0 - k).powi(3);
                a.chaves[i].1 = if a.chaves[i].0 { suave } else { 1.0 - suave };
                if k >= 1.0 {
                    a.animando = None;
                    parar(T_CHAVE);
                }
                a.j.sujar(Some(Id::Chave(i as u8)));
                if a.ocupada[i] {
                    repintar(a.j.h); // desabilitada não tem zona
                }
            })
        }
        T_TOQUE => {
            parar(id);
            TOQUE_PENDENTE.store(false, Release);
            com(|a| a.j.sujar_area(a.area_da_imagem));
        }
        T_RECUSA => {
            parar(id);
            com(|a| {
                if let Some(c) = &mut a.capturando {
                    c.1 = "aperte as teclas…".into();
                    repintar(a.j.h);
                }
            });
        }
        T_CLIQUE => {
            parar(id);
            let clique = com(|a| a.clique_bandeja.take()).flatten();
            alternar(clique);
        }
        T_ATUALIZA => {
            let vencida = com(|a| {
                let dias = PRAZOS.iter().find(|p| p.0 == a.ajustes.procurar).map_or(0, |p| p.2);
                let passou = a.ajustes.ultima_procura.map_or(i64::MAX, |u| Local::agora().segundos() - u.segundos());
                dias > 0 && passou >= dias * 86_400
            });
            if vencida == Some(true) {
                procurar(false);
            }
            com(|a| a.marcar_procura(60_000));
        }
        T_ENXUGAR => {
            parar(id);
            if !VISIVEL.load(Relaxed) {
                compactar();
                unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
            }
        }
        T_CAPTURA => {
            parar(id);
            if unsafe { GetForegroundWindow() } != janela() {
                com(|a| a.cancelar_captura());
            }
        }
        _ => {}
    }
}

fn tecla(vk: u16) -> bool {
    if com(|a| a.capturando.is_some()) == Some(true) {
        com(|a| a.tecla_capturada(vk as u32));
        return true;
    }
    let ap = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    if vk == VK_TAB && !ap(VK_CONTROL) && !ap(VK_MENU) {
        com(|a| {
            a.j.proximo_foco(ap(VK_SHIFT));
            a.mostrar_foco();
        });
        return true;
    }
    if ap(VK_CONTROL) || ap(VK_MENU) || ap(VK_SHIFT) {
        return false;
    }
    let inicio = com(|a| a.pagina == Pagina::Inicio) == Some(true);
    match vk {
        VK_SPACE | VK_RETURN => match com(|a| a.j.foco.filter(|_| a.j.mostra_foco)).flatten() {
            Some(id) => executar(id),
            None => return false,
        },
        VK_ESCAPE if !inicio => _ = com(|a| a.ir(Pagina::Inicio)),
        VK_1 | VK_NUMPAD1 if inicio => _ = com(|a| a.escolher_perfil(Perfil::Xbox)),
        VK_2 | VK_NUMPAD2 if inicio => _ = com(|a| a.escolher_perfil(Perfil::Ds4)),
        VK_0 | VK_NUMPAD0 if inicio => _ = com(|a| a.desativar()),
        _ => return false,
    }
    true
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let ok = com(|a| {
                // O App se desenha usando a própria janela: ela sai por um instante.
                let mut j = std::mem::replace(&mut a.j, Janela::nova(h));
                j.pintar(|p| a.desenhar(p));
                a.j = j;
            });
            if ok.is_none() {
                unsafe { ValidateRect(h, null()) };
            }
        }
        WM_ERASEBKGND => return 1,
        WM_NCHITTEST => {
            // A barra arrasta a janela, menos em cima dos botões.
            let mut p = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            unsafe { ScreenToClient(h, &mut p) };
            let barra = com(|a| {
                let e = a.j.esc();
                let (x, y) = (p.x as f32 / e, p.y as f32 / e);
                y < 34.0 && a.j.em(x, y).is_none()
            });
            return if barra == Some(true) { HTCAPTION } else { HTCLIENT } as LRESULT;
        }
        WM_MOUSEMOVE => {
            let antes = com(|a| a.j.sobre).flatten();
            com(|a| a.mover(lp));
            if com(|a| a.j.sobre).flatten() != antes {
                popup::fechar_dica();
            }
        }
        WM_MOUSELEAVE => {
            parar(T_DICA);
            popup::fechar_dica();
            com(|a| a.j.mouse(-1.0, -1.0));
        }
        WM_SETCURSOR if lp as u16 as u32 == HTCLIENT => {
            let mao = com(|a| {
                a.j.sobre.is_some_and(|i| !matches!(i, Id::Rolagem(_) | Id::Ajuda | Id::Opcoes | Id::Minimizar | Id::Fechar | Id::Atualizar))
            });
            unsafe { SetCursor(LoadCursorW(null_mut(), if mao == Some(true) { IDC_HAND } else { IDC_ARROW })) };
            return 1;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            popup::fechar_dica();
            com(|a| a.apertar(lp));
        }
        WM_LBUTTONUP => {
            let id = com(|a| a.soltar(lp)).flatten();
            unsafe { ReleaseCapture() };
            if let Some(id) = id {
                executar(id);
            }
        }
        WM_CAPTURECHANGED => {
            com(|a| {
                a.j.apertado = None;
                a.arrastando = None;
                a.largar_x();
            });
        }
        WM_MOUSEWHEEL => {
            popup::fechar_dica();
            com(|a| {
                let mut p = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
                unsafe { ScreenToClient(h, &mut p) };
                let e = a.j.esc();
                a.rolar_em(p.x as f32 / e, p.y as f32 / e, (wp >> 16) as i16 as f32 / 120.0);
            });
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if tecla(wp as u16) => {}
        // Alt solto durante a captura abriria o menu do sistema.
        WM_SYSCHAR | WM_CHAR => {}
        WM_SYSKEYUP if com(|a| a.capturando.is_some()) == Some(true) => {}
        WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => {
            let capturando = com(|a| {
                a.perdeu_foco = Some(Instant::now());
                a.capturando.is_some()
            });
            if capturando == Some(true) {
                relogio(T_CAPTURA, 300);
            }
        }
        WM_SIZE => {
            // Minimizada também não precisa de nada para desenhar.
            let mini = wp as u32 == SIZE_MINIMIZED;
            if unsafe { IsWindowVisible(h) } != 0 {
                VISIVEL.store(!mini, Release);
            }
            if mini {
                com(|a| a.esvaziar());
                enxugar();
            } else {
                repintar(h);
            }
        }
        WM_EXITSIZEMOVE => _ = com(|a| a.guardar_posicao()),
        WM_DPICHANGED => {
            let r = unsafe { *(lp as *const RECT) };
            let (l, a) = tamanho((wp & 0xFFFF) as f32 / 96.0);
            unsafe { SetWindowPos(h, null_mut(), r.left, r.top, l, a, SWP_NOZORDER | SWP_NOACTIVATE) };
            repintar(h);
        }
        WM_TIMER => venceu(wp),
        // Chega a toda janela, sem registro: "a lista de aparelhos mudou".
        WM_DEVICECHANGE => {
            if wp as u32 == DBT_DEVNODES_CHANGED {
                VIGIA.por(Msg::Aparelhos);
            }
            return 1;
        }
        WM_HOTKEY => atalho_global(wp.wrapping_sub(1)),
        WM_MUDOU => repintar(h),
        WM_TOQUE => relogio(T_TOQUE, 33),
        WM_BANDEJA => bandeja_mandou(lp),
        WM_TAREFA => {
            let f = unsafe { Box::from_raw(lp as *mut Box<dyn FnOnce() + Send>) };
            f();
        }
        WM_CLOSE => esconder(),
        // Desligando ou saindo da sessão: devolve os controles antes de o Windows matar.
        WM_QUERYENDSESSION => return 1,
        WM_ENDSESSION if wp != 0 => {
            registro!("[app] o Windows está encerrando");
            crate::devolver_controles();
        }
        _ if msg == crate::msg_barra_criada() => bandeja::por(h), // o Explorer reiniciou
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}
