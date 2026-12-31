//! Equivalência com a versão em C#: `testes/ouro.txt` foi gerado pelo código dela.

use crate::ajustes::{Ajustes, Perfis};
use crate::atalhos::Detector;
use crate::entrada::*;
use crate::saida::{self, Motores, Pedido};
use crate::vigem::Perfil;
use std::collections::HashMap;

const OURO: &str = include_str!("../testes/ouro.txt");

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn casos(tipo: &str) -> impl Iterator<Item = Vec<&'static str>> {
    let p = format!("{tipo} ");
    OURO.lines().filter(move |l| l.starts_with(&p)).map(|l| l.split(' ').skip(1).collect())
}
fn com_tab(tipo: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let p = format!("{tipo}\t");
    OURO.lines().filter_map(move |l| l.strip_prefix(&p)).map(|l| l.split_once('\t').unwrap())
}

#[test]
fn entrada_igual_ao_cs() {
    #[derive(Default)]
    struct Grupo {
        antes: Option<Entrada>,
        xbox: Option<[u8; 12]>,
        pacote: u8,
    }
    let mut grupos: HashMap<(String, bool), Grupo> = HashMap::new();
    let mut n = 0;
    for c in casos("in") {
        let [tipo, bt, bruto, estado, mudou, xbox, ds4, ativo] = c[..] else { panic!("{c:?}") };
        let (bt, r) = (bt == "1", hex(bruto));
        let g = grupos.entry((tipo.into(), bt)).or_default();
        let tipo = if tipo == "ds4" { Tipo::Ds4 } else { Tipo::DualSense };
        let e = Entrada::ler(tipo, bt, &r).unwrap();
        const ORDEM: [u32; 18] =
            [CRUZ, CIRCULO, QUADRADO, TRIANGULO, L1, R1, L3, R3, SHARE, OPTIONS, PS, TOUCHPAD, CIMA, BAIXO, ESQUERDA, DIREITA, L2, R2];
        let mut bits: u32 = ORDEM.iter().enumerate().map(|(i, b)| (e.tem(*b) as u32) << i).sum();
        bits |= (e.toque as u32) << 18 | (e.carregando as u32) << 19;
        let x = |i| e.eixo16(i);
        let meu = format!(
            "{bits},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            e.l2,
            e.r2,
            x(0),
            x(1),
            x(2),
            x(3),
            e.giro[0],
            e.giro[1],
            e.giro[2],
            e.acel[0],
            e.acel[1],
            e.acel[2],
            e.toque_x,
            e.toque_y,
            e.bateria,
            e.bateria_crua
        );
        assert_eq!(meu, estado, "{bruto}");

        let px = e.para_xbox();
        let i = |k: usize| i16::from_le_bytes([px[k], px[k + 1]]);
        let meu = format!("{},{},{},{},{},{},{}", i(0) as u16, px[2], px[3], i(4), i(6), i(8), i(10));
        assert_eq!(meu, xbox, "{bruto}");
        assert_eq!(g.xbox != Some(px), mudou == "1", "{bruto}");
        g.xbox = Some(px);

        let v = if tipo == Tipo::Ds4 { copiar_ds4(bt, &r) } else { e.para_ds4(0, g.pacote) };
        g.pacote = g.pacote.wrapping_add(1);
        assert_eq!(v[..], hex(ds4)[..], "{bruto}");
        assert_eq!(e.em_uso(g.antes.as_ref()), ativo == "1", "{bruto}");
        g.antes = Some(e);
        n += 1;
    }
    assert_eq!(n, 440);
}

#[test]
fn report_curto_nao_quebra() {
    for t in [Tipo::Ds4, Tipo::DualSense] {
        for bt in [false, true] {
            for n in 0..80 {
                let r = vec![0xFF; n];
                let _ = Entrada::ler(t, bt, &r);
                copiar_ds4(bt, &r);
            }
        }
    }
}

