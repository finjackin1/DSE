//! Janelinhas que flutuam: menus e dicas.

use super::desenho::*;
use super::{CASA, cantos, escala, modulo, registrar_classe};
use crate::avisos::WM_MOUSELEAVE;
use crate::util::w;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub enum Item {
    Acao(String),
    /// Só leitura: nome e o que vai à direita.
    Info(String, String, Cor),
    Separador,
}

pub enum Onde {
    /// Menu da bandeja: no cursor.
    Cursor,
    /// Lista suspensa: sob a âncora (em pixels da tela), alinhada à direita.
    Sob(RECT),
}

struct Menu {
    h: HWND,
    itens: Vec<Item>,
    sobre: Option<usize>,
    escolhido: Option<usize>,
    aberto: bool,
    tela: Option<Tela>,
    bandeja: bool,
}

thread_local! {
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
    static DICA: RefCell<Option<(HWND, Tela)>> = const { RefCell::new(None) };
}

fn classes() {
    static UMA: Once = Once::new();
    UMA.call_once(|| {
        registrar_classe("DSE.Menu", Some(proc_menu));
        registrar_classe("DSE.Dica", Some(proc_dica));
    });
}

impl Menu {
    fn letra(&self) -> Letra {
        Letra(if self.bandeja { 15.0 } else { 13.3 }, false)
    }
    fn folga(&self) -> f32 {
        if self.bandeja { 6.0 } else { 5.0 }
    }
    fn altura(&self, i: &Item) -> f32 {
        match i {
            Item::Separador => 6.0,
            _ => self.letra().0 * LINHA_DE_TEXTO + if self.bandeja { 14.0 } else { 12.0 },
        }
    }
    /// Onde o texto começa dentro do item.
    fn recuo(&self) -> f32 {
        if self.bandeja { 32.0 } else { 12.0 }
    }
    fn em(&self, y: f32) -> Option<usize> {
        let mut topo = self.folga();
        for (i, it) in self.itens.iter().enumerate() {
            let a = self.altura(it);
            if y >= topo && y < topo + a {
                return matches!(it, Item::Acao(_)).then_some(i);
            }
            topo += a;
        }
        None
    }
    fn medida(&self, t: &mut Tela) -> (f32, f32) {
        let letra = self.letra();
        let l = self.itens.iter().map(|i| match i {
            Item::Acao(s) => t.largura(s, letra),
            Item::Info(s, d, _) => t.largura(s, letra) + if d.is_empty() { 0.0 } else { 16.0 + t.largura(d, letra) },
            Item::Separador => 0.0,
        });
        let l = l.fold(0.0, f32::max) + self.recuo() + 12.0 + 2.0 * self.folga();
        let a = self.itens.iter().map(|i| self.altura(i)).sum::<f32>() + 2.0 * self.folga();
        (l.max(if self.bandeja { 230.0 } else { 0.0 }), a)
    }
    fn desenhar(&mut self) {
        let Some(mut t) = self.tela.take() else { return };
        let (l, a) = (t.l as f32 / t.esc, t.a as f32 / t.esc);
        t.painel(ret(0.0, 0.0, l, a), if self.bandeja { 10.0 } else { 8.0 }, SUPERFICIE, SUPERFICIE_BORDA);
        let (f, letra) = (self.folga(), self.letra());
        let mut y = f;
        for (i, it) in self.itens.iter().enumerate() {
            let alt = self.altura(it);
            let r = ret(f, y, l - 2.0 * f, alt);
            match it {
                Item::Acao(s) => {
                    if self.sobre == Some(i) {
                        t.caixa_alfa(r, 7.0, TEXTO, REALCE);
                    }
                    t.texto(s, r.x + self.recuo(), y, alt, letra, TEXTO);
                }
                Item::Info(s, d, cor) => {
                    t.texto(s, r.x + self.recuo(), y, alt, letra, TEXTO);
                    let ld = t.largura(d, letra);
                    t.texto(d, r.fim_x() - 12.0 - ld, y, alt, letra, *cor);
                }
                Item::Separador => t.caixa(ret(r.x + 10.0, y + 2.0, r.l - 20.0, 1.0), 0.0, SUPERFICIE_BORDA),
            }
            y += alt;
        }
        self.tela = Some(t);
    }
    /// Próxima ação para baixo (+1) ou para cima (-1).
    fn andar(&mut self, d: isize) {
        let n = self.itens.len() as isize;
        let mut i = self.sobre.map_or(if d > 0 { -1 } else { n }, |i| i as isize);
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if matches!(self.itens[i as usize], Item::Acao(_)) {
                self.sobre = Some(i as usize);
                return repintar(self.h);
            }
        }
    }
    fn fechar(&mut self, escolha: Option<usize>) {
        self.escolhido = escolha;
        self.aberto = false;
    }
}

