//! PlayStation controller support: SDL3.dll beside larp.exe, put there automatically.
//!
//! LARP 1.3.0 reads DualShock 4 / DualSense through SDL3 only when `SDL3.dll` sits beside
//! `larp.exe` (`bin\`) or in `LARP_SDL_PATH` (crates\larp-hle\src\modules\gameinput\sdl.rs; without
//! it play.log says the pads come from XInput, "SDL3.dll not loaded"). The kit carries the official
//! SDL 3.4.22 x64 in `Runtimes\SDL3` (manifest.json: version, origin, sha256, licence).
//!
//! When the player picks PlayStation button prompts (menu_style.ini `prompts = playstation`) or a
//! PlayStation pad is connected (read-only HID enumeration), the launcher has the kit install it:
//! `duke.ps1 sdl3 -On`, which records it in Backups\state.json first (path, sha256, version,
//! origin), copies it hash-checked, never over an SDL3.dll of another hash and never while the
//! game runs; `sdl3 -Off`, uninstall and "Voltar ao LARP oficial" take it away by hash. This module
//! only decides and asks; it never writes in the LARP folder itself.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::larp::{self, Larp};

/// PlayStation pads (Sony, VID 054C) by product id.
pub const PS_PADS: &[(u16, &str)] = &[(0x05C4, "DualShock 4"), (0x09CC, "DualShock 4"), (0x0CE6, "DualSense"), (0x0DF2, "DualSense Edge")];
const SONY: u16 = 0x054C;

/// The file the kit installs, relative to the LARP folder.
pub const SDL3_REL: &str = "bin/SDL3.dll";

/// The PlayStation pad a HID device path names, if any. USB: `...VID_054C&PID_0CE6...`;
/// Bluetooth: `...VID&0002054C_PID&0CE6...` (the Bluetooth vendor source in front of the id).
pub fn pad_of_path(path: &str) -> Option<&'static str> {
    let p = path.to_ascii_uppercase();
    let hex_after = |tag: &str| -> Option<u16> {
        let at = p.find(tag)? + tag.len();
        let digits: String = p[at..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        // Bluetooth writes 8 digits (0002054C): the id is the last four
        let tail = digits.get(digits.len().checked_sub(4)?..)?;
        u16::from_str_radix(tail, 16).ok()
    };
    let vid = hex_after("VID_").or_else(|| hex_after("VID&"))?;
    let pid = hex_after("PID_").or_else(|| hex_after("PID&"))?;
    (vid == SONY).then(|| PS_PADS.iter().find(|(id, _)| *id == pid).map(|(_, n)| *n)).flatten()
}

/// The PlayStation pads present now (HID interfaces, read only).
#[cfg(windows)]
pub fn connected_pads() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = hid_paths().iter().filter_map(|p| pad_of_path(p)).collect();
    out.dedup();
    out
}

#[cfg(not(windows))]
pub fn connected_pads() -> Vec<&'static str> {
    Vec::new()
}

// ------------------------------------------------------------------ every controller (first-run step)

/// Xbox pads (Microsoft, VID 045E) by product id: 360 (USB and the wireless receiver), One, One S,
/// Elite, Elite 2, Series X|S (USB and Bluetooth).
pub const XBOX_PADS: &[(u16, &str)] = &[
    (0x028E, "Xbox 360"),
    (0x028F, "Xbox 360"),
    (0x0719, "Xbox 360"),
    (0x02D1, "Xbox One"),
    (0x02DD, "Xbox One"),
    (0x02E3, "Xbox Elite"),
    (0x02EA, "Xbox One S"),
    (0x02FD, "Xbox One S"),
    (0x0B20, "Xbox One S"),
    (0x0B00, "Xbox Elite 2"),
    (0x0B05, "Xbox Elite 2"),
    (0x0B22, "Xbox Elite 2"),
    (0x0B12, "Xbox Series X|S"),
    (0x0B13, "Xbox Series X|S"),
];
const MICROSOFT: u16 = 0x045E;