#[test]
fn saida_igual_ao_cs() {
    for c in casos("led") {
        let v: Vec<u8> = c[..6].iter().map(|x| x.parse().unwrap()).collect();
        let (cor, motores, seq, vale) = ((v[0], v[1], v[2]), Motores { forte: v[3], fraco: v[4] }, v[5], c[6] == "1");
        let luz = |motores_valem| Pedido::Luz { cor, motores, motores_valem };
        use Tipo::*;
        let pedidos = [
            (Ds4, false, luz(false)),
            (Ds4, true, luz(vale)),
            (Ds4, false, Pedido::Vibrar(motores)),
            (Ds4, true, Pedido::Vibrar(motores)),
            (DualSense, false, luz(false)),
            (DualSense, true, luz(false)),
            (DualSense, false, Pedido::Vibrar(motores)),
            (DualSense, true, Pedido::Vibrar(motores)),
            (DualSense, false, Pedido::Apagar),
            (DualSense, true, Pedido::Apagar),
            (DualSense, false, Pedido::Apagar),
            (DualSense, true, Pedido::Apagar),
        ];
        for (i, (t, bt, p)) in pedidos.into_iter().enumerate() {
            let r = saida::montar(t, bt, seq, p);
            let meu: String = r.b[..r.n].iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(meu, c[7 + i], "coluna {i} de {c:?}");
        }
    }
}

#[test]
fn atalhos_iguais_ao_cs() {
    for c in casos("tecla") {
        let (mut d, mut ms, mut saiu) = (Detector::default(), 0u64, vec![]);
        for t in c[0].split(',') {
            let (dur, b) = t.split_once(':').unwrap();
            let b: u32 = b.parse().unwrap();
            let botoes = [PS, SHARE, OPTIONS, TOUCHPAD].iter().enumerate().filter(|(i, _)| b >> i & 1 == 1).map(|(_, b)| b).sum();
            let e = Entrada { botoes, ..Entrada::VAZIA };
            for _ in 0..dur.parse::<u64>().unwrap() / 4 {
                d.passo(&e, ms * 1000, |a| saiu.push(format!("{ms}:{}", a as u8)));
                ms += 4;
            }
        }
        let saiu = if saiu.is_empty() { "-".into() } else { saiu.join(",") };
        assert_eq!(saiu, c[1], "{}", c[0]);
    }
}

#[test]
fn textos_iguais_ao_cs() {
    for (e, s) in com_tab("mac") {
        assert_eq!(crate::hid::mac(e).as_deref().unwrap_or("-"), s);
    }
    for (e, s) in com_tab("inst") {
        assert_eq!(crate::hid::instancia_do_texto(e).as_deref().unwrap_or("-"), s);
    }
    assert_eq!(crate::radio::enderecos("a1b2c3d4e5f6"), Some([0xf6e5d4c3b2a1, 0xa1b2c3d4e5f6]));
}

fn copia(nome: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dse-teste-{nome}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for f in std::fs::read_dir("testes/json").unwrap().flatten() {
        std::fs::copy(f.path(), d.join(f.file_name())).unwrap();
    }
    d
}

