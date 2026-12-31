//! Registro de diagnóstico, DESLIGADO por padrão: só grava se existir algo chamado
//! "log" (com ou sem extensão, arquivo ou pasta) ao lado do .exe. Grava em dse.log,
//! ou no próprio marcador se ele se chamar log.log. Recomeça a cada execução.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

const MAX: u64 = 1_000_000;

static ARQUIVO: OnceLock<Option<Mutex<File>>> = OnceLock::new();

fn abrir() -> Option<Mutex<File>> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let mut marcadores =
        std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("log"))).peekable();
    marcadores.peek()?;
    let proprio = marcadores.find(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")));
    let f = OpenOptions::new().create(true).write(true).truncate(true).open(proprio.unwrap_or(dir.join("dse.log"))).ok()?;
    Some(Mutex::new(f))
}

pub fn ligado() -> bool {
    ARQUIVO.get_or_init(abrir).is_some()
}

pub fn gravar(texto: std::fmt::Arguments) {
    let Some(Some(m)) = ARQUIVO.get() else { return };
    let Ok(mut f) = m.lock() else { return };
    if f.metadata().is_ok_and(|m| m.len() > MAX) {
        use std::io::Seek;
        let _ = f.set_len(0);
        let _ = f.rewind();
    }
    let t = crate::relogio::Local::agora();
    let _ = writeln!(f, "{} {texto}\r", t.para_registro());
}

/// Escreve no registro. Desligado, custa uma comparação: nem formata o texto.
#[macro_export]
macro_rules! registro {
    ($($t:tt)*) => {
        if $crate::registro::ligado() { $crate::registro::gravar(format_args!($($t)*)) }
    };
}