/// A controller seen now: `kind` playstation | xbox | generic, and its name for the screen.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pad {
    pub kind: &'static str,
    pub name: &'static str,
}

/// Vendor and product id a HID device path names. USB: `...VID_054C&PID_0CE6...`; Bluetooth:
/// `...VID&0002054C_PID&0CE6...` (the Bluetooth vendor source in front of the id).
pub fn ids_of_path(path: &str) -> Option<(u16, u16)> {
    let p = path.to_ascii_uppercase();
    let hex_after = |tag: &str| -> Option<u16> {
        let at = p.find(tag)? + tag.len();
        let digits: String = p[at..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        let tail = digits.get(digits.len().checked_sub(4)?..)?;
        u16::from_str_radix(tail, 16).ok()
    };
    Some((hex_after("VID_").or_else(|| hex_after("VID&"))?, hex_after("PID_").or_else(|| hex_after("PID&"))?))
}

/// What a device is, from its ids, the XInput mark of its path (`&IG_`: Windows' XInput HID
/// interface) and its HID usage (generic desktop joystick or gamepad). Sony and Microsoft by their
/// tables; another maker only when it says it is a controller. Anything else (a keyboard, a headset,
/// another Sony device) is no controller.
pub fn classify(vid: u16, pid: u16, xinput: bool, gamepad_usage: bool) -> Option<Pad> {
    if vid == SONY {
        return PS_PADS.iter().find(|(id, _)| *id == pid).map(|(_, n)| Pad { kind: "playstation", name: n });
    }
    if vid == MICROSOFT {
        if let Some((_, n)) = XBOX_PADS.iter().find(|(id, _)| *id == pid) {
            return Some(Pad { kind: "xbox", name: n });
        }
        // a newer Xbox pad on XInput
        return (xinput || gamepad_usage).then_some(Pad { kind: "xbox", name: "Xbox" });
    }
    if xinput {
        return Some(Pad { kind: "generic", name: "XInput" });
    }
    gamepad_usage.then_some(Pad { kind: "generic", name: "HID" })
}

/// The HID usage of a device: generic desktop (page 1) joystick (4) or gamepad (5). Opened without
/// access rights (attributes only), never read from.
#[cfg(windows)]
fn hid_is_gamepad(path: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Devices::HumanInterfaceDevice::{HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps, HIDP_CAPS, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated path; no access asked, so no read or write can happen.
    let Ok(h) = (unsafe { CreateFileW(PCWSTR(wide.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }) else {
        return false;
    };
    let mut pd = PHIDP_PREPARSED_DATA::default();
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `h` is the device just opened; the preparsed data is freed before the handle closes.
    let ok = unsafe {
        let got = HidD_GetPreparsedData(h, &mut pd);
        let r = got && HidP_GetCaps(pd, &mut caps) == HIDP_STATUS_SUCCESS;
        if got {
            let _ = HidD_FreePreparsedData(pd);
        }
        let _ = CloseHandle(h);
        r
    };
    ok && caps.UsagePage == 0x01 && matches!(caps.Usage, 0x04 | 0x05)
}

/// The controllers present now (HID interfaces, read only), one per kind and name.
#[cfg(windows)]
pub fn connected_controllers() -> Vec<Pad> {
    let mut out: Vec<Pad> = hid_paths()
        .iter()
        .filter_map(|p| {
            let (vid, pid) = ids_of_path(p)?;
            let xinput = p.to_ascii_uppercase().contains("&IG_");
            // the HID usage is asked only of other makers' devices without the XInput mark
            let usage = vid != SONY && vid != MICROSOFT && !xinput && hid_is_gamepad(p);
            classify(vid, pid, xinput, usage)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(not(windows))]
pub fn connected_controllers() -> Vec<Pad> {
    Vec::new()
}

/// The HID interface paths present now.
#[cfg(windows)]
fn hid_paths() -> Vec<String> {
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_BUFFER_SMALL, CR_SUCCESS};
    const HID: GUID = GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);
    for _ in 0..3 {
        let mut len = 0u32;
        // SAFETY: plain out-parameter call; the buffer below is sized by it.
        if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &HID, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: `buf` is `len` UTF-16 units, as asked for.
        let r = unsafe { CM_Get_Device_Interface_ListW(&HID, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) };
        if r == CR_BUFFER_SMALL {
            continue;
        }
        if r != CR_SUCCESS {
            return Vec::new();
        }
        return buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
    }
    Vec::new()
}

/// The first-run "Controle" step: what is connected, and for a PlayStation pad what the build
/// reads it with (the kit's SDL3, its version, origin and hash, and where it stands now).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PadDetect {
    pub pads: Vec<Pad>,
    pub sdl: PadSdl,
    /// The kit's SDL3.dll hash (the manifest's), when the runtime is there.
    pub sha256: Option<String>,
    /// Where the kit's copy comes from (the manifest's `origin.source`).
    pub origin: Option<String>,
    /// The kit can install it now: the runtime is intact, the place is free (or already the kit's),
    /// the kit keeps a record, the game is closed.
    pub can_install: bool,
    /// Installed by the kit (on record): `padsdl_set(false)` takes it out by hash.
    pub can_remove: bool,
}

/// `origin.source` of the kit's SDL3 manifest.
fn origin_of(kit: &Path) -> Option<String> {
    let t = std::fs::read_to_string(kit.join("Runtimes").join("SDL3").join("manifest.json")).ok()?;
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    v.get("origin")?.get("source")?.as_str().map(str::to_string).filter(|s| !s.trim().is_empty())
}

/// Pure: the step from the folder, the kit, the pads seen and whether the game runs.
pub fn detect_in(root: &Path, kit: &Path, prompts: Option<&str>, pads: Vec<Pad>, running: bool) -> PadDetect {
    let ps: Vec<&'static str> = pads.iter().filter(|p| p.kind == "playstation").map(|p| p.name).collect();
    let sdl = status_in(root, kit, prompts, &ps);
    let rt = runtime_of(kit);
    PadDetect {
        can_install: !running && sdl.available && sdl.kit_installed && sdl.state == "absent",
        can_remove: !running && sdl.state == "kit",
        sha256: rt.map(|r| r.sha256),
        origin: origin_of(kit),
        pads,
        sdl,
    }
}

/// The controllers connected now, nothing else (the Mods tab shows hotkeys in the pad's own buttons).
#[tauri::command]
pub async fn pads_now() -> Result<Vec<Pad>, String> {
    tauri::async_runtime::spawn_blocking(connected_controllers).await.map_err(|e| format!("tarefa interrompida: {e}"))
}

#[tauri::command]
pub async fn pad_detect() -> Result<PadDetect, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let pads = connected_controllers();
        let Some(l) = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()) else {
            // no build folder yet: the pads only
            return Ok(PadDetect { pads, sdl: PadSdl::default(), sha256: None, origin: None, can_install: false, can_remove: false });
        };
        Ok(detect_in(&l.root, &l.kit(), prompts_of(&l).as_deref(), pads, crate::game::running()))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// On the user's click: the kit installs its SDL3.dll (`sdl3 -On`: record first, hash-checked copy,
/// never over another SDL3.dll) or takes its own copy out by hash (`sdl3 -Off`: the place as it was).
#[tauri::command]
pub async fn padsdl_set(on: bool) -> Result<crate::kit::ActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo.".to_string())?;
        if crate::game::running() {
            return Ok(crate::kit::ActionResult::refused("Feche o jogo antes."));
        }
        let Some(held) = crate::kit::hold_patient() else {
            return Ok(crate::kit::ActionResult::refused("Outra ação do ShieldSix está em andamento. Tente de novo em instantes."));
        };
        Ok(crate::kit::run_duke_held(&l, &["sdl3", if on { "-On" } else { "-Off" }], &|_| {}, &held))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// The kit's runtime as its manifest names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Runtime {
    pub version: String,
    pub sha256: String,
    pub src: PathBuf,
}

/// `<kit>\Runtimes\SDL3\manifest.json`: the entry for bin/SDL3.dll (install: true, a real hash).
pub fn runtime_of(kit: &Path) -> Option<Runtime> {
    let dir = kit.join("Runtimes").join("SDL3");
    let t = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    let f = v.get("files")?.as_array()?.iter().find(|f| {
        f.get("path").and_then(Value::as_str).is_some_and(|p| p.replace('\\', "/").eq_ignore_ascii_case(SDL3_REL)) && f.get("install").and_then(Value::as_bool) != Some(false)
    })?;
    let sha = f.get("sha256")?.as_str()?.trim().to_ascii_uppercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let src = crate::mods::rel_of(f.get("src")?.as_str()?).ok()?;
    Some(Runtime { version: v.get("version").and_then(Value::as_str).unwrap_or("").to_string(), sha256: sha, src: dir.join(src) })
}

/// What the screen shows (one quiet line) and what decides an install.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct PadSdl {
    /// absent | kit (the kit's copy, recorded) | same (the official file, put there by someone
    /// else) | foreign (another SDL3.dll: left alone, the kit never writes over it).
    pub state: String,
    /// bin\SDL3.dll is there and LARP reads PlayStation pads (kit or same).
    pub installed: bool,
    /// The kit runtime's SDL version.
    #[serde(default)]
    pub version: Option<String>,
    /// The kit's runtime is there and is the file its manifest names.
    pub available: bool,
    /// PlayStation chosen or a PlayStation pad connected.
    pub wanted: bool,
    /// "prompts" or "pad".
    #[serde(default)]
    pub why: Option<String>,
    /// The pad seen ("DualSense").
    #[serde(default)]
    pub pad: Option<String>,
    /// The kit is installed (Backups\state.json): what it copies has a record.
    pub kit_installed: bool,
    /// "Voltar ao LARP oficial" was asked for: nothing goes in by itself.
    pub opted_out: bool,
}

