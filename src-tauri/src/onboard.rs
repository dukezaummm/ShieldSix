//! First run: find the LARP folder and the game's folder on this PC (local disks only, no network),
//! and name the game's folder the way LARP itself does.
//!
//! LARP keeps the game's folder in `<larp>\game-dir.txt`: one line, the folder holding
//! `game_scarlett_master.exe` (bin\configure.ps1 writes it with `Set-Content -Encoding utf8`, so UTF-8
//! with a BOM and CRLF; bin\launch.ps1 reads the first line, trimmed). The title's folder may also carry
//! `MicrosoftGame.config`, which larp.exe reads when present (apps/larp/src/run.rs).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::larp::{self, Larp};

/// The file LARP reads the game's folder from, in the LARP folder.
pub const GAME_DIR_FILE: &str = "game-dir.txt";
/// The game's program LARP starts (bin\launch.ps1, bin\configure.ps1).
pub const TITLE_EXE: &str = "game_scarlett_master.exe";
/// Read by larp.exe from the title's folder when present (optional).
pub const TITLE_CONFIG: &str = "MicrosoftGame.config";

/// Search budget: the wizard shows a spinner meanwhile.
pub const BUDGET: Duration = Duration::from_millis(3000);

// ------------------------------------------------------------------ bounded folder walk

/// Folder names never walked into (system, caches, package stores).
const SKIP: &[&str] = &[
    "windows",
    "programdata",
    "recovery",
    "perflogs",
    "system volume information",
    "documents and settings",
    "appdata",
    "application data",
    "node_modules",
    "windowsapps",
    "winsxs",
    "msocache",
    "config.msi",
    "intel",
    "amd",
    "nvidia",
    "drivers",
    "target",
];

fn skipped(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with('$') || n.starts_with('.') || SKIP.contains(&n.as_str())
}

/// Breadth-first walk of `root` down to `depth` levels below it, stopping at `deadline`. Folders for
/// which `hit` is true are passed to `found` and not walked into. Links and junctions are not followed.
/// Returns false when the deadline cut the walk short.
fn walk(root: &Path, depth: usize, deadline: Instant, extra_skip: &[&str], hit: &dyn Fn(&Path) -> bool, found: &mut dyn FnMut(PathBuf)) -> bool {
    if !root.is_dir() {
        return true;
    }
    let mut q: VecDeque<(PathBuf, usize)> = VecDeque::from([(root.to_path_buf(), 0)]);
    while let Some((dir, d)) = q.pop_front() {
        if Instant::now() >= deadline {
            return false;
        }
        if hit(&dir) {
            found(dir);
            continue;
        }
        if d >= depth {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if skipped(&name) || extra_skip.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                continue;
            }
            q.push_back((e.path(), d + 1));
        }
    }
    true
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// Only local disks are walked: a mapped network drive (or a CD, or a letter with nothing behind
/// it) can block a single read for many seconds.
pub fn drive_kind_walked(kind: u32) -> bool {
    kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
}

/// Local drive roots (C: to Z:, fixed and removable only), fixed order. The type is asked first
/// (no disk access), so a dead network letter is never touched.
fn drive_roots() -> Vec<PathBuf> {
    ('C'..='Z')
        .filter(|c| {
            let w: Vec<u16> = format!("{c}:\\").encode_utf16().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated root path that lives for the call.
            drive_kind_walked(unsafe { GetDriveTypeW(w.as_ptr()) })
        })
        .map(|c| PathBuf::from(format!("{c}:\\")))
        .filter(|p| p.is_dir())
        .collect()
}

/// A known folder's real path (Desktop, Documents, Downloads): OneDrive folder backup and a GPO
/// redirect move them, and on a non-English Windows the OneDrive copies have localized names
/// ("Area de Trabalho", "Escritorio").
fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY: a known-folder id; the returned string is freed below.
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: a valid NUL-terminated wide string from the call above.
    let s = unsafe { p.to_string() }.ok();
    // SAFETY: memory the shell allocated for us.
    unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _)) };
    s.filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Desktop, Downloads and Documents of this user (OneDrive copies too), when they exist.
