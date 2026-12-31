//! Controles físicos: achar, identificar e abrir.

use crate::entrada::Tipo;
use crate::util::{Alca, UsoDeDispositivos, de_lista, de_w, erro, w};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Devices::Properties::DEVPROPTYPE;
use windows_sys::Win32::Foundation::{DEVPROPKEY, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
use windows_sys::core::GUID;

#[derive(Clone, Debug)]
pub struct Aparelho {
    pub caminho: String,
    pub tipo: Tipo,
    pub bt: bool,
    /// MAC (12 hex), igual por cabo e Bluetooth; sem MAC, o próprio caminho.
    pub serial: String,
    pub tam_entrada: u16,
    pub tam_saida: u16,
    pub tam_recurso: u16,
}

/// Lista as interfaces presentes de uma classe.
pub fn interfaces(classe: &GUID) -> Vec<String> {
    let _uso = UsoDeDispositivos::novo();
    let mut n = 0;
    unsafe {
        loop {
            if CM_Get_Device_Interface_List_SizeW(&mut n, classe, null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return vec![];
            }
            let mut b = vec![0u16; n as usize + 1];
            match CM_Get_Device_Interface_ListW(classe, null(), b.as_mut_ptr(), b.len() as u32, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) {
                CR_SUCCESS => return de_lista(&b),
                CR_BUFFER_SMALL => {} // chegou aparelho entre as duas chamadas
                _ => return vec![],
            }
        }
    }
}

/// GUID_DEVINTERFACE_HID, fixo: perguntar ao HidD_GetHidGuid carregaria a hid.dll.
const CLASSE_HID: GUID = GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);

/// O caminho traz o fabricante tanto no cabo ("vid_054c") quanto no BT
/// ("vid&0002054c"): evita abrir todo mouse e teclado do PC para perguntar.
pub fn talvez_sony(caminho: &str) -> bool {
    caminho.to_ascii_lowercase().contains("054c")
}

pub fn caminhos() -> Vec<String> {
    let _uso = UsoDeDispositivos::novo();
    interfaces(&CLASSE_HID).into_iter().filter(|c| talvez_sony(c)).collect()
}

/// None = não é um controle que o DSE conhece, ou é virtual.
pub fn identificar(caminho: &str) -> Option<Aparelho> {
    let _uso = UsoDeDispositivos::novo();
    let h = Alca::abrir(caminho, 0, 0).ok()?;
    let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
    if !unsafe { HidD_GetAttributes(h.0, &mut a) } {
        return None;
    }
    let tipo = Tipo::de_ids(a.VendorID, a.ProductID)?;
    if !fisico(caminho) {
        return None;
    }
    let caps = capacidades(&h)?;
    let bt = caps.InputReportByteLength >= 78;
    let serial = serial(&h, caminho, tipo, bt, caps.FeatureReportByteLength).unwrap_or_else(|| caminho.to_string());
    Some(Aparelho {
        caminho: caminho.to_string(),
        tipo,
        bt,
        serial,
        tam_entrada: caps.InputReportByteLength,
        tam_saida: caps.OutputReportByteLength,
        tam_recurso: caps.FeatureReportByteLength,
    })
}

fn capacidades(h: &Alca) -> Option<HIDP_CAPS> {
    unsafe {
        let mut p: PHIDP_PREPARSED_DATA = std::mem::zeroed();
        if !HidD_GetPreparsedData(h.0, &mut p) {
            return None;
        }
        let mut c: HIDP_CAPS = std::mem::zeroed();
        let ok = HidP_GetCaps(p, &mut c) == HIDP_STATUS_SUCCESS;
        HidD_FreePreparsedData(p);
        ok.then_some(c)
    }
}

pub fn abrir(caminho: &str) -> Result<Alca, u32> {
    Alca::abrir(caminho, GENERIC_READ | GENERIC_WRITE, FILE_FLAG_OVERLAPPED)
}

/// Lê um "feature report".
pub fn recurso(h: HANDLE, id: u8, tam: u16) -> Result<Vec<u8>, u32> {
    let _uso = UsoDeDispositivos::novo();
    let mut b = vec![0u8; tam as usize];
    b[0] = id;
    if unsafe { HidD_GetFeature(h, b.as_mut_ptr().cast(), b.len() as u32) } { Ok(b) } else { Err(erro()) }
}

