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
