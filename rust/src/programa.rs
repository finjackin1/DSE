//! Qual programa está na frente. O Windows avisa quando muda; nada é consultado por relógio.

use crate::util::{Alca, exe, w};
use crate::vigia::{self, Msg, VIGIA};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, STILL_ACTIVE};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programa {
    /// Caminho do .exe em minúsculas, sem o número de versão dos aplicativos da loja.
    pub exe: String,
    pub pid: u32,
}

impl Programa {
    fn do_processo(pid: u32) -> Option<Programa> {
        let p = Alca::nova(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
        let (mut b, mut n, mut codigo) = ([0u16; 1024], 1024, 0);
        let ok = unsafe { GetExitCodeProcess(p.0, &mut codigo) != 0 && QueryFullProcessImageNameW(p.0, 0, b.as_mut_ptr(), &mut n) != 0 };
        (ok && codigo == STILL_ACTIVE as u32).then(|| Programa { exe: chave(&String::from_utf16_lossy(&b[..n as usize])), pid })
    }

    pub fn aberto(&self) -> bool {
        Programa::do_processo(self.pid).as_ref() == Some(self)
    }
}

/// `...\WindowsApps\Jogo_1.2.3.0_x64__abc\jogo.exe` muda de pasta a cada atualização.
pub fn chave(caminho: &str) -> String {
    let c = caminho.to_lowercase();
    let Some((antes, resto)) = c.split_once(r"\windowsapps\") else { return c };
    match resto.split_once('\\') {
        Some((pasta, arq)) => format!(r"{antes}\windowsapps\{}\{arq}", pasta.split('_').next().unwrap_or(pasta)),
        None => c,
    }
}

/// Não são "o programa em uso": a área de trabalho, o menu Iniciar, a Game Bar e o próprio DSE,
/// que se abre por cima do jogo justamente para trocar o perfil dele.
#[cfg_attr(test, allow(dead_code))]
fn de_passagem(caminho: &str) -> bool {
    const NOMES: [&str; 9] = [
        "explorer.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "applicationframehost.exe",
        "textinputhost.exe",
        "lockapp.exe",
        "gamebar.exe",
        "gamebarftserver.exe",
    ];
    NOMES.contains(&caminho.rsplit('\\').next().unwrap_or(caminho)) || caminho == chave(&exe())
}

#[cfg_attr(test, allow(dead_code))]
pub fn em_frente() -> Option<Programa> {
    unsafe fn dono(h: HWND) -> Option<Programa> {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        Programa::do_processo(pid)
    }
    unsafe {
        let h = GetForegroundWindow();
        let mut p = dono(h)?;
        if p.exe.ends_with(r"\applicationframehost.exe") {
            // Aplicativo da loja: a moldura é do Windows, e ele mora numa janela de dentro.
            p = dono(FindWindowExW(h, null_mut(), w("Windows.UI.Core.CoreWindow").as_ptr(), null()))?;
        }
        (!de_passagem(&p.exe)).then_some(p)
    }
}

unsafe extern "system" fn mudou(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if vigia::quer_programa() {
        VIGIA.por(Msg::Frente);
    }
}

/// Chamar na thread da janela: é nela que os avisos chegam.
pub fn escutar() {
    let (so, opcoes) = (EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    unsafe { SetWinEventHook(so, so, null_mut(), Some(mudou), 0, 0, opcoes) };
}
