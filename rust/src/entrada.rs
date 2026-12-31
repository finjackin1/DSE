//! Tradução do report bruto do controle para um estado neutro, e deste para os
//! reports dos controles virtuais. Tudo sem alocar: roda centenas de vezes por segundo.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Ds4,
    DualSense,
}

impl Tipo {
    pub fn de_ids(vid: u16, pid: u16) -> Option<Tipo> {
        match (vid, pid) {
            (0x054C, 0x05C4 | 0x09CC) => Some(Tipo::Ds4),
            (0x054C, 0x0CE6 | 0x0DF2) => Some(Tipo::DualSense),
            _ => None,
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Ds4 => "DualShock 4",
            Tipo::DualSense => "DualSense",
        }
    }
    /// Id do report COMPLETO. Por BT o controle manda antes o 0x01 "simples", de
    /// outro formato: lido como completo viraria botão e bateria fantasma.
    pub fn id_completo(self, bt: bool) -> u8 {
        match (bt, self) {
            (false, _) => 0x01,
            (true, Tipo::Ds4) => 0x11,
            (true, Tipo::DualSense) => 0x31,
        }
    }
    /// Onde o conteúdo começa (depois do id e do cabeçalho do transporte).
    fn inicio(self, bt: bool) -> usize {
        match (bt, self) {
            (false, _) => 1,
            (true, Tipo::Ds4) => 3,
            (true, Tipo::DualSense) => 2,
        }
    }
}

// Botões. Do bit 0 ao 11 e nos gatilhos a posição é a dos bytes do próprio
// controle (iguais no DS4 e no DualSense), então a tradução é uma máscara só.
pub const QUADRADO: u32 = 1 << 4;
pub const CRUZ: u32 = 1 << 5;
pub const CIRCULO: u32 = 1 << 6;
pub const TRIANGULO: u32 = 1 << 7;
pub const L1: u32 = 1 << 8;
pub const R1: u32 = 1 << 9;
pub const L2: u32 = 1 << 10;
pub const R2: u32 = 1 << 11;
pub const SHARE: u32 = 1 << 12;
pub const OPTIONS: u32 = 1 << 13;
pub const L3: u32 = 1 << 14;
pub const R3: u32 = 1 << 15;
pub const PS: u32 = 1 << 16;
pub const TOUCHPAD: u32 = 1 << 17;
pub const CIMA: u32 = 1 << 20;
pub const BAIXO: u32 = 1 << 21;
pub const ESQUERDA: u32 = 1 << 22;
pub const DIREITA: u32 = 1 << 23;

/// Direcional (0 = norte, sentido horário, 8+ = solto) em bits.
const DIRECIONAL: [u32; 16] =
    [CIMA, CIMA | DIREITA, DIREITA, DIREITA | BAIXO, BAIXO, BAIXO | ESQUERDA, ESQUERDA, ESQUERDA | CIMA, 0, 0, 0, 0, 0, 0, 0, 0];

/// Gatilho gasto pode repousar em 1-3: até aqui não conta como apertado.
const FOLGA_GATILHO: u8 = 8;

#[derive(Clone, Copy, Debug)]
pub struct Entrada {
    pub botoes: u32,
    pub l2: u8,
    pub r2: u8,
    /// Analógicos crus (0-255, centro 128): LX, LY, RX, RY.
    pub eixos: [u8; 4],
    pub giro: [i16; 3],
    pub acel: [i16; 3],
    pub toque: bool,
    pub toque_x: u16,
    pub toque_y: u16,
    /// 0-100; -1 = não lido.
    pub bateria: i8,
    pub carregando: bool,
    /// Byte cru, só para o registro de diagnóstico; -1 = não lido.
    pub bateria_crua: i16,
}

impl Entrada {
    pub const VAZIA: Entrada = Entrada {
        botoes: 0,
        l2: 0,
        r2: 0,
        eixos: [128; 4],
        giro: [0; 3],
        acel: [0; 3],
        toque: false,
        toque_x: 0,
        toque_y: 0,
        bateria: -1,
        carregando: false,
        bateria_crua: -1,
    };

