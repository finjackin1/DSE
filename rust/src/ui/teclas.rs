//! Atalhos globais do teclado (RegisterHotKey, sem gancho): valem com o DSE na bandeja.

use crate::ajustes::{Ajustes, Teclas};
use crate::registro;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// (ação, nome), na ordem do menu "+".
pub const ACOES: [(&str, &str); 4] = [
    ("janela", "Mostrar / esconder a janela"),
    ("perfil", "Alternar perfil (Xbox ↔ DS4)"),
    ("emulacao", "Ligar / desligar a emulação"),
    ("desligar", "Desligar controles Bluetooth"),
];

pub fn rotulo(acao: &str) -> &str {
    ACOES.iter().find(|a| a.0 == acao).map_or(acao, |a| a.1)
}

pub fn soltar(h: HWND) {
    for id in 1..=ACOES.len() {
        unsafe { UnregisterHotKey(h, id as i32) };
    }
}

/// Registra todos. Devolve os que o Windows recusou (outro programa já usa).
pub fn aplicar(h: HWND, a: &Ajustes) -> Vec<&'static str> {
    soltar(h);
    let mut falhas = vec![];
    for (i, (acao, _)) in ACOES.iter().enumerate() {
        let Some(t) = a.atalho(acao).filter(|t| t.vk != 0) else { continue };
        if unsafe { RegisterHotKey(h, i as i32 + 1, t.mods | MOD_NOREPEAT, t.vk) } == 0 {
            registro!("[atalhos] o Windows recusou {} ({acao})", texto(t));
            falhas.push(*acao);
        }
    }
    falhas
}

pub fn texto(t: Teclas) -> String {
    let mut s = String::new();
    for (bit, nome) in [(MOD_CONTROL, "Ctrl+"), (MOD_ALT, "Alt+"), (MOD_SHIFT, "Shift+"), (MOD_WIN, "Win+")] {
        if t.mods & bit != 0 {
            s += nome;
        }
    }
    s + &nome(t.vk)
}

pub fn nome(vk: u32) -> String {
    let fixo = match vk {
        3 => "Cancel",
        8 => "Backspace",
        9 => "Tab",
        12 => "Clear",
        13 => "Enter",
        19 => "Pause",
        20 => "Capital",
        27 => "Escape",
        32 => "Espaço",
        33 => "PgUp",
        34 => "PgDn",
        35 => "End",
        36 => "Home",
        37 => "←",
        38 => "↑",
        39 => "→",
        40 => "↓",
        41 => "Select",
        42 => "Print",
        43 => "Execute",
        44 => "Snapshot",
        45 => "Ins",
        46 => "Del",
        47 => "Help",
        93 => "Apps",
        95 => "Sleep",
        106 => "Num *",
        107 => "Num +",
        108 => "Separator",
        109 => "Num -",
        110 => "Num ,",
        111 => "Num /",
        144 => "NumLock",
        145 => "Scroll",
        166 => "BrowserBack",
        167 => "BrowserForward",
        168 => "BrowserRefresh",
        169 => "BrowserStop",
        170 => "BrowserSearch",
        171 => "BrowserFavorites",
        172 => "BrowserHome",
        173 => "VolumeMute",
        174 => "VolumeDown",
        175 => "VolumeUp",
        176 => "MediaNextTrack",
        177 => "MediaPreviousTrack",
        178 => "MediaStop",
        179 => "MediaPlayPause",
        180 => "LaunchMail",
        181 => "SelectMedia",
        182 => "LaunchApplication1",
        183 => "LaunchApplication2",
        193 => "AbntC1",
        194 => "AbntC2",
        _ => "",
    };
    match vk {
        _ if !fixo.is_empty() => fixo.into(),
        48..=57 | 65..=90 => (vk as u8 as char).into(),
        96..=105 => format!("Num {}", vk - 96),
        112..=135 => format!("F{}", vk - 111),
        _ => {
            // Tecla de símbolo: o caractere que ela escreve no layout atual.
            let c = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) } & 0x7FFF;
            match char::from_u32(c).filter(|_| c > 32) {
                Some(c) => c.to_uppercase().collect(),
                None => format!("Tecla {vk}"),
            }
        }
    }
}
