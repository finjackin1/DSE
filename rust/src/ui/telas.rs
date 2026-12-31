//! O que aparece na janela: início, opções e ajuda.

use super::desenho::*;
use super::principal::{App, Pagina, Rol};
use super::teclas;
use super::{Botao, Id, Pintor};
use crate::ajustes::Teclas;
use crate::atualiza::VERSAO;
use crate::controle::Painel;
use crate::entrada::Tipo;
use crate::saida;
use crate::vigem::Perfil;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Área da janela em unidades.
pub const LARGURA: f32 = 500.0;
pub const ALTURA: f32 = 400.0;
const CORPO: Ret = ret(12.0, 44.0, 476.0, 326.0);
/// Opções e ajuda: o que rola, abaixo do título.
const ROLA: Ret = ret(12.0, 84.0, 476.0, 286.0);

const TITULO: Letra = Letra(14.0, true);
const CORPO_L: Letra = Letra(14.0, false);
const LEGENDA: Letra = Letra(12.0, false);
const MEIO: Letra = Letra(13.3, false);
const PEQUENA: Letra = Letra(12.7, false);
const fn linha(l: Letra) -> f32 {
    l.0 * LINHA_DE_TEXTO
}

pub const PRAZOS: [(&str, &str, i64); 4] =
    [("diario", "todo dia", 1), ("semanal", "toda semana", 7), ("mensal", "todo mês", 30), ("nunca", "nunca", 0)];

pub fn sim(b: &std::sync::atomic::AtomicBool) -> bool {
    b.load(Relaxed)
}

/// Dois do mesmo tipo: o segundo ganha número.
pub fn nome_de(ps: &[Arc<Painel>], i: usize) -> String {
    let t = ps[i].tipo;
    let iguais = |ate: usize| ps[..ate].iter().filter(|p| p.tipo == t).count();
    if iguais(ps.len()) > 1 { format!("{} {}", t.nome(), iguais(i) + 1) } else { t.nome().into() }
}

pub fn cor_da_bateria(pct: i8) -> Cor {
    match pct {
        ..=15 => ERRO,
        16..=35 => ALERTA,
        _ => TEXTO_2,
    }
}

impl App {
    pub fn desenhar(&mut self, p: &mut Pintor) {
        p.t.caixa(ret(0.0, 0.0, LARGURA + 1.0, ALTURA + 1.0), 0.0, FUNDO);
        self.barra(p);
        let ps = self.paineis();
        match self.pagina {
            Pagina::Inicio => self.inicio(p, &ps),
            Pagina::Opcoes => self.opcoes(p),
            Pagina::Ajuda => self.ajuda(p),
        }
        self.rodape(p, &ps);
        if self.borda_propria {
            p.t.borda(ret(0.0, 0.0, LARGURA, ALTURA), 0.0, SUPERFICIE_BORDA, 0.7);
        }
    }

    fn barra(&mut self, p: &mut Pintor) {
        p.t.caixa(ret(0.0, 0.0, LARGURA + 1.0, 34.0), 0.0, BARRA);
        self.icone_do_programa(p.t, 10.0, 9.0, 16.0);
        p.t.texto("DSE", 32.0, 0.0, 34.0, Letra(13.3, true), TEXTO_2);
        let aceso = |sim: bool| sim.then_some(ACENTO);
        if let Some(n) = self.nova.as_ref().filter(|_| self.mostra_nova) {
            p.barra(Id::Atualizar, 324.0, 34.0, "baixar", Some(VERDE), format!("Saiu a versão {}\nclique para atualizar", n.versao));
        }
        p.barra(Id::Ajuda, 358.0, 34.0, "ajuda", aceso(self.pagina == Pagina::Ajuda), "Ajuda e atalhos do controle");
        p.barra(Id::Opcoes, 392.0, 34.0, "opcoes", aceso(self.pagina == Pagina::Opcoes), "Opções");
        p.barra(Id::Minimizar, 426.0, 34.0, "minimizar", None, "Minimizar");
        // Segurar 1 s fecha de vez: o vermelho nasce do centro.
        let k = self.segurando;
        if k > 0.0 {
            let (l, a) = (40.0 * k, 34.0 * k);
            p.t.caixa(ret(480.0 - l / 2.0, 17.0 - a / 2.0, l, a), if k < 1.0 { 6.0 * k } else { 0.0 }, FECHAR);
        }
        p.barra(Id::Fechar, 460.0, 40.0, "fechar", (k > 0.0).then_some(BRANCO), "Fechar\nclique: esconde na bandeja\nsegurar 1 s: fecha o DSE");
    }

