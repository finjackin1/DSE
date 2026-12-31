//! Controles virtuais, falando direto com o driver ViGEmBus (protocolo de
//! ViGEmClient/include/ViGEm/km/BusShared.h), sem a biblioteca cliente.

use crate::entrada::Entrada;
use crate::registro;
use crate::util::{Alca, Assincrona};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::core::GUID;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Perfil {
    Xbox,
    Ds4,
}

impl Perfil {
    pub fn nome(self) -> &'static str {
        match self {
            Perfil::Xbox => "Xbox 360",
            Perfil::Ds4 => "DualShock 4",
        }
    }
    pub fn outro(self) -> Perfil {
        match self {
            Perfil::Xbox => Perfil::Ds4,
            Perfil::Ds4 => Perfil::Xbox,
        }
    }
    /// Cor fixa da luz: verde escuro no Xbox, azul escuro no DS4.
    pub fn cor(self) -> (u8, u8, u8) {
        match self {
            Perfil::Xbox => (0, 20, 0),
            Perfil::Ds4 => (0, 0, 20),
        }
    }
}

const CLASSE: GUID = GUID::from_u128(0x96E42B22_F5E9_42F8_B043_ED0F932F014F);

const fn codigo(n: u32, acesso: u32) -> u32 {
    0x2A << 16 | acesso << 14 | (0x801 + n) << 2
}
const ESCRITA: u32 = 2;
const LEITURA_ESCRITA: u32 = 3;
pub const PLUGAR: u32 = codigo(0, ESCRITA);
const DESPLUGAR: u32 = codigo(1, ESCRITA);
const VERSAO: u32 = codigo(2, ESCRITA);
const ESPERAR_PRONTO: u32 = codigo(3, ESCRITA);
const XBOX_AVISO: u32 = codigo(0x200, LEITURA_ESCRITA);
const XBOX_ENVIAR: u32 = codigo(0x201, ESCRITA);
const DS4_ENVIAR: u32 = codigo(0x202, ESCRITA);
const DS4_SAIDA: u32 = codigo(0x207, LEITURA_ESCRITA);

/// O driver não responde em tempo humano = falha, e não espera eterna.
const LIMITE_MS: u32 = 5000;

/// Todo pedido começa com o próprio tamanho e o número do alvo.
fn pedido(tam: usize, numero: u32) -> Vec<u8> {
    let mut b = vec![0; tam];
    b[..4].copy_from_slice(&(tam as u32).to_le_bytes());
    b[4..8].copy_from_slice(&numero.to_le_bytes());
    b
}

fn chamar(h: &Alca, codigo: u32, b: Vec<u8>) -> Result<(), u32> {
    let mut op = Assincrona::nova(0);
    op.buf = b;
    op.controlar(h, codigo, false)?;
    op.esperar(h, LIMITE_MS).map(drop)
}

/// Um controle virtual. Cada um tem a própria conexão com o driver: fechar a conexão
/// é o único jeito comprovado de ele soltar o dispositivo, sem deixar fantasma.
pub struct Virtual {
    h: Alca,
    numero: u32,
    pub perfil: Perfil,
    envio: Assincrona,
    /// O que o jogo manda de volta (vibração e cor).
    pub retorno: Assincrona,
    ultimo: Option<[u8; 12]>,
    pacote: u8,
    falhas: u8,
}

pub enum Retorno {
    Vibrar { forte: u8, fraco: u8 },
    VibrarECor { forte: u8, fraco: u8, cor: (u8, u8, u8) },
}

impl Virtual {
    /// Tenta até 5 vezes: logo depois do boot o driver pode não estar pronto.
    pub fn criar(perfil: Perfil) -> Result<Virtual, u32> {
        let mut e = 0;
        for n in 1..=5 {
            match Self::tentar(perfil) {
                Ok(v) => {
                    registro!("[vigem] {} virtual criado (tentativa {n})", perfil.nome());
                    return Ok(v);
                }
                Err(x) => {
                    registro!("[vigem] criar {} falhou (tentativa {n}): erro {x}", perfil.nome());
                    e = x;
                }
            }
            if e == ERROR_FILE_NOT_FOUND {
                break; // sem driver não adianta insistir
            }
            std::thread::sleep(Duration::from_millis(100 * n));
        }
        Err(e)
    }

