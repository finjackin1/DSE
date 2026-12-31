//! Assistente dos drivers que faltam: baixa e abre o instalador oficial de cada um,
//! espera e confere. Se o download falhar, o botão passa a abrir a página oficial.

use super::desenho::*;
use super::{Botao, CASA, Id, Janela, Pintor, escala, modulo, principal, registrar_classe};
use crate::avisos::WM_MOUSELEAVE;
use crate::deps::{self, DRIVERS, Resultado};
use crate::processo;
use crate::util::w;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Linha {
    driver: usize,
    estado: &'static str,
    cor: Cor,
    botao: &'static str,
    pronto: bool,
    manual: bool,
}

struct Assistente {
    j: Janela,
    linhas: Vec<Linha>,
    ocupado: Option<usize>,
    /// "Instalar tudo": o que ainda vem depois deste.
    fila: Vec<usize>,
}

thread_local! {
    static A: RefCell<Option<Assistente>> = const { RefCell::new(None) };
}

fn com<R>(f: impl FnOnce(&mut Assistente) -> R) -> Option<R> {
    A.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn faltando() -> Vec<Linha> {
    let falta = |i: &usize| !(DRIVERS[*i].instalado)();
    (0..DRIVERS.len())
        .filter(falta)
        .map(|driver| Linha { driver, estado: "não instalado", cor: ERRO, botao: "Instalar", pronto: false, manual: false })
        .collect()
}

const ESTILO: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

pub fn abrir() {
    if let Some(h) = com(|a| a.j.h) {
        unsafe { SetForegroundWindow(h) };
        return;
    }
    static UMA: Once = Once::new();
    UMA.call_once(|| registrar_classe("DSE.Assistente", Some(proc)));
    unsafe {
        let h = CreateWindowExW(
            0,
            w("DSE.Assistente").as_ptr(),
            w("DSE — Dependências").as_ptr(),
            ESTILO,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            560,
            480,
            null_mut(),
            null_mut(),
            modulo(),
            null(),
        );
        let escuro = 1i32;
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const escuro).cast(), 4);
        let e = escala(h);
        let mut r = RECT { left: 0, top: 0, right: (560.0 * e) as i32, bottom: (480.0 * e) as i32 };
        AdjustWindowRectExForDpi(&mut r, ESTILO, 0, 0, (e * 96.0) as u32);
        let (l, a) = (r.right - r.left, r.bottom - r.top);
        let mut t = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut t).cast(), 0);
        SetWindowPos(h, null_mut(), (t.left + t.right - l) / 2, (t.top + t.bottom - a) / 2, l, a, SWP_NOZORDER);
        A.set(Some(Assistente { j: Janela::nova(h), linhas: faltando(), ocupado: None, fila: vec![] }));
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
    }
}

pub fn fechar() {
    if let Some(h) = com(|a| a.j.h) {
        unsafe { DestroyWindow(h) };
    }
}

fn fechar_se_completo() {
    if deps::tudo_certo() {
        fechar();
    }
}