    fn rodape(&mut self, p: &mut Pintor, ps: &[Arc<Painel>]) {
        let ativos = ps.iter().filter(|p| sim(&p.emulando)).count();
        let verde = if ativos > 0 { VERDE } else { APAGADO };
        let (cor, texto) = match ps {
            _ if self.faltam_drivers => (ERRO, "Faltam drivers".into()),
            [] => (APAGADO, "Procurando controles".into()),
            [c] if ativos > 0 => (verde, format!("{} · emulando como {}", c.tipo.nome(), c.perfil().nome())),
            [c] => (verde, format!("{} · emulação desativada", c.tipo.nome())),
            _ => (verde, format!("{} controles · {ativos} emulando", ps.len())),
        };
        icone(p.t, "controle", 12.0, 377.0, 14.0, cor);
        p.t.texto(&texto, 31.0, 376.0, 16.0, LEGENDA, TEXTO_2);
    }

    // ---- início ----

    fn inicio(&mut self, p: &mut Pintor, ps: &[Arc<Painel>]) {
        let sel = self.indice_selecionado(ps);
        match sel.filter(|_| !self.faltam_drivers) {
            Some(i) => self.coluna_do_controle(p, &ps[i]),
            None => self.dica(p),
        }
        self.coluna_dos_controles(p, ps, sel);
    }

    fn painel(p: &mut Pintor, r: Ret) -> Ret {
        p.t.painel(r, 12.0, CAMADA_1, LINHA);
        r.dentro(13.0)
    }

    fn titulo(p: &mut Pintor, r: Ret, a: f32, texto: &str, legenda: &str) {
        let l = p.t.texto(texto, r.x, r.y, a, TITULO, TEXTO);
        p.t.texto_ate(legenda, r.x + l + 6.0, r.y, a, r.l - l - 6.0, LEGENDA, TEXTO_2);
    }

    fn dica(&mut self, p: &mut Pintor) {
        let r = ret(CORPO.x, CORPO.y, 222.0, CORPO.a);
        p.t.painel(r, 12.0, CAMADA_1, ALERTA_BORDA);
        let r = r.dentro(13.0);
        let (titulo, texto, botao, ic) = if self.faltam_drivers {
            (
                "Faltam drivers",
                "O DSE precisa do ViGEmBus (cria o controle virtual) e do HidHide (esconde o controle original do jogo).\n\n\
                 Instale os dois e reinicie o computador.",
                "Instalar",
                "",
            )
        } else {
            (
                "Nenhum controle conectado",
                "Ligue o DualShock 4 ou o DualSense no cabo USB, ou pelo Bluetooth.\n\n\
                 Para parear: segure PS + Share (DualShock 4) ou PS + Create (DualSense) até a luz piscar rápido e adicione \
                 o controle nas configurações de Bluetooth do Windows.\n\nEle aparece aqui sozinho.",
                "Abrir Bluetooth",
                "bluetooth",
            )
        };
        let a = p.t.paragrafo(titulo, r.x, r.y, r.l, TITULO, ALERTA, linha(TITULO));
        p.t.paragrafo(texto, r.x, r.y + a + 6.0, r.l, PEQUENA, TEXTO_2, 17.0);
        let b = Botao { texto: botao, icone: ic, lado: 14.0, letra: Letra(13.3, true), ..Default::default() };
        p.botao(Id::Dica, ret(r.x, r.fim_y() - 34.0, r.l, 34.0), b);
    }

