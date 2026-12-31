//! Desenho em memória comum: formas suavizadas calculadas aqui (distância até a
//! forma) e texto do GDI. Sem Direct2D/WPF, que sozinhos custam dezenas de MB.
//! Medidas em unidades da janela (500x400); `esc` leva para pixels.

use crate::util::{soltar_dll, w};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

pub type Cor = u32; // 0xRRGGBB

pub const FUNDO: Cor = 0x16161A;
pub const BARRA: Cor = 0x101013;
pub const CAMADA_1: Cor = 0x1D1D22;
pub const BORDA_1: Cor = 0x2F2F37;
pub const BORDA_MOUSE: Cor = 0x4A4A54;
pub const CAMADA_2: Cor = 0x25252C;
pub const SUPERFICIE: Cor = 0x2C2C34;
pub const SUPERFICIE_BORDA: Cor = 0x4C4C57;
pub const LINHA: Cor = 0x2C2C33;
pub const TEXTO: Cor = 0xE9E6DF;
pub const TEXTO_2: Cor = 0x9A978F;
pub const APAGADO: Cor = 0x6F6D68;
pub const ACENTO: Cor = 0xFF5A1F;
pub const VERDE: Cor = 0x57C27A;
pub const ERRO: Cor = 0xFF5A5A;
pub const ALERTA: Cor = 0xE8C15A;
pub const ALERTA_BORDA: Cor = 0x7D6A3A;
pub const FOCO: Cor = 0x8E8B93;
pub const FECHAR: Cor = 0xC42B1C;
pub const BRANCO: Cor = 0xFFFFFF;
/// Realce do mouse: TEXTO a 10% por cima.
pub const REALCE: f32 = 0.1;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Ret {
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub a: f32,
}

pub const fn ret(x: f32, y: f32, l: f32, a: f32) -> Ret {
    Ret { x, y, l, a }
}

impl Ret {
    pub fn tem(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.l && y < self.y + self.a
    }
    pub fn fim_x(&self) -> f32 {
        self.x + self.l
    }
    pub fn fim_y(&self) -> f32 {
        self.y + self.a
    }
    pub fn dentro(&self, d: f32) -> Ret {
        ret(self.x + d, self.y + d, self.l - 2.0 * d, self.a - 2.0 * d)
    }
    /// Parte comum aos dois (pode sair vazia).
    pub fn corte(&self, o: Ret) -> Ret {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        ret(x, y, (self.fim_x().min(o.fim_x()) - x).max(0.0), (self.fim_y().min(o.fim_y()) - y).max(0.0))
    }
}

/// Fonte: tamanho em unidades da janela e se é a seminegrito.
#[derive(Clone, Copy, PartialEq)]
pub struct Letra(pub f32, pub bool);

/// Altura de linha da Segoe UI.
pub const LINHA_DE_TEXTO: f32 = 1.33;

pub fn misturar(a: Cor, b: Cor, k: f32) -> Cor {
    let c = |d: u32| {
        let (x, y) = ((a >> d & 255) as f32, (b >> d & 255) as f32);
        ((x + (y - x) * k + 0.5) as u32) << d
    };
    c(16) | c(8) | c(0)
}

struct Fonte {
    letra: Letra,
    h: HFONT,
    altura: i32,
}

