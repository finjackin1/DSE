//! Ferramentas pequenas sobre a API do Windows.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::*;

/// Texto terminado em zero, em UTF-16.
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// UTF-16 até o primeiro zero.
pub fn de_w(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

/// Lista "a\0b\0\0" do Windows.
pub fn de_lista(b: &[u16]) -> Vec<String> {
    b.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

pub fn erro() -> u32 {
    unsafe { GetLastError() }
}

/// Identificador do Windows fechado sozinho.
pub struct Alca(pub HANDLE);
unsafe impl Send for Alca {}
unsafe impl Sync for Alca {}

impl Alca {
    pub fn nova(h: HANDLE) -> Option<Alca> {
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(Alca(h))
    }
    /// Evento de rearme manual (o que a E/S assíncrona pede) ou automático.
    pub fn evento(manual: bool) -> Alca {
        Alca(unsafe { CreateEventW(null(), manual as i32, 0, null()) })
    }
    pub fn sinalizar(&self) {
        unsafe { SetEvent(self.0) };
    }
    pub fn abrir(caminho: &str, acesso: u32, extra: u32) -> Result<Alca, u32> {
        let h = unsafe {
            CreateFileW(
                w(caminho).as_ptr(),
                acesso,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | extra,
                null_mut(),
            )
        };
        Alca::nova(h).ok_or_else(erro)
    }
}

impl Drop for Alca {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Uma operação assíncrona reutilizável: o evento e o OVERLAPPED vivem na heap (o
/// kernel escreve neles) e o buffer só é liberado depois de a operação terminar.
pub struct Assincrona {
    ov: Box<OVERLAPPED>,
    pub evento: Alca,
    pub pendente: bool,
    pub buf: Vec<u8>,
}

impl Assincrona {
    pub fn nova(tam: usize) -> Assincrona {
        let evento = Alca::evento(true);
        let mut ov: Box<OVERLAPPED> = Box::new(unsafe { std::mem::zeroed() });
        ov.hEvent = evento.0;
        Assincrona { ov, evento, pendente: false, buf: vec![0; tam] }
    }

    fn iniciada(&mut self, ok: i32) -> Result<(), u32> {
        // Concluída na hora também sinaliza o evento: segue pelo mesmo caminho.
        let e = if ok == 0 { erro() } else { 0 };
        self.pendente = ok != 0 || e == ERROR_IO_PENDING;
        if self.pendente { Ok(()) } else { Err(e) }
    }
    pub fn ler(&mut self, h: &Alca) -> Result<(), u32> {
        let ok = unsafe { ReadFile(h.0, self.buf.as_mut_ptr(), self.buf.len() as u32, null_mut(), &mut *self.ov) };
        self.iniciada(ok)
    }
    pub fn escrever(&mut self, h: &Alca) -> Result<(), u32> {
        let ok = unsafe { WriteFile(h.0, self.buf.as_ptr(), self.buf.len() as u32, null_mut(), &mut *self.ov) };
        self.iniciada(ok)
    }
    /// `resposta`: o driver devolve os dados no próprio buffer.
    pub fn controlar(&mut self, h: &Alca, codigo: u32, resposta: bool) -> Result<(), u32> {
        let (p, n) = (self.buf.as_mut_ptr(), self.buf.len() as u32);
        let (saida, ns) = if resposta { (p, n) } else { (null_mut(), 0) };
        let ok = unsafe { DeviceIoControl(h.0, codigo, p.cast(), n, saida.cast(), ns, null_mut(), &mut *self.ov) };
        self.iniciada(ok)
    }

    /// Resultado de uma operação cujo evento já sinalizou.
    pub fn concluir(&mut self, h: &Alca) -> Result<usize, u32> {
        let mut n = 0;
        let ok = unsafe { GetOverlappedResult(h.0, &*self.ov, &mut n, 0) };
        let e = if ok == 0 { erro() } else { 0 };
        if e == ERROR_IO_INCOMPLETE {
            return Err(e); // ainda em andamento
        }
        self.pendente = false;
        if ok != 0 { Ok(n as usize) } else { Err(e) }
    }
    /// Espera até `ms`; se passar disso, cancela.
    pub fn esperar(&mut self, h: &Alca, ms: u32) -> Result<usize, u32> {
        // O comum é já ter terminado na própria chamada: nem vai ao kernel esperar.
        match self.concluir(h) {
            Err(ERROR_IO_INCOMPLETE) => {}
            r => return r,
        }
        if unsafe { WaitForSingleObject(self.evento.0, ms) } != WAIT_OBJECT_0 {
            self.cancelar(h);
            return Err(ERROR_TIMEOUT);
        }
        self.concluir(h)
    }
    /// Cancela e só volta quando o kernel largou o buffer.
    pub fn cancelar(&mut self, h: &Alca) {
        if self.pendente {
            let mut n = 0;
            unsafe {
                CancelIoEx(h.0, &*self.ov);
                GetOverlappedResult(h.0, &*self.ov, &mut n, 1);
            }
            self.pendente = false;
        }
    }
}

impl Drop for Assincrona {
    fn drop(&mut self) {
        if self.pendente {
            // Sem saber se o kernel terminou, vazar é o único jeito seguro.
            std::mem::forget(std::mem::replace(&mut self.ov, Box::new(unsafe { std::mem::zeroed() })));
            std::mem::forget(std::mem::take(&mut self.buf));
        }
    }
}

/// Caixa de entrada de uma thread: ela dorme no evento até chegar algo.
pub struct Fila<T> {
    itens: std::sync::Mutex<std::collections::VecDeque<T>>,
    pub evento: Alca,
}

impl<T> Fila<T> {
    pub fn nova() -> Fila<T> {
        Fila { itens: Default::default(), evento: Alca::evento(false) }
    }
    pub fn por(&self, t: T) {
        self.itens.lock().unwrap().push_back(t);
        self.evento.sinalizar();
    }
    pub fn tirar(&self) -> Option<T> {
        self.itens.lock().unwrap().pop_front()
    }
}

/// Caminho do próprio .exe.
pub fn exe() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

/// %AppData%\DSE.App: a mesma pasta da versão em C#.
pub fn pasta_dados() -> std::path::PathBuf {
    // Os testes nunca gravam na configuração de quem os roda.
    #[cfg(test)]
    return std::env::temp_dir().join("dse-testes");
    #[cfg(not(test))]
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("DSE.App")
}

/// Thread com pilha pequena (o padrão reserva 1 MB, que aqui ninguém usa).
pub fn linha<T: Send + 'static>(nome: &str, f: impl FnOnce() -> T + Send + 'static) -> std::thread::JoinHandle<T> {
    std::thread::Builder::new().name(nome.into()).stack_size(256 * 1024).spawn(f).expect("sem memória para uma thread")
}

/// Descarrega uma DLL de carregamento tardio; usada de novo, ela volta sozinha.
/// Só para as que uma única thread usa.
pub fn soltar_dll(nome: &std::ffi::CStr) {
    #[cfg(not(test))]
    {
        unsafe extern "system" {
            fn __FUnloadDelayLoadedDLL2(nome: *const std::ffi::c_char) -> i32;
        }
        unsafe { __FUnloadDelayLoadedDLL2(nome.as_ptr()) };
    }
    #[cfg(test)]
    let _ = nome;
}

/// Uso das DLLs de dispositivo (hid, cfgmgr32), que várias threads chamam: a última a
/// terminar as descarrega. Só servem quando um controle chega ou sai.
pub struct UsoDeDispositivos;
static USOS: std::sync::Mutex<u32> = std::sync::Mutex::new(0);

impl UsoDeDispositivos {
    pub fn novo() -> UsoDeDispositivos {
        *USOS.lock().unwrap() += 1;
        UsoDeDispositivos
    }
}

impl Drop for UsoDeDispositivos {
    fn drop(&mut self) {
        // Descarrega com a trava na mão: ninguém começa a usar no meio.
        let mut n = USOS.lock().unwrap();
        *n -= 1;
        if *n == 0 {
            soltar_dll(c"hid.dll");

            soltar_dll(c"cfgmgr32.dll");
        }
    }
}