    fn coluna_do_controle(&mut self, p: &mut Pintor, c: &Painel) {
        let (ativo, perfil, jogo) = (sim(&c.emulando), c.perfil(), sim(&c.luz_do_jogo));
        let r = Self::painel(p, ret(CORPO.x, CORPO.y, 222.0, 155.0));
        Self::titulo(p, r, linha(TITULO), "Perfil", "como o jogo vê o controle");
        let (y, meia) = (r.y + 28.6, (r.l - 6.0) / 2.0);
        let dicas = [
            "Perfil Xbox 360 (1)\no jogo vê um controle de Xbox",
            "Perfil DualShock 4 (2)\no jogo vê um controle de PS4: touchpad, giroscópio e cor da luz",
        ];
        for (i, x) in [Perfil::Xbox, Perfil::Ds4].into_iter().enumerate() {
            let b = Botao { texto: x.nome(), raio: 12.0, sel: ativo && perfil == x, dica: dicas[i].into(), ..Default::default() };
            p.botao(Id::Perfil(x), ret(r.x + i as f32 * (meia + 6.0), y, meia, 56.0), b);
        }
        let texto = if ativo { "Desativar emulação" } else { "Emulação desativada" };
        let dica = "Desativar a emulação (0)\no jogo passa a ver o controle original".into();
        p.botao(
            Id::Desativar,
            ret(r.x, y + 62.0, r.l, 38.0),
            Botao { texto, icone: "desligar", raio: 10.0, sel: !ativo, dica, ..Default::default() },
        );

        let r = Self::painel(p, ret(CORPO.x, CORPO.y + 165.0, 222.0, 88.6));
        let legenda = match (ativo, perfil, jogo) {
            (false, ..) => "com a emulação ativa",
            (_, Perfil::Xbox, true) => "o jogo só manda cor no DS4",
            _ => "cor da barra de luz",
        };
        Self::titulo(p, r, linha(TITULO), "Luz", legenda);
        let opcoes = [
            ("Cor do perfil", false, "Luz fixa: verde no Xbox 360, azul no DualShock 4"),
            ("Cor do jogo", true, "O jogo escolhe a cor da luz (perfil DualShock 4)"),
        ];
        for (i, (texto, j, dica)) in opcoes.into_iter().enumerate() {
            let b = Botao { texto, letra: Letra(13.3, true), raio: 10.0, sel: ativo && jogo == j, ativo, dica: dica.into(), ..Default::default() };
            p.botao(Id::Luz(j), ret(r.x + i as f32 * (meia + 6.0), r.y + 28.6, meia, 34.0), b);
        }
    }

    fn coluna_dos_controles(&mut self, p: &mut Pintor, ps: &[Arc<Painel>], sel: Option<usize>) {
        let r = Self::painel(p, ret(CORPO.x + 232.0, CORPO.y, 244.0, CORPO.a));
        let legenda = match ps.len() {
            0 => String::new(),
            1 => "1 conectado".into(),
            n => format!("{n} conectados"),
        };
        Self::titulo(p, r, linha(TITULO), "Controles", &legenda);
        let y = r.y + 26.6;
        if ps.is_empty() {
            p.t.texto("Nenhum controle conectado.", r.x, y + 4.0, linha(PEQUENA), PEQUENA, TEXTO_2);
            return;
        }
        const ITEM: f32 = 42.6;
        let total = ps.len() as f32 * (ITEM + 4.0);
        let area = ret(r.x, y, r.l, total.min(96.0));
        let l = if total > area.a { r.l - 6.0 } else { r.l };
        let rol = self.rolar(p, Rol::Lista, area, total);
        for (i, c) in ps.iter().enumerate() {
            self.item(p, ret(r.x, y - rol + i as f32 * (ITEM + 4.0), l, ITEM), ps, i, c, sel == Some(i));
        }
        p.rolar(None);
        if let Some(i) = sel {
            let y = area.fim_y() + 8.0;
            self.imagem_do_controle(p, ret(r.x, y, r.l, r.fim_y() - y), &ps[i]);
        }
    }