fn desenhar(linhas: &[Linha], ocupado: Option<usize>, p: &mut Pintor) {
    let e = p.t.esc;
    let (l, a) = (p.t.l as f32 / e, p.t.a as f32 / e);
    p.t.caixa(ret(0.0, 0.0, l + 1.0, a + 1.0), 0.0, FUNDO);
    let m = 24.0 / CASA;
    let largo = l - 2.0 * m;
    p.t.texto("Faltam dependências", m, m, 24.0, Letra(18.0, true), TEXTO);
    let texto = "O DSE precisa dos drivers abaixo pra funcionar. Clique em \"Instalar tudo que falta\": o DSE baixa e abre cada \
                 instalador oficial (aceite o pedido de administrador), espera terminar e confere sozinho. Se o instalador ou o \
                 DSE pedir, REINICIE o computador — o Windows precisa disso pra carregar os drivers direito (senão o controle \
                 virtual pode falhar ao criar).";
    let mut y = m + 28.0;
    y += p.t.paragrafo(texto, m, y, largo, Letra(11.0, false), TEXTO_2, 14.6) + 14.0;
    for (i, x) in linhas.iter().enumerate() {
        let r = ret(m, y, largo, 60.0);
        p.t.caixa(r, 10.0, CAMADA_1);
        p.t.texto(DRIVERS[x.driver].nome, r.x + 14.0, y + 13.0, 17.3, Letra(13.0, true), TEXTO);
        p.t.texto_ate(x.estado, r.x + 14.0, y + 31.0, 14.6, r.l - 172.0, Letra(11.0, false), x.cor);
        let b = Botao {
            texto: x.botao,
            letra: Letra(13.0, true),
            cor: ACENTO,
            frente: BRANCO,
            ativo: ocupado.is_none() && !x.pronto,
            ..Default::default()
        };
        let b = if b.ativo { b } else { Botao { cor: CAMADA_2, ..b } };
        p.botao(Id::Instalar(i as u8), ret(r.fim_x() - 144.0, y + 13.0, 130.0, 34.0), b);
        y += 68.0;
    }
    let livre = ocupado.is_none();
    let b = Botao {
        texto: "Instalar tudo que falta",
        letra: Letra(13.0, true),
        cor: if livre { ACENTO } else { CAMADA_2 },
        frente: BRANCO,
        ativo: livre,
        ..Default::default()
    };
    p.botao(Id::InstalarTudo, ret(m, a - m - 74.6, largo, 33.3), b);
    let b = Botao { texto: "Já instalei — verificar de novo", letra: Letra(13.0, true), ativo: livre, ..Default::default() };
    p.botao(Id::Verificar, ret(m, a - m - 33.3, largo, 33.3), b);
}

/// Foto para o autoteste, com os dois drivers "faltando".
pub fn foto(esc: f32, caminho: &str) -> bool {
    let linhas: Vec<Linha> =
        (0..2).map(|driver| Linha { driver, estado: "não instalado", cor: ERRO, botao: "Instalar", pronto: false, manual: false }).collect();
    let Some(mut t) = Tela::nova((560.0 * esc / CASA) as i32, (480.0 * esc / CASA) as i32, esc) else { return false };
    Janela::nova(null_mut()).desenhar(&mut t, |p| desenhar(&linhas, None, p));
    salvar_png(&t, caminho)
}

fn mudar(i: usize, f: impl FnOnce(&mut Linha)) {
    com(|a| {
        if let Some(l) = a.linhas.get_mut(i) {
            f(l);
        }
        repintar(a.j.h);
    });
}

fn instalar(i: usize) {
    let driver = com(|a| {
        let livre = a.ocupado.is_none() && !a.linhas.get(i)?.pronto;
        livre.then(|| {
            a.ocupado = Some(i);
            a.linhas[i].driver
        })
    });
    let Some(driver) = driver.flatten() else { return };
    mudar(i, |l| (l.estado, l.cor, l.botao) = ("baixando o instalador oficial...", ACENTO, "Baixando..."));
    principal::em_fundo(
        move || {
            deps::instalar(&DRIVERS[driver], || {
                principal::na_janela(move || {
                    mudar(i, |l| (l.estado, l.botao) = ("conclua o instalador que abriu (aceite o administrador)", "Instalando..."));
                });
            })
        },
        move |r| {
            mudar(i, |l| match r {
                Resultado::Instalado { reiniciar } => {
                    l.estado = if reiniciar { "instalado — REINICIE o PC para carregar o driver" } else { "instalado ✓" };
                    (l.cor, l.botao, l.pronto) = (VERDE, "Instalado", true);
                }
                Resultado::Incompleto { reiniciar } => {
                    l.estado = if reiniciar {
                        "instalado — REINICIE o PC e abra o DSE de novo"
                    } else {
                        "não concluiu — tente de novo (ou reinicie o PC)"
                    };
                    (l.cor, l.botao) = (ERRO, "Tentar de novo");
                }
                Resultado::NaoAbriu => {
                    l.estado = "download automático falhou — baixe manualmente";
                    (l.cor, l.botao, l.manual) = (ERRO, "Baixar manualmente", true);
                }
            });
            let proximo = com(|a| {
                a.ocupado = None;
                (!a.fila.is_empty()).then(|| a.fila.remove(0))
            });
            match proximo.flatten() {
                Some(p) => instalar(p),
                None => fechar_se_completo(),
            }
        },
    );
}

