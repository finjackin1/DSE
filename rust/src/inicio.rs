//! "Iniciar com o Windows": chave Run do usuário (sem administrador), abrindo com
//! `--bandeja`. "Iniciar mais rápido": tarefa de logon no Agendador, que sobe sem o
//! atraso do Run e pede o administrador uma vez. Nunca os dois juntos.

use crate::processo::{abrir, do_sistema, esperar, rodar};
use crate::registro;
use crate::util::{de_w, exe, w};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::ERROR_PROC_NOT_FOUND;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_SZ};

const CHAVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NOME: &str = "DSE.App";
const TAREFA: &str = "DSE - iniciar com o Windows";
pub const BANDEJA: &str = "--bandeja";

fn comando() -> String {
    format!("\"{}\" {BANDEJA}", exe())
}

/// As funções do registro moram na KernelBase, que todo processo já tem. O ligador só sabe
/// achá-las na advapi32, que traria junto o RPC e outros: por isso são buscadas aqui.
macro_rules! da_kernelbase {
    ($(fn $nome:ident($($a:ident: $t:ty),*);)*) => {
        $(
            #[allow(non_snake_case, clippy::too_many_arguments)]
            unsafe fn $nome($($a: $t),*) -> u32 {
                unsafe {
                    let m = GetModuleHandleW(w("kernelbase.dll").as_ptr());
                    match GetProcAddress(m, concat!(stringify!($nome), "\0").as_ptr()) {
                        Some(f) => std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn($($t),*) -> u32>(f)($($a),*),
                        None => ERROR_PROC_NOT_FOUND,
                    }
                }
            }
        )*
    };
}
da_kernelbase! {
    fn RegOpenKeyExW(pai: HKEY, chave: *const u16, op: u32, acesso: u32, h: *mut HKEY);
    fn RegQueryValueExW(h: HKEY, nome: *const u16, r: *const u32, tipo: *mut u32, b: *mut u8, n: *mut u32);
    fn RegSetValueExW(h: HKEY, nome: *const u16, r: u32, tipo: u32, b: *const u8, n: u32);
    fn RegDeleteValueW(h: HKEY, nome: *const u16);
    fn RegCloseKey(h: HKEY);
}

fn com_chave<T>(pai: HKEY, chave: &str, acesso: u32, f: impl FnOnce(HKEY) -> T) -> Result<T, u32> {
    let mut h = null_mut();
    let r = unsafe { RegOpenKeyExW(pai, w(chave).as_ptr(), 0, acesso, &mut h) };
    if r != 0 {
        return Err(r);
    }
    let t = f(h);
    unsafe { RegCloseKey(h) };
    Ok(t)
}

pub fn servico_existe(nome: &str) -> bool {
    com_chave(HKEY_LOCAL_MACHINE, &format!(r"SYSTEM\CurrentControlSet\Services\{nome}"), KEY_READ, |_| ()).is_ok()
}

fn valor() -> Option<String> {
    com_chave(HKEY_CURRENT_USER, CHAVE, KEY_READ, |h| {
        let mut b = [0u16; 1024];
        let mut n = size_of_val(&b) as u32 - 2; // o último fica zero
        let r = unsafe { RegQueryValueExW(h, w(NOME).as_ptr(), null(), null_mut(), b.as_mut_ptr().cast(), &mut n) };
        (r == 0).then(|| de_w(&b))
    })
    .ok()?
}

fn escrever(ligar: bool) -> bool {
    let nome = w(NOME);
    let r = com_chave(HKEY_CURRENT_USER, CHAVE, KEY_SET_VALUE, |h| unsafe {
        if ligar {
            let v = w(&comando());
            RegSetValueExW(h, nome.as_ptr(), 0, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32)
        } else {
            match RegDeleteValueW(h, nome.as_ptr()) {
                2 => 0, // já não existia
                r => r,
            }
        }
    });
    let r = r.unwrap_or_else(|e| e);
    if r != 0 {
        registro!("[inicio] não consegui gravar o Run: erro {r}");
    }
    r == 0
}

/// Na abertura: o Run passa a apontar para o .exe atual e com `--bandeja`.
pub fn atualizar() {
    if valor().is_some_and(|v| !v.eq_ignore_ascii_case(&comando())) {
        escrever(true);
    }
}

/// (ligado, mais rápido). Consulta o Agendador: chamar fora da thread da janela.
pub fn estado() -> (bool, bool) {
    let r = rapido();
    (r || valor().is_some(), r)
}

pub fn definir(ligar: bool) -> bool {
    if ligar {
        return escrever(true);
    }
    let ok = escrever(false);
    ok & (!rapido() || apagar_tarefa())
}

fn schtasks(args: &str) -> bool {
    match abrir(&do_sistema("schtasks.exe"), args, true, true) {
        Ok(Some(p)) => esperar(&p, 15000) == Some(0),
        Ok(None) => false,
        Err(e) => {
            registro!("[inicio] schtasks: erro {e}");
            false
        }
    }
}

fn rapido() -> bool {
    rodar(&do_sistema("schtasks.exe"), &format!("/Query /TN \"{TAREFA}\"")) == Some(0)
}

pub fn definir_rapido(ligar: bool) -> bool {
    if ligar {
        criar_tarefa() && {
            escrever(false);
            true
        }
    } else {
        apagar_tarefa() && escrever(true)
    }
}

fn apagar_tarefa() -> bool {
    schtasks(&format!("/Delete /F /TN \"{TAREFA}\""));
    !rapido()
}

pub fn xml(texto: &str) -> String {
    texto.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Dispara só no logon deste usuário, sem senha, sem limite de tempo e na bateria.
fn descricao_da_tarefa() -> String {
    let v = |n: &str| std::env::var(n).unwrap_or_default();
    let usuario = xml(&format!("{}\\{}", v("USERDOMAIN"), v("USERNAME")));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{usuario}</UserId></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{usuario}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
      <Arguments>{BANDEJA}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        xml(&exe())
    )
}

fn criar_tarefa() -> bool {
    let arq = std::env::temp_dir().join(format!("dse-tarefa-{}.xml", std::process::id()));
    let texto: Vec<u8> = "\u{feff}".encode_utf16().chain(descricao_da_tarefa().encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let ok = std::fs::write(&arq, texto).is_ok() && schtasks(&format!("/Create /F /TN \"{TAREFA}\" /XML \"{}\"", arq.display())) && rapido();
    let _ = std::fs::remove_file(arq);
    ok
}