    fn item(&mut self, p: &mut Pintor, r: Ret, ps: &[Arc<Painel>], i: usize, c: &Painel, sel: bool) {
        let cor = if sel { CAMADA_2 } else { CAMADA_1 };
        p.t.caixa(r, 8.0, cor);
        p.zona(Id::Controle(i as u8), r, "", true);
        let bt = sim(&c.bt);
        let mut fim = r.fim_x() - 4.0;
        if bt {
            fim -= 28.0;
            let dica = "Desligar o controle (Bluetooth)".into();
            p.botao(Id::Desligar(i as u8), ret(fim, r.y + 7.3, 28.0, 28.0), Botao { icone: "desligar", lado: 14.0, cor, dica, ..Default::default() });
        }
        fim -= 4.0;
        let pct = c.bateria.load(Relaxed);
        if pct >= 0 {
            let texto = format!("{pct}%");
            let lt = p.t.largura(&texto, LEGENDA);
            let carregando = sim(&c.carregando);
            let li = if carregando { 29.0 } else { 21.0 };
            let x = fim - lt - 4.0 - li;
            p.t.texto(&texto, fim - lt, r.y, r.a, LEGENDA, cor_da_bateria(pct));
            bateria(p.t, x, r.y + r.a / 2.0, pct, carregando);
            p.zona(Id::Controle(i as u8), ret(x, r.y, fim - x, r.a), if carregando { "Carregando" } else { "Bateria" }, false);
            fim = x - 6.0;
        }
        let max = fim - r.x - 8.0;
        p.t.texto_ate(&nome_de(ps, i), r.x + 8.0, r.y + 4.0, linha(CORPO_L), max, CORPO_L, TEXTO);
        let estado = if sim(&c.emulando) { c.perfil().nome() } else { "emulação desativada" };
        let legenda = format!("{} · {estado}", if bt { "Bluetooth" } else { "USB" });
        p.t.texto_ate(&legenda, r.x + 8.0, r.y + 4.0 + linha(CORPO_L), linha(LEGENDA), max, LEGENDA, TEXTO_2);
        p.aro(Id::Controle(i as u8), r);
    }

    fn imagem_do_controle(&mut self, p: &mut Pintor, r: Ret, c: &Painel) {
        let m = Molde::de(c.tipo);
        let k = (216.0 / 900.0f32).min(150.0 / m.altura);
        let (l, a) = (900.0 * k, m.altura * k);
        let (x, y) = (r.x + (r.l - l) / 2.0, r.y + (r.a - a) / 2.0);
        self.area_da_imagem = ret(x, y, l, a);
        let e = p.t.esc;
        let px = |v: f32| (v * e).round() as i32;
        let tp = ret(x + m.touchpad.x * k, y + m.touchpad.y * k, m.touchpad.l * k, m.touchpad.a * k);
        let (cl, ca, tl, ta) = (px(l), px(a), px(tp.l), px(tp.a));
        if self.imagens.as_ref().is_none_or(|i| i.0 != c.tipo || i.1[0].l != cl) {
            self.imagens = abrir_pngs(&[(m.corpo, cl, ca), (m.mascara, tl, ta)]).map(|v| (c.tipo, v));
        }
        let ativo = sim(&c.emulando);
        if let Some((_, im)) = &self.imagens {
            p.t.imagem(px(x), px(y), &im[0]);
            let mascara = &im[1];
            let luz = ativo.then(|| cores_da_luz(cor_da_luz(c)));
            p.t.pixels(px(tp.x), px(tp.y), tl, ta, |i| {
                let alfa = mascara.px[i] >> 24;
                let cor = luz.map_or(BRANCO, |(nucleo, vivo)| {
                    // Brilho radial: o centro mais claro, a borda na cor viva.
                    let u = ((i as i32 % tl) as f32 + 0.5) / tl as f32 - 0.5;
                    let v = ((i as i32 / tl) as f32 + 0.5) / ta as f32 - 0.5;
                    misturar(nucleo, vivo, (u.hypot(v) / (0.6 * 0.65)).min(1.0))
                });
                let c = |d: u32| (((cor >> d & 255) * alfa + 127) / 255) << d;
                alfa << 24 | c(16) | c(8) | c(0)
            });
        }
        let t = c.toque.load(Relaxed);
        if ativo && c.perfil() == Perfil::Ds4 && t >> 31 != 0 {
            let fx = ((t & 0xFFF) as f32 / 1920.0).min(1.0);
            let fy = ((t >> 12 & 0xFFF) as f32 / m.toque_max_y).min(1.0);
            let (cx, cy) = (tp.x + fx * tp.l, tp.y + fy * tp.a);
            p.t.bola(cx, cy, 13.0 * k, BRANCO, 0.65);
            p.t.anel(cx, cy, 12.0 * k, 2.0 * k, 0, 0.4);
        }
        p.zona(Id::Corpo, self.area_da_imagem, "Clique no controle: liga/desliga a emulação\nClique no touchpad: troca a cor da luz", false);
        p.zona(Id::Touchpad, tp, "Clique pra trocar o modo do LED", false);
    }