pub struct Tela {
    dc: HDC,
    bmp: HBITMAP,
    velho: HGDIOBJ,
    bits: *mut u32,
    pub l: i32,
    pub a: i32,
    pub esc: f32,
    fontes: Vec<Fonte>,
    familias: [&'static str; 2],
    /// Área onde se pode pintar, em pixels.
    corte: [i32; 4],
    base: [i32; 4],
}

impl Tela {
    pub fn nova(l: i32, a: i32, esc: f32) -> Option<Tela> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut i: BITMAPINFO = std::mem::zeroed();
            i.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: l,
                biHeight: -a,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            let velho = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            let familias = if existe(dc, "Segoe UI Variable Text") {
                ["Segoe UI Variable Text", "Segoe UI Variable Text Semibold"]
            } else {
                ["Segoe UI", "Segoe UI Semibold"]
            };
            Some(Tela { dc, bmp, velho, bits: bits.cast(), l, a, esc, fontes: vec![], familias, corte: [0, 0, l, a], base: [0, 0, l, a] })
        }
    }

    pub fn mostrar(&self, destino: HDC, r: &RECT) {
        unsafe { BitBlt(destino, r.left, r.top, r.right - r.left, r.bottom - r.top, self.dc, r.left, r.top, SRCCOPY) };
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    /// Limita tudo ao pedaço que vai ser mostrado, em pixels.
    pub fn base(&mut self, b: [i32; 4]) {
        self.base = [b[0].max(0), b[1].max(0), b[2].min(self.l), b[3].min(self.a)];
        self.cortar(None);
    }

    pub fn cortar(&mut self, r: Option<Ret>) {
        let b = self.base;
        self.corte = r.map_or(b, |r| {
            let [x0, y0, x1, y1] = self.em_px(r).map(|v| v as i32);
            [x0.max(b[0]), y0.max(b[1]), x1.min(b[2]), y1.min(b[3])]
        });
        let c = self.corte;
        unsafe {
            SelectClipRgn(self.dc, null_mut());
            IntersectClipRect(self.dc, c[0], c[1], c[2], c[3]);
        }
    }

    // ---- formas ----

    /// Pinta cada pixel conforme a distância (em pixels, negativa = dentro) à forma.
    fn forma(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, cor: Cor, alfa: f32, dist: impl Fn(f32, f32) -> f32) {
        unsafe { GdiFlush() };
        let c = self.corte;
        let (ax, ay) = (((x0 - 1.0).floor() as i32).max(c[0]), ((y0 - 1.0).floor() as i32).max(c[1]));
        let (bx, by) = (((x1 + 1.0).ceil() as i32).min(c[2]), ((y1 + 1.0).ceil() as i32).min(c[3]));
        for y in ay..by {
            // SAFETY: a faixa foi limitada ao bitmap acima.
            let linha = unsafe { std::slice::from_raw_parts_mut(self.bits.add((y * self.l) as usize), self.l as usize) };
            for x in ax..bx {
                let k = (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0) * alfa;
                if k > 0.0 {
                    let p = &mut linha[x as usize];
                    *p = if k >= 1.0 { cor } else { misturar(*p, cor, k) };
                }
            }
        }
    }

    fn em_px(&self, r: Ret) -> [f32; 4] {
        let e = self.esc;
        // Encosta nos pixels, como o UseLayoutRounding: borda de 1 px fica nítida.
        [(r.x * e).round(), (r.y * e).round(), (r.fim_x() * e).round(), (r.fim_y() * e).round()]
    }

    pub fn caixa(&mut self, r: Ret, raio: f32, cor: Cor) {
        self.caixa_alfa(r, raio, cor, 1.0);
    }
    pub fn caixa_alfa(&mut self, r: Ret, raio: f32, cor: Cor, alfa: f32) {
        let [x0, y0, x1, y1] = self.em_px(r);
        let d = arredondado(x0, y0, x1, y1, raio * self.esc);
        self.forma(x0, y0, x1, y1, cor, alfa, d);
    }
    pub fn borda(&mut self, r: Ret, raio: f32, cor: Cor, esp: f32) {
        let [x0, y0, x1, y1] = self.em_px(r);
        let e = (esp * self.esc).round().max(1.0);
        let d = arredondado(x0, y0, x1, y1, raio * self.esc);
        self.forma(x0, y0, x1, y1, cor, 1.0, move |x, y| {
            let d = d(x, y);
            d.max(-d - e)
        });
    }
    /// Fundo com borda por dentro.
    pub fn painel(&mut self, r: Ret, raio: f32, fundo: Cor, borda: Cor) {
        self.caixa(r, raio, borda);
        let px = (self.esc.round().max(1.0)) / self.esc;
        self.caixa(r.dentro(px), raio - px, fundo);
    }
    pub fn bola(&mut self, x: f32, y: f32, raio: f32, cor: Cor, alfa: f32) {
        let e = self.esc;
        let (x, y, r) = (x * e, y * e, raio * e);
        self.forma(x - r, y - r, x + r, y + r, cor, alfa, move |a, b| (a - x).hypot(b - y) - r);
    }
    pub fn anel(&mut self, x: f32, y: f32, raio: f32, esp: f32, cor: Cor, alfa: f32) {
        let e = self.esc;
        let (x, y, r, m) = (x * e, y * e, raio * e, esp * e / 2.0);
        self.forma(x - r - m, y - r - m, x + r + m, y + r + m, cor, alfa, move |a, b| ((a - x).hypot(b - y) - r).abs() - m);
    }
    /// Traços de ponta redonda; cada item é uma linha de vários pontos.
    pub fn tracos(&mut self, linhas: &[Vec<(f32, f32)>], esp: f32, cor: Cor) {
        let e = self.esc;
        let m = esp * e / 2.0;
        let seg: Vec<[f32; 4]> = linhas.iter().flat_map(|l| l.windows(2)).map(|p| [p[0].0 * e, p[0].1 * e, p[1].0 * e, p[1].1 * e]).collect();
        let lim = |i: usize, f: fn(f32, f32) -> f32, ini: f32| seg.iter().fold(ini, |a, s| f(f(a, s[i]), s[i + 2]));
        let (x0, y0) = (lim(0, f32::min, f32::MAX), lim(1, f32::min, f32::MAX));
        let (x1, y1) = (lim(0, f32::max, f32::MIN), lim(1, f32::max, f32::MIN));
        self.forma(x0 - m, y0 - m, x1 + m, y1 + m, cor, 1.0, |x, y| {
            let d2 = seg.iter().fold(f32::MAX, |d, s| {
                let (vx, vy, px, py) = (s[2] - s[0], s[3] - s[1], x - s[0], y - s[1]);
                let t = ((px * vx + py * vy) / (vx * vx + vy * vy).max(1e-9)).clamp(0.0, 1.0);
                let (dx, dy) = (px - vx * t, py - vy * t);
                d.min(dx * dx + dy * dy)
            });
            d2.sqrt() - m
        });
    }

    /// Imagem já no tamanho certo, com alfa pré-multiplicado; canto em pixels.
    pub fn imagem(&mut self, x: i32, y: i32, im: &Imagem) {
        self.pixels(x, y, im.l, im.a, |i| im.px[i]);
    }
    /// `f(índice)` devolve o pixel pré-multiplicado.
    pub fn pixels(&mut self, x: i32, y: i32, l: i32, a: i32, f: impl Fn(usize) -> u32) {
        unsafe { GdiFlush() };
        let c = self.corte;
        for j in y.max(c[1])..(y + a).min(c[3]) {
            for i in x.max(c[0])..(x + l).min(c[2]) {
                let s = f(((j - y) * l + i - x) as usize);
                let alfa = s >> 24;
                if alfa == 0 {
                    continue;
                }
                let p = unsafe { &mut *self.bits.add((j * self.l + i) as usize) };
                let v = 255 - alfa;
                let canal = |d: u32| ((s >> d & 255) + ((*p >> d & 255) * v + 127) / 255).min(255) << d;
                *p = canal(16) | canal(8) | canal(0);
            }
        }
    }

    // ---- texto ----

    fn fonte(&mut self, letra: Letra) -> (HFONT, i32) {
        if let Some(f) = self.fontes.iter().find(|f| f.letra == letra) {
            return (f.h, f.altura);
        }
        let px = (letra.0 * self.esc).round() as i32;
        let nome = w(self.familias[letra.1 as usize]);
        unsafe {
            let peso = if letra.1 { FW_SEMIBOLD } else { FW_NORMAL } as i32;
            let h = CreateFontW(-px, 0, 0, 0, peso, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
            SelectObject(self.dc, h);
            let mut m: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut m);
            self.fontes.push(Fonte { letra, h, altura: m.tmHeight });
            (h, m.tmHeight)
        }
    }

    pub fn largura(&mut self, s: &str, letra: Letra) -> f32 {
        let (h, _) = self.fonte(letra);
        let t: Vec<u16> = s.encode_utf16().collect();
        let mut z = SIZE::default();
        unsafe {
            SelectObject(self.dc, h);
            GetTextExtentPoint32W(self.dc, t.as_ptr(), t.len() as i32, &mut z);
        }
        z.cx as f32 / self.esc
    }

    /// Uma linha, centrada na altura `a` a partir de `y`. Devolve a largura.
    pub fn texto(&mut self, s: &str, x: f32, y: f32, a: f32, letra: Letra, cor: Cor) -> f32 {
        let l = self.largura(s, letra);
        let (_, altura) = self.fonte(letra);
        let t: Vec<u16> = s.encode_utf16().collect();
        let py = ((y + a / 2.0) * self.esc - altura as f32 / 2.0).round() as i32;
        unsafe {
            SetTextColor(self.dc, (cor & 0xFF) << 16 | cor & 0xFF00 | cor >> 16);
            TextOutW(self.dc, (x * self.esc).round() as i32, py, t.as_ptr(), t.len() as i32);
        }
        l
    }
    /// Corta com "…" se não couber.
    pub fn texto_ate(&mut self, s: &str, x: f32, y: f32, a: f32, max: f32, letra: Letra, cor: Cor) -> f32 {
        if self.largura(s, letra) <= max {
            return self.texto(s, x, y, a, letra, cor);
        }
        let mut c = s.to_string();
        while c.pop().is_some() {
            let t = format!("{}…", c.trim_end());
            if self.largura(&t, letra) <= max {
                return self.texto(&t, x, y, a, letra, cor);
            }
        }
        0.0
    }
    pub fn quebrar(&mut self, s: &str, letra: Letra, max: f32) -> Vec<String> {
        let mut r = vec![];
        for par in s.split('\n') {
            let mut l = String::new();
            for p in par.split(' ') {
                let junto = if l.is_empty() { p.to_string() } else { format!("{l} {p}") };
                if !l.is_empty() && self.largura(&junto, letra) > max {
                    r.push(std::mem::replace(&mut l, p.to_string()));
                } else {
                    l = junto;
                }
            }
            r.push(l);
        }
        r
    }
    /// Texto com quebra de linha. Devolve a altura ocupada.
    pub fn paragrafo(&mut self, s: &str, x: f32, y: f32, max: f32, letra: Letra, cor: Cor, linha: f32) -> f32 {
        let ls = self.quebrar(s, letra, max);
        for (i, l) in ls.iter().enumerate() {
            self.texto(l, x, y + i as f32 * linha, linha, letra, cor);
        }
        ls.len() as f32 * linha
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, GetStockObject(SYSTEM_FONT));
            for f in &self.fontes {
                DeleteObject(f.h);
            }
            SelectObject(self.dc, self.velho);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

fn existe(dc: HDC, familia: &str) -> bool {
    unsafe extern "system" fn achou(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, p: isize) -> i32 {
        unsafe { *(p as *mut bool) = true };
        0
    }
    let mut sim = false;
    unsafe { EnumFontFamiliesW(dc, w(familia).as_ptr(), Some(achou), &raw mut sim as isize) };
    sim
}

fn arredondado(x0: f32, y0: f32, x1: f32, y1: f32, raio: f32) -> impl Fn(f32, f32) -> f32 + Copy {
    let (cx, cy, ml, ma) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let r = raio.min(ml).min(ma).max(0.0);
    move |x, y| {
        let (dx, dy) = ((x - cx).abs() - ml + r, (y - cy).abs() - ma + r);
        if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() - r } else { dx.max(dy) - r }
    }
}

