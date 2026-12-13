//! A tela onde o launcher esta (tela "Tela" do assistente): nome do monitor (EDID), resolucao e
//! taxa de atualizacao atuais. So leitura: EnumDisplaySettingsW, EnumDisplayDevicesW e o EDID do
//! registro (HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY\<modelo>\<instancia>\Device Parameters).

use serde::Serialize;

/// A tela lida agora. `name` None = sem EDID legivel (a tela mostra so os seletores).
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct DisplayInfo {
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

/// O nome do monitor no EDID: o descritor 0xFC de um dos 4 blocos de 18 bytes (texto ASCII ate 0x0A).
pub fn edid_name(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[0..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    (0..4).find_map(|i| {
        let d = &edid[54 + i * 18..72 + i * 18];
        if d[0..3] != [0, 0, 0] || d[3] != 0xFC {
            return None;
        }
        let s: String = d[5..18].iter().take_while(|&&b| b != 0x0A && b != 0).map(|&b| b as char).collect();
        let s = s.trim().to_string();
        (!s.is_empty() && s.chars().all(|c| c.is_ascii_graphic() || c == ' ')).then_some(s)
    })
}

/// O caminho de interface do monitor ("\\?\DISPLAY#GSM5B7F#5&1a2b&0&UID4352#{guid}") em (modelo,
/// instancia), as duas pastas do registro onde fica o EDID.
pub fn interface_parts(id: &str) -> Option<(String, String)> {
    let mut it = id.split('#');
    if !it.next()?.to_ascii_uppercase().ends_with("DISPLAY") {
        return None;
    }
    let model = it.next()?.trim().to_string();
    let inst = it.next()?.trim().to_string();
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '&' | '_' | '-'));
    (ok(&model) && ok(&inst)).then_some((model, inst))
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn from_wide(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())])
}

/// O nome GDI da tela principal ("\\.\DISPLAY1").
#[cfg(windows)]
fn primary_device() -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_PRIMARY_DEVICE};
    for i in 0u32..16 {
        let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: the struct with its size; the list ends with FALSE.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0) }.as_bool() {
            break;
        }
        if (d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0 {
            return Some(from_wide(&d.DeviceName));
        }
    }
    None
}

/// A tela `device` (nome GDI, ex.: o monitor onde a janela do launcher esta) ou a principal.
#[cfg(windows)]
pub fn read(device: Option<&str>) -> Option<DisplayInfo> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS};
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY};
    let name = device.filter(|d| d.starts_with("\\\\.\\")).map(str::to_string).or_else(primary_device)?;
    let w = wide(&name);
    let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: a NUL-terminated device name and the struct with its size.
    if !unsafe { EnumDisplaySettingsW(PCWSTR(w.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool() {
        return None;
    }
    let mut info = DisplayInfo { name: None, width: dm.dmPelsWidth, height: dm.dmPelsHeight, hz: dm.dmDisplayFrequency };
    // o monitor ligado a esta saida: o caminho de interface leva ao EDID no registro
    let mut mon = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    // SAFETY: as above; flag 1 = EDD_GET_DEVICE_INTERFACE_NAME (DeviceID vira o caminho de interface).
    if unsafe { EnumDisplayDevicesW(PCWSTR(w.as_ptr()), 0, &mut mon, 1) }.as_bool() {
        if let Some((model, inst)) = interface_parts(&from_wide(&mon.DeviceID)) {
            let key = format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{inst}\\Device Parameters");
            info.name = crate::pcsetup::reg_raw(HKEY_LOCAL_MACHINE, &key, "EDID", RRF_RT_REG_BINARY).and_then(|e| edid_name(&e));
        }
    }
    (info.width > 0 && info.height > 0).then_some(info)
}

#[cfg(not(windows))]
pub fn read(_: Option<&str>) -> Option<DisplayInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid_with(desc: &[u8]) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[0..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        // bloco 1: tempo (nao e texto); bloco 2: o nome
        e[54] = 0x3A;
        e[72..75].copy_from_slice(&[0, 0, 0]);
        e[75] = 0xFC;
        e[77..77 + desc.len()].copy_from_slice(desc);
        e
    }

    #[test]
    fn monitor_name_from_edid() {
        assert_eq!(edid_name(&edid_with(b"LG ULTRAGEAR\n ")).as_deref(), Some("LG ULTRAGEAR"));
        assert_eq!(edid_name(&edid_with(b"\n")), None);
        assert_eq!(edid_name(&[0u8; 128]), None);
        assert_eq!(edid_name(&[0u8; 10]), None);
    }

    /// Na maquina real: `cargo test --lib display -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reads_this_screen() {
        let d = read(None).expect("tela principal");
        println!("{d:?}");
        assert!(d.width > 0 && d.height > 0 && d.hz > 0);
    }

    #[test]
    fn registry_folders_from_interface_path() {
        let id = "\\\\?\\DISPLAY#GSM5B7F#5&1a2b3c&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(interface_parts(id), Some(("GSM5B7F".into(), "5&1a2b3c&0&UID4352".into())));
        assert_eq!(interface_parts("MONITOR\\GSM5B7F\\{x}"), None);
        assert_eq!(interface_parts("\\\\?\\DISPLAY#..\\x#y#z"), None);
    }
}