    fn tentar(perfil: Perfil) -> Result<Virtual, u32> {
        let h = conectar()?;
        let (tipo, vid, pid, tam_envio, tam_retorno) = match perfil {
            Perfil::Xbox => (0u32, 0x045Eu16, 0x028Eu16, 20, 12),
            Perfil::Ds4 => (2, 0x054C, 0x05C4, 71, 72),
        };
        let mut e = ERROR_NO_MORE_ITEMS;
        for numero in 1..=64 {
            let mut b = pedido(16, numero);
            b[8..12].copy_from_slice(&tipo.to_le_bytes());
            b[12..14].copy_from_slice(&vid.to_le_bytes());
            b[14..16].copy_from_slice(&pid.to_le_bytes());
            if let Err(x) = chamar(&h, PLUGAR, b) {
                e = x; // número ocupado por outro alvo: tenta o próximo
                continue;
            }
            match chamar(&h, ESPERAR_PRONTO, pedido(8, numero)) {
                // parâmetro inválido = driver anterior ao 1.17, que não tem esse pedido
                Ok(()) | Err(ERROR_INVALID_PARAMETER) => {}
                Err(x) => return Err(x), // fechar a conexão remove o alvo
            }
            let mut envio = Assincrona::nova(0);
            envio.buf = pedido(tam_envio, numero);
            let mut v = Virtual { h, numero, perfil, envio, retorno: Assincrona::nova(tam_retorno), ultimo: None, pacote: 0, falhas: 0 };
            v.pedir_retorno();
            return Ok(v);
        }
        Err(e)
    }

    fn pedir_retorno(&mut self) {
        let (tam, numero, cod) = match self.perfil {
            Perfil::Xbox => (12, self.numero, XBOX_AVISO),
            Perfil::Ds4 => (72, 0, DS4_SAIDA),
        };
        self.retorno.buf.fill(0);
        self.retorno.buf[..4].copy_from_slice(&(tam as u32).to_le_bytes());
        self.retorno.buf[4..8].copy_from_slice(&numero.to_le_bytes());
        if let Err(e) = self.retorno.controlar(&self.h, cod, true) {
            registro!("[vigem] sem retorno do jogo (vibração/cor): erro {e}");
        }
    }

    /// O evento de `retorno` sinalizou: lê e já pede o próximo.
    pub fn ler_retorno(&mut self) -> Option<Retorno> {
        let r = match self.retorno.concluir(&self.h) {
            Ok(_) => {
                self.falhas = 0;
                let b = &self.retorno.buf;
                match self.perfil {
                    Perfil::Xbox => Some(Retorno::Vibrar { forte: b[8], fraco: b[9] }),
                    // report de saída do DS4 a partir do byte 8: id, flags, .., fraco, forte, R, G, B
                    Perfil::Ds4 if b[4..8] == self.numero.to_le_bytes() => {
                        Some(Retorno::VibrarECor { forte: b[13], fraco: b[12], cor: (b[14], b[15], b[16]) })
                    }
                    Perfil::Ds4 => None,
                }
            }
            Err(ERROR_IO_INCOMPLETE) => return None,
            Err(e) => {
                self.falhas += 1;
                let desistir = self.falhas >= 5 || matches!(e, ERROR_INVALID_PARAMETER | ERROR_ACCESS_DENIED | ERROR_OPERATION_ABORTED);
                if desistir {
                    registro!("[vigem] retorno do jogo parou: erro {e}");
                    return None;
                }
                None
            }
        };
        self.pedir_retorno();
        r
    }

    fn enviar(&mut self, cod: u32) -> Result<(), u32> {
        self.envio.controlar(&self.h, cod, false)?;
        self.envio.esperar(&self.h, LIMITE_MS).map(drop)
    }

    /// Xbox 360: só envia quando algo muda, como o aparelho real. Repetir o mesmo
    /// estado enchia a fila de jogo sem foco e atrasava o controle na volta.
    pub fn enviar_xbox(&mut self, e: &Entrada) -> Result<(), u32> {
        let r = e.para_xbox();
        if self.ultimo == Some(r) {
            return Ok(());
        }
        self.envio.buf[8..20].copy_from_slice(&r);
        self.enviar(XBOX_ENVIAR)?;
        self.ultimo = Some(r);
        Ok(())
    }

    pub fn enviar_ds4(&mut self, r: &[u8; 63]) -> Result<(), u32> {
        self.envio.buf[8..71].copy_from_slice(r);
        self.enviar(DS4_ENVIAR)
    }

    pub fn proximo_pacote(&mut self) -> u8 {
        let p = self.pacote;
        self.pacote = p.wrapping_add(1);
        p
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        self.retorno.cancelar(&self.h);
        self.envio.cancelar(&self.h);
        let r = chamar(&self.h, DESPLUGAR, pedido(8, self.numero));
        registro!("[vigem] {} virtual removido ({r:?})", self.perfil.nome());
    }
}

fn conectar() -> Result<Alca, u32> {
    let mut e = ERROR_FILE_NOT_FOUND;
    for caminho in crate::hid::interfaces(&CLASSE) {
        let h = match Alca::abrir(&caminho, GENERIC_READ | GENERIC_WRITE, FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH | FILE_FLAG_OVERLAPPED) {
            Ok(h) => h,
            Err(x) => {
                e = x;
                continue;
            }
        };
        match chamar(&h, VERSAO, pedido(8, 1)) {
            Ok(()) => return Ok(h),
            Err(x) => e = x,
        }
    }
    Err(e)
}