    // ---- o que rola ----

    /// Começa uma área que rola e desenha a barra. Devolve quanto está rolado.
    fn rolar(&mut self, p: &mut Pintor, qual: Rol, area: Ret, total: f32) -> f32 {
        let i = qual as usize;
        let sobra = (total - area.a).max(0.0);
        self.rolagem[i] = self.rolagem[i].clamp(0.0, sobra);
        self.areas[i] = (area, total);
        if sobra > 0.0 {
            let a = (area.a * area.a / total).max(16.0);
            let y = area.y + (area.a - a) * self.rolagem[i] / sobra;
            p.t.caixa(ret(area.fim_x() - 3.0, y, 3.0, a), 1.5, BORDA_MOUSE);
            p.zona(Id::Rolagem(i as u8), ret(area.fim_x() - 7.0, y, 7.0, a), "", false);
        }
        p.rolar(Some(area));
        self.rolagem[i]
    }

    fn cabecalho(p: &mut Pintor, texto: &str) {
        let b = Botao { icone: "voltar", cor: FUNDO, dica: "Voltar (Esc)".into(), ..Default::default() };
        p.botao(Id::Voltar, ret(CORPO.x, CORPO.y, 32.0, 32.0), b);
        p.t.texto(texto, CORPO.x + 38.0, CORPO.y, 32.0, Letra(16.0, true), TEXTO);
    }

    // ---- opções ----

