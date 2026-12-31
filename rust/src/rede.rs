//! Baixar por HTTPS com o WinHTTP do próprio Windows, e SHA-256 com o CNG.

use crate::util::{erro, w};
use std::ffi::c_void;
use std::io::Read;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;

struct Alca(*mut c_void);
impl Alca {
    fn nova(h: *mut c_void) -> Result<Alca, String> {
        if h.is_null() { Err(format!("erro {}", erro())) } else { Ok(Alca(h)) }
    }
}
impl Drop for Alca {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Endereço "file:///C:/..." da bancada de testes.
fn arquivo(url: &str) -> Option<String> {
    let p = url.get(..5).filter(|p| p.eq_ignore_ascii_case("file:"))?.len();
    Some(url[p..].trim_start_matches('/').replace("%20", " ").replace('/', "\\"))
}

/// Entrega o corpo em pedaços a `f` (devolver false para). `segundos` = por etapa.
pub fn baixar(url: &str, segundos: i32, mut f: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let mut b = vec![0u8; 64 * 1024];
    if let Some(p) = arquivo(url) {
        let mut a = std::fs::File::open(p).map_err(|e| e.to_string())?;
        loop {
            match a.read(&mut b).map_err(|e| e.to_string())? {
                0 => return Ok(()),
                n => f(&b[..n])?,
            }
        }
    }
    let resto = url.strip_prefix("https://").ok_or("endereço sem https")?;
    let (host, caminho) = resto.split_once('/').ok_or("endereço inválido")?;
    let falha = || format!("erro {}", erro());
    unsafe {
        let s = Alca::nova(WinHttpOpen(w("DSE-Atualizador").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        let ms = segundos * 1000;
        WinHttpSetTimeouts(s.0, ms, ms, ms, ms);
        let c = Alca::nova(WinHttpConnect(s.0, w(host).as_ptr(), 443, 0))?;
        let r =
            Alca::nova(WinHttpOpenRequest(c.0, w("GET").as_ptr(), w(&format!("/{caminho}")).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let cab = w("Accept: application/vnd.github+json, */*");
        if WinHttpSendRequest(r.0, cab.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 {
            return Err(falha());
        }
        let (mut codigo, mut n) = (0u32, 4);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut codigo).cast(), &mut n, null_mut());
        if codigo != 200 {
            return Err(format!("resposta {codigo}"));
        }
        loop {
            let mut n = 0;
            if WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut n) == 0 {
                return Err(falha());
            }
            if n == 0 {
                return Ok(());
            }
            f(&b[..n as usize])?;
        }
    }
}

pub struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    pub fn novo() -> Sha256 {
        let mut h = null_mut();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, null_mut(), 0, null(), 0, 0) };
        Sha256(h)
    }
    pub fn mais(&mut self, b: &[u8]) {
        unsafe { BCryptHashData(self.0, b.as_ptr(), b.len() as u32, 0) };
    }
    pub fn fim(self) -> String {
        let mut r = [0u8; 32];
        let ok = unsafe { BCryptFinishHash(self.0, r.as_mut_ptr(), 32, 0) } == 0;
        if ok { r.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
    }
}
impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe { BCryptDestroyHash(self.0) };
    }
}
