//! OptiScaler of the kit (profile 9): what the package activates in bin\ and the pre-launch guard.
//!
//! The kit (duke.ps1) installs and activates OptiScaler only for its profile 9: OptiScaler.dll as
//! bin\dxgi.dll and its ini as bin\OptiScaler.ini. larp.exe imports dxgi.dll, so while that file is in
//! bin\ OptiScaler runs in ANY profile. Every other profile removes it by hash; this guard is the
//! last line before the game starts: the kit's own dxgi.dll (by the hash its manifest names) with a
//! profile other than the one that manages it is removed, and so is its ini (same rule). A file of
//! any other hash is never touched.

use std::io::Write;
use std::path::PathBuf;

use serde_json::Value;

use crate::larp::{self, Larp};

/// `<kit>\Mods\optiscaler\manifest.json`.
fn manifest_path(larp: &Larp) -> PathBuf {
    larp.kit().join("Mods").join("optiscaler").join("manifest.json")
}

/// What the package activates: (path inside the LARP folder, sha256), and the profile that manages it.
#[derive(Debug, Clone, PartialEq)]
pub struct Activation {
    pub profile: String,
    pub files: Vec<(PathBuf, String)>,
}

/// Reads `activation.activeFiles` and `managedBy` ("profile:<id>") of the kit's manifest.
pub fn activation_of(text: &str) -> Option<Activation> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let profile = v.get("managedBy").and_then(Value::as_str)?.strip_prefix("profile:")?.trim().to_string();
    if profile.is_empty() {
        return None;
    }
    let files: Vec<(PathBuf, String)> = v
        .get("activation")?
        .get("activeFiles")?
        .as_array()?
        .iter()
        .filter_map(|f| {
            let rel = crate::mods::rel_of(f.get("path")?.as_str()?).ok()?;
            let sha = f.get("sha256")?.as_str()?.to_ascii_lowercase();
            (sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit())).then_some((rel, sha))
        })
        .collect();
    (!files.is_empty()).then_some(Activation { profile, files })
}

pub fn activation(larp: &Larp) -> Option<Activation> {
    activation_of(&std::fs::read_to_string(manifest_path(larp)).ok()?)
}

/// The kit's own files that are in bin\ now (by hash).
pub fn ours_present(larp: &Larp, a: &Activation) -> Vec<PathBuf> {
    a.files
        .iter()
        .filter(|(rel, sha)| {
            let p = larp.root.join(rel);
            p.is_file() && larp::sha256_file(&p).is_ok_and(|h| h.eq_ignore_ascii_case(sha))
        })
        .map(|(rel, _)| rel.clone())
        .collect()
}

/// Before the game starts: the kit's OptiScaler files left active while the profile in use is not
/// the one that manages them are removed (only while they are byte for byte the kit's). Returns
/// what was done, one line each, for the log.
pub fn guard(larp: &Larp, profile: Option<&str>) -> Vec<String> {
    let Some(a) = activation(larp) else { return Vec::new() };
    guard_with(larp, &a, profile)
}

