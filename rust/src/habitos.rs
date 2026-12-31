//! O perfil favorito de cada controle em cada programa, aprendido pelo uso.
//!
//! Conta só o tempo com o controle nas mãos. O primeiro favorito sai do tempo; depois, basta
//! a pessoa trocar à mão e ficar um minuto no outro perfil para ele virar o novo.

use crate::ajustes::{gravar, ler};
use crate::json::Json::{self, Num, Obj, Texto};
use crate::programa::Programa;
use crate::vigem::Perfil;
use std::path::PathBuf;

/// Uso necessário para o primeiro favorito, em segundos.
const MINIMO: u32 = 2 * 60;
/// Parte do tempo que o favorito precisa ter.
const MAIORIA: f64 = 0.6;
/// Só o uso recente pesa: passando disto, o antigo encolhe para dar lugar ao novo.
const TETO: u32 = 3 * 3600;
/// Menos que isto no outro perfil não diz nada (menu, teste rápido).
const VALE: u32 = 60;
/// Programas guardados por controle; sai o que não é usado há mais tempo.
const PROGRAMAS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habito {
    /// Segundos em cada perfil: [Xbox, DualShock 4].
    pub tempo: [u32; 2],
    pub favorito: Option<Perfil>,
}

/// Uma abertura do programa, do início ao fim dele, com um controle.
struct Visita {
    serial: String,
    programa: Programa,
    /// O que a pessoa escolheu à mão: vale até o programa fechar.
    escolha: Option<Perfil>,
    /// Desde a última troca à mão.
    tempo: [u32; 2],
}

impl Habito {
    fn de(j: &Json) -> Habito {
        let n = |c| j.campo(c).num().unwrap_or(0.0) as u32;
        let favorito = match j.campo("Favorito").texto() {
            Some("Xbox") => Some(Perfil::Xbox),
            Some("Ds4") => Some(Perfil::Ds4),
            _ => None,
        };
        Habito { tempo: [n("Xbox"), n("Ds4")], favorito }
    }

    fn json(&self) -> Json {
        let num = |k: &str, v: u32| (k.to_string(), Num(v as f64));
        let mut o = vec![num("Xbox", self.tempo[0]), num("Ds4", self.tempo[1])];
        if let Some(f) = self.favorito {
            o.push(("Favorito".into(), Texto(if f == Perfil::Ds4 { "Ds4" } else { "Xbox" }.into())));
        }
        Obj(o)
    }

    /// Devolve true se o favorito mudou.
    fn somar(&mut self, v: &mut Visita, p: Perfil, segundos: u32) -> bool {
        self.tempo[p as usize] += segundos;
        v.tempo[p as usize] += segundos;
        let total = self.tempo[0] + self.tempo[1];
        if total > TETO {
            self.tempo = self.tempo.map(|t| (t as u64 * TETO as u64 / total as u64) as u32);
        }
        let total = (self.tempo[0] + self.tempo[1]).max(1);
        let maioria = |p: Perfil| total >= MINIMO && self.tempo[p as usize] as f64 >= MAIORIA * total as f64;
        let novo = match self.favorito {
            None => [Perfil::Xbox, Perfil::Ds4].into_iter().find(|&p| maioria(p)),
            Some(f) => {
                let o = f.outro();
                let (tf, to) = (v.tempo[f as usize], v.tempo[o as usize]);
                (to >= VALE && to > tf).then_some(o)
            }
        };
        if novo.is_some() {
            self.favorito = novo;
            v.tempo = [0; 2];
        }
        novo.is_some()
    }
}

/// O arquivo só é lido e gravado quando preciso: não ocupa memória entre um e outro.
pub struct Habitos {
    arq: PathBuf,
    visitas: Vec<Visita>,
}

impl Habitos {
    pub fn abrir(dir: PathBuf) -> Habitos {
        Habitos { arq: dir.join("programas.json"), visitas: vec![] }
    }

    pub fn habito(&self, serial: &str, p: &Programa) -> Habito {
        Habito::de(ler(&self.arq).campo(serial).campo(&p.exe))
    }

    fn guardar(&self, serial: &str, p: &Programa, h: &Habito) {
        let mut tudo = ler(&self.arq).campos().to_vec();
        let mut dele = tudo.iter().position(|x| x.0 == serial).map_or(vec![], |i| tudo.remove(i).1.campos().to_vec());
        dele.retain(|x| x.0 != p.exe);
        dele.push((p.exe.clone(), h.json())); // o mais recente fica no fim
        let sobra = dele.len().saturating_sub(PROGRAMAS);
        dele.drain(..sobra);
        tudo.push((serial.to_string(), Obj(dele)));
        gravar(&self.arq, &Obj(tudo));
    }

    fn visita(&mut self, serial: &str, p: &Programa) -> &mut Visita {
        let i = self.visitas.iter().position(|v| v.serial == serial && v.programa == *p).unwrap_or_else(|| {
            self.visitas.retain(|v| v.programa.aberto());
            self.visitas.push(Visita { serial: serial.into(), programa: p.clone(), escolha: None, tempo: [0; 2] });
            self.visitas.len() - 1
        });
        &mut self.visitas[i]
    }

    /// O controle foi usado `segundos` neste perfil. Devolve true se o favorito mudou.
    pub fn somar(&mut self, serial: &str, p: &Programa, perfil: Perfil, segundos: u32) -> bool {
        let mut h = self.habito(serial, p);
        let mudou = h.somar(self.visita(serial, p), perfil, segundos);
        self.guardar(serial, p, &h);
        mudou
    }

    /// A pessoa trocou à mão. Devolve true se o programa já tinha favorito.
    pub fn escolheu(&mut self, serial: &str, p: &Programa, perfil: Perfil) -> bool {
        let v = self.visita(serial, p);
        v.escolha = Some(perfil);
        v.tempo = [0; 2];
        self.habito(serial, p).favorito.is_some()
    }

    /// O perfil para este programa, se houver um, e se ele vem do favorito aprendido.
    pub fn perfil(&self, serial: &str, p: &Programa) -> Option<(Perfil, bool)> {
        let favorito = self.habito(serial, p).favorito;
        let escolha = self.visitas.iter().find(|v| v.serial == serial && v.programa == *p).and_then(|v| v.escolha);
        escolha.or(favorito).map(|q| (q, favorito.is_some()))
    }
}