    /// `r` inclui o id do report. None = curto demais para ser um report completo.
    pub fn ler(tipo: Tipo, bt: bool, r: &[u8]) -> Option<Entrada> {
        let p = r.get(tipo.inicio(bt)..)?;
        match tipo {
            Tipo::Ds4 => Self::ler_ds4(p.first_chunk()?),
            Tipo::DualSense => Self::ler_dualsense(p.first_chunk()?),
        }
        .into()
    }

    fn botoes(b0: u8, b1: u8, b2: u8) -> u32 {
        (b0 & 0xF0) as u32 | (b1 as u32) << 8 | ((b2 & 3) as u32) << 16 | DIRECIONAL[(b0 & 0x0F) as usize]
    }

    fn ler_ds4(p: &[u8; 30]) -> Entrada {
        // Nível 0-10 nos 4 bits baixos (11 no cabo = carga completa); 0x10 = cabo.
        let b = p[29];
        let nivel = b & 0x0F;
        Entrada {
            botoes: Self::botoes(p[4], p[5], p[6]),
            l2: p[7],
            r2: p[8],
            eixos: [p[0], p[1], p[2], p[3]],
            bateria: if nivel >= 10 { 100 } else { nivel as i8 * 10 + 5 },
            carregando: b & 0x10 != 0 && nivel < 11,
            bateria_crua: b as i16,
            ..Self::VAZIA
        }
    }

    // Layout: PS5StatePacket_t da SDL; bateria: hid-playstation.c do Linux.
    fn ler_dualsense(p: &[u8; 53]) -> Entrada {
        let i16le = |i: usize| i16::from_le_bytes([p[i], p[i + 1]]);
        let b = p[52];
        let estado = b >> 4;
        Entrada {
            botoes: Self::botoes(p[7], p[8], p[9]),
            l2: p[4],
            r2: p[5],
            eixos: [p[0], p[1], p[2], p[3]],
            giro: [i16le(15), i16le(17), i16le(19)],
            acel: [i16le(21), i16le(23), i16le(25)],
            toque: p[32] & 0x80 == 0,
            toque_x: p[33] as u16 | ((p[34] & 0x0F) as u16) << 8,
            toque_y: (p[34] >> 4) as u16 | (p[35] as u16) << 4,
            bateria: if estado == 2 { 100 } else { ((b & 0x0F) * 10 + 5).min(100) as i8 },
            carregando: estado != 0,
            bateria_crua: b as i16,
        }
    }

    pub fn tem(&self, b: u32) -> bool {
        self.botoes & b != 0
    }

    /// Eixo em 16 bits, como o XInput espera.
    pub fn eixo16(&self, i: usize) -> i16 {
        (self.eixos[i] as i16 - 128) * 256
    }

    /// Houve uso de verdade neste report? Decide o desligamento por inatividade.
    /// Analógico e giroscópio contam pela VARIAÇÃO: um analógico gasto repousa fora
    /// do centro e o sensor parado tem ruído, e nenhum dos dois é uso.
    pub fn em_uso(&self, antes: Option<&Entrada>) -> bool {
        const QUALQUER: u32 = !(L2 | R2);
        if self.botoes & QUALQUER != 0 || self.l2 > FOLGA_GATILHO || self.r2 > FOLGA_GATILHO || self.toque {
            return true;
        }
        let Some(a) = antes else { return false };
        // 3200 na escala de 16 bits = 12,5 passos do valor cru
        self.eixos.iter().zip(&a.eixos).any(|(x, y)| x.abs_diff(*y) > 12) || self.giro.iter().zip(&a.giro).any(|(x, y)| x.abs_diff(*y) > 6000)
    }

