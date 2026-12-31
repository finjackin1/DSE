//! O que fica gravado em %AppData%\DSE.App, nos mesmos arquivos da versão em C#
//! (perfis, luzes e opções de quem já usava continuam valendo).

use crate::json::Json::{self, Logico, Nulo, Num, Obj, Texto};
use crate::relogio::Local;
use crate::vigem::Perfil;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Teclas {
    /// MOD_ALT=1, CTRL=2, SHIFT=4, WIN=8.
    pub mods: u32,
    pub vk: u32,
}

pub struct Ajustes {
    arq: PathBuf,
    pub com_windows: bool,
    pub abrir_janela: bool,
    /// Aprende o perfil favorito em cada programa e troca sozinho.
    pub por_programa: bool,
    pub atalhos: Vec<(String, Teclas)>,
    /// Canto da janela, em unidades de 96 dpi. None = centralizada.
    pub janela: Option<(f64, f64)>,
    pub procurar: String,
    pub ultima_procura: Option<Local>,
    pub pular: Option<String>,
}

pub fn ler(arq: &PathBuf) -> Json {
    std::fs::read_to_string(arq).ok().and_then(|s| Json::ler(&s)).unwrap_or(Nulo)
}

/// Grava ao lado e troca: uma queda de energia não deixa o arquivo pela metade.
pub fn gravar(arq: &PathBuf, j: &Json) {
    if let Some(dir) = arq.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let novo = arq.with_extension("novo");
    if std::fs::write(&novo, j.escrever()).is_ok() && std::fs::rename(&novo, arq).is_err() {
        let _ = std::fs::remove_file(&novo);
    }
}

impl Ajustes {
    pub fn abrir(arq: PathBuf) -> Ajustes {
        let j = ler(&arq);
        let atalhos = j.campo("Atalhos").campos().iter().map(|(k, v)| {
            let n = |c| v.campo(c).num().unwrap_or(0.0) as u32;
            (k.clone(), Teclas { mods: n("Mods"), vk: n("Vk") })
        });
        Ajustes {
            com_windows: j.campo("StartWithWindows").logico().unwrap_or(true),
            abrir_janela: j.campo("OpenWindowOnStartup").logico().unwrap_or(true),
            por_programa: j.campo("PerfilPorPrograma").logico().unwrap_or(true),
            atalhos: atalhos.collect(),
            janela: j.campo("JanelaX").num().zip(j.campo("JanelaY").num()),
            procurar: j.campo("ProcurarAtualizacao").texto().unwrap_or("semanal").to_string(),
            ultima_procura: j.campo("UltimaProcura").texto().and_then(Local::de_texto),
            pular: j.campo("PularVersao").texto().map(String::from),
            arq,
        }
    }

    pub fn salvar(&self) {
        let campo = |k: &str, v| (k.to_string(), v);
        let num = |n: Option<f64>| n.map_or(Nulo, Num);
        let txt = |s: Option<String>| s.map_or(Nulo, Texto);
        let atalhos = self.atalhos.iter().map(|(k, t)| (k.clone(), Obj(vec![campo("Mods", Num(t.mods as f64)), campo("Vk", Num(t.vk as f64))])));
        gravar(
            &self.arq,
            &Obj(vec![
                campo("StartWithWindows", Logico(self.com_windows)),
                campo("OpenWindowOnStartup", Logico(self.abrir_janela)),
                campo("PerfilPorPrograma", Logico(self.por_programa)),
                campo("Atalhos", Obj(atalhos.collect())),
                campo("JanelaX", num(self.janela.map(|j| j.0))),
                campo("JanelaY", num(self.janela.map(|j| j.1))),
                campo("ProcurarAtualizacao", Texto(self.procurar.clone())),
                campo("UltimaProcura", txt(self.ultima_procura.map(Local::para_texto))),
                campo("PularVersao", txt(self.pular.clone())),
            ]),
        );
    }

    pub fn atalho(&self, acao: &str) -> Option<Teclas> {
        self.atalhos.iter().find(|a| a.0 == acao).map(|a| a.1)
    }
    pub fn definir_atalho(&mut self, acao: &str, t: Option<Teclas>) {
        self.atalhos.retain(|a| a.0 != acao);
        if let Some(t) = t {
            self.atalhos.push((acao.to_string(), t));
        }
    }
}

/// Perfil, luz e emulação de cada controle, pelo número de série.
pub struct Perfis {
    dir: PathBuf,
    perfis: Vec<(String, Json)>,
    luzes: Vec<(String, Json)>,
    desativados: Vec<(String, Json)>,
}

fn por(l: &mut Vec<(String, Json)>, serial: &str, v: Json) -> bool {
    match l.iter_mut().find(|x| x.0 == serial) {
        Some(x) if x.1 == v => false,
        Some(x) => {
            x.1 = v;
            true
        }
        None => {
            l.push((serial.to_string(), v));
            true
        }
    }
}

fn achar<'a>(l: &'a [(String, Json)], serial: &str) -> &'a Json {
    l.iter().find(|x| x.0 == serial).map_or(&Nulo, |x| &x.1)
}

impl Perfis {
    pub fn abrir(dir: PathBuf) -> Perfis {
        let l = |n: &str| ler(&dir.join(n)).campos().to_vec();
        Perfis { perfis: l("profiles.json"), luzes: l("leds.json"), desativados: l("emulacao.json"), dir }
    }
    pub fn perfil(&self, serial: &str) -> Perfil {
        if achar(&self.perfis, serial).num() == Some(1.0) { Perfil::Ds4 } else { Perfil::Xbox }
    }
    pub fn definir_perfil(&mut self, serial: &str, p: Perfil) {
        if por(&mut self.perfis, serial, Num((p == Perfil::Ds4) as u8 as f64)) {
            gravar(&self.dir.join("profiles.json"), &Obj(self.perfis.clone()));
        }
    }
    /// true = o jogo escolhe a cor.
    pub fn luz_do_jogo(&self, serial: &str) -> bool {
        achar(&self.luzes, serial).num() == Some(1.0)
    }
    pub fn definir_luz(&mut self, serial: &str, do_jogo: bool) {
        if por(&mut self.luzes, serial, Num(do_jogo as u8 as f64)) {
            gravar(&self.dir.join("leds.json"), &Obj(self.luzes.clone()));
        }
    }
    pub fn desativado(&self, serial: &str) -> bool {
        achar(&self.desativados, serial).logico() == Some(true)
    }
    pub fn definir_desativado(&mut self, serial: &str, sim: bool) {
        if self.desativado(serial) == sim {
            return;
        }
        self.desativados.retain(|x| x.0 != serial);
        if sim {
            self.desativados.push((serial.to_string(), Logico(true)));
        }
        gravar(&self.dir.join("emulacao.json"), &Obj(self.desativados.clone()));
    }
}