// ---- ícones (grade 24, traço 2) ----

enum P {
    M(f32, f32),
    L(f32, f32),
    /// Arco: raio, arco grande?, sentido horário?, fim.
    A(f32, bool, bool, f32, f32),
    C([f32; 6]),
}
use P::*;

pub fn icone(t: &mut Tela, nome: &str, x: f32, y: f32, lado: f32, cor: Cor) {
    let (passos, bolas): (&[P], &[(f32, f32, f32)]) = match nome {
        "fechar" => (&[M(6., 6.), L(18., 18.), M(18., 6.), L(6., 18.)], &[]),
        "minimizar" => (&[M(6., 12.), L(18., 12.)], &[]),
        "opcoes" => (&[M(4., 6.), L(20., 6.), M(4., 12.), L(20., 12.), M(4., 18.), L(20., 18.)], &[(15., 6., 2.6), (8., 12., 2.6), (13., 18., 2.6)]),
        "voltar" => (&[M(19., 12.), L(5., 12.), M(11., 6.), L(5., 12.), L(11., 18.)], &[]),
        "mais" => (&[M(12., 5.), L(12., 19.), M(5., 12.), L(19., 12.)], &[]),
        "lixo" => {
            (&[M(4.5, 7.), L(19.5, 7.), M(9.5, 7.), L(10., 4.5), L(14., 4.5), L(14.5, 7.), M(6.5, 7.), L(7.5, 19.5), L(16.5, 19.5), L(17.5, 7.)], &[])
        }
        "desligar" => (&[M(7.3, 6.4), A(7.5, true, false, 16.7, 6.4), M(12., 3.5), L(12., 11.)], &[]),
        "seta_baixo" => (&[M(7., 10.), L(12., 15.), L(17., 10.)], &[]),
        "baixar" => (&[M(12., 4.), L(12., 15.), M(7., 10.5), L(12., 15.5), L(17., 10.5), M(5., 20.), L(19., 20.)], &[]),
        "ajuda" => (
            &[M(12., 3.5), A(8.5, true, true, 11.99, 3.5), M(9.6, 9.6), A(2.5, true, true, 13.2, 11.9), C([12.4, 12.4, 12., 12.9, 12., 13.8])],
            &[(12., 17., 1.25)],
        ),
        "bluetooth" => (&[M(7., 7.5), L(17., 16.5), L(12., 21.), L(12., 3.), L(17., 7.5), L(7., 16.5)], &[]),
        "controle" => (
            &[
                M(7.5, 7.),
                L(16.5, 7.),
                A(4.5, false, true, 20.9, 10.6),
                L(21.6, 15.2),
                A(2.7, false, true, 16.9, 17.4),
                L(15.4, 15.5),
                L(8.6, 15.5),
                L(7.1, 17.4),
                A(2.7, false, true, 2.4, 15.2),
                L(3.1, 10.6),
                A(4.5, false, true, 7.5, 7.),
                M(7.5, 9.8),
                L(7.5, 12.8),
                M(6., 11.3),
                L(9., 11.3),
            ],
            &[(15.6, 10.6, 1.15), (17.8, 12.6, 1.15)],
        ),
        // Do menu, em outra grade: marca de escolhido.
        _ => (&[], &[]),
    };
    let k = lado / 24.0;
    let mut linhas: Vec<Vec<(f32, f32)>> = vec![];
    for p in passos {
        if let M(a, b) = *p {
            linhas.push(vec![(a, b)]);
            continue;
        }
        let l = linhas.last_mut().unwrap();
        let ini = *l.last().unwrap();
        match *p {
            M(..) => {}
            L(a, b) => l.push((a, b)),
            A(r, grande, horario, a, b) => arco(l, ini, r, grande, horario, (a, b)),
            C([a, b, c, d, e, f]) => l.extend((1..=6).map(|i| {
                let t = i as f32 / 6.0;
                let u = 1.0 - t;
                let v = |p0: f32, p1: f32, p2: f32, p3: f32| u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
                (v(ini.0, a, c, e), v(ini.1, b, d, f))
            })),
        }
    }
    for p in linhas.iter_mut().flatten() {
        *p = (x + p.0 * k, y + p.1 * k);
    }
    t.tracos(&linhas, 2.0 * k, cor);
    for b in bolas {
        t.bola(x + b.0 * k, y + b.1 * k, b.2 * k, cor, 1.0);
    }
}

