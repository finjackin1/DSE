//! Interface: Win32 puro. Cada pintura refaz a lista de zonas clicáveis, então o que
//! se vê e o que se clica saem do mesmo lugar.

pub mod assistente;
pub mod bandeja;
pub mod desenho;
pub mod popup;
pub mod principal;
pub mod teclas;
pub mod telas;

use crate::util::soltar_dll;
use crate::vigem::Perfil;
use desenho::*;
use std::borrow::Cow;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Atualizar,
    Ajuda,
    Opcoes,
    Minimizar,
    Fechar,
    Perfil(Perfil),
    Desativar,
    Luz(bool),
    Dica,
    Controle(u8),
    Desligar(u8),
    Corpo,
    Touchpad,
    Voltar,
    /// 0 = iniciar com o Windows, 1 = mais rápido, 2 = minimizado.
    Chave(u8),
    Prazo,
    Procurar,
    NovoAtalho,
    Teclas(u8),
    Tirar(u8),
    Rolagem(u8),
    // assistente
    Instalar(u8),
    InstalarTudo,
    Verificar,
}

pub struct Zona {
    pub id: Id,
    pub r: Ret,
    pub dica: Cow<'static, str>,
    /// Alcançável com Tab.
    pub foco: bool,
}

/// Janela com o desenho em memória e o estado do mouse e do teclado.
pub struct Janela {
    pub h: HWND,
    esc: f32,
    pub zonas: Vec<Zona>,
    pub sobre: Option<Id>,
    pub apertado: Option<Id>,
    pub foco: Option<Id>,
    /// A borda de foco só aparece navegando por Tab.
    pub mostra_foco: bool,
}

/// Escala da casa: a janela é desenhada em 500x400 e cresce 1,3.
pub const CASA: f32 = 1.3;

pub fn escala(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0
}

impl Janela {
    pub fn nova(h: HWND) -> Janela {
        Janela { h, esc: CASA, zonas: vec![], sobre: None, apertado: None, foco: None, mostra_foco: false }
    }

    pub fn em(&self, x: f32, y: f32) -> Option<&Zona> {
        self.zonas.iter().rev().find(|z| z.r.tem(x, y))
    }
    pub fn zona(&self, id: Id) -> Option<&Zona> {
        self.zonas.iter().find(|z| z.id == id)
    }
    pub fn esc(&self) -> f32 {
        self.esc
    }
    /// Coordenadas do lParam do mouse em unidades da janela.
    pub fn ponto(&self, l: LPARAM) -> (f32, f32) {
        let e = self.esc();
        (l as i16 as f32 / e, (l >> 16) as i16 as f32 / e)
    }

    /// Repinta só a zona (com a folga da borda de foco).
    pub fn sujar(&self, id: Option<Id>) {
        if let Some(z) = id.and_then(|i| self.zona(i)) {
            self.sujar_area(z.r);
        }
    }
    pub fn sujar_area(&self, r: Ret) {
        let (e, r) = (self.esc(), r.dentro(-3.0));
        let r = RECT { left: (r.x * e) as i32, top: (r.y * e) as i32, right: (r.fim_x() * e) as i32 + 1, bottom: (r.fim_y() * e) as i32 + 1 };
        unsafe { InvalidateRect(self.h, &r, 0) };
    }

    /// O mouse andou. Devolve true se mudou de zona.
    pub fn mouse(&mut self, x: f32, y: f32) -> bool {
        let agora = self.em(x, y).map(|z| z.id);
        if agora == self.sobre {
            return false;
        }
        let antes = std::mem::replace(&mut self.sobre, agora);
        self.sujar(antes);
        self.sujar(agora);
        true
    }

    pub fn proximo_foco(&mut self, voltar: bool) {
        let ids: Vec<Id> = self.zonas.iter().filter(|z| z.foco).map(|z| z.id).collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len();
        let i = ids.iter().position(|i| Some(*i) == self.foco);
        let i = match (i, voltar) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.foco = Some(ids[i]);
        self.mostra_foco = true;
        repintar(self.h);
    }

    /// Desenha com `f` o que o Windows pediu e mostra.
    pub fn pintar(&mut self, f: impl FnOnce(&mut Pintor)) {
        let mut p = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.h, &mut p) };
        let mut r = RECT::default();
        unsafe { GetClientRect(self.h, &mut r) };
        let (l, a, esc) = (r.right.max(1), r.bottom.max(1), escala(self.h) * CASA);
        self.esc = esc;
        // A folha só existe durante a pintura: parada, a janela não guarda nada.
        if let Some(t) = &mut Tela::nova(l, a, esc) {
            t.base([p.rcPaint.left, p.rcPaint.top, p.rcPaint.right, p.rcPaint.bottom]);
            self.desenhar(t, f);
            t.mostrar(dc, &p.rcPaint);
        }
        unsafe { EndPaint(self.h, &p) };
    }

    pub fn desenhar(&mut self, t: &mut Tela, f: impl FnOnce(&mut Pintor)) {
        let foco = self.foco.filter(|_| self.mostra_foco);
        let mut p = Pintor { t, zonas: vec![], sobre: self.sobre, foco, area: None };
        f(&mut p);
        self.zonas = p.zonas;
    }
}