    fn opcoes(&mut self, p: &mut Pintor) {
        Self::cabecalho(p, "Opções");
        let l = ROLA.l - 10.0;
        let win = self.chaves[0].0;
        let acoes: Vec<usize> = (0..teclas::ACOES.len()).filter(|&i| self.ajustes.atalho(teclas::ACOES[i].0).is_some()).collect();
        let linhas = if win { 6.0 } else { 5.0 };
        let a1 = 26.0 + linha(TITULO) + linhas * 44.6;
        let a2 = 26.0 + 28.0 + if acoes.is_empty() { 25.0 } else { acoes.len() as f32 * 38.0 };
        let nota = format!("DSE {VERSAO} · registro de diagnóstico: crie uma pasta \"log\" ao lado do DSE.App.exe");
        let letra_nota = Letra(11.3, false);
        let total = a1 + 10.0 + a2 + 8.0 + p.t.quebrar(&nota, letra_nota, l).len() as f32 * linha(letra_nota);
        let y0 = ROLA.y - self.rolar(p, Rol::Opcoes, ROLA, total);

        let r = Self::painel(p, ret(ROLA.x, y0, l, a1));
        p.t.texto("Programa", r.x, r.y, linha(TITULO), TITULO, TEXTO);
        let mut y = r.y + linha(TITULO) + 10.0;
        let mut textos = |p: &mut Pintor, recuo: f32, nome: &str, legenda: &str| {
            let max = r.l - 150.0;
            p.t.texto_ate(nome, r.x + recuo, y, linha(CORPO_L), max, CORPO_L, TEXTO);
            p.t.texto_ate(legenda, r.x + recuo, y + linha(CORPO_L), linha(LEGENDA), max, LEGENDA, TEXTO_2);
            y += 44.6;
            y - 44.6
        };
        let nomes = [
            ("Iniciar com o Windows", "abre escondido na bandeja"),
            ("Iniciar mais rápido", "junto com o login; pede o administrador uma vez"),
            ("Iniciar minimizado", "abre direto na bandeja"),
            ("Perfil por programa", "troca sozinho para o que você mais usa"),
        ];
        for (i, (nome, legenda)) in nomes.into_iter().enumerate() {
            if i == 1 && !win {
                continue; // só com a de cima ligada
            }
            let y = textos(p, if i == 1 { 16.0 } else { 0.0 }, nome, legenda);
            let (ligada, k) = self.chaves[i];
            p.chave(Id::Chave(i as u8), r.fim_x() - 40.0, y + 6.3, k, ligada, !self.ocupada[i]);
        }
        let prazo = PRAZOS.iter().find(|x| x.0 == self.ajustes.procurar).unwrap_or(&PRAZOS[1]).1;
        let y1 = textos(p, 0.0, "Procurar atualização", "no GitHub do DSE; avisa na bandeja");
        let b = Botao { texto: prazo, icone: "seta_baixo", lado: 12.0, letra: PEQUENA, ..Default::default() };
        p.botao(Id::Prazo, ret(r.fim_x() - 130.0, y1 + 2.3, 130.0, 30.0), b);
        let y1 = textos(p, 0.0, &format!("Versão {VERSAO}"), &self.andamento);
        let b = Botao { texto: "Procurar agora", letra: PEQUENA, ativo: !self.procurando, ..Default::default() };
        p.botao(Id::Procurar, ret(r.fim_x() - 130.0, y1 + 2.3, 130.0, 30.0), b);

        let r = Self::painel(p, ret(ROLA.x, y0 + a1 + 10.0, l, a2));
        Self::titulo(p, r, 28.0, "Atalhos do teclado", "Ctrl, Alt ou Win + uma tecla");
        if acoes.len() < teclas::ACOES.len() {
            let b = Botao { icone: "mais", lado: 14.0, cor: CAMADA_1, dica: "Novo atalho".into(), ..Default::default() };
            p.botao(Id::NovoAtalho, ret(r.fim_x() - 28.0, r.y, 28.0, 28.0), b);
        }
        if acoes.is_empty() {
            p.t.texto("Nenhum atalho. Use o + para criar.", r.x, r.y + 36.0, linha(PEQUENA), PEQUENA, TEXTO_2);
        }
        for (n, i) in acoes.into_iter().enumerate() {
            let (acao, rotulo) = teclas::ACOES[i];
            let y = r.y + 36.0 + n as f32 * 38.0;
            let xb = r.fim_x() - 182.0;
            p.t.texto_ate(rotulo, r.x, y, 30.0, xb - 8.0 - r.x, MEIO, TEXTO);
            let t = self.ajustes.atalho(acao).unwrap_or_default();
            let capturando = self.capturando.as_ref().filter(|c| c.0 == acao);
            let falhou = self.falhas.contains(&acao);
            let texto = match capturando {
                Some(c) => c.1.clone(),
                None if t == Teclas::default() => "definir".into(),
                None => teclas::texto(t),
            };
            let b = Botao {
                texto: &texto,
                letra: PEQUENA,
                sel: capturando.is_some(),
                frente: if falhou { ERRO } else { TEXTO },
                dica: if falhou { "O Windows recusou: outro programa já usa" } else { "Clique e aperte as teclas" }.into(),
                ..Default::default()
            };
            p.botao(Id::Teclas(i as u8), ret(xb, y, 150.0, 30.0), b);
            let b = Botao { icone: "lixo", lado: 13.0, cor: CAMADA_1, dica: "Tirar".into(), ..Default::default() };
            p.botao(Id::Tirar(i as u8), ret(r.fim_x() - 28.0, y, 28.0, 30.0), b);
        }
        p.t.paragrafo(&nota, ROLA.x, y0 + a1 + 10.0 + a2 + 8.0, l, letra_nota, APAGADO, linha(letra_nota));
        p.rolar(None);
    }

    // ---- ajuda ----

