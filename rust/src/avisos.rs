//! Avisos das threads dos controles para a janela. Escondida, ela não é acordada:
//! relê tudo quando abre.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::*};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_MUDOU: u32 = WM_APP + 1;
pub const WM_TOQUE: u32 = WM_APP + 2;
pub const WM_BANDEJA: u32 = WM_APP + 5;
pub const WM_TAREFA: u32 = WM_APP + 6;

/// A janela que recebe os avisos.
pub static JANELA: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
pub static VISIVEL: AtomicBool = AtomicBool::new(false);
/// Já há um aviso de toque a caminho: o dedo manda centenas por segundo.
pub static TOQUE_PENDENTE: AtomicBool = AtomicBool::new(false);

pub fn avisar(msg: u32, w: usize, l: isize) -> bool {
    let h = JANELA.load(Acquire);
    !h.is_null() && unsafe { PostMessageW(h, msg, w, l) } != 0
}

pub fn mudou() {
    if VISIVEL.load(Relaxed) {
        avisar(WM_MUDOU, 0, 0);
    }
}

pub fn toque() {
    if VISIVEL.load(Relaxed) && !TOQUE_PENDENTE.swap(true, AcqRel) && !avisar(WM_TOQUE, 0, 0) {
        TOQUE_PENDENTE.store(false, Release);
    }
}

/// O mouse saiu da janela (o windows-sys a guarda num módulo que não usamos).
pub const WM_MOUSELEAVE: u32 = 0x02A3;
