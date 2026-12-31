//! Atualizador pelo GitHub: pergunta a última versão, baixa o zip, confere tamanho e
//! SHA-256 e troca o programa. A troca pede administrador: um script elevado espera o
//! DSE fechar e copia os arquivos por cima; outro, sem administrador, reabre o DSE.
//!
//! `DSE_TESTE_API` (file:///…) e `DSE_TESTE_SEM_ADMIN=1` são só para a bancada.

use crate::json::Json;
use crate::processo;
use crate::rede::{Sha256, baixar};
use crate::registro;
use crate::util::{exe, pasta_dados};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

const API: &str = "https://api.github.com/repos/finjackin1/DSE/releases/latest";
const PAGINA: &str = "https://github.com/finjackin1/DSE/releases/latest";
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
const PROGRAMA: &str = "DSE.App.exe";

#[derive(Clone, Debug)]
pub struct Novidade {
    pub versao: String,
    pub pagina: String,
    /// None = a versão saiu sem o zip do DSE.
    pub zip: Option<Zip>,
}

#[derive(Clone, Debug)]
pub struct Zip {
    pub url: String,
    pub nome: String,
    pub tamanho: u64,
    pub sha256: Option<String>,
}

pub fn pasta() -> PathBuf {
    pasta_dados().join("atualizacao")
}

/// "v1.2" = (1, 2, 0); texto inválido = zeros.
pub fn numeros(v: &str) -> [u32; 3] {
    let mut r = [0; 3];
    let n = v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse().unwrap_or(0));
    r.iter_mut().zip(n).for_each(|(r, n)| *r = n);
    r
}

pub fn mais_nova(v: &str) -> bool {
    numeros(v) > numeros(VERSAO)
}

/// "DSE-1.2.3-windows.zip".
fn eh_o_zip(nome: &str) -> bool {
    let n = nome.to_ascii_lowercase();
    let meio = n.strip_prefix("dse-").and_then(|n| n.strip_suffix("-windows.zip"));
    meio.is_some_and(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}

pub fn interpretar(json: &str) -> Option<Novidade> {
    let j = Json::ler(json)?;
    let tag = j.campo("tag_name").texto()?.trim_start_matches(['v', 'V']);
    let zip = j.campo("assets").lista().iter().find_map(|a| {
        let nome = a.campo("name").texto().filter(|n| eh_o_zip(n))?;
        Some(Zip {
            url: a.campo("browser_download_url").texto()?.into(),
            nome: nome.into(),
            tamanho: a.campo("size").num().unwrap_or(0.0) as u64,
            sha256: a.campo("digest").texto().and_then(|d| d.strip_prefix("sha256:")).map(str::to_ascii_lowercase),
        })
    });
    let pagina = j.campo("html_url").texto().filter(|p| p.starts_with("https://")).unwrap_or(PAGINA);
    (!tag.is_empty()).then(|| Novidade { versao: tag.into(), pagina: pagina.into(), zip })
}

/// Internet deixa mais de 1 MB e várias threads para trás, mesmo depois de fechada:
/// quem pergunta é outro DSE, que nasce, grava a resposta e some.
pub const PROCURAR: &str = "--procurar";

fn arquivo_da_resposta() -> PathBuf {
    pasta().join("resposta.json")
}

/// O outro lado: roda no processo passageiro. Devolve o código de saída.
pub fn perguntar() -> i32 {
    let url = std::env::var("DSE_TESTE_API").unwrap_or(API.into());
    let mut b = vec![];
    let r = baixar(&url, 20, |p| {
        b.extend_from_slice(p);
        if b.len() > 4 << 20 { Err("resposta grande demais".into()) } else { Ok(()) }
    });
    if r.is_err() {
        return 1;
    }
    let gravou = fs::create_dir_all(pasta()).and_then(|()| fs::write(arquivo_da_resposta(), b));
    if gravou.is_ok() { 0 } else { 2 }
}

pub fn ultima() -> Result<Novidade, &'static str> {
    let arq = arquivo_da_resposta();
    let _ = fs::remove_file(&arq);
    if processo::rodar(&exe(), PROCURAR) != Some(0) {
        registro!("[atualiza] procura falhou");
        return Err("sem resposta do GitHub");
    }
    let b = fs::read(&arq).unwrap_or_default();
    let _ = fs::remove_file(&arq);
    let n = interpretar(&String::from_utf8_lossy(&b)).ok_or("resposta do GitHub sem versão")?;
    registro!("[atualiza] publicada {} (atual {VERSAO}), zip: {}", n.versao, n.zip.is_some());
    Ok(n)
}

