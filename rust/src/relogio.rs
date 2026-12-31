//! Hora local, no formato que a versão em C# grava ("2026-12-30T12:34:56").

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Time::SystemTimeToFileTime;

#[derive(Clone, Copy)]
pub struct Local(SYSTEMTIME);

impl Local {
    pub fn agora() -> Local {
        let mut t = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut t) };
        Local(t)
    }

    /// Aceita fração e fuso no fim, e ignora os dois.
    pub fn de_texto(s: &str) -> Option<Local> {
        let mut n = s.split(|c: char| !c.is_ascii_digit()).map(|x| x.parse::<u16>().ok());
        let mut p = || n.next().flatten();
        let t = SYSTEMTIME { wYear: p()?, wMonth: p()?, wDay: p()?, wHour: p()?, wMinute: p()?, wSecond: p()?, ..Default::default() };
        let l = Local(t);
        (l.segundos() > 0).then_some(l)
    }
    pub fn para_texto(self) -> String {
        let t = &self.0;
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    pub fn para_registro(self) -> String {
        format!("{}.{:03}", self.para_texto().replace('T', " "), self.0.wMilliseconds)
    }
    /// Segundos desde 1601; 0 = data impossível.
    pub fn segundos(self) -> i64 {
        let mut f = FILETIME::default();
        if unsafe { SystemTimeToFileTime(&self.0, &mut f) } == 0 {
            return 0;
        }
        ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / 10_000_000
    }
}
