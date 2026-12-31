//! Ícone da bandeja. Clique alterna a janela; duplo clique SÓ abre; direito = menu.

use super::modulo;
use crate::avisos::WM_BANDEJA;
use crate::util::w;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{FreeLibrary, HWND};
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn dados(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}

/// A shell32 (e o que ela arrasta) só fica na memória durante o recado.
fn mandar(oque: NOTIFY_ICON_MESSAGE, d: &NOTIFYICONDATAW) {
    type Notificar = unsafe extern "system" fn(NOTIFY_ICON_MESSAGE, *const NOTIFYICONDATAW) -> i32;
    unsafe {
        let m = LoadLibraryExW(w("shell32.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if let Some(f) = GetProcAddress(m, c"Shell_NotifyIconW".as_ptr().cast()) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Notificar>(f)(oque, d);
        }
        FreeLibrary(m);
    }
}

fn copiar(para: &mut [u16], s: &str) {
    let t = w(s);
    let n = t.len().min(para.len());
    para[..n].copy_from_slice(&t[..n]);
    para[para.len() - 1] = 0;
}

pub fn por(h: HWND) {
    unsafe {
        let mut d = dados(h);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_BANDEJA;
        d.hIcon = LoadImageW(modulo(), 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
        copiar(&mut d.szTip, "DSE");
        mandar(NIM_ADD, &d);
    }
}

pub fn tirar(h: HWND) {
    mandar(NIM_DELETE, &dados(h));
}

/// Aviso do Windows: alcança quem deixa o DSE na bandeja e nunca vê a janela.
pub fn balao(h: HWND, texto: &str) {
    let mut d = dados(h);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_INFO;
    copiar(&mut d.szInfoTitle, "DSE");
    copiar(&mut d.szInfo, texto);
    mandar(NIM_MODIFY, &d);
}
