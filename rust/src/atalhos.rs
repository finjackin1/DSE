//! Atalhos nos botões do próprio controle.
//!
//!  - Share 1 s = perfil DualShock 4; Options 1 s = perfil Xbox 360.
//!  - PS: aos 0,5 s avisa pelo tato; solto entre 0,5 e 1 s alterna a emulação;
//!    segurado até 1 s desliga o controle.
//!  - Touchpad + PS por 1 s = troca o modo da luz.
//!
//! Share/Options junto do PS cancelam tudo: PS + Share é o pareamento do aparelho.

use crate::entrada::{Entrada, OPTIONS, PS, SHARE, TOUCHPAD};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Atalho {
    PerfilPs,
    PerfilXbox,
    AlternarEmulacao,
    Desligar,
    AlternarLuz,
    AvisoPs,
}

const SEGURAR: u64 = 1_000_000; // µs
const AVISO: u64 = 500_000;

#[derive(Default)]
struct Segurada {
    inicio: Option<u64>,
    disparou: bool,
}

impl Segurada {
    fn passo(&mut self, apertado: bool, agora: u64) -> bool {
        if !apertado {
            *self = Segurada::default();
            return false;
        }
        let inicio = *self.inicio.get_or_insert(agora);
        let sim = !self.disparou && agora - inicio >= SEGURAR;
        self.disparou |= sim;
        sim
    }
}

#[derive(Default)]
struct Ps {
    inicio: Option<u64>,
    avisou: bool,
    desligou: bool,
    luz: bool,
    cancelado: bool,
    touchpad: bool,
}

#[derive(Default)]
pub struct Detector {
    /// Só vale depois de ver PS, Share e Options soltos: a troca de emulação cria um
    /// detector novo, que não pode contar de novo a segurada que o criou.
    pronto: bool,
    share: Segurada,
    options: Segurada,
    ps: Ps,
}

impl Detector {
    pub fn passo(&mut self, e: &Entrada, agora: u64, mut disparar: impl FnMut(Atalho)) {
        let so = |b| e.botoes & (PS | SHARE | OPTIONS) == b;
        if so(0) && self.ps.inicio.is_none() {
            // caminho de quase todos os reports: nada apertado, nada pendente
            self.pronto = true;
            self.share = Segurada::default();
            self.options = Segurada::default();
            return;
        }
        if !self.pronto {
            return;
        }
        if self.share.passo(so(SHARE), agora) {
            disparar(Atalho::PerfilPs);
        }
        if self.options.passo(so(OPTIONS), agora) {
            disparar(Atalho::PerfilXbox);
        }

        let p = &mut self.ps;
        if !e.tem(PS) {
            if let Some(inicio) = p.inicio {
                let limpo = !(p.cancelado || p.touchpad || p.desligou || p.luz);
                if limpo && (AVISO..SEGURAR).contains(&(agora - inicio)) {
                    disparar(Atalho::AlternarEmulacao);
                }
            }
            *p = Ps::default();
            return;
        }
        let t = agora - *p.inicio.get_or_insert(agora);
        p.cancelado |= e.tem(SHARE | OPTIONS);
        p.touchpad |= e.tem(TOUCHPAD);
        if p.cancelado {
            return;
        }
        if p.touchpad {
            if !p.luz && t >= SEGURAR {
                p.luz = true;
                disparar(Atalho::AlternarLuz);
            }
            return;
        }
        if !p.avisou && t >= AVISO {
            p.avisou = true;
            disparar(Atalho::AvisoPs);
        }
        if !p.desligou && t >= SEGURAR {
            p.desligou = true;
            disparar(Atalho::Desligar);
        }
    }
}
