//! Desliga o controle derrubando a conexão Bluetooth (não desfaz o pareamento).

use crate::util::Alca;
use std::ptr::null_mut;
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000C;

/// "a1b2c3d4e5f6" nas duas ordens de byte: as pilhas BT não concordam em qual usar.
pub fn enderecos(mac: &str) -> Option<[u64; 2]> {
    let m: String = mac.chars().filter(char::is_ascii_hexdigit).collect();
    if m.len() != 12 {
        return None;
    }
    let n = u64::from_str_radix(&m, 16).ok()?;
    Some([n.swap_bytes() >> 16, n])
}

pub fn desligar(serial: &str) -> bool {
    enderecos(serial).is_some_and(|e| e.into_iter().any(pedir))
}

fn pedir(endereco: u64) -> bool {
    unsafe {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = null_mut();
        let busca = BluetoothFindFirstRadio(&p, &mut radio);
        if busca.is_null() {
            return false;
        }
        let radio = Alca(radio);
        let mut n = 0;
        let ok = DeviceIoControl(radio.0, IOCTL_BTH_DISCONNECT_DEVICE, (&raw const endereco).cast(), 8, null_mut(), 0, &mut n, null_mut());
        BluetoothFindRadioClose(busca);
        ok != 0
    }
}
