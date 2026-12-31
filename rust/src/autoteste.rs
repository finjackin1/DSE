//! `--autoteste [pasta]`: desenha cada tela sem abrir janela, com controles de
//! mentira, e grava as fotos. Não toca em driver, controle nem configuração.

use crate::ajustes::{Ajustes, Teclas};
use crate::atualiza;
use crate::controle::Painel;
use crate::entrada::Tipo;
use crate::relogio::Local;
use crate::ui::desenho::{Tela, salvar_png};
use crate::ui::principal::{App, Pagina, tamanho};
use crate::ui::{CASA, Janela, assistente, popup};
use crate::util::exe;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

fn gravar(arq: &Path, linhas: &[String]) {
    if let Some(d) = arq.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(arq, linhas.join("\r\n") + "\r\n");
}

fn cabecalho(nome: &str) -> Vec<String> {
    vec![format!("[{nome}] {} DSE {}", Local::agora().para_texto().replace('T', " "), atualiza::VERSAO)]
}

pub fn telas(pasta: Option<&str>) -> i32 {
    let mut linhas = cabecalho("autoteste");
    let codigo = match fotografar(pasta, &mut linhas) {
        Ok(()) => {
            linhas.push("ok".into());
            0
        }
        Err(e) => {
            linhas.push(format!("ERRO: {e}"));
            1
        }
    };
    let dir = Path::new(&exe()).parent().map(|p| p.join("relatorios")).unwrap_or_default();
    gravar(&dir.join("autoteste.txt"), &linhas);
    codigo
}

fn fotografar(pasta: Option<&str>, linhas: &mut Vec<String>) -> Result<(), String> {
    if let Some(p) = pasta {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let dpi = std::env::var("DSE_TESTE_ESCALA").ok().and_then(|e| e.parse().ok()).unwrap_or(1.0f32);
    let mut ajustes = Ajustes::abrir(std::env::temp_dir().join("dse-autoteste").join("nao-existe.json"));
    ajustes.definir_atalho("janela", Some(Teclas { mods: 3, vk: 0x44 }));
    let mut app = App::novo(null_mut(), ajustes, false);
    let caminho = |nome: &str| pasta.map(|p| Path::new(p).join(format!("{nome}.png")).to_string_lossy().into_owned());
    let mut foto = |app: &mut App, nome: &str| {
        let (l, a) = tamanho(dpi);
        let mut t = Tela::nova(l, a, CASA * dpi).ok_or("sem memória para a tela")?;
        for _ in 0..2 {
            // a segunda já conhece a altura do que rola
            Janela::nova(null_mut()).desenhar(&mut t, |p| app.desenhar(p));
        }
        if let Some(c) = caminho(nome) {
            if !salvar_png(&t, &c) {
                return Err(format!("não gravei {c}"));
            }
            linhas.push(format!("foto {nome}"));
        }
        Ok(())
    };

    app.teste = Some(vec![]);
    foto(&mut app, "1-sem-controle")?;
    let novo = |serial, tipo, bt: bool, ds4: bool| {
        let p = Painel::novo(serial, tipo);
        p.bt.store(bt, Relaxed);
        p.ds4.store(ds4, Relaxed);
        p.emulando.store(true, Relaxed);
        Arc::new(p)
    };
    let sense = novo("AA", Tipo::DualSense, true, false);
    app.teste = Some(vec![sense.clone()]);
    foto(&mut app, "2-dualsense-xbox")?;
    let ds4 = novo("BB", Tipo::Ds4, false, true);
    app.teste = Some(vec![sense.clone(), ds4.clone()]);
    app.selecionado = Some("BB".into());
    foto(&mut app, "3-dois-controles-ds4")?;
    if let Some(c) = caminho("3b-menu-bandeja")
        && !popup::foto(app.itens_da_bandeja(), dpi, &c)
    {
        return Err("menu da bandeja".into());
    }
    ds4.emulando.store(false, Relaxed);
    foto(&mut app, "4-desativado")?;
    // O que o C# não fotografava: bateria, dedo no touchpad e cor vinda do jogo.
    ds4.emulando.store(true, Relaxed);
    ds4.luz_do_jogo.store(true, Relaxed);
    ds4.cor.store(0xFF00C8, Relaxed);
    ds4.toque.store(1 << 31 | 300 << 12 | 600, Relaxed);
    ds4.bateria.store(95, Relaxed);
    ds4.carregando.store(true, Relaxed);
    sense.bateria.store(15, Relaxed);
    let outro = novo("CC", Tipo::DualSense, true, false);
    app.teste = Some(vec![sense, ds4.clone(), outro]);
    foto(&mut app, "4b-bateria-toque")?;
    ds4.emulando.store(false, Relaxed);
    let v = app.teste.as_mut().unwrap();
    v.pop();
    app.pagina = Pagina::Opcoes;
    foto(&mut app, "5-opcoes")?;
    app.rolagem = [f32::MAX; 3];
    foto(&mut app, "5b-opcoes-atalhos")?;
    app.rolagem = [0.0; 3];
    app.pagina = Pagina::Ajuda;
    foto(&mut app, "6-ajuda")?;
    if let Some(c) = caminho("7-assistente")
        && !assistente::foto(CASA * dpi, &c)
    {
        return Err("assistente".into());
    }
    Ok(())
}

/// `--autoteste-atualizacao` (com DSE_TESTE_API e DSE_TESTE_SEM_ADMIN): procura, baixa,
/// confere e arma a troca, sem janela.
pub fn atualizacao() {
    let mut linhas = cabecalho("autoteste-atualizacao");
    match atualiza::ultima() {
        Err(e) => linhas.push(format!("procura: {e}")),
        Ok(n) => {
            let nova = atualiza::mais_nova(&n.versao);
            linhas.push(format!("procura: {} zip {} nova={nova}", n.versao, n.zip.as_ref().map_or("nenhum", |z| &z.nome)));
            if let Some(z) = n.zip.filter(|_| nova) {
                match atualiza::trazer(&z, |_, _| {}) {
                    Err(e) => linhas.push(format!("baixar: {e}")),
                    Ok(p) => {
                        linhas.push("baixar: ok".into());
                        linhas.push(atualiza::trocar(&p).map_or_else(|e| format!("trocar: {e}"), |()| "trocar: armado".into()));
                    }
                }
            }
        }
    }
    gravar(&atualiza::pasta().join("autoteste-atualizacao.txt"), &linhas);
}
