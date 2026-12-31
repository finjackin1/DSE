//! HidHide: esconde o controle físico dos jogos (que veriam dois) e devolve depois.
//! Protocolo de HidHideCLI/src/FilterDriverProxy.cpp.

use crate::registro;
use crate::util::{Alca, de_lista, de_w, erro, exe};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE};
use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::core::GUID;

const CLASSE: GUID = GUID::from_u128(0x0C320FF7_BD9B_42B6_BDAF_49FEB9C91649);

const fn codigo(n: u32) -> u32 {
    32769 << 16 | 1 << 14 | n << 2
}
const LER_PROGRAMAS: u32 = codigo(2048);
const GRAVAR_PROGRAMAS: u32 = codigo(2049);
const LER_ESCONDIDOS: u32 = codigo(2050);
const GRAVAR_ESCONDIDOS: u32 = codigo(2051);
const GRAVAR_ATIVO: u32 = codigo(2053);

/// (caminho, instância) do que ESTE processo escondeu.
static ESCONDIDOS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

pub fn instalado() -> bool {
    !crate::hid::interfaces(&CLASSE).is_empty()
}

fn controle() -> Result<Alca, u32> {
    // O driver só aceita um programa por vez: ocupado, é esperar a vez.
    for _ in 0..20 {
        match abrir() {
            Err(ERROR_ACCESS_DENIED) => std::thread::sleep(Duration::from_millis(25)),
            r => return r,
        }
    }
    abrir()
}

fn abrir() -> Result<Alca, u32> {
    Alca::abrir(r"\\.\HidHide", GENERIC_READ | GENERIC_WRITE, 0)
}

fn ler(h: &Alca, cod: u32) -> Result<Vec<String>, u32> {
    unsafe {
        let mut n = 0;
        if DeviceIoControl(h.0, cod, null(), 0, null_mut(), 0, &mut n, null_mut()) == 0 {
            return Err(erro());
        }
        let mut b = vec![0u16; (n as usize).div_ceil(2)];
        if DeviceIoControl(h.0, cod, null(), 0, b.as_mut_ptr().cast(), n, &mut n, null_mut()) == 0 {
            return Err(erro());
        }
        Ok(de_lista(&b))
    }
}

fn gravar(h: &Alca, cod: u32, lista: &[String]) -> Result<(), u32> {
    let b: Vec<u16> = lista.iter().flat_map(|s| s.encode_utf16().chain([0])).chain([0]).collect();
    let mut n = 0;
    let ok = unsafe { DeviceIoControl(h.0, cod, b.as_ptr().cast(), (b.len() * 2) as u32, null_mut(), 0, &mut n, null_mut()) };
    if ok == 0 { Err(erro()) } else { Ok(()) }
}

/// Põe ou tira um item, sem tocar nos que são de outros programas.
fn mudar(cod_ler: u32, cod_gravar: u32, item: &str, por: bool) -> Result<(), u32> {
    let h = controle()?;
    let mut l = ler(&h, cod_ler)?;
    let tinha = l.iter().any(|x| x.eq_ignore_ascii_case(item));
    if tinha == por {
        return Ok(());
    }
    if por {
        l.push(item.to_string());
    } else {
        l.retain(|x| !x.eq_ignore_ascii_case(item));
    }
    gravar(&h, cod_gravar, &l)
}

/// O próprio .exe como o driver vê: "\Device\HarddiskVolume3\...".
pub fn exe_no_driver() -> Option<String> {
    const VOLUME_NAME_NT: u32 = 2;
    let h = Alca::abrir(&exe(), 0, 0).ok()?;
    let mut b = vec![0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(h.0, b.as_mut_ptr(), b.len() as u32, VOLUME_NAME_NT) } as usize;
    (n > 0 && n < b.len()).then(|| de_w(&b))
}

/// O DSE precisa enxergar o que ele mesmo esconde.
pub fn autorizar(sim: bool) {
    let Some(eu) = exe_no_driver() else { return };
    let mut r = mudar(LER_PROGRAMAS, GRAVAR_PROGRAMAS, &eu, sim);
    if sim && r.is_ok() {
        r = controle().and_then(|h| {
            let (um, mut n) = (1u8, 0);
            let ok = unsafe { DeviceIoControl(h.0, GRAVAR_ATIVO, (&raw const um).cast(), 1, null_mut(), 0, &mut n, null_mut()) };
            if ok == 0 { Err(erro()) } else { Ok(()) }
        });
    }
    if let Err(e) = r {
        registro!("[hidhide] autorizar o DSE ({sim}) falhou: erro {e}");
    }
}

pub fn esconder(caminho: &str) {
    let mut l = ESCONDIDOS.lock().unwrap();
    if l.iter().any(|(c, _)| c == caminho) {
        return;
    }
    let Some(id) = crate::hid::instancia(caminho) else { return };
    match mudar(LER_ESCONDIDOS, GRAVAR_ESCONDIDOS, &id, true) {
        Ok(()) => l.push((caminho.to_string(), id)),
        Err(e) => registro!("[hidhide] esconder falhou: erro {e}"),
    }
}

/// Falhou = continua na lista, e a saída do programa tenta de novo.
pub fn mostrar(caminho: &str) {
    let mut l = ESCONDIDOS.lock().unwrap();
    devolver(&mut l, |c| c == caminho);
}

fn devolver(l: &mut Vec<(String, String)>, quais: impl Fn(&str) -> bool) {
    l.retain(|(c, id)| {
        if !quais(c) {
            return true;
        }
        match mudar(LER_ESCONDIDOS, GRAVAR_ESCONDIDOS, id, false) {
            Ok(()) => false,
            Err(e) => {
                registro!("[hidhide] devolver falhou: erro {e}");
                true
            }
        }
    });
}

/// Última rede de segurança, também usada se o programa quebrar: o pior cenário do
/// DSE é fechar e deixar a pessoa sem controle nenhum.
pub fn devolver_tudo() {
    if let Ok(mut l) = ESCONDIDOS.try_lock() {
        devolver(&mut l, |_| true);
    }
}