/// The inputs of the decision, read from the LARP folder and the kit (tests give their own).
pub fn status_in(root: &Path, kit: &Path, prompts: Option<&str>, pads: &[&'static str]) -> PadSdl {
    let rt = runtime_of(kit);
    let available = rt.as_ref().is_some_and(|r| r.src.is_file() && larp::sha256_file(&r.src).is_ok_and(|h| h.eq_ignore_ascii_case(&r.sha256)));
    let state_text = std::fs::read_to_string(kit.join("Backups").join("state.json")).ok();
    let st: Option<Value> = state_text.as_deref().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
    let rec_sha = st.as_ref().and_then(|v| v.get("sdl3")).and_then(|r| r.get("sha256")).and_then(Value::as_str).map(str::to_ascii_uppercase);
    let dll = root.join("bin").join("SDL3.dll");
    let now = dll.is_file().then(|| larp::sha256_file(&dll).ok()).flatten().map(|h| h.to_ascii_uppercase());
    let state = match &now {
        None => "absent",
        Some(h) if rec_sha.as_deref() == Some(h.as_str()) => "kit",
        Some(h) if rt.as_ref().is_some_and(|r| &r.sha256 == h) => "same",
        Some(_) => "foreign",
    };
    let by_prompts = prompts.is_some_and(|p| p.trim().eq_ignore_ascii_case("playstation"));
    let why = if by_prompts { Some("prompts") } else if !pads.is_empty() { Some("pad") } else { None };
    PadSdl {
        state: state.into(),
        installed: matches!(state, "kit" | "same"),
        version: rt.map(|r| r.version).filter(|v| !v.is_empty()),
        available,
        wanted: why.is_some(),
        why: why.map(str::to_string),
        pad: pads.first().map(|p| p.to_string()),
        kit_installed: st.is_some(),
        opted_out: st.as_ref().and_then(|v| v.get("nativeOptOut")).and_then(Value::as_bool).unwrap_or(false),
    }
}

/// Install now? Only into an empty place, with the kit's runtime intact and a kit record to keep it in.
pub fn should_install(s: &PadSdl) -> bool {
    s.wanted && s.state == "absent" && s.available && s.kit_installed && !s.opted_out
}

/// The `prompts` choice of menu_style.ini (LARP's F10 menu file), if any.
pub fn prompts_of(larp: &Larp) -> Option<String> {
    let t = std::fs::read_to_string(larp.root.join("data").join(crate::options::TITLE_ID).join("menu_style.ini")).ok()?;
    crate::options::menu_get(&t, "prompts")
}

pub fn status(larp: &Larp) -> PadSdl {
    status_in(&larp.root, &larp.kit(), prompts_of(larp).as_deref(), &connected_pads())
}

/// Under the kit's lock the caller holds: the kit installs SDL3.dll when it is wanted and the place
/// is free. None when nothing was to be done.
pub fn ensure_held(larp: &Larp, held: &crate::kit::Held, emit: &(dyn Fn(String) + Sync)) -> Option<crate::kit::ActionResult> {
    if !larp.kit_found() || crate::game::running() || !should_install(&status(larp)) {
        return None;
    }
    Some(crate::kit::run_duke_held(larp, &["sdl3", "-On"], emit, held))
}

/// As [`ensure_held`], taking the kit's lock (nothing when another kit action runs: the next start tries again).
pub fn ensure(larp: &Larp, emit: &(dyn Fn(String) + Sync)) -> Option<crate::kit::ActionResult> {
    if crate::game::running() {
        return None;
    }
    let held = crate::kit::hold()?;
    ensure_held(larp, &held, emit)
}

#[tauri::command]
pub async fn padsdl_status() -> Result<PadSdl, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let l = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo.".to_string())?;
        Ok(status(&l))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-padsdl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    fn sha(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        larp::hex(&Sha256::digest(b)).to_ascii_uppercase()
    }

    fn kit_with_runtime(root: &Path, dll: &[u8]) -> PathBuf {
        let kit = root.join("DUKE-LARP-XESS");
        put(&kit, "Runtimes/SDL3/bin/SDL3.dll", dll);
        put(
            &kit,
            "Runtimes/SDL3/manifest.json",
            format!(r#"{{"id":"controle-playstation","version":"3.4.22","files":[{{"path":"bin/SDL3.dll","src":"bin/SDL3.dll","sha256":"{}","install":true}},{{"path":"licenses/SDL3-LICENSE.txt","src":"licenses/SDL3-LICENSE.txt","sha256":"{}","install":false}}]}}"#, sha(dll), sha(b"lic")).as_bytes(),
        );
        kit
    }

    #[test]
    fn pads_by_hid_path() {
        assert_eq!(pad_of_path(r"\\?\HID#VID_054C&PID_0CE6&MI_03#7&1a2b&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"), Some("DualSense"));
        assert_eq!(pad_of_path(r"\\?\hid#vid_054c&pid_09cc&mi_03#8&abc#{4d1e55b2-f16f-11cf-88cb-001111000030}"), Some("DualShock 4"));
        assert_eq!(pad_of_path(r"\\?\HID#VID_054C&PID_05C4#x"), Some("DualShock 4"));
        assert_eq!(pad_of_path(r"\\?\HID#VID_054C&PID_0DF2&MI_03#x"), Some("DualSense Edge"));
        // Bluetooth
        assert_eq!(pad_of_path(r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&0ce6#9&1&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"), Some("DualSense"));
        // not a PlayStation pad: an Xbox pad, another Sony device, a keyboard
        assert_eq!(pad_of_path(r"\\?\HID#VID_045E&PID_0B12&IG_00#x"), None);
        assert_eq!(pad_of_path(r"\\?\HID#VID_054C&PID_0268#x"), None);
        assert_eq!(pad_of_path(r"\\?\HID#ConvertedDevice&Col01#x"), None);
    }

    #[test]
    fn controllers_by_vid_pid() {
        let ids = |p: &str| ids_of_path(p).unwrap();
        // PlayStation (Sony 054C)
        assert_eq!(classify(0x054C, 0x0CE6, false, true), Some(Pad { kind: "playstation", name: "DualSense" }));
        assert_eq!(classify(0x054C, 0x09CC, false, false), Some(Pad { kind: "playstation", name: "DualShock 4" }));
        assert_eq!(classify(0x054C, 0x0DF2, false, false).map(|p| p.name), Some("DualSense Edge"));
        // another Sony device (a DualShock 3, a headset): not offered as a PlayStation pad
        assert_eq!(classify(0x054C, 0x0268, false, false), None);
        // Xbox (Microsoft 045E): by table, and a newer one by its XInput mark
        assert_eq!(classify(0x045E, 0x0B12, true, false), Some(Pad { kind: "xbox", name: "Xbox Series X|S" }));
        assert_eq!(classify(0x045E, 0x028E, true, false).map(|p| p.name), Some("Xbox 360"));
        assert_eq!(classify(0x045E, 0x0B13, false, true).map(|p| p.kind), Some("xbox"));
        assert_eq!(classify(0x045E, 0x0BFF, true, false), Some(Pad { kind: "xbox", name: "Xbox" }));
        // a Microsoft keyboard or mouse: no
        assert_eq!(classify(0x045E, 0x07A5, false, false), None);
        // other makers: XInput pads and HID gamepads are generic, the rest nothing
        assert_eq!(classify(0x046D, 0xC21D, true, false), Some(Pad { kind: "generic", name: "XInput" }));
        assert_eq!(classify(0x2DC8, 0x6101, false, true), Some(Pad { kind: "generic", name: "HID" }));
        assert_eq!(classify(0x046D, 0xC52B, false, false), None);
        // paths: USB and Bluetooth
        assert_eq!(ids(r"\\?\HID#VID_045E&PID_0B12&IG_00#8&1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"), (0x045E, 0x0B12));
        assert_eq!(ids(r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&0ce6#9&1&0000#x"), (0x054C, 0x0CE6));
        assert_eq!(ids_of_path(r"\\?\HID#ConvertedDevice&Col01#x"), None);
    }

    #[test]
    fn step_offers_sdl3_only_when_it_can() {
        let root = tmp("detect");
        let kit = kit_with_runtime(&root, b"sdl3 dll");
        put(&kit, "Runtimes/SDL3/manifest.json", format!(r#"{{"version":"3.4.22","origin":{{"source":"libsdl-org/SDL release-3.4.22"}},"files":[{{"path":"bin/SDL3.dll","src":"bin/SDL3.dll","sha256":"{}","install":true}}]}}"#, sha(b"sdl3 dll")).as_bytes());
        let ds = vec![Pad { kind: "playstation", name: "DualSense" }];
        // no kit record yet: shown, not installable
        let d = detect_in(&root, &kit, None, ds.clone(), false);
        assert_eq!((d.sdl.why.as_deref(), d.can_install, d.can_remove), (Some("pad"), false, false));
        assert_eq!(d.sha256.as_deref(), Some(sha(b"sdl3 dll").as_str()));
        assert_eq!(d.origin.as_deref(), Some("libsdl-org/SDL release-3.4.22"));
        put(&kit, "Backups/state.json", b"{}");
        assert!(detect_in(&root, &kit, None, ds.clone(), false).can_install);
        // never while the game runs
        assert!(!detect_in(&root, &kit, None, ds.clone(), true).can_install);
        // none connected: the step still works, nothing wanted
        let d = detect_in(&root, &kit, None, vec![], false);
        assert!(d.pads.is_empty() && !d.sdl.wanted);
        // another SDL3.dll: never offered over it
        put(&root, "bin/SDL3.dll", b"someone else");
        let d = detect_in(&root, &kit, None, ds.clone(), false);
        assert!(!d.can_install && !d.can_remove);
        // the kit's own copy on record: removable (restore = the place as it was)
        put(&root, "bin/SDL3.dll", b"sdl3 dll");
        put(&kit, "Backups/state.json", format!(r#"{{"sdl3":{{"path":"bin\\SDL3.dll","sha256":"{}"}}}}"#, sha(b"sdl3 dll")).as_bytes());
        let d = detect_in(&root, &kit, None, ds, false);
        assert!(d.can_remove && !d.can_install && d.sdl.installed);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn runtime_from_manifest() {
        let root = tmp("rt");
        let kit = kit_with_runtime(&root, b"sdl3 dll");
        let r = runtime_of(&kit).unwrap();
        assert_eq!((r.version.as_str(), r.sha256.as_str()), ("3.4.22", sha(b"sdl3 dll").as_str()));
        assert!(r.src.ends_with("Runtimes/SDL3/bin/SDL3.dll") || r.src.ends_with(r"Runtimes\SDL3\bin\SDL3.dll"));
        // a src outside the runtime folder is not followed
        put(&kit, "Runtimes/SDL3/manifest.json", br#"{"files":[{"path":"bin/SDL3.dll","src":"../../x.dll","sha256":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}]}"#);
        assert!(runtime_of(&kit).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn decides_only_into_an_empty_place_with_a_record() {
        let root = tmp("decide");
        let kit = kit_with_runtime(&root, b"sdl3 dll");
        // no kit record yet: wanted, but not installed by itself
        let s = status_in(&root, &kit, Some("playstation"), &[]);
        assert_eq!((s.state.as_str(), s.wanted, s.why.as_deref(), s.available, s.kit_installed), ("absent", true, Some("prompts"), true, false));
        assert!(!should_install(&s));
        put(&kit, "Backups/state.json", b"{\"profile\":\"5-xess-fg\"}");
        assert!(should_install(&status_in(&root, &kit, Some("playstation"), &[])));
        // a pad connected, prompts on auto
        let s = status_in(&root, &kit, Some("auto"), &["DualSense"]);
        assert_eq!((s.why.as_deref(), s.pad.as_deref()), (Some("pad"), Some("DualSense")));
        assert!(should_install(&s));
        // neither: nothing
        let s = status_in(&root, &kit, Some("xbox"), &[]);
        assert!(!s.wanted && !should_install(&s));
        // "Voltar ao LARP oficial": nothing goes in by itself
        put(&kit, "Backups/state.json", b"{\"nativeOptOut\":true}");
        assert!(!should_install(&status_in(&root, &kit, Some("playstation"), &[])));
        put(&kit, "Backups/state.json", b"{}");
        // another SDL3.dll in bin: never over it
        put(&root, "bin/SDL3.dll", b"someone else");
        let s = status_in(&root, &kit, Some("playstation"), &["DualSense"]);
        assert_eq!((s.state.as_str(), s.installed), ("foreign", false));
        assert!(!should_install(&s));
        // the official bytes, not recorded: someone else's copy, already working
        put(&root, "bin/SDL3.dll", b"sdl3 dll");
        let s = status_in(&root, &kit, None, &[]);
        assert_eq!((s.state.as_str(), s.installed), ("same", true));
        // recorded by the kit
        put(&kit, "Backups/state.json", format!(r#"{{"sdl3":{{"path":"bin\\SDL3.dll","sha256":"{}","version":"3.4.22"}}}}"#, sha(b"sdl3 dll")).as_bytes());
        let s = status_in(&root, &kit, None, &[]);
        assert_eq!((s.state.as_str(), s.installed, s.version.as_deref()), ("kit", true, Some("3.4.22")));
        assert!(!should_install(&s));
        // a damaged runtime is not available
        std::fs::remove_file(root.join("bin").join("SDL3.dll")).unwrap();
        put(&kit, "Runtimes/SDL3/bin/SDL3.dll", b"tampered");
        let s = status_in(&root, &kit, Some("playstation"), &[]);
        assert!(!s.available && !should_install(&s));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn real_kit_runtime_when_present() {
        if let Some(d) = larp::default_dir() {
            let l = Larp::new(d);
            if let Some(r) = runtime_of(&l.kit()) {
                assert_eq!(r.sha256.len(), 64);
                assert!(!r.version.is_empty());
            }
            // read only: never writes
            let _ = status(&l);
        }
    }
}