fn arco(l: &mut Vec<(f32, f32)>, p: (f32, f32), r: f32, grande: bool, horario: bool, q: (f32, f32)) {
    use std::f32::consts::TAU;
    let (mx, my, dx, dy) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0, q.0 - p.0, q.1 - p.1);
    let d = dx.hypot(dy);
    let r = r.max(d / 2.0);
    let h = (r * r - d * d / 4.0).sqrt() * if grande == horario { -1.0 } else { 1.0 };
    let (cx, cy) = (mx - dy / d * h, my + dx / d * h);
    let a0 = (p.1 - cy).atan2(p.0 - cx);
    let mut da = (q.1 - cy).atan2(q.0 - cx) - a0;
    if horario && da < 0.0 {
        da += TAU;
    } else if !horario && da > 0.0 {
        da -= TAU;
    }
    let n = (da.abs() * 5.0).ceil().max(2.0) as i32;
    l.extend((1..=n).map(|i| {
        let a = a0 + da * i as f32 / n as f32;
        (cx + r * a.cos(), cy + r * a.sin())
    }));
}

// ---- imagens ----

/// BGRA com alfa pré-multiplicado, no tamanho em que será desenhada.
pub struct Imagem {
    pub l: i32,
    pub a: i32,
    pub px: Vec<u32>,
}

