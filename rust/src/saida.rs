//! Reports de saída: luz e vibração do controle físico.
//! DS4: controllers.fandom.com + hid-sony; DualSense: hid-playstation.c (Linux).

use crate::entrada::Tipo;

pub const MAX: usize = 78;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Motores {
    /// Esquerdo: grave, pesado.
    pub forte: u8,
    /// Direito: agudo, seco.
    pub fraco: u8,
}

pub type Cor = (u8, u8, u8);

#[derive(Clone, Copy)]
pub enum Pedido {
    /// Cor + vibração. `motores_valem`: no DS4 por BT, só o report que MUDA a
    /// vibração liga o bit que manda aplicá-la.
    Luz { cor: Cor, motores: Motores, motores_valem: bool },
    /// Só vibração: com a emulação desativada a luz é do Windows/Steam.
    Vibrar(Motores),
    /// DualSense, uma vez ao assumir e ao soltar: encerra a animação do firmware e
    /// apaga a barra e os LEDs brancos. Nunca junto de uma cor (ela sumiria em 1 s).
    Apagar,
}

pub struct Report {
    pub b: [u8; MAX],
    pub n: usize,
}

/// `seq`: contador por controle. O DualSense por BT descarta número repetido.
pub fn montar(tipo: Tipo, bt: bool, seq: u8, p: Pedido) -> Report {
    let mut b = [0u8; MAX];
    let n = match (tipo, bt) {
        (Tipo::Ds4, false) => {
            b[0] = 0x05;
            match p {
                Pedido::Luz { cor, motores, .. } => {
                    b[1] = 0x07;
                    ds4(&mut b[4..], motores, cor);
                }
                Pedido::Vibrar(m) => {
                    b[1] = 0x01;
                    ds4(&mut b[4..], m, (0, 0, 0));
                }
                Pedido::Apagar => b[1] = 0x07,
            }
            32
        }
        (Tipo::Ds4, true) => {
            b[..3].copy_from_slice(&[0x11, 0xC0, 0x20]);
            match p {
                Pedido::Luz { cor, motores, motores_valem } => {
                    b[3] = 0x02 | motores_valem as u8;
                    ds4(&mut b[6..], motores, cor);
                }
                Pedido::Vibrar(m) => {
                    b[3] = 0x01;
                    ds4(&mut b[6..], m, (0, 0, 0));
                }
                Pedido::Apagar => b[3] = 0x03,
            }
            78
        }
        (Tipo::DualSense, false) => {
            b[0] = 0x02;
            dualsense(&mut b[1..], p);
            48 // o tamanho exato que o aparelho declara; com 63 (Linux) o Windows recusa
        }
        (Tipo::DualSense, true) => {
            b[..3].copy_from_slice(&[0x31, seq << 4, 0x10]);
            dualsense(&mut b[3..], p);
            78
        }
    };
    if bt {
        let crc = crc32(&b[..74]);
        b[74..78].copy_from_slice(&crc.to_le_bytes());
    }
    Report { b, n }
}

fn ds4(b: &mut [u8], m: Motores, cor: Cor) {
    b[..5].copy_from_slice(&[m.fraco, m.forte, cor.0, cor.1, cor.2]);
}

fn dualsense(b: &mut [u8], p: Pedido) {
    b[0] = 0x03; // valem os motores
    match p {
        Pedido::Luz { cor, motores, .. } => {
            b[1] = 0x04; // vale a cor
            b[2] = motores.fraco;
            b[3] = motores.forte;
            b[44..47].copy_from_slice(&[cor.0, cor.1, cor.2]);
        }
        Pedido::Vibrar(m) => {
            b[2] = m.fraco;
            b[3] = m.forte;
        }
        Pedido::Apagar => {
            b[1] = 0x04 | 0x10; // cor + LEDs brancos (ambos zerados)
            b[38] = 0x02;
            b[41] = 0x02; // LIGHT_OUT
        }
    }
}

/// CRC-32 (zlib) sobre 0xA2 (cabeçalho do transporte BT) + dados.
fn crc32(dados: &[u8]) -> u32 {
    const TABELA: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    let passo = |c: u32, b: u8| TABELA[(c as u8 ^ b) as usize] ^ (c >> 8);
    !dados.iter().fold(passo(!0, 0xA2), |c, &b| passo(c, b))
}