/// Os componentes da casa: botão, chave, ícone da barra.
pub struct Pintor<'a> {
    pub t: &'a mut Tela,
    pub zonas: Vec<Zona>,
    pub sobre: Option<Id>,
    pub foco: Option<Id>,
    /// Dentro de uma área que rola: o que sai dela não aparece nem é clicável.
    pub area: Option<Ret>,
}

pub struct Botao<'a> {
    pub texto: &'a str,
    pub icone: &'a str,
    pub lado: f32,
    pub letra: Letra,
    pub raio: f32,
    pub cor: Cor,
    pub frente: Cor,
    pub sel: bool,
    pub ativo: bool,
    pub dica: Cow<'static, str>,
}

impl Default for Botao<'_> {
    fn default() -> Self {
        Botao {
            texto: "",
            icone: "",
            lado: 16.0,
            letra: Letra(14.0, true),
            raio: 8.0,
            cor: CAMADA_2,
            frente: TEXTO,
            sel: false,
            ativo: true,
            dica: "".into(),
        }
    }
}

impl Pintor<'_> {
    pub fn rolar(&mut self, area: Option<Ret>) {
        self.area = area;
        self.t.cortar(area);
    }

    pub fn zona(&mut self, id: Id, r: Ret, dica: impl Into<Cow<'static, str>>, foco: bool) {
        let r = self.area.map_or(r, |a| r.corte(a));
        // Rolado para fora continua na ordem do Tab, mas sem área para o mouse.
        self.zonas.push(Zona { id, r, dica: dica.into(), foco });
    }

    pub fn aro(&mut self, id: Id, r: Ret) {
        if self.foco == Some(id) {
            self.t.borda(r, 8.0, FOCO, 1.2);
        }
    }

    pub fn botao(&mut self, id: Id, r: Ret, b: Botao) {
        let (fundo, frente) = match (b.sel, b.ativo) {
            (true, _) => (ACENTO, BRANCO),
            (_, false) => (b.cor, APAGADO),
            _ => (b.cor, b.frente),
        };
        self.t.caixa(r, b.raio, fundo);
        if b.ativo {
            if !b.sel && self.sobre == Some(id) {
                self.t.caixa_alfa(r, b.raio, TEXTO, REALCE);
            }
            self.zona(id, r, b.dica, true);
        }
        let folga = if b.texto.is_empty() || b.icone.is_empty() { 0.0 } else { 8.0 };
        let li = if b.icone.is_empty() { 0.0 } else { b.lado };
        let max = r.l - 8.0 - li - folga;
        let lt = if b.texto.is_empty() { 0.0 } else { self.t.largura(b.texto, b.letra).min(max.max(0.0)) };
        let x = r.x + (r.l - li - folga - lt) / 2.0;
        // A seta da lista suspensa vem depois do texto.
        let (xi, xt) = if b.icone == "seta_baixo" { (x + lt + folga, x) } else { (x, x + li + folga) };
        if !b.icone.is_empty() {
            icone(self.t, b.icone, xi, r.y + (r.a - b.lado) / 2.0, b.lado, frente);
        }
        if !b.texto.is_empty() {
            self.t.texto_ate(b.texto, xt, r.y, r.a, max, b.letra, frente);
        }
        self.aro(id, r);
    }

    /// Interruptor 40x22. `k`: 0 = desligado, 1 = ligado (no meio enquanto desliza).
    pub fn chave(&mut self, id: Id, x: f32, y: f32, k: f32, ligada: bool, ativa: bool) {
        let r = ret(x, y, 40.0, 22.0);
        let (fundo, borda, bola) = if ligada { (ACENTO, ACENTO, BRANCO) } else { (CAMADA_2, BORDA_MOUSE, TEXTO_2) };
        self.t.painel(r, 11.0, fundo, borda);
        self.t.bola(x + 11.0 + 18.0 * k, y + 11.0, 7.0, bola, 1.0);
        if ativa {
            self.zona(id, r, "", true);
        }
        self.aro(id, r);
    }

    /// Célula da barra de título; só o ícone acende.
    pub fn barra(&mut self, id: Id, x: f32, l: f32, nome: &str, cor: Option<Cor>, dica: impl Into<Cow<'static, str>>) {
        let c = cor.unwrap_or(if self.sobre == Some(id) { TEXTO } else { TEXTO_2 });
        icone(self.t, nome, x + (l - 16.0) / 2.0, 9.0, 16.0, c);
        self.zona(id, ret(x, 0.0, l, 34.0), dica, false);
    }
}

pub fn modulo() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

pub fn registrar_classe(nome: &str, proc: WNDPROC) {
    let nome = crate::util::w(nome);
    unsafe {
        let c = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: modulo(),
            hIcon: LoadIconW(modulo(), 1 as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: nome.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&c);
    }
}

/// Cantos e borda do Windows 11. false = Windows 10: a janela desenha a própria borda.
pub fn cantos(h: HWND, pequeno: bool) -> bool {
    let canto = if pequeno { DWMWCP_ROUNDSMALL } else { DWMWCP_ROUND };
    let borda = SUPERFICIE_BORDA & 0xFF00 | (SUPERFICIE_BORDA & 0xFF) << 16 | SUPERFICIE_BORDA >> 16;
    unsafe {
        let ok = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const canto).cast(), 4) == 0;
        if ok {
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, (&raw const borda).cast(), 4);
        }
        soltar_dll(c"dwmapi.dll");
        ok
    }
}