pub fn guard_with(larp: &Larp, a: &Activation, profile: Option<&str>) -> Vec<String> {
    if profile == Some(a.profile.as_str()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for rel in ours_present(larp, a) {
        let p = larp.root.join(&rel);
        let shown = crate::mods::shown(&rel);
        match std::fs::remove_file(&p) {
            Ok(()) => out.push(format!(
                "OptiScaler do kit desativado antes de jogar: {shown} removido (hash do kit; perfil em uso {}, nao {})",
                profile.unwrap_or("nenhum"),
                a.profile
            )),
            Err(e) => out.push(format!("OptiScaler do kit ainda ativo: nao consegui remover {shown} ({e})")),
        }
    }
    if !out.is_empty() {
        log_lines(larp, &out);
    }
    out
}

// ------------------------------------------------------------------ the card passed off as another

/// OptiScaler's ini text with `[Spoofing] Dxgi=false`, or none when it says false or `true`. Its `auto`
/// (or no line) is "true for AMD/Intel" (OptiScaler 0.9.5 ini), which passes an AMD or Intel card off
/// as an NVIDIA RTX 4090 to the game: the build's card rules (AMD fixes, NVIDIA paths) then go by the
/// wrong card. Clancy 1.9.0 writes Dxgi=false when it installs OptiScaler on a card that is not NVIDIA
/// (apps/clancy-launcher system.rs:417-444 reads the disguise). An explicit `true` is the player's
/// choice (the kit's ini says false; OptiScaler's menu saved it) and stays. Only that line changes;
/// a leading BOM, the line endings and every other line stay.
pub fn without_dxgi_spoof(text: &str) -> Option<String> {
    let (bom, text) = match text.strip_prefix('\u{feff}') {
        Some(t) => ("\u{feff}", t),
        None => ("", text),
    };
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = Vec::new();
    let mut in_spoof = false;
    let mut seen_section = false;
    let mut changed = false;
    let mut done = false;
    for line in text.split(nl) {
        let t = line.trim();
        if t.starts_with('[') {
            if in_spoof && !done {
                // the section ends without the line: add it before the next one
                out.push("Dxgi=false".into());
                changed = true;
                done = true;
            }
            in_spoof = t.trim_start_matches('[').trim_end_matches(']').trim().eq_ignore_ascii_case("spoofing");
            seen_section |= in_spoof;
        } else if in_spoof && !done {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case("dxgi") && !t.starts_with([';', '#']) {
                    done = true;
                    let val = v.split([';', '#']).next().unwrap_or("").trim();
                    if val.is_empty() || val.eq_ignore_ascii_case("auto") {
                        out.push("Dxgi=false".into());
                        changed = true;
                        continue;
                    }
                }
            }
        }
        out.push(line.to_string());
    }
    if in_spoof && !done {
        // the last section, no line: at the end (before a final empty line)
        let at = if out.last().is_some_and(|l| l.is_empty()) { out.len() - 1 } else { out.len() };
        out.insert(at, "Dxgi=false".into());
        changed = true;
    }
    if !seen_section {
        let at = if out.last().is_some_and(|l| l.is_empty()) { out.len() - 1 } else { out.len() };
        out.insert(at, "Dxgi=false".into());
        out.insert(at, "[Spoofing]".into());
        changed = true;
    }
    changed.then(|| format!("{bom}{}", out.join(nl)))
}

/// The `[Spoofing] Dxgi` value of OptiScaler's ini, lower case without a comment; none without the line.
fn dxgi_value(text: &str) -> Option<String> {
    let mut in_spoof = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_spoof = t.trim_start_matches('[').trim_end_matches(']').trim().eq_ignore_ascii_case("spoofing");
        } else if in_spoof && !t.starts_with([';', '#']) {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case("dxgi") {
                    return Some(v.split([';', '#']).next().unwrap_or("").trim().to_ascii_lowercase());
                }
            }
        }
    }
    None
}

/// OptiScaler active in bin\ (dxgi.dll and OptiScaler.ini): whether its card disguise is off or the
/// start turns it off ([`no_spoof`]), false when the player set it on (`Dxgi=true`). None without it.
pub fn disguise_handled(larp: &Larp) -> Option<bool> {
    if !larp.bin().join("dxgi.dll").is_file() {
        return None;
    }
    let text = std::fs::read_to_string(larp.bin().join("OptiScaler.ini")).ok()?;
    Some(dxgi_value(&text).as_deref() != Some("true"))
}

/// The ini as it was before the launcher first changed it, beside it in bin\.
pub const INI_BACKUP: &str = "OptiScaler.ini.shieldsix-bak";

/// Before the game starts on a card that is not NVIDIA, with OptiScaler active (bin\dxgi.dll and
/// bin\OptiScaler.ini there): its card disguise left on `auto` turned off in the ini (`Dxgi=false`).
/// The first time, the ini as it was is kept beside it ([`INI_BACKUP`]); the write is atomic. On
/// NVIDIA (or with an NVIDIA card in the PC too), without OptiScaler, or with the disguise set on by
/// the player, nothing is written. The line for the log when it wrote.
pub fn no_spoof(larp: &Larp, nvidia: bool) -> Option<String> {
    if nvidia || !larp.bin().join("dxgi.dll").is_file() {
        return None;
    }
    let ini = larp.bin().join("OptiScaler.ini");
    let text = std::fs::read_to_string(&ini).ok()?;
    let new = without_dxgi_spoof(&text)?;
    let bak = larp.bin().join(INI_BACKUP);
    let saved = if bak.exists() { Ok(()) } else { crate::prefs::write_atomic(&bak, text.as_bytes()) };
    let line = match saved.and_then(|()| crate::prefs::write_atomic(&ini, new.as_bytes())) {
        Ok(()) => "OptiScaler: o disfarce da placa foi desligado para o jogo ver a placa de verdade.".to_string(),
        Err(e) => format!("OptiScaler: não deu para desligar o disfarce da placa ({e})."),
    };
    log_lines(larp, std::slice::from_ref(&line));
    Some(line)
}