    fn ajuda(&mut self, p: &mut Pintor) {
        Self::cabecalho(p, "Ajuda");
        let l = ROLA.l - 10.0;
        // A altura só se sabe desenhando; a da última vez serve, e a primeira corrige.
        let total = if self.altura_ajuda > 0.0 { self.altura_ajuda } else { 700.0 };
        let y0 = ROLA.y - self.rolar(p, Rol::Ajuda, ROLA, total);
        let mut y = y0;
        for (titulo, linhas, nota) in AJUDA {
            let larg = l - 26.0;
            let notas = if nota.is_empty() { vec![] } else { p.t.quebrar(nota, LEGENDA, larg) };
            let faz: Vec<Vec<String>> = linhas.iter().map(|x| p.t.quebrar(x.1, MEIO, larg - 158.0)).collect();
            let alt = |q: &Vec<String>| (q.len() as f32 * linha(MEIO)).max(23.0);
            let a = 26.0
                + linha(TITULO)
                + faz.iter().map(|q| 8.0 + alt(q)).sum::<f32>()
                + if notas.is_empty() { 0.0 } else { 10.0 + notas.len() as f32 * 17.0 };
            let r = Self::painel(p, ret(ROLA.x, y, l, a));
            p.t.texto(titulo, r.x, r.y, linha(TITULO), TITULO, TEXTO);
            let mut yl = r.y + linha(TITULO);
            for ((tecla, _), q) in linhas.iter().zip(&faz) {
                yl += 8.0;
                let a = alt(q);
                let letra = Letra(12.7, true);
                let lt = p.t.largura(tecla, letra);
                p.t.caixa(ret(r.x, yl + (a - 23.0) / 2.0, lt + 16.0, 23.0), 6.0, CAMADA_2);
                p.t.texto(tecla, r.x + 8.0, yl, a, letra, TEXTO);
                let topo = yl + (a - q.len() as f32 * linha(MEIO)) / 2.0;
                for (i, s) in q.iter().enumerate() {
                    p.t.texto(s, r.x + 158.0, topo + i as f32 * linha(MEIO), linha(MEIO), MEIO, TEXTO);
                }
                yl += a;
            }
            for (i, s) in notas.iter().enumerate() {
                p.t.texto(s, r.x, yl + 10.0 + i as f32 * 17.0, 17.0, LEGENDA, TEXTO_2);
            }
            y += a + 10.0;
        }
        p.rolar(None);
        if (y - y0 - total).abs() > 0.5 {
            self.altura_ajuda = y - y0;
            repintar(self.j.h);
        }
    }
}

type Painelzinho = (&'static str, &'static [(&'static str, &'static str)], &'static str);
const AJUDA: [Painelzinho; 4] = [
    (
        "No controle",
        &[
            ("Share por 1 s", "perfil PlayStation (DualShock 4); se já estiver nele, nada muda"),
            ("Options por 1 s", "perfil Xbox 360; se já estiver nele, nada muda"),
            ("PS por 0,5 s, e soltar", "liga ou desliga a emulação (o controle vibra de leve aos 0,5 s)"),
            ("PS por 1 s", "desliga o controle (só Bluetooth), sem mexer na emulação"),
            ("Touchpad + PS por 1 s", "troca a luz: cor do perfil ou cor do jogo"),
        ],
        "Cada controle guarda o seu perfil, a luz e se a emulação está ligada. Os atalhos do PS funcionam mesmo com a \
         emulação desativada, com o DSE aberto. Para só alternar a emulação, solte o PS ao sentir a vibração; para \
         desligar, continue segurando até 1 s.",
    ),
    (
        "Perfil por programa",
        &[],
        "O DSE aprende qual perfil você mais usa em cada jogo ou programa (2 minutos de uso bastam) e, nas próximas \
         vezes, troca sozinho. Trocou à mão? Vale até fechar o programa e, com 1 minuto de uso, vira o \
         novo favorito. Ao fechar o programa, volta o perfil de antes. Dá para desligar nas Opções.",
    ),
    (
        "Na janela",
        &[
            ("1  /  2", "perfil Xbox 360 / DualShock 4"),
            ("0", "desativa a emulação"),
            ("Clique no controle", "liga ou desliga a emulação"),
            ("Clique no touchpad", "troca a cor da luz"),
            ("Fechar (X)", "clique esconde na bandeja; segurar 1 s fecha o DSE"),
            ("Bandeja", "clique mostra ou esconde; duplo clique abre"),
        ],
        "",
    ),
    (
        "Bom saber",
        &[],
        "Mantenha o firmware do controle atualizado: melhora a compatibilidade e corrige falhas. No DualSense, pelo \
         aplicativo PlayStation Accessories (Microsoft Store) ou por um PS5; no DualShock 4, por um PS4.\n\n\
         O controle parado por 10 minutos no Bluetooth desliga sozinho, pra poupar a bateria.",
    ),
];

struct Molde {
    corpo: &'static [u8],
    mascara: &'static [u8],
    altura: f32,
    touchpad: Ret,
    /// Grade que o touchpad reporta (a largura é 1920 nos dois).
    toque_max_y: f32,
}

impl Molde {
    fn de(t: Tipo) -> &'static Molde {
        static DS4: Molde = Molde {
            corpo: include_bytes!("../../dados/ds4_body.png"),
            mascara: include_bytes!("../../dados/ds4_touchpad_mask.png"),
            altura: 567.0,
            touchpad: ret(309.0, 29.0, 279.0, 150.0),
            toque_max_y: 942.0,
        };
        static DUALSENSE: Molde = Molde {
            corpo: include_bytes!("../../dados/dualsense_body.png"),
            mascara: include_bytes!("../../dados/dualsense_touchpad_mask.png"),
            altura: 590.0,
            touchpad: ret(292.0, 15.0, 317.0, 177.0),
            toque_max_y: 1080.0,
        };
        match t {
            Tipo::Ds4 => &DS4,
            Tipo::DualSense => &DUALSENSE,
        }
    }
}