#[test]
fn configuracoes_do_cs_continuam_valendo() {
    let d = copia("ajustes");
    for _ in 0..2 {
        // segunda volta: o que o Rust gravou
        let a = Ajustes::abrir(d.join("appsettings.json"));
        assert!(a.com_windows && !a.abrir_janela);
        assert_eq!(a.atalho("janela").map(|t| (t.mods, t.vk)), Some((3, 68)));
        assert_eq!((a.janela, a.procurar.as_str(), a.pular.as_deref()), (Some((-12.5, 300.0)), "mensal", Some("1.3.0")));
        assert_eq!(a.ultima_procura.unwrap().para_texto(), "2026-12-30T12:34:56");
        a.salvar();
        let mut p = Perfis::abrir(d.clone());
        let m = "a1b2c3d4e5f6";
        assert!(p.perfil(m) == Perfil::Ds4 && p.luz_do_jogo(m) && p.desativado(m));
        assert!(p.perfil("outro") == Perfil::Xbox && !p.luz_do_jogo("outro") && !p.desativado("outro"));
        p.definir_perfil(m, Perfil::Xbox);
        p.definir_perfil(m, Perfil::Ds4);
        p.definir_perfil("\\\\?\\hid#vid_054c&pid_0ce6#8&2f'ção", Perfil::Xbox);
        p.definir_luz(m, false);
        p.definir_luz(m, true);
        p.definir_desativado(m, false);
        assert!(!Perfis::abrir(d.clone()).desativado(m));
        p.definir_desativado(m, true);
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn json_estragado_vira_padrao() {
    use crate::json::Json;
    for s in ["", "{", "[1,", "{\"a\":}", "\"\\u12", "{\"a\" 1}", "nul", "1 2", &"[".repeat(5000)] {
        assert_eq!(Json::ler(s), None, "{s:.20}");
    }
    assert_eq!(Json::ler(r#" {"a":[1,-2.5e1,"\u00e7\ud83c\udfae\n"]} "#).unwrap().campo("a").lista()[2].texto(), Some("ç🎮\n"));
}

/// Custo do caminho quente. `cargo test --release -- --ignored --nocapture custo`
#[test]
#[ignore]
fn custo_por_report() {
    let casos: Vec<_> = casos("in").map(|c| (if c[0] == "ds4" { Tipo::Ds4 } else { Tipo::DualSense }, c[1] == "1", hex(c[2]))).collect();
    let mut melhor = f64::MAX;
    for _ in 0..20 {
        let (mut d, mut antes, mut s) = (Detector::default(), Entrada::VAZIA, 0u64);
        let t = std::time::Instant::now();
        for v in 0..2000u64 {
            for (t, bt, r) in &casos {
                let e = Entrada::ler(*t, *bt, std::hint::black_box(r)).unwrap();
                d.passo(&e, v, |_| s += 1);
                s += e.em_uso(Some(&antes)) as u64;
                antes = e;
            }
        }
        std::hint::black_box(s);
        melhor = melhor.min(t.elapsed().as_nanos() as f64 / (2000 * casos.len()) as f64);
    }
    println!("leitura + atalhos + atividade: {melhor:.1} ns por report");
}

#[test]
fn versao_teclas_e_cor_iguais_ao_cs() {
    let mut n = [0; 3];
    for (v, certo) in com_tab("ver") {
        assert_eq!(crate::atualiza::numeros(v).map(|x| x.to_string()).join("."), certo, "{v}");
        n[0] += 1;
    }
    // Teclas de verdade; as de IME e as reservadas aparecem como "Tecla N".
    for (vk, certo) in com_tab("vk") {
        let meu = crate::ui::teclas::nome(vk.parse().unwrap());
        if !meu.starts_with("Tecla ") {
            assert_eq!(meu, certo, "vk {vk}");
            n[1] += 1;
        }
    }
    for c in casos("cor") {
        let v: Vec<u32> = c[..3].iter().map(|x| x.parse().unwrap()).collect();
        let cor = v[0] << 16 | v[1] << 8 | v[2];
        for (i, (ds, dv)) in [(0.15, 0.22), (-0.10, 0.38)].into_iter().enumerate() {
            let m = crate::ui::telas::hsv(cor, ds, dv);
            assert_eq!(format!("{},{},{}", m >> 16, m >> 8 & 255, m & 255), c[3 + i], "{c:?}");
        }
        n[2] += 1;
    }
    assert!(n[0] == 6 && n[1] > 120 && n[2] == 6, "{n:?}");
}

#[test]
fn atualizacao_so_aceita_o_zip_do_dse() {
    let j = r#"{"tag_name":"v9.1.0","html_url":"javascript:x","assets":[
        {"name":"DSE-src.zip","browser_download_url":"a"},
        {"name":"DSE-9.1.0-windows.zip","browser_download_url":"https://b","size":12,"digest":"sha256:ABCD"}]}"#;
    let n = crate::atualiza::interpretar(j).unwrap();
    let z = n.zip.unwrap();
    assert_eq!((n.versao.as_str(), z.url.as_str(), z.tamanho, z.sha256.as_deref()), ("9.1.0", "https://b", 12, Some("abcd")));
    assert!(n.pagina.starts_with("https://"));
    for ruim in ["", "{}", "[]", r#"{"tag_name":""}"#, r#"{"tag_name":5}"#] {
        assert!(crate::atualiza::interpretar(ruim).is_none(), "{ruim}");
    }
}

#[test]
fn sha256_conhecido() {
    let mut s = crate::rede::Sha256::novo();
    s.mais(b"abc");
    assert_eq!(s.fim(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

/// Leitura e escrita assíncronas sobre um pipe: no ar, concluída, vencida e cancelada.
#[test]
fn entrada_e_saida_assincronas() {
    use crate::util::{Alca, Assincrona, w};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::Pipes::*;
    let nome = format!(r"\\.\pipe\dse-teste-{}", std::process::id());
    let a = unsafe { CreateNamedPipeW(w(&nome).as_ptr(), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED, 0, 1, 64, 64, 0, std::ptr::null()) };
    let a = Alca::nova(a).unwrap();
    let b = Alca::abrir(&nome, GENERIC_READ | GENERIC_WRITE, FILE_FLAG_OVERLAPPED).unwrap();
    let mut l = Assincrona::nova(8);
    l.ler(&a).unwrap();
    assert_eq!(l.concluir(&a), Err(ERROR_IO_INCOMPLETE));
    assert!(l.pendente);
    assert_eq!(l.esperar(&a, 20), Err(ERROR_TIMEOUT));
    assert!(!l.pendente);
    l.ler(&a).unwrap();
    let mut e = Assincrona::nova(3);
    e.buf.copy_from_slice(b"dse");
    e.escrever(&b).unwrap();
    assert_eq!(e.esperar(&b, 1000), Ok(3));
    assert_eq!(l.esperar(&a, 1000), Ok(3));
    assert_eq!(&l.buf[..3], b"dse");
    l.ler(&a).unwrap();
    drop(b);
    assert_eq!(l.esperar(&a, 1000), Err(ERROR_BROKEN_PIPE));
}

/// O caminho inteiro nos drivers de verdade, sem controle físico: um DualShock 4
/// virtual faz o papel do aparelho. Precisa do ViGEmBus e do HidHide.
/// `cargo test -- --ignored --nocapture nos_drivers`
#[test]
#[ignore]
fn nos_drivers_de_verdade() {
    use crate::controle::{Ordem, Painel, rodar};
    use crate::util::{Alca, Assincrona, Fila, w};
    use crate::vigem::{Retorno, Virtual};
    use crate::{hid, hidhide};
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::LibraryLoader::*;

    #[repr(C)]
    #[derive(Default)]
    struct Estado {
        pacote: u32,
        botoes: u16,
        gatilhos: [u8; 2],
        eixos: [i16; 4],
    }
    type Ler = unsafe extern "system" fn(u32, *mut Estado) -> u32;
    type Vibrar = unsafe extern "system" fn(u32, *const [u16; 2]) -> u32;
    let (ler, vibrar): (Ler, Vibrar) = unsafe {
        let m = LoadLibraryW(w("xinput1_4.dll").as_ptr());
        let f = |n: &[u8]| GetProcAddress(m, n.as_ptr()).unwrap();
        type F = unsafe extern "system" fn() -> isize;
        (std::mem::transmute::<F, Ler>(f(b"XInputGetState\0")), std::mem::transmute::<F, Vibrar>(f(b"XInputSetState\0")))
    };
    let vagas = || (0..4).filter(|&i| unsafe { ler(i, &mut Estado::default()) } == 0).collect::<Vec<u32>>();
    fn ate<T>(o_que: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let t = Instant::now();
        loop {
            if let Some(v) = f() {
                println!("{o_que}: {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
                return v;
            }
            assert!(t.elapsed() < Duration::from_secs(5), "não aconteceu: {o_que}");
            std::thread::sleep(Duration::from_micros(200));
        }
    }
    let novo_hid = |antes: &[String]| hid::caminhos().into_iter().find(|c| !antes.contains(c));

    let (antes, vagas_antes) = (hid::caminhos(), vagas());
    assert!(!antes.iter().any(|c| hid::identificar(c).is_some()), "há um controle de verdade ligado: desligue-o antes deste teste");
    let mut aparelho = Virtual::criar(Perfil::Ds4).unwrap();
    let caminho = ate("DS4 de mentira no Windows", || novo_hid(&antes));
    assert!(hid::identificar(&caminho).is_none(), "o DSE não pode adotar um controle virtual");

    let mut r = [0u8; 63];
    r[..4].fill(128);
    r[4] = 8;
    r[29] = 0x1B; // no cabo, cheia
    /// Falhando no meio, não deixa nada escondido.
    struct Limpar;
    impl Drop for Limpar {
        fn drop(&mut self) {
            hidhide::devolver_tudo();
            hidhide::autorizar(false);
        }
    }
    let limpar = Limpar;
    hidhide::autorizar(true);
    let painel = Arc::new(Painel::novo("teste", Tipo::Ds4));
    painel.emulando.store(true, Relaxed);
    let ordens = Arc::new(Fila::nova());
    let ap = hid::Aparelho {
        caminho: caminho.clone(),
        tipo: Tipo::Ds4,
        bt: false,
        serial: "teste".into(),
        tam_entrada: 64,
        tam_saida: 32,
        tam_recurso: 64,
    };
    let linha = std::thread::spawn({
        let (p, o) = (painel.clone(), ordens.clone());
        move || rodar(ap, p, o, true, 0)
    });
    let vaga = ate("Xbox virtual no XInput", || vagas().into_iter().find(|v| !vagas_antes.contains(v)));

    // Botão: aparelho -> DSE -> Xbox que o jogo lê.
    let mut soma = 0.0;
    for i in 0..40 {
        let apertar = i % 2 == 0;
        r[4] = if apertar { 8 | 0x20 } else { 8 };
        r[0] = if apertar { 255 } else { 128 };
        let t = Instant::now();
        let mut enviado = None;
        loop {
            // Como o de verdade: repete o estado a cada 4 ms.
            if enviado.is_none_or(|x: Instant| x.elapsed() > Duration::from_millis(4)) {
                aparelho.enviar_ds4(&r).unwrap();
                enviado = Some(Instant::now());
            }
            let mut e = Estado::default();
            unsafe { ler(vaga, &mut e) };
            if (e.botoes & 0x1000 != 0) == apertar && (e.eixos[0] > 32000) == apertar {
                break;
            }
            assert!(
                t.elapsed() < Duration::from_secs(2),
                "botão {i} não chegou: {:x} {:?} toque={:x}",
                e.botoes,
                e.eixos,
                painel.bateria.load(Relaxed)
            );
        }
        soma += t.elapsed().as_secs_f64() * 1e3;
    }
    println!("botão até o jogo: {:.2} ms em média", soma / 40.0);

    // Quanto custa um controle em uso, a 250 reports por segundo com o analógico mexendo.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryThreadCycleTime(h: *mut std::ffi::c_void, c: *mut u64) -> i32;
    }
    let ciclos = || {
        use std::os::windows::io::AsRawHandle;
        let mut c = 0;
        unsafe { QueryThreadCycleTime(linha.as_raw_handle(), &mut c) };
        c
    };
    let (c0, t0, r0) = (ciclos(), Instant::now(), unsafe { std::arch::x86_64::_rdtsc() });
    for i in 0..750u32 {
        r[0] = i as u8;
        aparelho.enviar_ds4(&r).unwrap();
        std::thread::sleep((t0 + Duration::from_millis(4 * (i as u64 + 1))).saturating_duration_since(Instant::now()));
    }
    let uso = (ciclos() - c0) as f64 / unsafe { std::arch::x86_64::_rdtsc() - r0 } as f64;
    println!("thread do controle: {:.3}% de um núcleo ({:.0} reports/s)", uso * 100.0, 750.0 / t0.elapsed().as_secs_f64());

    let usado = painel.uso.load(Relaxed);
    println!("uso contado: {usado} s");
    assert!((1..=5).contains(&usado));

    // Vibração: jogo -> DSE -> aparelho; a luz vai junto, verde no perfil Xbox.
    unsafe { vibrar(vaga, &[0xFFFF, 0x8000]) };
    ate("vibração e luz do Xbox", || match aparelho.ler_retorno() {
        Some(Retorno::VibrarECor { forte: 255, fraco: 128, cor }) => {
            assert_eq!(cor, (0, 20, 0));
            Some(())
        }
        _ => None,
    });

    // Troca de perfil: o Xbox some e entra um DS4 com os mesmos dados.
    let hids = hid::caminhos();
    ordens.por(Ordem::Perfil(None));
    ate("Xbox saiu", || (!vagas().contains(&vaga)).then_some(()));
    let jogo = ate("DS4 virtual no lugar", || novo_hid(&hids));
    assert!(painel.ds4.load(Relaxed));
    let h: Alca = ate("abrir como jogo", || hid::abrir(&jogo).ok());
    let mut l = Assincrona::nova(64);
    r[4] = 8 | 0x40;
    ate("círculo no DS4 virtual", || {
        aparelho.enviar_ds4(&r).unwrap();
        l.ler(&h).unwrap();
        l.esperar(&h, 500).ok().filter(|_| l.buf[5] & 0xF0 == 0x40)
    });
    // Cor do jogo.
    ordens.por(Ordem::Luz(true));
    ate("modo cor do jogo", || painel.luz_do_jogo.load(Relaxed).then_some(()));
    let mut e = Assincrona::nova(32);
    e.buf[0] = 5;
    e.buf[1] = 0xFF;
    e.buf[4..9].copy_from_slice(&[7, 9, 200, 100, 50]);
    ate("cor e vibração do jogo", || {
        e.escrever(&h).unwrap();
        e.esperar(&h, 500).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        match aparelho.ler_retorno() {
            Some(Retorno::VibrarECor { forte: 9, fraco: 7, cor: (200, 100, 50) }) => Some(()),
            _ => None,
        }
    });
    drop(h);
    // Atalho do controle: Options por 1 s volta ao Xbox.
    r[4] = 8;
    r[5] = 0x20;
    ate("Options 1 s volta ao Xbox", || {
        aparelho.enviar_ds4(&r).unwrap();
        std::thread::sleep(Duration::from_millis(4));
        (!painel.ds4.load(Relaxed) && vagas().len() > vagas_antes.len()).then_some(())
    });
    ordens.por(Ordem::Encerrar { mudo: false });
    linha.join().unwrap();
    drop(limpar);
    ate("tudo desfeito", || (vagas() == vagas_antes).then_some(()));
    drop(aparelho);
    ate("aparelho saiu", || (hid::caminhos().len() == antes.len()).then_some(()));
}

/// Simula semanas de uso: o favorito nasce do tempo, aguenta exceções e acompanha a mudança.
#[test]
fn favorito_por_programa() {
    use crate::habitos::Habitos;
    use crate::programa::{Programa, chave};
    use Perfil::{Ds4, Xbox};
    let d = std::env::temp_dir().join(format!("dse-habitos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut h = Habitos::abrir(d.clone());
    let mut pid = 0;
    // Uma abertura do programa: cada item é (perfil, segundos).
    let mut abrir = |h: &mut Habitos, exe: &str, usos: &[(Perfil, u32)]| {
        pid += 1;
        let p = Programa { exe: exe.into(), pid };
        for &(perfil, s) in usos {
            h.somar("c", &p, perfil, s);
        }
        h.habito("c", &p)
    };

    // Pouco uso não decide; 2 minutos sim; empate não.
    assert_eq!(abrir(&mut h, "a", &[(Ds4, 80)]).favorito, None);
    assert_eq!(abrir(&mut h, "a", &[(Ds4, 40)]).favorito, Some(Ds4));
    assert_eq!(abrir(&mut h, "b", &[(Xbox, 100), (Ds4, 100)]).favorito, None);
    // 40 aberturas de 1 h no favorito, com testes rápidos do outro perfil.
    for _ in 0..40 {
        assert_eq!(abrir(&mut h, "a", &[(Xbox, 30), (Ds4, 3600)]).favorito, Some(Ds4));
    }
    // Uma só abertura preferindo o outro já muda, apesar das 40 h; e muda de volta igual.
    assert_eq!(abrir(&mut h, "a", &[(Ds4, 10), (Xbox, 60)]).favorito, Some(Xbox));
    assert_eq!(abrir(&mut h, "a", &[(Xbox, 600)]).favorito, Some(Xbox));
    assert_eq!(abrir(&mut h, "a", &[(Ds4, 60)]).favorito, Some(Ds4));

    // Cada controle e cada programa por si; relido do arquivo; a lista tem limite.
    let p = Programa { exe: "a".into(), pid: 9999 };
    assert_eq!(h.perfil("outro", &p), None);
    assert_eq!(Habitos::abrir(d.clone()).perfil("c", &p), Some((Ds4, true)));
    for i in 0..230 {
        abrir(&mut h, &format!("x{i}"), &[(Xbox, 1)]);
    }
    let j = crate::ajustes::ler(&d.join("programas.json"));
    assert_eq!((j.campo("c").campos().len(), j.campo("c").campos()[199].0.as_str()), (200, "x229"));
    std::fs::remove_dir_all(d).unwrap();

    assert_eq!(chave(r"C:\Program Files\WindowsApps\Jogo.X_1.2.3.0_x64__8we\Bin\Jogo.exe"), r"c:\program files\windowsapps\jogo.x\bin\jogo.exe");
    assert_eq!(chave(r"D:\Jogos\A.EXE"), r"d:\jogos\a.exe");
}