/// Appended to `<kit>\Diagnostics\launcher-guard.log` with the time.
fn log_lines(larp: &Larp, lines: &[String]) {
    let dir = larp.diagnostics();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("launcher-guard.log")) else { return };
    let when = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    for l in lines {
        let _ = writeln!(f, "{when} {l}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_disguise_turned_off_only_where_on() {
        // the kit's own ini already says false: untouched
        let kit = "[Upscalers]\r\nDx12Upscaler=xess\r\n\r\n[Spoofing]\r\n; Enables Nvidia GPU spoofing for DXGI\r\nDxgi=false\r\nDxgiFactoryWrapping=auto\r\n";
        assert_eq!(without_dxgi_spoof(kit), None);
        // auto (OptiScaler's own default) or empty: false, every other line and CRLF kept
        for v in ["auto", " Auto ", "auto ; menu", ""] {
            let t = kit.replace("Dxgi=false", &format!("Dxgi = {v}"));
            assert_eq!(without_dxgi_spoof(&t).as_deref(), Some(kit), "{v}");
        }
        // true set on by the player: kept
        for v in ["true", " True ", "true ; menu"] {
            assert_eq!(without_dxgi_spoof(&kit.replace("Dxgi=false", &format!("Dxgi={v}"))), None, "{v}");
        }
        // a BOM before the first section: the section is still seen, the BOM kept, nothing appended
        let t = "\u{feff}[Spoofing]\r\nDxgi=auto\r\n[Log]\r\nLogLevel=2\r\n";
        assert_eq!(without_dxgi_spoof(t).as_deref(), Some("\u{feff}[Spoofing]\r\nDxgi=false\r\n[Log]\r\nLogLevel=2\r\n"));
        assert_eq!(without_dxgi_spoof("\u{feff}[Spoofing]\r\nDxgi=false\r\n"), None);
        assert_eq!(dxgi_value("\u{feff}[Spoofing]\r\n;Dxgi=auto\r\nDxgi = True ; x\r\n").as_deref(), Some("true"));
        assert_eq!(dxgi_value("[Log]\r\nDxgi=true\r\n"), None);
        // a commented line is not the setting; no line in the section: added at its end
        let t = "[Spoofing]\n;Dxgi=true\nSpoofedGPUName=auto\n[Log]\nLogLevel=2\n";
        assert_eq!(without_dxgi_spoof(t).as_deref(), Some("[Spoofing]\n;Dxgi=true\nSpoofedGPUName=auto\nDxgi=false\n[Log]\nLogLevel=2\n"));
        let t = "[Log]\nLogLevel=2\n[Spoofing]\nSpoofedGPUName=auto\n";
        assert_eq!(without_dxgi_spoof(t).as_deref(), Some("[Log]\nLogLevel=2\n[Spoofing]\nSpoofedGPUName=auto\nDxgi=false\n"));
        // no section: the section and the line at the end
        assert_eq!(without_dxgi_spoof("[Log]\nLogLevel=2\n").as_deref(), Some("[Log]\nLogLevel=2\n[Spoofing]\nDxgi=false\n"));
        // a key named like it in another section is not touched
        assert_eq!(without_dxgi_spoof("[Other]\nDxgi=true\n[Spoofing]\nDxgi=false\n"), None);
    }

    #[test]
    fn disguise_off_only_off_nvidia_with_optiscaler_there() {
        let root = std::env::temp_dir().join(format!("ss-opti-spoof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let l = Larp::new(&root);
        let ini = root.join("bin").join("OptiScaler.ini");
        std::fs::write(&ini, "[Spoofing]\r\nDxgi=auto\r\n").unwrap();
        // no dxgi.dll: OptiScaler is not active, nothing read
        assert_eq!(no_spoof(&l, false), None);
        std::fs::write(root.join("bin").join("dxgi.dll"), b"x").unwrap();
        // NVIDIA: never touched
        assert_eq!(no_spoof(&l, true), None);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[Spoofing]\r\nDxgi=auto\r\n");
        assert_eq!(disguise_handled(&l), Some(true));
        // AMD or Intel: off, once, with the ini as it was kept beside it
        assert!(no_spoof(&l, false).is_some());
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[Spoofing]\r\nDxgi=false\r\n");
        assert_eq!(std::fs::read_to_string(root.join("bin").join(INI_BACKUP)).unwrap(), "[Spoofing]\r\nDxgi=auto\r\n");
        assert_eq!(no_spoof(&l, false), None);
        // set on by the player: never written, and the backup of the first time is not replaced
        std::fs::write(&ini, "[Spoofing]\r\nDxgi=true\r\n").unwrap();
        assert_eq!(no_spoof(&l, false), None);
        assert_eq!(disguise_handled(&l), Some(false));
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[Spoofing]\r\nDxgi=true\r\n");
        assert_eq!(std::fs::read_to_string(root.join("bin").join(INI_BACKUP)).unwrap(), "[Spoofing]\r\nDxgi=auto\r\n");
        std::fs::remove_file(root.join("bin").join("dxgi.dll")).unwrap();
        assert_eq!(disguise_handled(&l), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn sha(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        larp::hex(&Sha256::digest(b))
    }

    fn manifest(dll: &str, ini: &str) -> String {
        format!(
            r#"{{"id":"optiscaler","managedBy":"profile:9-optiscaler-dlss-xefg","activation":{{"activeFiles":[{{"path":"bin/dxgi.dll","sha256":"{dll}"}},{{"path":"bin/OptiScaler.ini","sha256":"{ini}"}}]}},"files":[]}}"#
        )
    }

    #[test]
    fn manifest_activation_is_read() {
        let a = activation_of(&manifest(&"A".repeat(64), &"b".repeat(64))).unwrap();
        assert_eq!(a.profile, "9-optiscaler-dlss-xefg");
        assert_eq!(a.files.len(), 2);
        assert_eq!(a.files[0].1, "a".repeat(64));
        assert!(activation_of(r#"{"activation":{"activeFiles":[]}}"#).is_none());
        // a path outside the folder is dropped
        let bad = manifest(&"a".repeat(64), &"b".repeat(64)).replace("bin/OptiScaler.ini", "../x.ini");
        assert_eq!(activation_of(&bad).unwrap().files.len(), 1);
    }

    #[test]
    fn guard_removes_only_the_kits_files_outside_profile_9() {
        let root = std::env::temp_dir().join(format!("shieldsix-opti-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("DUKE-LARP-XESS").join("Diagnostics")).unwrap();
        let l = Larp::new(&root);
        let a = activation_of(&manifest(&sha(b"opti-dll"), &sha(b"opti-ini"))).unwrap();
        std::fs::write(root.join("bin").join("dxgi.dll"), b"opti-dll").unwrap();
        std::fs::write(root.join("bin").join("OptiScaler.ini"), b"opti-ini").unwrap();
        // profile 9 in use: nothing happens
        assert!(guard_with(&l, &a, Some("9-optiscaler-dlss-xefg")).is_empty());
        assert!(root.join("bin").join("dxgi.dll").is_file());
        // another profile: both go
        let done = guard_with(&l, &a, Some("7-intel-nativo"));
        assert_eq!(done.len(), 2);
        assert!(!root.join("bin").join("dxgi.dll").exists());
        assert!(!root.join("bin").join("OptiScaler.ini").exists());
        assert!(root.join("DUKE-LARP-XESS").join("Diagnostics").join("launcher-guard.log").is_file());
        // a dxgi.dll of another hash (the user's, ReShade...) is never touched
        std::fs::write(root.join("bin").join("dxgi.dll"), b"someone else").unwrap();
        std::fs::write(root.join("bin").join("OptiScaler.ini"), b"edited by hand").unwrap();
        assert!(guard_with(&l, &a, None).is_empty());
        assert_eq!(std::fs::read(root.join("bin").join("dxgi.dll")).unwrap(), b"someone else");
        assert!(root.join("bin").join("OptiScaler.ini").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn real_manifest_names_profile_9_when_present() {
        if let Some(d) = larp::default_dir() {
            let l = Larp::new(d);
            if let Some(a) = activation(&l) {
                assert!(a.profile.starts_with("9-"));
                assert!(a.files.iter().any(|(p, _)| crate::mods::shown(p).eq_ignore_ascii_case("bin/dxgi.dll")));
            }
        }
    }
}