fn bateria(t: &mut Tela, x: f32, meio: f32, pct: i8, carregando: bool) {
    let (acesas, cor) = match pct {
        67.. => (3, VERDE),
        34.. => (2, ALERTA),
        _ => (1, ERRO),
    };
    let y = meio - 6.05;
    t.borda(ret(x, y, 18.2, 12.1), 2.5, TEXTO_2, 1.2);
    for i in 0..3 {
        t.caixa(ret(x + 2.8 + i as f32 * 4.6, y + 2.8, 3.4, 6.5), 0.8, if i < acesas { cor } else { BORDA_1 });
    }
    t.caixa(ret(x + 19.2, meio - 2.25, 1.8, 4.5), 0.8, TEXTO_2);
    if carregando {
        let p = |a: f32, b: f32| (x + 23.0 + a, meio - 4.5 + b);
        t.tracos(&[vec![p(3.4, 0.5), p(1.0, 5.0), p(4.2, 4.2), p(1.8, 8.7)]], 1.4, ALERTA);
    }
}

// ---- cor da luz na tela ----

fn rgb((r, g, b): saida::Cor) -> Cor {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn cor_da_luz(c: &Painel) -> Cor {
    if sim(&c.luz_do_jogo) {
        // Apagada: mostra o laranja da casa, para o touchpad não sumir.
        return match c.cor.load(Relaxed) {
            0 => ACENTO,
            cor => cor,
        };
    }
    // O controle recebe 20, que na tela ficaria escuro demais.
    let (r, g, b) = c.perfil().cor();
    let forte = |v: u8| if v == 0 { 0 } else { 126 };
    rgb((forte(r), forte(g), forte(b)))
}

/// (centro, borda) do brilho.
fn cores_da_luz(c: Cor) -> (Cor, Cor) {
    let vivo = hsv(c, 0.15, 0.22);
    (misturar(vivo, hsv(c, -0.10, 0.38), 0.33), vivo)
}

/// Soma saturação e brilho mantendo a matiz.
pub fn hsv(c: Cor, ds: f64, dv: f64) -> Cor {
    let [r, g, b] = [16, 8, 0].map(|d| (c >> d & 255) as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    let mut h = match () {
        _ if delta <= 0.0 => 0.0,
        _ if max == r => 60.0 * ((g - b) / delta % 6.0),
        _ if max == g => 60.0 * ((b - r) / delta + 2.0),
        _ => 60.0 * ((r - g) / delta + 4.0),
    };
    if h < 0.0 {
        h += 360.0;
    }
    let s = (if max <= 0.0 { 0.0 } else { delta / max } + ds).clamp(0.0, 1.0);
    let v = (max + dv).clamp(0.0, 1.0);
    let cc = v * s;
    let x = cc * (1.0 - (h / 60.0 % 2.0 - 1.0).abs());
    let m = v - cc;
    let (r, g, b) = match h {
        ..60.0 => (cc, x, 0.0),
        ..120.0 => (x, cc, 0.0),
        ..180.0 => (0.0, cc, x),
        ..240.0 => (0.0, x, cc),
        ..300.0 => (x, 0.0, cc),
        _ => (cc, 0.0, x),
    };
    let u = |v: f64| ((v + m) * 255.0) as u8;
    rgb((u(r), u(g), u(b)))
}