fn user_roots() -> Vec<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads};
    let mut v: Vec<PathBuf> = [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Documents].iter().filter_map(known_folder).collect();
    // the literal names stay as a fallback
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        v.extend([home.join("Desktop"), home.join("OneDrive").join("Desktop"), home.join("Downloads"), home.join("Documents"), home.join("OneDrive").join("Documents")]);
    }
    if let Some(od) = std::env::var_os("OneDrive").map(PathBuf::from) {
        v.push(od.join("Desktop"));
        v.push(od.join("Documents"));
    }
    v.retain(|p| p.is_dir());
    dedup(v)
}

fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase()
}

fn dedup(v: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|p| seen.insert(key(p))).collect()
}

/// Where to look, in order. Each step is a root and how deep to walk below it.
#[derive(Clone, Debug)]
pub struct Step {
    pub root: PathBuf,
    pub depth: usize,
}

fn step(root: impl Into<PathBuf>, depth: usize) -> Step {
    Step { root: root.into(), depth }
}

/// Runs the steps in order on a worker thread; stops at the first step that found something when
/// `first_only`, at `cap` results, or at the budget. Returns (found, timed out).
#[cfg(test)]
pub fn search(steps: Vec<Step>, hit: fn(&Path) -> bool, first_only: bool, cap: usize, budget: Duration) -> (Vec<PathBuf>, bool) {
    search_lazy(move || steps, hit, first_only, cap, budget)
}

/// As [`search`], with the steps made on the worker thread (the drive and known-folder probes
/// count against the budget too).
pub fn search_lazy(make: impl FnOnce() -> Vec<Step> + Send + 'static, hit: fn(&Path) -> bool, first_only: bool, cap: usize, budget: Duration) -> (Vec<PathBuf>, bool) {
    let out: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel::<bool>();
    let shared = out.clone();
    let deadline = Instant::now() + budget;
    std::thread::spawn(move || {
        let mut complete = true;
        for s in make() {
            // a drive root walk skips Users: the user's folders are their own steps
            let extra: &[&str] = if s.root.parent().is_none() { &["users"] } else { &[] };
            let mut push = |p: PathBuf| {
                if let Ok(mut g) = shared.lock() {
                    if g.len() < cap && !g.iter().any(|x| key(x) == key(&p)) {
                        g.push(p);
                    }
                }
            };
            if !walk(&s.root, s.depth, deadline, extra, &hit, &mut push) {
                complete = false;
                break;
            }
            let n = shared.lock().map(|g| g.len()).unwrap_or(0);
            if n >= cap || (first_only && n > 0) {
                break;
            }
        }
        let _ = tx.send(complete);
    });
    // a slow disk (a sleeping drive, a network share) may block one read past the deadline: do not wait on it
    let complete = rx.recv_timeout(budget + Duration::from_millis(400)).unwrap_or(false);
    let v = out.lock().map(|g| g.clone()).unwrap_or_default();
    (v, !complete)
}

