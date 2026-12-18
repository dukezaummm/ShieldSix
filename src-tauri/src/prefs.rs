//! Launcher preferences in %LOCALAPPDATA%\ShieldSix\prefs.json, and the data folder itself.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

fn pt() -> String {
    "pt".into()
}

fn auto() -> String {
    "auto".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Prefs {
    #[serde(default = "pt")]
    pub lang: String,
    #[serde(default)]
    pub close_on_play: bool,
    #[serde(default = "yes")]
    pub live_monitor: bool,
    #[serde(default)]
    pub larp_dir: Option<String>,
    // `auto_download` ("Baixar estáveis sozinho") is gone with the LarpCity downloads: an older
    // prefs.json that still has it reads the same (the field is ignored) and loses it at the next save.
    /// Check the mods catalog and the launcher's own updates (every 6 h and at start).
    #[serde(default = "yes")]
    pub check_updates: bool,
    /// The vault ("Cofre") folder; none = beside the launcher, or %LOCALAPPDATA%\ShieldSix\cofre.
    #[serde(default)]
    pub vault_dir: Option<String>,
    /// The first-run wizard was finished or skipped ("Configurar depois").
    #[serde(default)]
    pub onboarded: bool,
    /// The mods catalog (catalog.json on GitHub); none = the launcher's default.
    #[serde(default)]
    pub mods_catalog_url: Option<String>,
    /// Back up the game's saves before each Jogar (saves.rs).
    #[serde(default = "yes")]
    pub save_backup: bool,
    /// The LarpCity folder an older launcher (0.4.2 and before) used, kept by the migration to the
    /// ShieldSix root (dist::migrate_prefs): offered for saves and cache, only read, never written.
    #[serde(default)]
    pub legacy_larp_dir: Option<String>,
    /// Send a crash report to the team on its own after a crash (report.rs). On by default; the
    /// first-run steps and About say so, About turns it off.
    #[serde(default = "yes")]
    pub crash_reports: bool,
    /// The "Ray tracing" choice (rt.rs): auto (follows the upscaler's mode), on or off. Owned by
    /// `rt_set_mode`: the settings screen's copy never writes it back.
    #[serde(default = "auto")]
    pub rt_mode: String,
    /// Capture programs not to warn about on Jogar again (capture.rs ids: obs, rtss, tiktok, medal).
    /// Owned by `capture_quiet`: the settings screen's copy never writes it back.
    #[serde(default)]
    pub capture_quiet: Vec<String>,
    /// Graphics drivers (AMD/Intel, by version) whose age warning was dismissed (pcsetup.rs). Owned
    /// by `driver_quiet`: the settings screen's copy never writes it back.
    #[serde(default)]
    pub driver_quiet: Vec<String>,
    /// Raise the game's process to above normal once it runs (game.rs watch). Off by default: the
    /// game starts at the class Windows gives it, as before (SHADDER v10 offers the same switch,
    /// shadder-launcher/Program.cs:2993, on by default there).
    #[serde(default)]
    pub game_priority: bool,
    /// Set aside the NVIDIA driver's shader cache files the game wrote once past this PC's cap, with
    /// the game closed (drivercache.rs). On by default (Kelvaroq 0.3.1 ships its cap on, for its own
    /// engine's files only, as here); off: the folder untouched.
    #[serde(default = "yes")]
    pub dxcache_tidy: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { lang: pt(), close_on_play: false, live_monitor: true, larp_dir: None, check_updates: true, vault_dir: None, onboarded: false, mods_catalog_url: None, save_backup: true, legacy_larp_dir: None, crash_reports: true, rt_mode: auto(), capture_quiet: Vec::new(), driver_quiet: Vec::new(), game_priority: false, dxcache_tidy: true }
    }
}