/// Desenha o menu da bandeja numa imagem (autoteste).
pub fn foto(itens: Vec<Item>, esc: f32, caminho: &str) -> bool {
    let mut m = Menu { h: null_mut(), itens, sobre: None, escolhido: None, aberto: false, tela: None, bandeja: true };
    let Some(mut t) = Tela::nova(8, 8, esc) else { return false };
    let (l, a) = m.medida(&mut t);
    m.tela = Tela::nova((l * esc).ceil() as i32, (a * esc).ceil() as i32, esc);
    m.desenhar();
    m.tela.is_some_and(|t| salvar_png(&t, caminho))
}

/// Abre e espera a escolha. Quem chama não pode estar com o App emprestado.
pub fn menu(dona: HWND, itens: Vec<Item>, onde: Onde) -> Option<usize> {
    classes();
    unsafe {
        let mut c = POINT::default();
        GetCursorPos(&mut c);
        let bandeja = matches!(onde, Onde::Cursor);
        let ponto = if let Onde::Sob(r) = &onde { POINT { x: r.right, y: r.bottom } } else { c };
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w("DSE.Menu").as_ptr(),
            null(),
            WS_POPUP,
            ponto.x,
            ponto.y,
            1,
            1,
            if bandeja { null_mut() } else { dona },
            null_mut(),
            modulo(),
            null(),
        );
        let esc = escala(h) * if bandeja { 1.0 } else { CASA };
        let mut m = Menu { h, itens, sobre: None, escolhido: None, aberto: true, tela: Tela::nova(8, 8, esc), bandeja };
        let (l, a) = m.tela.as_mut().map(|_| ()).and_then(|()| Tela::nova(8, 8, esc)).map(|mut t| m.medida(&mut t)).unwrap_or((10.0, 10.0));
        let (l, a) = ((l * esc).ceil() as i32, (a * esc).ceil() as i32);
        m.tela = Tela::nova(l, a, esc);
        m.desenhar();
        MENU.set(Some(m));

        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(ponto, MONITOR_DEFAULTTONEAREST), &mut mi);
        let t = mi.rcWork;
        let folga = (4.0 * esc) as i32;
        // Não coube: vira para o outro lado.
        let (x, y) = match onde {
            Onde::Cursor => {
                (if c.x + l > t.right { c.x.min(t.right) - l } else { c.x }, if c.y + a > t.bottom { c.y.min(t.bottom) - a } else { c.y })
            }
            Onde::Sob(r) => (r.right - l, if r.bottom + folga + a > t.bottom { r.top - folga - a } else { r.bottom + folga }),
        };
        SetWindowPos(h, null_mut(), x.max(t.left), y.max(t.top), l, a, SWP_NOZORDER | SWP_NOACTIVATE);
        cantos(h, !bandeja);
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h); // sem isto o menu não fecharia ao clicar fora

        let aberto = || MENU.with_borrow(|m| m.as_ref().is_some_and(|m| m.aberto));
        let mut msg = MSG::default();
        while aberto() {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(0); // o programa está saindo: devolve o aviso ao laço principal
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let escolhido = MENU.take().and_then(|m| m.escolhido);
        DestroyWindow(h);
        escolhido
    }
}