/// Abre os PNGs já reduzidos para o tamanho pedido. O GDI+ entra só aqui e sai em
/// seguida: fica na memória apenas o resultado.
pub fn abrir_pngs(pngs: &[(&[u8], i32, i32)]) -> Option<Vec<Imagem>> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    use windows_sys::Win32::UI::Shell::SHCreateMemStream;
    unsafe {
        let mut ficha = 0usize;
        let ini = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        if GdiplusStartup(&mut ficha, &ini, null_mut()) != 0 {
            return None;
        }
        let r = pngs
            .iter()
            .map(|&(png, l, a)| {
                let fluxo = SHCreateMemStream(png.as_ptr(), png.len() as u32);
                if fluxo.is_null() {
                    return None;
                }
                let (mut orig, mut dest, mut g) = (null_mut(), null_mut(), null_mut());
                let mut px = vec![0u32; (l * a) as usize];
                const PARGB: i32 = 0xE200B;
                GdipCreateBitmapFromStream(fluxo.cast(), &mut orig);
                GdipCreateBitmapFromScan0(l, a, l * 4, PARGB, px.as_mut_ptr().cast(), &mut dest);
                GdipGetImageGraphicsContext(dest.cast(), &mut g);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
                let ok = GdipDrawImageRectI(g, orig.cast(), 0, 0, l, a) == 0;
                GdipDeleteGraphics(g);
                GdipDisposeImage(dest.cast());
                GdipDisposeImage(orig.cast());
                // IUnknown::Release é a terceira função da tabela.
                let tabela = *(fluxo as *const *const unsafe extern "system" fn(*mut core::ffi::c_void) -> u32);
                (*tabela.add(2))(fluxo.cast());
                ok.then_some(Imagem { l, a, px })
            })
            .collect();
        GdiplusShutdown(ficha);
        soltar_dll(c"gdiplus.dll");
        soltar_dll(c"shlwapi.dll");
        r
    }
}

/// Escreve um PNG (fotos do autoteste).
pub fn salvar_png(t: &Tela, caminho: &str) -> bool {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    unsafe {
        GdiFlush();
        let mut ficha = 0usize;
        let ini = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        GdiplusStartup(&mut ficha, &ini, null_mut());
        let mut b = null_mut();
        const RGB32: i32 = 0x22009;
        GdipCreateBitmapFromScan0(t.l, t.a, t.l * 4, RGB32, t.bits.cast(), &mut b);
        let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let ok = GdipSaveImageToFile(b.cast(), w(caminho).as_ptr(), &png, null()) == 0;
        GdipDisposeImage(b.cast());
        GdiplusShutdown(ficha);
        ok
    }
}

/// Redesenha a janela inteira logo.
pub fn repintar(h: HWND) {
    unsafe { InvalidateRect(h, null(), 0) };
}
