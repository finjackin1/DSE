//! Abrir outros programas.

use crate::util::{Alca, erro, w};
use std::ptr::null;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

/// Programa do próprio Windows, pelo caminho completo (nunca o que estiver no PATH).
pub fn do_sistema(nome: &str) -> String {
    format!(r"{}\System32\{nome}", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()))
}

pub fn powershell() -> String {
    do_sistema(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// Roda sem janela e espera. None = nem começou.
pub fn rodar(exe: &str, args: &str) -> Option<i32> {
    esperar(&criar(exe, args)?, INFINITE).map(|c| c as i32)
}

/// Roda sem janela e não espera.
pub fn soltar(exe: &str, args: &str) -> bool {
    criar(exe, args).is_some()
}

/// Direto no Windows: o `Command` da biblioteca padrão traz pipes e números aleatórios.
fn criar(exe: &str, args: &str) -> Option<Alca> {
    let mut linha = w(&format!("\"{exe}\" {args}"));
    let (si, mut pi) = (STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() }, PROCESS_INFORMATION::default());
    let (exe, nada) = (w(exe), null());
    let ok = unsafe { CreateProcessW(exe.as_ptr(), linha.as_mut_ptr(), nada, nada, 0, CREATE_NO_WINDOW, null(), null(), &si, &mut pi) };
    if ok == 0 {
        return None;
    }
    drop(Alca(pi.hThread));
    Alca::nova(pi.hProcess)
}

/// Abre pelo Explorer (com `admin`, pede o administrador). Err(1223) = recusado.
pub fn abrir(alvo: &str, args: &str, admin: bool, oculto: bool) -> Result<Option<Alca>, u32> {
    let (alvo, args, verbo) = (w(alvo), w(args), w("runas"));
    let mut i: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    i.lpVerb = if admin { verbo.as_ptr() } else { null() };
    i.lpFile = alvo.as_ptr();
    i.lpParameters = args.as_ptr();
    i.nShow = if oculto { SW_HIDE } else { SW_SHOWNORMAL };
    if unsafe { ShellExecuteExW(&mut i) } == 0 { Err(erro()) } else { Ok(Alca::nova(i.hProcess)) }
}

/// Código de saída; None = passou do tempo.
pub fn esperar(p: &Alca, ms: u32) -> Option<u32> {
    let mut c = 0;
    unsafe { (WaitForSingleObject(p.0, ms) == 0 && GetExitCodeProcess(p.0, &mut c) != 0).then_some(c) }
}

/// Quem abre é o Explorer: chamar o ShellExecute daqui deixaria o COM na memória.
pub fn no_navegador(url: &str) -> bool {
    let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
    soltar(&format!(r"{windows}\explorer.exe"), &format!("\"{url}\""))
}