impl Prefs {
    /// Values outside the contract's sets fall back to the defaults.
    pub fn normalized(mut self) -> Self {
        if self.lang != "pt" && self.lang != "en" {
            self.lang = pt();
        }
        if self.larp_dir.as_deref().is_some_and(|d| d.trim().is_empty()) {
            self.larp_dir = None;
        }
        if self.vault_dir.as_deref().is_some_and(|d| d.trim().is_empty()) {
            self.vault_dir = None;
        }
        if self.mods_catalog_url.as_deref().is_some_and(|d| d.trim().is_empty()) {
            self.mods_catalog_url = None;
        }
        if self.legacy_larp_dir.as_deref().is_some_and(|d| d.trim().is_empty()) {
            self.legacy_larp_dir = None;
        }
        self.rt_mode = crate::rt::normal_mode(&self.rt_mode).to_string();
        self
    }
}

/// %LOCALAPPDATA%\ShieldSix (made if missing).
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("ShieldSix");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn prefs_path() -> PathBuf {
    data_dir().join("prefs.json")
}

pub fn load() -> Prefs {
    load_from(&prefs_path())
}

pub fn load_from(path: &Path) -> Prefs {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Prefs>(&t).ok())
        .unwrap_or_default()
        .normalized()
}

pub fn save(p: &Prefs) -> Result<(), String> {
    let text = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    write_atomic(&prefs_path(), text.as_bytes())
}

static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serializes the read-modify-write of prefs.json (set_prefs, set_larp_dir, vault restore).
pub fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the settings screen sends, merged over what is on disk: larp_dir, legacy_larp_dir and
/// onboarded always come from disk. set_larp_dir, the vault restore and the migration own the
/// folders; only `finish_onboarding` sets onboarded (the migration clears it to reopen the first-run
/// steps, and a screen holding a copy read before that would otherwise write true back).
pub fn merge_screen(screen: Prefs, disk: &Prefs) -> Prefs {
    Prefs { larp_dir: disk.larp_dir.clone(), legacy_larp_dir: disk.legacy_larp_dir.clone(), onboarded: disk.onboarded, rt_mode: disk.rt_mode.clone(), capture_quiet: disk.capture_quiet.clone(), driver_quiet: disk.driver_quiet.clone(), ..screen }.normalized()
}

/// The first-run steps were finished or skipped: the only way `onboarded` becomes true.
pub fn finished_onboarding(disk: Prefs) -> Prefs {
    Prefs { onboarded: true, ..disk }.normalized()
}

