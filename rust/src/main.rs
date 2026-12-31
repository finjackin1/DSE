//! DSE: controles PlayStation no Windows como Xbox 360 ou DualShock 4.
//! Fica parado na bandeja: tudo aqui dorme até o Windows avisar de algo.
#![cfg_attr(not(test), windows_subsystem = "windows", no_main)]

mod ajustes;
mod atalhos;
mod atualiza;
mod autoteste;
mod avisos;
#[cfg(not(test))]
mod cabecalho;
mod controle;
mod deps;
mod entrada;
mod habitos;
mod hid;
mod hidhide;
mod inicio;
mod json;
mod processo;
mod programa;
mod radio;
mod rede;
mod registro;
mod relogio;
mod saida;
#[cfg(test)]
mod testes;
mod ui;
mod util;
mod vigem;
mod vigia;

use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use util::{Alca, erro, pasta_dados, w};
use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Nomes no Windows. DSE_TESTE_NOME os troca: o teste convive com um DSE em uso.
fn nome(n: &str) -> String {
    teste().map_or_else(|| format!("DSE.App.{n}"), |t| format!("DSE.App.{t}.{n}"))
}
pub fn teste() -> Option<String> {
    std::env::var("DSE_TESTE_NOME").ok()
}

/// Encerra os controles e só volta quando o Windows os tem de novo.
pub fn devolver_controles() {
    vigia::VIGIA.encerrar();
}

/// O Explorer (re)criou a barra de tarefas: o ícone precisa voltar.
pub fn msg_barra_criada() -> u32 {
    static M: OnceLock<u32> = OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) })
}

/// O DSE não tem onde escrever: dispensa o teclado de escrita asiática e o que ele carrega.
fn sem_servico_de_texto() {
    #[link(name = "imm32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn ImmDisableIME(thread: u32) -> i32;
        fn ImmDisableTextFrameService(thread: u32) -> i32;
    }
    unsafe {
        ImmDisableIME(u32::MAX);
        ImmDisableTextFrameService(u32::MAX);
    }
}

/// Mensagens da janela e recados de outros processos, na mesma espera.
fn laco(sinais: &[Alca; 2]) {
    let alcas = [sinais[0].0, sinais[1].0];
    let mut m = MSG::default();
    loop {
        match unsafe { MsgWaitForMultipleObjectsEx(2, alcas.as_ptr(), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) } {
            0 => ui::principal::mostrar(),
            1 => ui::principal::sair(),
            _ => {}
        }
        while unsafe { PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if m.message == WM_QUIT {
                return;
            }
            unsafe {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}

/// Entrada direta do CRT: a da biblioteca padrão reserva pilha para um aviso que ninguém leria.
#[cfg(not(test))]
#[unsafe(no_mangle)]
extern "C" fn main(_: i32, _: *const *const u8) -> i32 {
    programa();
    0
}

#[cfg_attr(test, allow(dead_code))]
fn programa() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--autoteste") {
        std::process::exit(autoteste::telas(args.get(i + 1).map(String::as_str)));
    }
    if args.iter().any(|a| a == "--autoteste-atualizacao") {
        return autoteste::atualizacao();
    }
    if args.iter().any(|a| a == atualiza::PROCURAR) {
        std::process::exit(atualiza::perguntar());
    }
    let do_windows = args.iter().any(|a| a == inicio::BANDEJA);

    // Instância única: a segunda aberta à mão mostra a janela da primeira.
    let trava = Alca(unsafe { CreateMutexW(null(), 1, w(&nome("SingleInstance.Mutex")).as_ptr()) });
    if erro() == ERROR_ALREADY_EXISTS {
        if !do_windows && let Some(s) = Alca::nova(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, w(&nome("Mostrar")).as_ptr()) }) {
            // Quem o usuário acabou de abrir pode passar a vez de ficar na frente.
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            s.sinalizar();
        }
        return;
    }

    std::panic::set_hook(Box::new(|p| {
        // O programa vai cair: o controle não pode ficar escondido do Windows.
        registro!("[app] QUEBROU: {p}");
        hidhide::devolver_tudo();
    }));
    registro!("[app] DSE {} iniciando", atualiza::VERSAO);

    sem_servico_de_texto();
    let ajustes = ajustes::Ajustes::abrir(pasta_dados().join("appsettings.json"));
    if teste().is_none() {
        inicio::atualizar();
    }
    // Recados de outros processos: a segunda abertura e o empacotador.
    let sinais = ["Mostrar", "Sair"].map(|n| Alca(unsafe { CreateEventW(null(), 0, 0, w(&nome(n)).as_ptr()) }));
    let na_bandeja = do_windows || !ajustes.abrir_janela;
    ui::principal::criar(ajustes, na_bandeja);

    laco(&sinais);
    devolver_controles();
    ui::principal::encerrar();
    registro!("[app] DSE encerrando normalmente");
    drop(trava);
}
