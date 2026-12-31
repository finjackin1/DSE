//! Os dois drivers de que o DSE precisa: ViGEmBus e HidHide.

use crate::processo;
use crate::rede::baixar;
use std::time::Duration;
use windows_sys::Win32::System::Threading::INFINITE;

pub struct Driver {
    pub nome: &'static str,
    instalador: &'static str,
    pub pagina: &'static str,
    pub instalado: fn() -> bool,
}

pub static DRIVERS: [Driver; 2] = [
    Driver {
        nome: "ViGEmBus Driver",
        instalador: "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe",
        pagina: "https://github.com/nefarius/ViGEmBus/releases/latest",
        instalado: vigembus,
    },
    Driver {
        nome: "HidHide Driver",
        instalador: "https://github.com/nefarius/HidHide/releases/download/v1.5.230.0/HidHide_1.5.230_x64.exe",
        pagina: "https://github.com/nefarius/HidHide/releases/latest",
        instalado: crate::hidhide::instalado,
    },
];

pub fn tudo_certo() -> bool {
    DRIVERS.iter().all(|d| (d.instalado)())
}

/// Instalado = o serviço existe. Lido do registro: perguntar ao gerenciador de serviços
/// carregaria a advapi32 e o RPC.
fn vigembus() -> bool {
    crate::inicio::servico_existe("ViGEmBus")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    Instalado {
        reiniciar: bool,
    },
    /// Abriu e fechou, mas o driver não apareceu.
    Incompleto {
        reiniciar: bool,
    },
    /// Nem abriu: sobra o download manual.
    NaoAbriu,
}

/// Baixa o instalador oficial, abre, espera fechar e confere.
pub fn instalar(d: &Driver, abriu: impl FnOnce()) -> Resultado {
    let arq = std::env::temp_dir().join(format!("DSE_{}_{}.exe", d.nome.replace(' ', ""), std::process::id()));
    let mut b = vec![];
    let baixou = baixar(d.instalador, 60, |p| {
        b.extend_from_slice(p);
        Ok(())
    });
    if baixou.is_err() || b.len() < 100_000 || std::fs::write(&arq, b).is_err() {
        return Resultado::NaoAbriu;
    }
    let r = match processo::abrir(&arq.to_string_lossy(), "", false, false) {
        Ok(Some(p)) => {
            abriu();
            let codigo = processo::esperar(&p, INFINITE).unwrap_or(0);
            let reiniciar = matches!(codigo, 3010 | 1641);
            // O serviço leva um instante para aparecer.
            let ok = (0..6).any(|i| {
                std::thread::sleep(Duration::from_secs(if i == 0 { 0 } else { 1 }));
                (d.instalado)()
            });
            if ok { Resultado::Instalado { reiniciar } } else { Resultado::Incompleto { reiniciar } }
        }
        _ => Resultado::NaoAbriu,
    };
    let _ = std::fs::remove_file(arq);
    r
}