/// Writes next to the target, then renames over it (MoveFileEx replace). The temp name is unique per
/// call (pid + counter), so two threads writing the same file never share one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = path.parent().ok_or("caminho sem pasta")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("nao consegui criar {}: {e}", dir.display()))?;
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!("{name}.tmp-{}-{n}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("nao consegui gravar {}: {e}", tmp.display()))?;
    // a rename racing another replace of the same target can get a transient sharing error
    let mut last = None;
    for i in 0..8 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(15 * (i + 1)));
    }
    let _ = std::fs::remove_file(&tmp);
    Err(format!("nao consegui gravar {}: {}", path.display(), last.map(|e| e.to_string()).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_missing_fields() {
        let p: Prefs = serde_json::from_str(r#"{"lang":"en"}"#).unwrap();
        assert_eq!(p, Prefs { lang: "en".into(), ..Prefs::default() });
        assert!(p.check_updates && p.live_monitor && !p.close_on_play);
        assert!(p.crash_reports, "crash reports on by default");
        let off: Prefs = serde_json::from_str(r#"{"crash_reports":false}"#).unwrap();
        assert!(!off.crash_reports);
    }

    #[test]
    fn an_older_prefs_file_with_auto_download_still_reads() {
        let p: Prefs = serde_json::from_str(r#"{"lang":"pt","auto_download":true,"check_updates":false,"onboarded":true}"#).unwrap();
        assert_eq!(p, Prefs { check_updates: false, onboarded: true, ..Prefs::default() });
        let back = serde_json::to_string(&p).unwrap();
        assert!(!back.contains("auto_download"), "{back}");
    }

    #[test]
    fn bad_values_normalized() {
        let p = Prefs { lang: "xx".into(), larp_dir: Some("  ".into()), ..Prefs::default() }.normalized();
        assert_eq!(p.lang, "pt");
        assert_eq!(p.larp_dir, None);
    }

    #[test]
    fn atomic_write_round_trip() {
        let dir = std::env::temp_dir().join(format!("shieldsix-prefs-test-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let p = Prefs { close_on_play: true, ..Prefs::default() };
        write_atomic(&path, serde_json::to_string(&p).unwrap().as_bytes()).unwrap();
        write_atomic(&path, serde_json::to_string(&p).unwrap().as_bytes()).unwrap();
        assert_eq!(load_from(&path), p);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn screen_merge_keeps_disk_larp_dir() {
        let disk = Prefs { larp_dir: Some("D:\\B".into()), ..Prefs::default() };
        // stale screen copy (A) and a screen that never saw a folder (None): both keep B
        let a = merge_screen(Prefs { larp_dir: Some("D:\\A".into()), close_on_play: true, ..Prefs::default() }, &disk);
        assert_eq!(a.larp_dir.as_deref(), Some("D:\\B"));
        assert!(a.close_on_play);
        let n = merge_screen(Prefs { lang: "en".into(), ..Prefs::default() }, &disk);
        assert_eq!(n.larp_dir.as_deref(), Some("D:\\B"));
        assert_eq!(n.lang, "en");
        // a folder that is gone is not validated here: the save of other fields goes through
        let gone = Prefs { larp_dir: Some("Z:\\nao-existe-shieldsix".into()), ..Prefs::default() };
        assert!(merge_screen(Prefs { check_updates: false, ..Prefs::default() }, &gone).larp_dir.is_some());
    }

    #[test]
    fn screen_merge_never_marks_the_first_run_done() {
        // the migration reopened the steps (disk false); a stale screen copy says true: stays false
        let disk = Prefs { onboarded: false, legacy_larp_dir: Some(r"D:\Larp".into()), larp_dir: Some(r"C:\S\game".into()), ..Prefs::default() };
        let m = merge_screen(Prefs { onboarded: true, legacy_larp_dir: None, close_on_play: true, ..Prefs::default() }, &disk);
        assert!(!m.onboarded, "only finish_onboarding sets it");
        assert_eq!(m.legacy_larp_dir.as_deref(), Some(r"D:\Larp"));
        assert!(m.close_on_play);
        // and a screen never clears it either
        let done = Prefs { onboarded: true, ..Prefs::default() };
        assert!(merge_screen(Prefs::default(), &done).onboarded);
        // finishing keeps every other field of the disk
        let f = finished_onboarding(disk.clone());
        assert!(f.onboarded);
        assert_eq!(Prefs { onboarded: false, ..f }, disk);
    }

    /// The capture and driver "nao avisar de novo" lists belong to their own commands: a screen copy
    /// never clears them, and an older prefs.json without them reads as empty lists.
    #[test]
    fn quiet_lists_kept_from_disk() {
        let disk = Prefs { capture_quiet: vec!["obs".into()], driver_quiet: vec!["31.0.24033.1003".into()], ..Prefs::default() };
        let m = merge_screen(Prefs { close_on_play: true, ..Prefs::default() }, &disk);
        assert_eq!((m.capture_quiet, m.driver_quiet), (disk.capture_quiet.clone(), disk.driver_quiet.clone()));
        let old: Prefs = serde_json::from_str(r#"{"lang":"en","close_on_play":true}"#).unwrap();
        assert!(old.capture_quiet.is_empty() && old.driver_quiet.is_empty() && old.close_on_play);
    }

    #[test]
    fn atomic_write_parallel_same_file() {
        let dir = std::env::temp_dir().join(format!("shieldsix-prefs-par-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        let p = Prefs { close_on_play: i % 2 == 0, ..Prefs::default() };
                        write_atomic(&path, serde_json::to_string(&p).unwrap().as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        assert!(serde_json::from_str::<Prefs>(&std::fs::read_to_string(&path).unwrap()).is_ok());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp files left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
