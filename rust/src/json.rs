//! JSON mínimo: o que as configurações, os perfis e a API do GitHub usam.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Nulo,
    Logico(bool),
    Num(f64),
    Texto(String),
    Lista(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

use Json::*;

impl Json {
    pub fn ler(s: &str) -> Option<Json> {
        let mut l = Leitor { b: s.trim_start_matches('\u{feff}').as_bytes(), i: 0, fundo: 0 };
        let v = l.valor()?;
        l.espaco();
        (l.i == l.b.len()).then_some(v)
    }
    pub fn campo(&self, nome: &str) -> &Json {
        match self {
            Obj(o) => o.iter().find(|(k, _)| k == nome).map_or(&Nulo, |(_, v)| v),
            _ => &Nulo,
        }
    }
    pub fn texto(&self) -> Option<&str> {
        if let Texto(s) = self { Some(s) } else { None }
    }
    pub fn num(&self) -> Option<f64> {
        if let Num(n) = self { Some(*n) } else { None }
    }
    pub fn logico(&self) -> Option<bool> {
        if let Logico(b) = self { Some(*b) } else { None }
    }
    pub fn lista(&self) -> &[Json] {
        if let Lista(l) = self { l } else { &[] }
    }
    pub fn campos(&self) -> &[(String, Json)] {
        if let Obj(o) = self { o } else { &[] }
    }

    pub fn escrever(&self) -> String {
        let mut s = String::new();
        self.por(&mut s, 0);
        s
    }
    fn por(&self, s: &mut String, nivel: usize) {
        let linha = |s: &mut String, n: usize| {
            s.push_str("\r\n");
            s.extend(std::iter::repeat_n("  ", n));
        };
        match self {
            Nulo => s.push_str("null"),
            Logico(b) => s.push_str(if *b { "true" } else { "false" }),
            Num(n) => s.push_str(&n.to_string()),
            Texto(t) => aspas(s, t),
            Lista(l) => {
                s.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    v.por(s, nivel + 1);
                }
                s.push(']');
            }
            Obj(o) if o.is_empty() => s.push_str("{}"),
            Obj(o) => {
                s.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    linha(s, nivel + 1);
                    aspas(s, k);
                    s.push_str(": ");
                    v.por(s, nivel + 1);
                }
                linha(s, nivel);
                s.push('}');
            }
        }
    }
}

fn aspas(s: &mut String, t: &str) {
    s.push('"');
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if c < ' ' => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
}

struct Leitor<'a> {
    b: &'a [u8],
    i: usize,
    fundo: u8,
}

impl Leitor<'_> {
    fn espaco(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn come(&mut self, c: u8) -> bool {
        self.espaco();
        let sim = self.b.get(self.i) == Some(&c);
        self.i += sim as usize;
        sim
    }
    fn palavra(&mut self, p: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(p.as_bytes()).then(|| {
            self.i += p.len();
            v
        })
    }
    fn valor(&mut self) -> Option<Json> {
        self.espaco();
        match *self.b.get(self.i)? {
            b'n' => self.palavra("null", Nulo),
            b't' => self.palavra("true", Logico(true)),
            b'f' => self.palavra("false", Logico(false)),
            b'"' => self.texto().map(Texto),
            c @ (b'[' | b'{') => {
                self.fundo += 1;
                if self.fundo > 64 {
                    return None; // arquivo malicioso não estoura a pilha
                }
                self.i += 1;
                let v = if c == b'[' { self.lista() } else { self.objeto() };
                self.fundo -= 1;
                v
            }
            _ => {
                let ini = self.i;
                while self.b.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[ini..self.i]).ok()?.parse().ok().map(Num)
            }
        }
    }
    fn lista(&mut self) -> Option<Json> {
        let mut l = vec![];
        if self.come(b']') {
            return Some(Lista(l));
        }
        loop {
            l.push(self.valor()?);
            if !self.come(b',') {
                return self.come(b']').then_some(Lista(l));
            }
        }
    }
    fn objeto(&mut self) -> Option<Json> {
        let mut o = vec![];
        if self.come(b'}') {
            return Some(Obj(o));
        }
        loop {
            self.espaco();
            let k = self.texto()?;
            if !self.come(b':') {
                return None;
            }
            o.push((k, self.valor()?));
            if !self.come(b',') {
                return self.come(b'}').then_some(Obj(o));
            }
        }
    }
    fn texto(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut s = vec![];
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(s).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    let c = match e {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let a = self.hex()?;
                            if (0xD800..0xDC00).contains(&a) && self.b[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                char::decode_utf16([a as u16, self.hex()? as u16]).next()?.ok()?
                            } else {
                                char::from_u32(a)?
                            }
                        }
                        e => e as char,
                    };
                    s.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                c => s.push(c),
            }
        }
    }
    fn hex(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
}