fn serial(h: &Alca, caminho: &str, tipo: Tipo, bt: bool, tam_recurso: u16) -> Option<String> {
    let mut b = [0u16; 128];
    let texto = if unsafe { HidD_GetSerialNumberString(h.0, b.as_mut_ptr().cast(), size_of_val(&b) as u32) } { de_w(&b) } else { String::new() };
    if let Some(m) = mac(&texto) {
        return Some(m);
    }
    if bt {
        return (!texto.trim().is_empty()).then_some(texto);
    }
    // No cabo o número de série vem vazio: o MAC está no report de pareamento, do
    // byte menos significativo para o mais.
    let id = match tipo {
        Tipo::DualSense => 0x09,
        Tipo::Ds4 => 0x12,
    };
    let r = recurso(abrir(caminho).ok()?.0, id, tam_recurso.max(16)).ok()?;
    if r[0] != id {
        return None;
    }
    let m: String = r[1..7].iter().rev().map(|b| format!("{b:02x}")).collect();
    (m != "000000000000" && m != "ffffffffffff").then_some(m)
}

/// "A1:B2:C3-d4 e5f6" -> "a1b2c3d4e5f6"; None se não for um MAC.
pub fn mac(s: &str) -> Option<String> {
    let m: String = s.chars().filter(|c| !matches!(c, ':' | '-' | ' ')).collect();
    (m.len() == 12 && m.bytes().all(|b| b.is_ascii_hexdigit())).then(|| m.to_ascii_lowercase())
}

/// Físico, e não o DualShock 4 virtual que o próprio DSE cria com o mesmo VID/PID?
/// Pelo cabo o caminho não diz "usb" (o controle é composto): quem diz é o pai.
fn fisico(caminho: &str) -> bool {
    pela_arvore(caminho).unwrap_or_else(|| {
        let c = caminho.to_ascii_lowercase();
        c.contains("usb#") || c.contains("usb\\") || c.contains("{00001124-0000-1000-8000-00805f9b34fb}")
    })
}

fn pela_arvore(caminho: &str) -> Option<bool> {
    let id = w(&instancia_do_texto(caminho)?);
    let mut no = 0;
    let mut barramento = false;
    unsafe {
        if CM_Locate_DevNodeW(&mut no, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        for _ in 0..8 {
            if CM_Get_Parent(&mut no, no, 0) != CR_SUCCESS {
                break;
            }
            let mut b = [0u16; 512];
            let mut n = size_of_val(&b) as u32;
            if CM_Get_DevNode_Registry_PropertyW(no, CM_DRP_SERVICE, null_mut(), b.as_mut_ptr().cast(), &mut n, 0) == CR_SUCCESS
                && de_w(&b).eq_ignore_ascii_case("ViGEmBus")
            {
                return Some(false);
            }
            let mut b = [0u16; 512];
            if CM_Get_Device_IDW(no, b.as_mut_ptr(), b.len() as u32, 0) == CR_SUCCESS {
                let id = de_w(&b).to_ascii_uppercase();
                barramento |= id.starts_with("USB\\") || id.starts_with("BTHENUM\\");
            }
        }
    }
    Some(barramento)
}

/// "\\?\hid#a#b#{guid}" -> "HID\A\B".
pub fn instancia_do_texto(caminho: &str) -> Option<String> {
    let c = caminho.strip_prefix(r"\\?\").unwrap_or(caminho);
    let fim = c.rfind("#{").filter(|&i| i > 0)?;
    Some(c[..fim].replace('#', "\\").to_uppercase())
}

/// O nome do aparelho como o HidHide conhece.
pub fn instancia(caminho: &str) -> Option<String> {
    let _uso = UsoDeDispositivos::novo();
    // DEVPKEY_Device_InstanceId
    const CHAVE: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x78c34fc8_104a_4aca_9ea4_524d52996e57), pid: 256 };
    let mut b = [0u16; 400];
    let mut n = size_of_val(&b) as u32;
    let mut t: DEVPROPTYPE = 0;
    let r = unsafe { CM_Get_Device_Interface_PropertyW(w(caminho).as_ptr(), &CHAVE, &mut t, b.as_mut_ptr().cast(), &mut n, 0) };
    if r == CR_SUCCESS { Some(de_w(&b)) } else { instancia_do_texto(caminho) }.filter(|s| !s.is_empty())
}