fn executar(h: HWND, id: Id) {
    match id {
        Id::Instalar(i) => {
            let i = i as usize;
            match com(|a| a.linhas.get(i).filter(|l| l.manual).map(|l| DRIVERS[l.driver].pagina)).flatten() {
                Some(pagina) if !processo::no_navegador(pagina) => {
                    principal::caixa(h, &format!("Não consegui abrir o navegador. Baixe manualmente em:\n\n{pagina}"), "DSE", MB_ICONINFORMATION);
                }
                Some(_) => {}
                None => instalar(i),
            }
        }
        Id::InstalarTudo => {
            let primeiro = com(|a| {
                a.fila = (0..a.linhas.len()).filter(|&i| !a.linhas[i].pronto).collect();
                (!a.fila.is_empty()).then(|| a.fila.remove(0))
            });
            match primeiro.flatten() {
                Some(i) => instalar(i),
                None => fechar_se_completo(),
            }
        }
        Id::Verificar => {
            if deps::tudo_certo() {
                return fechar();
            }
            com(|a| a.linhas = faltando());
            repintar(h);
            principal::caixa(h, "Ainda falta alguma dependência. Conclua a instalação e verifique de novo.", "DSE", MB_ICONWARNING);
        }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let ok = com(|a| {
                let Assistente { j, linhas, ocupado, .. } = a;
                j.pintar(|p| desenhar(linhas, *ocupado, p));
            });
            if ok.is_none() {
                unsafe { ValidateRect(h, null()) };
            }
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            com(|a| {
                let (x, y) = a.j.ponto(lp);
                if a.j.mouse(x, y) {
                    super::popup::sair_do_mouse(h);
                    let mao = if a.j.sobre.is_some() { IDC_HAND } else { IDC_ARROW };
                    unsafe { SetCursor(LoadCursorW(null_mut(), mao)) };
                }
            });
        }
        WM_MOUSELEAVE => _ = com(|a| a.j.mouse(-1.0, -1.0)),
        WM_SETCURSOR if lp as u16 as u32 == HTCLIENT => {
            let mao = com(|a| a.j.sobre.is_some()).unwrap_or(false);
            unsafe { SetCursor(LoadCursorW(null_mut(), if mao { IDC_HAND } else { IDC_ARROW })) };
            return 1;
        }
        WM_LBUTTONDOWN => {
            com(|a| {
                a.j.apertado = a.j.sobre;
                a.j.mostra_foco = false;
            });
        }
        WM_LBUTTONUP => {
            let id = com(|a| a.j.apertado.take().filter(|i| a.j.sobre == Some(*i))).flatten();
            if let Some(id) = id {
                executar(h, id);
            }
        }
        WM_KEYDOWN => match wp as u16 {
            VK_TAB => _ = com(|a| a.j.proximo_foco(unsafe { GetKeyState(VK_SHIFT as i32) } < 0)),
            VK_RETURN | VK_SPACE => {
                if let Some(id) = com(|a| a.j.foco.filter(|_| a.j.mostra_foco)).flatten() {
                    executar(h, id);
                }
            }
            VK_ESCAPE => unsafe {
                DestroyWindow(h);
            },
            _ => {}
        },
        WM_DESTROY => {
            A.take();
            principal::assistente_fechou();
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}