unsafe extern "system" fn proc_menu(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let com = |f: &mut dyn FnMut(&mut Menu)| {
        MENU.with(|m| {
            if let Ok(mut m) = m.try_borrow_mut()
                && let Some(m) = m.as_mut()
            {
                f(m);
            }
        });
    };
    let y_do_mouse = |m: &Menu| (lp >> 16) as i16 as f32 / m.tela.as_ref().map_or(1.0, |t| t.esc);
    match msg {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut p) };
            com(&mut |m| {
                m.desenhar();
                if let Some(t) = &m.tela {
                    t.mostrar(dc, &p.rcPaint);
                }
            });
            unsafe { EndPaint(h, &p) };
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => com(&mut |m| {
            let i = m.em(y_do_mouse(m));
            if i != m.sobre {
                m.sobre = i;
                repintar(h);
                sair_do_mouse(h);
            }
        }),
        WM_MOUSELEAVE => com(&mut |m| {
            m.sobre = None;
            repintar(h);
        }),
        WM_LBUTTONUP | WM_RBUTTONUP => com(&mut |m| {
            if let Some(i) = m.em(y_do_mouse(m)) {
                m.fechar(Some(i));
            }
        }),
        WM_KEYDOWN => com(&mut |m| match wp as u16 {
            VK_DOWN => m.andar(1),
            VK_UP => m.andar(-1),
            VK_RETURN | VK_SPACE if m.sobre.is_some() => m.fechar(m.sobre),
            VK_ESCAPE => m.fechar(None),
            _ => {}
        }),
        WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => {
            com(&mut |m| m.fechar(None));
            unsafe { PostMessageW(h, WM_NULL, 0, 0) }; // acorda o laço
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

/// Pede o aviso de que o mouse saiu da janela.
pub fn sair_do_mouse(h: HWND) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
    unsafe { TrackMouseEvent(&mut t) };
}

// ---- dica ----

pub fn dica(dona: HWND, texto: &str) {
    classes();
    fechar_dica();
    let esc = escala(dona);
    let letra = Letra(15.0, false);
    let Some(mut t) = Tela::nova(8, 8, esc) else { return };
    let linhas: Vec<&str> = texto.lines().collect();
    let l = linhas.iter().map(|s| t.largura(s, letra)).fold(0.0, f32::max) + 22.0;
    let a = linhas.len() as f32 * 20.0 + 12.0;
    let (lp, ap) = ((l * esc).ceil() as i32, (a * esc).ceil() as i32);
    let Some(mut t) = Tela::nova(lp, ap, esc) else { return };
    t.painel(ret(0.0, 0.0, l, a), 6.0, SUPERFICIE, SUPERFICIE_BORDA);
    for (i, s) in linhas.iter().enumerate() {
        t.texto(s, 11.0, 6.0 + i as f32 * 20.0, 20.0, letra, TEXTO);
    }
    unsafe {
        let mut c = POINT::default();
        GetCursorPos(&mut c);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcMonitor;
        let abaixo = c.y + (20.0 * esc) as i32;
        let x = c.x.min(m.right - lp).max(m.left);
        let y = if abaixo + ap > m.bottom { c.y - ap - 4 } else { abaixo };
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            w("DSE.Dica").as_ptr(),
            null(),
            WS_POPUP,
            x,
            y,
            lp,
            ap,
            dona,
            null_mut(),
            modulo(),
            null(),
        );
        cantos(h, true);
        DICA.set(Some((h, t)));
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
}

pub fn fechar_dica() {
    if let Some((h, _)) = DICA.take() {
        unsafe { DestroyWindow(h) };
    }
}

unsafe extern "system" fn proc_dica(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut p) };
            DICA.with(|d| {
                if let Ok(d) = d.try_borrow()
                    && let Some((_, t)) = d.as_ref()
                {
                    t.mostrar(dc, &p.rcPaint);
                }
            });
            unsafe { EndPaint(h, &p) };
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