    /// XUSB_REPORT (12 bytes) do Xbox 360 virtual.
    pub fn para_xbox(&self) -> [u8; 12] {
        const MAPA: [(u32, u16); 15] = [
            (CIMA, 0x0001),
            (BAIXO, 0x0002),
            (ESQUERDA, 0x0004),
            (DIREITA, 0x0008),
            (OPTIONS, 0x0010),
            (SHARE, 0x0020),
            (L3, 0x0040),
            (R3, 0x0080),
            (L1, 0x0100),
            (R1, 0x0200),
            (PS, 0x0400),
            (CRUZ, 0x1000),
            (CIRCULO, 0x2000),
            (QUADRADO, 0x4000),
            (TRIANGULO, 0x8000),
        ];
        let mut b = 0u16;
        for (de, para) in MAPA {
            if self.tem(de) {
                b |= para;
            }
        }
        // No HID o Y cresce para baixo; no XInput, para cima.
        let inverte = |v: i16| v.checked_neg().unwrap_or(i16::MAX);
        let mut r = [0; 12];
        r[..2].copy_from_slice(&b.to_le_bytes());
        r[2] = self.l2;
        r[3] = self.r2;
        r[4..6].copy_from_slice(&self.eixo16(0).to_le_bytes());
        r[6..8].copy_from_slice(&inverte(self.eixo16(1)).to_le_bytes());
        r[8..10].copy_from_slice(&self.eixo16(2).to_le_bytes());
        r[10..12].copy_from_slice(&inverte(self.eixo16(3)).to_le_bytes());
        r
    }

    /// DS4_REPORT_EX montado campo a campo (o DualSense tem outro formato).
    /// `relogio` em unidades de 5,33 µs e `pacote` = contador do touch.
    pub fn para_ds4(&self, relogio: u16, pacote: u8) -> [u8; 63] {
        let mut r = [0; 63];
        r[..4].copy_from_slice(&self.eixos);
        let v = |b| self.tem(b);
        let hat = match (v(CIMA), v(DIREITA), v(BAIXO), v(ESQUERDA)) {
            (true, true, ..) => 1,
            (_, true, true, _) => 3,
            (_, _, true, true) => 5,
            (true, _, _, true) => 7,
            (true, ..) => 0,
            (_, true, ..) => 2,
            (_, _, true, _) => 4,
            (.., true) => 6,
            _ => 8,
        };
        let mut b = (self.botoes & 0xFFF0) as u16 | hat;
        // Menus de jogo leem o bit digital do gatilho, não o analógico.
        if self.l2 > FOLGA_GATILHO {
            b |= L2 as u16;
        }
        if self.r2 > FOLGA_GATILHO {
            b |= R2 as u16;
        }
        r[4..6].copy_from_slice(&b.to_le_bytes());
        r[6] = (self.botoes >> 16 & 3) as u8;
        r[7] = self.l2;
        r[8] = self.r2;
        r[9..11].copy_from_slice(&relogio.to_le_bytes());
        for i in 0..3 {
            r[12 + i * 2..14 + i * 2].copy_from_slice(&self.giro[i].to_le_bytes());
            r[18 + i * 2..20 + i * 2].copy_from_slice(&self.acel[i].to_le_bytes());
        }
        if self.bateria >= 0 {
            let max = if self.carregando { 10.0 } else { 9.0 };
            let nivel = (self.bateria as f32 * max / 100.0).round_ties_even() as u8;
            r[29] = nivel | if self.carregando { 0x10 } else { 0 };
        }
        // Bit 7 LIGADO = dedo fora. O segundo dedo vai sempre fora: zerado, viraria
        // um toque fantasma no canto.
        r[32] = 1;
        r[33] = pacote;
        r[34] = if self.toque { 0 } else { 0x80 };
        r[35] = self.toque_x as u8;
        r[36] = (self.toque_x >> 8) as u8 & 0x0F | ((self.toque_y & 0x0F) as u8) << 4;
        r[37] = (self.toque_y >> 4) as u8;
        r[38] = 0x80;
        r
    }
}

/// DS4 físico -> DS4 virtual: o DS4_REPORT_EX é o próprio report do aparelho.
pub fn copiar_ds4(bt: bool, r: &[u8]) -> [u8; 63] {
    let mut s = [0; 63];
    let p = r.get(Tipo::Ds4.inicio(bt)..).unwrap_or(&[]);
    let n = p.len().min(60);
    s[..n].copy_from_slice(&p[..n]);
    s[6] &= 0x03; // os bits de cima são o contador de quadros do aparelho
    s
}