/// Baixa, confere e extrai. Devolve a pasta com o DSE novo.
pub fn trazer(zip: &Zip, mut progresso: impl FnMut(u64, u64)) -> Result<PathBuf, &'static str> {
    let dir = pasta();
    let destino = dir.join(&zip.nome);
    let mut gravar = || -> Result<(u64, String), String> {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut f = fs::File::create(&destino).map_err(|e| e.to_string())?;
        let (mut total, mut sha, mut ultimo) = (0, Sha256::novo(), Instant::now());
        baixar(&zip.url, 60, |p| {
            f.write_all(p).map_err(|e| e.to_string())?;
            sha.mais(p);
            total += p.len() as u64;
            if zip.tamanho > 0 && total > zip.tamanho {
                return Err("maior que o publicado".into());
            }
            if ultimo.elapsed().as_millis() > 200 {
                ultimo = Instant::now();
                progresso(total, zip.tamanho);
            }
            Ok(())
        })?;
        Ok((total, sha.fim()))
    };
    let r = gravar();
    let falhou = |motivo| {
        let _ = fs::remove_file(&destino);
        Err(motivo)
    };
    match r {
        Err(e) => {
            registro!("[atualiza] download falhou: {e}");
            return falhou("o download falhou");
        }
        Ok((n, _)) if zip.tamanho > 0 && n != zip.tamanho => return falhou("o arquivo chegou incompleto"),
        Ok((_, s)) if zip.sha256.as_ref().is_some_and(|x| *x != s) => return falhou("o arquivo chegou diferente do publicado"),
        Ok(_) => {}
    }
    // Extrai já, sem administrador (o tar do Windows abre zip): a parte elevada só copia.
    let novo = dir.join("novo");
    let _ = fs::remove_dir_all(&novo);
    let args = format!("-xf \"{}\" -C \"{}\"", destino.display(), novo.display());
    if fs::create_dir_all(&novo).is_err() || processo::rodar(&processo::do_sistema("tar.exe"), &args) != Some(0) {
        return falhou("não consegui abrir o arquivo baixado");
    }
    let _ = fs::remove_file(&destino);
    let dentro = fs::read_dir(&novo).into_iter().flatten().flatten().map(|e| e.path());
    std::iter::once(novo.clone()).chain(dentro).find(|p| p.join(PROGRAMA).is_file()).ok_or("o zip não tinha o DSE dentro")
}

/// Rodando de dentro de target\ (ou com outro nome): não troca nada.
pub fn eh_o_instalado() -> bool {
    let e = exe().to_lowercase();
    e.ends_with(r"\dse.app.exe") && !e.contains(r"\target\")
}

fn aspas(p: impl AsRef<Path>) -> String {
    format!("'{}'", p.as_ref().to_string_lossy().replace('\'', "''"))
}

/// Deixa a troca armada. Ok = o DSE deve fechar já.
pub fn trocar(nova: &Path) -> Result<(), &'static str> {
    let falha = "não consegui preparar a atualização";
    let dir = pasta();
    let eu = exe();
    let programa = Path::new(&eu).parent().ok_or(falha)?;
    let resultado = dir.join("resultado.txt");
    let _ = fs::remove_file(&resultado);

    let trocar = [
        "# Gerado pelo DSE: troca o programa pela versao nova. Pode apagar.".into(),
        format!("$res = {}; $log = {}", aspas(&resultado), aspas(dir.join("atualizar.txt"))),
        format!("$novo = {}; $prog = {}", aspas(nova), aspas(programa)),
        "Add-Content $log \"=== $(Get-Date -Format s) atualizar DSE ===\"".into(),
        "$n = 0".into(),
        format!("while (Get-Process -Id {} -ErrorAction SilentlyContinue) {{", std::process::id()),
        "    $n++; if ($n -ge 60) { Set-Content $res 'erro nao-fechou' -Encoding ascii; exit }".into(),
        "    Start-Sleep -Milliseconds 500".into(),
        "}".into(),
        "robocopy $novo $prog /E /R:3 /W:1 /NP /NFL /NDL | Out-File -Append -Encoding utf8 $log".into(),
        "if ($LASTEXITCODE -ge 8) { Set-Content $res 'erro copiar' -Encoding ascii; exit }".into(),
        format!("Remove-Item -Recurse -Force {} -ErrorAction SilentlyContinue", aspas(dir.join("novo"))),
        "Set-Content $res 'ok' -Encoding ascii".into(),
    ];
    let reabrir = [
        "# Gerado pelo DSE: reabre o programa depois da atualizacao. Pode apagar.".into(),
        format!("$res = {}", aspas(&resultado)),
        "$n = 0".into(),
        "while (-not (Test-Path $res) -and $n -lt 360) { $n++; Start-Sleep -Milliseconds 500 }".into(),
        "Start-Sleep -Seconds 1".into(),
        format!("Start-Process -FilePath {}", aspas(&eu)),
    ];
    // Com BOM: sem ele o PowerShell 5 estraga caminho com acento.
    let gravar = |nome: &str, linhas: &[String]| {
        let p = dir.join(nome);
        fs::write(&p, format!("\u{feff}{}\r\n", linhas.join("\r\n"))).map_err(|_| falha)?;
        Ok::<_, &'static str>(format!("-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"", p.display()))
    };
    let (trocar, reabrir) = (gravar("trocar.ps1", &trocar)?, gravar("reabrir.ps1", &reabrir)?);

    let admin = std::env::var("DSE_TESTE_SEM_ADMIN").as_deref() != Ok("1");
    match processo::abrir(&processo::powershell(), &trocar, admin, true) {
        Ok(_) => {}
        Err(1223) => return Err("a permissão de administrador foi negada"),
        Err(e) => {
            registro!("[atualiza] não armei a troca: erro {e}");
            return Err(falha);
        }
    }
    processo::soltar(&processo::powershell(), &reabrir);
    registro!("[atualiza] troca armada; fechando");
    Ok(())
}

/// Na abertura: None = não houve atualização; Ok = deu certo; Err = motivo.
pub fn resultado() -> Option<Result<(), &'static str>> {
    let arq = pasta().join("resultado.txt");
    let t = fs::read_to_string(&arq).ok()?;
    let _ = fs::remove_file(arq);
    Some(match t.trim().trim_start_matches('\u{feff}') {
        "ok" => Ok(()),
        "erro nao-fechou" => Err("o DSE demorou a fechar"),
        "erro copiar" => Err("não consegui copiar todos os arquivos novos"),
        _ => Err("motivo desconhecido"),
    })
}