// ------------------------------------------------------------------ LARP

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LarpFound {
    pub dir: String,
    /// "v1.3.0" (the native build's forBuild when one is in place, else BUILD.txt).
    pub version: Option<String>,
    pub kit_found: bool,
    /// It is the folder already in the preferences.
    pub configured: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct LarpDetect {
    pub found: Option<LarpFound>,
    /// Other LARP folders seen, in search order.
    pub others: Vec<String>,
    pub elapsed_ms: u64,
    pub timed_out: bool,
}

/// The search order for the LARP folder.
pub fn larp_steps(pref: Option<&str>, exe_dir: Option<&Path>, users: Vec<PathBuf>, drives: Vec<PathBuf>) -> Vec<Step> {
    let mut v = Vec::new();
    if let Some(p) = pref.map(str::trim).filter(|p| !p.is_empty()) {
        v.push(step(p, 0));
    }
    // the launcher's folder and up to three above it, each with its direct subfolders
    if let Some(d) = exe_dir {
        for a in d.ancestors().take(4) {
            v.push(step(a, 1));
        }
    }
    v.extend(users.into_iter().map(|r| step(r, 4)));
    v.extend(drives.into_iter().map(|r| step(r, 3)));
    v
}

fn larp_hit(p: &Path) -> bool {
    larp::is_larp_dir(p)
}

pub fn found_of(dir: &Path, pref: Option<&str>) -> LarpFound {
    let l = Larp::new(dir);
    let (version, _) = larp::installed(&l);
    let configured = pref.is_some_and(|p| key(Path::new(p.trim())) == key(dir));
    LarpFound { dir: dir.to_string_lossy().into_owned(), version, kit_found: l.kit_found(), configured }
}

pub fn detect_larp(pref: Option<&str>) -> LarpDetect {
    let t0 = Instant::now();
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let p = pref.map(str::to_string);
    let (found, timed_out) = search_lazy(move || larp_steps(p.as_deref(), exe_dir.as_deref(), user_roots(), drive_roots()), larp_hit, true, 6, BUDGET);
    let mut it = found.into_iter();
    let first = it.next().map(|d| found_of(&d, pref));
    LarpDetect { found: first, others: it.map(|p| p.to_string_lossy().into_owned()).collect(), elapsed_ms: t0.elapsed().as_millis() as u64, timed_out }
}

/// The folders to try around one the user picked, in order: itself (its folder, for a file), up to
/// `up` folders above it (nearest first), then its direct subfolders (by name; skipped ones left out).
pub fn around(picked: &Path, up: usize) -> Vec<PathBuf> {
    let p = if picked.is_file() { picked.parent().unwrap_or(picked) } else { picked };
    let mut v: Vec<PathBuf> = p.ancestors().take(up + 1).map(Path::to_path_buf).collect();
    let mut kids: Vec<PathBuf> = std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !skipped(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    kids.sort_by_key(|k| key(k));
    v.extend(kids);
    v
}

/// The game's install for a folder the user picked: the install itself, a folder up to two levels
/// inside it (bin, data\7952987A, logs...) or bin\larp.exe itself, or the folder right above it. The
/// install is the folder with bin\larp.exe and bin\launch.ps1. None: no install there.
pub fn resolve_larp_pick(raw: &str) -> Option<PathBuf> {
    let s = raw.trim().trim_matches('"');
    if s.is_empty() {
        return None;
    }
    around(Path::new(s), 2).into_iter().find(|c| larp::is_larp_dir(c))
}

// ------------------------------------------------------------------ game folder

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GameCheck {
    pub dir: String,
    /// game_scarlett_master.exe is there (required).
    pub exe: bool,
    /// MicrosoftGame.config is there (optional).
    pub config: bool,
    pub valid: bool,
}

pub fn check(dir: &Path) -> GameCheck {
    let exe = dir.join(TITLE_EXE).is_file();
    let config = dir.join(TITLE_CONFIG).is_file();
    GameCheck { dir: dir.to_string_lossy().into_owned(), exe, config, valid: exe }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GameDirStatus {
    pub larp_dir: Option<String>,
    /// `<larp>\game-dir.txt`.
    pub file: Option<String>,
    pub file_exists: bool,
    /// The folder named in the file (first line, trimmed).
    pub saved: Option<String>,
    pub saved_check: Option<GameCheck>,
}

/// First line of game-dir.txt, as launch.ps1 reads it (BOM, spaces and quotes taken off).
pub fn read_game_dir(larp_root: &Path) -> Option<String> {
    let t = std::fs::read_to_string(larp_root.join(GAME_DIR_FILE)).ok()?;
    let l = t.trim_start_matches('\u{feff}').lines().next()?.trim().trim_matches('"').trim().to_string();
    (!l.is_empty()).then_some(l)
}

/// Why LARP's launch.ps1 (Windows PowerShell 5.1) cannot use this path: it calls Test-Path and
/// Get-Content without -LiteralPath, so `[` and `]` are read as wildcards and the folder is "not found".
pub fn bracket_problem(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    (s.contains('[') || s.contains(']'))
        .then(|| format!("O larp.exe nao consegue abrir pastas com [ ou ] no caminho ({s}). Renomeie a pasta (sem colchetes) e escolha de novo."))
}

/// Whether launch.ps1 reads game-dir.txt the same way: `Get-Content` in PS 5.1 takes a file
/// without a BOM as the ANSI code page (a non-ASCII path comes out wrong), and it does not take
/// quotes off the line.
pub fn launch_reads_it(bytes: &[u8]) -> bool {
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { bytes };
    let first = body.split(|&b| b == b'\n').next().unwrap_or_default();
    let line = String::from_utf8_lossy(first);
    let line = line.trim();
    if line.starts_with('"') || line.ends_with('"') {
        return false;
    }
    bom || first.is_ascii()
}

pub fn status(larp: Option<&Larp>) -> GameDirStatus {
    let Some(l) = larp else {
        return GameDirStatus { larp_dir: None, file: None, file_exists: false, saved: None, saved_check: None };
    };
    let file = l.root.join(GAME_DIR_FILE);
    let saved = read_game_dir(&l.root);
    // a folder that has the game but that launch.ps1 would not find counts as not valid: the wizard
    // then offers it again and saving rewrites the file the way launch.ps1 reads it
    let readable = std::fs::read(&file).map(|b| launch_reads_it(&b)).unwrap_or(true);
    GameDirStatus {
        larp_dir: Some(l.root.to_string_lossy().into_owned()),
        file: Some(file.to_string_lossy().into_owned()),
        file_exists: file.is_file(),
        saved_check: saved.as_deref().map(|s| {
            let mut c = check(Path::new(s));
            c.valid = c.valid && readable && bracket_problem(Path::new(s)).is_none() && bracket_problem(&l.root).is_none();
            c
        }),
        saved,
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct GameDetect {
    pub status: GameDirStatus,
    /// Folders with the game's program, best first (the saved one first when valid).
    pub candidates: Vec<GameCheck>,
    pub elapsed_ms: u64,
    pub timed_out: bool,
}

fn game_hit(p: &Path) -> bool {
    p.join(TITLE_EXE).is_file()
}

/// The search order for the game's folder (after the saved one).
pub fn game_steps(users: Vec<PathBuf>, drives: &[PathBuf]) -> Vec<Step> {
    let mut v = Vec::new();
    for d in drives {
        for n in ["XboxGames", "Games", "Jogos"] {
            v.push(step(d.join(n), 3));
        }
    }
    v.extend(users.into_iter().map(|r| step(r, 4)));
    v.extend(drives.iter().map(|r| step(r.clone(), 3)));
    v
}

pub fn detect_game(larp: Option<&Larp>) -> GameDetect {
    let t0 = Instant::now();
    let st = status(larp);
    if let Some(c) = st.saved_check.clone().filter(|c| c.valid) {
        return GameDetect { status: st, candidates: vec![c], elapsed_ms: t0.elapsed().as_millis() as u64, timed_out: false };
    }
    let (found, timed_out) = search_lazy(|| game_steps(user_roots(), &drive_roots()), game_hit, false, 6, BUDGET);
    let candidates = found.iter().map(|p| check(p)).collect();
    GameDetect { status: st, candidates, elapsed_ms: t0.elapsed().as_millis() as u64, timed_out }
}

/// A folder typed or picked by the user: absolute, no control characters, existing, with the game's program.
/// Returns it as LARP stores it (no quotes, no trailing backslash except on a drive root).
pub fn validate_game_dir(raw: &str) -> Result<PathBuf, String> {
    let s = raw.trim().trim_matches('"').trim();
    if s.is_empty() {
        return Err("Escolha a pasta do jogo.".into());
    }
    if s.chars().any(|c| c.is_control()) {
        return Err("Caminho invalido.".into());
    }
    let s = if s.len() > 3 { s.trim_end_matches(['\\', '/']) } else { s };
    let p = PathBuf::from(s);
    if !p.is_absolute() {
        return Err("Escolha a pasta pelo botao (caminho completo).".into());
    }
    if !p.is_dir() {
        return Err("Essa pasta nao existe.".into());
    }
    if !game_hit(&p) {
        return Err(format!("Essa pasta nao tem o {TITLE_EXE}."));
    }
    if let Some(why) = bracket_problem(&p) {
        return Err(why);
    }
    Ok(p)
}

#[derive(Serialize, Clone, Debug)]
pub struct GameDirSaved {
    pub status: GameDirStatus,
    /// False when the file already named this folder (nothing written).
    pub changed: bool,
    /// The copy of the previous file (`game-dir.txt.bak-<timestamp>`), when there was one.
    pub backup: Option<String>,
}

/// Writes `dir` to `<larp_root>\game-dir.txt` the way bin\configure.ps1 does (one line, CRLF; UTF-8 with
/// a BOM, or without one when the existing file has none), after copying the old file to
/// `game-dir.txt.bak-<timestamp>`. Touches no other file of the LARP folder.
pub fn write_game_dir(larp_root: &Path, dir: &Path) -> Result<(Option<PathBuf>, bool), String> {
    let file = larp_root.join(GAME_DIR_FILE);
    let line = dir.to_string_lossy().into_owned();
    let old = std::fs::read(&file).ok();
    // same folder, and launch.ps1 reads it as written: nothing to do (a quoted or BOM-less
    // non-ASCII line is rewritten even when the folder is the same)
    if read_game_dir(larp_root).is_some_and(|s| s == line) && old.as_deref().is_some_and(launch_reads_it) {
        return Ok((None, false));
    }
    // PS 5.1 reads a file without a BOM as ANSI: a non-ASCII path always gets one
    let bom = !line.is_ascii() || old.as_ref().is_none_or(|b| b.starts_with(&[0xEF, 0xBB, 0xBF]));
    let mut bytes = Vec::with_capacity(line.len() + 5);
    if bom {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes.extend_from_slice(b"\r\n");
    let backup = match old {
        Some(_) => {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let mut b = larp_root.join(format!("{GAME_DIR_FILE}.bak-{stamp}"));
            let mut n = 2;
            while b.exists() {
                b = larp_root.join(format!("{GAME_DIR_FILE}.bak-{stamp}-{n}"));
                n += 1;
            }
            std::fs::copy(&file, &b).map_err(|e| format!("nao consegui guardar a copia de {}: {e}", file.display()))?;
            Some(b)
        }
        None => None,
    };
    crate::prefs::write_atomic(&file, &bytes)?;
    Ok((backup, true))
}

pub fn set_game_dir(larp: &Larp, raw: &str) -> Result<GameDirSaved, String> {
    let dir = validate_game_dir(raw)?;
    // launch.ps1 finds game-dir.txt through the LARP folder's own path
    if let Some(why) = bracket_problem(&larp.root) {
        return Err(why);
    }
    let (backup, changed) = write_game_dir(&larp.root, &dir)?;
    Ok(GameDirSaved { status: status(Some(larp)), changed, backup: backup.map(|b| b.to_string_lossy().into_owned()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-onboard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake_larp(root: &Path) {
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), b"x").unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), b"x").unwrap();
        std::fs::write(root.join("BUILD.txt"), "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)\r\n").unwrap();
    }

    fn fake_game(dir: &Path, config: bool) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(TITLE_EXE), b"x").unwrap();
        if config {
            std::fs::write(dir.join(TITLE_CONFIG), b"<x/>").unwrap();
        }
    }

    #[test]
    fn finds_larp_in_nested_folder_and_skips_system_ones() {
        let base = tmp("larp-walk");
        fake_larp(&base.join("Desktop").join("Jogos").join("Larp"));
        // deeper than the walk goes, and inside a skipped folder: neither is found
        fake_larp(&base.join("Desktop").join("a").join("b").join("c").join("d").join("Larp"));
        fake_larp(&base.join("Desktop").join("AppData").join("Larp"));
        let (v, timed_out) = search(vec![step(base.join("Desktop"), 3)], larp_hit, false, 6, BUDGET);
        assert!(!timed_out);
        assert_eq!(v, vec![base.join("Desktop").join("Jogos").join("Larp")]);
        let f = found_of(&v[0], Some(&format!("{}\\", v[0].display())));
        assert_eq!(f.version.as_deref(), Some("v1.3.0"));
        assert!(f.configured && !f.kit_found);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn larp_search_order_prefers_configured_then_launcher_folder() {
        let base = tmp("larp-order");
        let pref = base.join("Pref");
        let beside = base.join("Tools").join("Larp");
        fake_larp(&pref);
        fake_larp(&beside);
        let exe_dir = base.join("Tools").join("ShieldSix");
        std::fs::create_dir_all(&exe_dir).unwrap();
        let steps = larp_steps(Some(pref.to_str().unwrap()), Some(&exe_dir), vec![], vec![]);
        assert_eq!(steps[0].root, pref);
        let (v, _) = search(steps.clone(), larp_hit, true, 6, BUDGET);
        assert_eq!(v, vec![pref.clone()]);
        // without the preference, the LARP beside the launcher's folder
        let (v, _) = search(larp_steps(None, Some(&exe_dir), vec![], vec![]), larp_hit, true, 6, BUDGET);
        assert_eq!(v, vec![beside]);
        // a preference that is not a LARP folder is just skipped
        let (v, _) = search(larp_steps(Some(base.join("nope").to_str().unwrap()), None, vec![], vec![]), larp_hit, true, 6, BUDGET);
        assert!(v.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn zero_budget_reports_timeout() {
        let base = tmp("budget");
        fake_larp(&base.join("x").join("Larp"));
        let (v, timed_out) = search(vec![step(&base, 3)], larp_hit, false, 6, Duration::ZERO);
        assert!(v.is_empty() && timed_out);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn finds_game_folders_and_checks_files() {
        let base = tmp("game-walk");
        let g1 = base.join("Games").join("Title");
        let g2 = base.join("Other").join("Copy");
        fake_game(&g1, true);
        fake_game(&g2, false);
        std::fs::create_dir_all(base.join("Empty")).unwrap();
        let (mut v, _) = search(vec![step(&base, 3)], game_hit, false, 6, BUDGET);
        v.sort();
        assert_eq!(v, vec![g1.clone(), g2.clone()]);
        assert_eq!(check(&g1), GameCheck { dir: g1.to_string_lossy().into_owned(), exe: true, config: true, valid: true });
        let c2 = check(&g2);
        assert!(c2.valid && !c2.config);
        assert!(!check(&base.join("Empty")).valid);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn validates_typed_game_folders() {
        let base = tmp("game-validate");
        let g = base.join("Title");
        fake_game(&g, false);
        assert_eq!(validate_game_dir(&format!("  \"{}\\\" ", g.display())).unwrap(), g);
        assert!(validate_game_dir("").is_err());
        assert!(validate_game_dir("relative\\path").is_err());
        assert!(validate_game_dir(&format!("{}\nx", g.display())).is_err());
        assert!(validate_game_dir(base.join("missing").to_str().unwrap()).is_err());
        assert!(validate_game_dir(base.to_str().unwrap()).unwrap_err().contains(TITLE_EXE));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn writes_game_dir_like_configure_and_keeps_a_backup() {
        let base = tmp("game-write");
        let larp_root = base.join("Larp");
        fake_larp(&larp_root);
        std::fs::write(larp_root.join("options.ini"), "frame_rate = 60\r\n").unwrap();
        let g1 = base.join("G1");
        let g2 = base.join("G2");
        fake_game(&g1, false);
        fake_game(&g2, true);
        let l = Larp::new(&larp_root);

        // no file yet: written with a BOM and CRLF, no backup
        let r = set_game_dir(&l, g1.to_str().unwrap()).unwrap();
        assert!(r.changed && r.backup.is_none());
        let bytes = std::fs::read(larp_root.join(GAME_DIR_FILE)).unwrap();
        assert_eq!(bytes, [&[0xEF, 0xBB, 0xBF][..], g1.to_string_lossy().as_bytes(), b"\r\n"].concat());
        assert_eq!(r.status.saved.as_deref(), Some(g1.to_str().unwrap()));
        assert!(r.status.saved_check.unwrap().valid);

        // same folder again: nothing written
        let r = set_game_dir(&l, &format!("{}\\", g1.display())).unwrap();
        assert!(!r.changed && r.backup.is_none());

        // another folder: the old file is kept as .bak-<timestamp>
        let r = set_game_dir(&l, g2.to_str().unwrap()).unwrap();
        let bak = PathBuf::from(r.backup.unwrap());
        assert!(bak.file_name().unwrap().to_string_lossy().starts_with("game-dir.txt.bak-"));
        assert_eq!(std::fs::read(&bak).unwrap(), bytes);
        assert_eq!(read_game_dir(&larp_root).as_deref(), Some(g2.to_str().unwrap()));

        // a file without a BOM (as the open-source launchers write it) stays without one
        std::fs::write(larp_root.join(GAME_DIR_FILE), format!("{}\r\n", g1.display())).unwrap();
        set_game_dir(&l, g2.to_str().unwrap()).unwrap();
        assert_eq!(std::fs::read(larp_root.join(GAME_DIR_FILE)).unwrap(), format!("{}\r\n", g2.display()).into_bytes());

        // a folder without the game is refused and the file is untouched
        assert!(set_game_dir(&l, base.to_str().unwrap()).is_err());
        assert_eq!(read_game_dir(&larp_root).as_deref(), Some(g2.to_str().unwrap()));
        // the rest of the LARP folder is untouched
        assert_eq!(std::fs::read_to_string(larp_root.join("options.ini")).unwrap(), "frame_rate = 60\r\n");
        let names: Vec<String> = std::fs::read_dir(&larp_root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| n == "bin" || n == "BUILD.txt" || n == "options.ini" || n.starts_with("game-dir.txt")), "{names:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn status_without_larp_or_file() {
        assert_eq!(status(None).file, None);
        let base = tmp("status");
        fake_larp(&base);
        let s = status(Some(&Larp::new(&base)));
        assert!(!s.file_exists && s.saved.is_none() && s.file.unwrap().ends_with(GAME_DIR_FILE));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Read-only run on this PC: `cargo test --lib real_detection -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_detection() {
        let l = detect_larp(None);
        println!("larp: {:?} others {:?} in {} ms (timed out: {})", l.found, l.others, l.elapsed_ms, l.timed_out);
        let larp = l.found.as_ref().map(|f| Larp::new(&f.dir));
        let g = detect_game(larp.as_ref());
        println!("game: saved {:?} candidates {:?} in {} ms (timed out: {})", g.status.saved, g.candidates, g.elapsed_ms, g.timed_out);
        let (v, t) = search(game_steps(user_roots(), &drive_roots()), game_hit, false, 6, BUDGET);
        println!("full game search: {v:?} (timed out: {t})");
        assert!(l.elapsed_ms < 4000 && g.elapsed_ms < 4000);
    }

    #[test]
    fn non_ascii_quoted_and_bracket_paths_written_for_launch_ps1() {
        let base = tmp("game-enc");
        let larp_root = base.join("Larp");
        fake_larp(&larp_root);
        let l = Larp::new(&larp_root);
        let g = base.join("Área de Jogos");
        fake_game(&g, false);
        let file = larp_root.join(GAME_DIR_FILE);
        // an old BOM-less file: a non-ASCII path still gets a BOM (PS 5.1 would read it as ANSI)
        std::fs::write(&file, "C:\\Old\r\n").unwrap();
        set_game_dir(&l, g.to_str().unwrap()).unwrap();
        let b = std::fs::read(&file).unwrap();
        assert!(b.starts_with(&[0xEF, 0xBB, 0xBF]) && launch_reads_it(&b));
        // same folder, but written without a BOM by someone else: not valid, and saving rewrites it
        std::fs::write(&file, format!("{}\r\n", g.display())).unwrap();
        let s = status(Some(&l));
        assert!(s.saved_check.as_ref().is_some_and(|c| c.exe && !c.valid));
        let r = set_game_dir(&l, g.to_str().unwrap()).unwrap();
        assert!(r.changed && r.status.saved_check.unwrap().valid);
        // a quoted line: launch.ps1 does not take quotes off
        std::fs::write(&file, format!("\u{feff}\"{}\"\r\n", g.display())).unwrap();
        assert!(!status(Some(&l)).saved_check.unwrap().valid);
        assert!(set_game_dir(&l, g.to_str().unwrap()).unwrap().changed);
        assert!(launch_reads_it(&std::fs::read(&file).unwrap()));
        assert!(launch_reads_it(b"C:\\Games\\X\r\n") && !launch_reads_it("C:\\Jogos\\Ação\r\n".as_bytes()));
        // [ ] in the folder: refused with a clear reason
        let gb = base.join("Jogos [PC]");
        fake_game(&gb, false);
        let e = validate_game_dir(gb.to_str().unwrap()).unwrap_err();
        assert!(e.contains("[ ou ]"), "{e}");
        assert!(bracket_problem(Path::new("C:\\Jogos\\X")).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn only_local_drives_walked() {
        assert!(drive_kind_walked(3) && drive_kind_walked(2));
        // 0 unknown, 1 no root, 4 network, 5 CD, 6 RAM disk
        assert!(![0, 1, 4, 5, 6].iter().any(|&k| drive_kind_walked(k)));
        // the system drive is fixed; every root listed is a local one
        let roots = drive_roots();
        assert!(roots.iter().any(|r| r.to_string_lossy().eq_ignore_ascii_case("C:\\")));
    }

    #[test]
    fn lazy_steps_run_inside_the_budget() {
        let t0 = Instant::now();
        let (v, timed_out) = search_lazy(
            || {
                std::thread::sleep(Duration::from_millis(1500));
                Vec::new()
            },
            larp_hit,
            false,
            6,
            Duration::from_millis(200),
        );
        assert!(v.is_empty() && timed_out);
        assert!(t0.elapsed() < Duration::from_millis(1200), "a slow drive probe no longer adds to the wait");
    }

    #[test]
    fn known_folders_resolve() {
        use windows::Win32::UI::Shell::FOLDERID_Desktop;
        assert!(known_folder(&FOLDERID_Desktop).is_some_and(|p| p.is_absolute()));
    }

    #[test]
    fn game_steps_look_in_common_folders_first() {
        let s = game_steps(vec![PathBuf::from(r"C:\U\Desktop")], &[PathBuf::from("C:\\"), PathBuf::from("D:\\")]);
        assert_eq!(s[0].root, PathBuf::from(r"C:\XboxGames"));
        assert_eq!(s.last().unwrap().root, PathBuf::from("D:\\"));
        assert!(s.iter().any(|x| x.root == Path::new(r"C:\U\Desktop")));
    }

    #[test]
    fn larp_pick_finds_the_install_around_the_folder() {
        let base = tmp("larp-pick");
        let root = base.join("Jogos").join("Larp");
        fake_larp(&root);
        std::fs::create_dir_all(root.join("data").join("7952987A").join("saves")).unwrap();
        std::fs::create_dir_all(root.join("bin").join("scripts")).unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        // the install, one level above it, one and two levels inside it, the program itself
        assert_eq!(resolve_larp_pick(&s(&root)), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&format!("  \"{}\"  ", s(&root))), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&s(&base.join("Jogos"))), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&s(&root.join("bin"))), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&s(&root.join("bin").join("scripts"))), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&s(&root.join("data").join("7952987A"))), Some(root.clone()));
        assert_eq!(resolve_larp_pick(&s(&root.join("bin").join("larp.exe"))), Some(root.clone()));
        // three levels inside, two above, an empty folder, nothing: not found
        assert_eq!(resolve_larp_pick(&s(&root.join("data").join("7952987A").join("saves"))), None);
        assert_eq!(resolve_larp_pick(&s(&base)), None);
        std::fs::create_dir_all(base.join("vazio")).unwrap();
        assert_eq!(resolve_larp_pick(&s(&base.join("vazio"))), None);
        assert_eq!(resolve_larp_pick("   "), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
