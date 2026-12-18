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
/// inside it (bin, data\7952987A, logs...) or bin\shield.exe (bin\larp.exe up to 0.6.1) itself, or the folder right above it. The
/// install is the folder with the game exe and bin\launch.ps1. None: no install there.
pub fn resolve_larp_pick(raw: &str) -> Option<PathBuf> {
    let s = raw.trim().trim_matches('"');
    if s.is_empty() {
        return None;
    }
    around(Path::new(s), 2).into_iter().find(|c| larp::is_larp_dir(c))
}

// ------------------------------------------------------------------ game folder

/// Files of the game dump the title asserts on at start, beside game_scarlett_master.exe (VODKA
/// 0.4.14 launcher pcsetup.rs:373-376, GPL-3.0; V18-03).
pub const GAME_FILES: &[&str] = &["appdata0.rpf", r"data\ttdb\graphics\ttdb_graphics.ttpf"];
/// A game program smaller than this is a placeholder, not the dump's exe (Clancy launcher
/// apps-larp-launcher.patch:543-577, GPL-3.0; C01-07).
pub const GAME_EXE_MIN: u64 = 1024 * 1024;
/// PE machine type of the dump's exe (x64).
const PE_MACHINE_AMD64: u16 = 0x8664;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GameCheck {
    pub dir: String,
    /// game_scarlett_master.exe is there (required).
    pub exe: bool,
    /// MicrosoftGame.config is there (optional).
    pub config: bool,
    /// No [`problem`](Self::problem): LARP can start the game from this folder.
    pub valid: bool,
    /// Why the folder cannot be used, a stable code (see [`verify`]); None when valid.
    pub problem: Option<String>,
    /// For "files_missing": the files of [`GAME_FILES`] not there ("appdata0.rpf, ...").
    pub missing: Option<String>,
}

/// The file is a cloud placeholder (recall on open or offline): its attributes only, never its data.
#[cfg(windows)]
pub fn cloud_only(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
pub fn cloud_only(_meta: &std::fs::Metadata) -> bool {
    false
}

/// A path inside a system package folder (`...\WindowsApps\...`): LARP cannot read there.
pub fn in_package_store(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case("windowsapps"))
}

/// What reading the exe's first bytes tells.
#[derive(Debug, PartialEq, Eq)]
pub enum ExeHead {
    /// "MZ", "PE\0\0" at e_lfanew, machine x64.
    Pe64,
    /// Opened and read, but not an x64 PE (another file renamed, an x86 program, unreadable data).
    NotPe,
    /// Could not open or read it (access denied).
    Unreadable,
}

/// The PE header of `bytes` (the start of the file, at least the DOS header): an x64 PE or not.
/// `rest` reads the 6 bytes at an offset past `bytes` when e_lfanew points beyond them.
pub fn pe_head(bytes: &[u8], rest: &mut dyn FnMut(u64) -> Option<[u8; 6]>) -> ExeHead {
    if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
        return ExeHead::NotPe;
    }
    let off = u32::from_le_bytes([bytes[0x3c], bytes[0x3d], bytes[0x3e], bytes[0x3f]]) as usize;
    // a real header sits in the first few KB; past 64 KB it is noise
    if !(0x40..=0x1_0000).contains(&off) {
        return ExeHead::NotPe;
    }
    let sig: [u8; 6] = match bytes.get(off..off + 6) {
        Some(s) => [s[0], s[1], s[2], s[3], s[4], s[5]],
        None => match rest(off as u64) {
            Some(s) => s,
            None => return ExeHead::NotPe,
        },
    };
    if &sig[..4] != b"PE\0\0" || u16::from_le_bytes([sig[4], sig[5]]) != PE_MACHINE_AMD64 {
        return ExeHead::NotPe;
    }
    ExeHead::Pe64
}

/// Reads only the first 4 KB of `exe` (and 6 bytes more when the header is further in).
pub fn read_exe_head(exe: &Path) -> ExeHead {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(exe) else { return ExeHead::Unreadable };
    let mut buf = vec![0u8; 4096];
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return ExeHead::Unreadable,
        }
    }
    buf.truncate(n);
    pe_head(&buf, &mut |off| {
        let mut s = [0u8; 6];
        f.seek(SeekFrom::Start(off)).ok()?;
        f.read_exact(&mut s).ok()?;
        Some(s)
    })
}

/// The one deep check of a game folder, shared by the wizard, Sobre, Meu Setup and Jogar. In order:
/// - "bracket": `[` or `]` in the path (launch.ps1 reads them as wildcards);
/// - "exe_missing": no game_scarlett_master.exe;
/// - "exe_cloud": the exe only in the cloud (OneDrive files on demand; never opened then);
/// - "exe_small": the exe under 1 MB (a placeholder);
/// - "exe_unreadable": the exe cannot be opened or read, is not an x64 program (no "MZ", no
///   "PE\0\0", another machine), or sits in a system package folder;
/// - "files_missing": a file of [`GAME_FILES`] missing (`missing` names them).
pub fn verify(dir: &Path) -> (Option<&'static str>, Option<String>) {
    if bracket_problem(dir).is_some() {
        return (Some("bracket"), None);
    }
    if in_package_store(dir) {
        return (Some("exe_unreadable"), None);
    }
    let exe = dir.join(TITLE_EXE);
    let meta = match std::fs::metadata(&exe) {
        Ok(m) if m.is_file() => m,
        _ => return (Some("exe_missing"), None),
    };
    if cloud_only(&meta) {
        return (Some("exe_cloud"), None);
    }
    if meta.len() < GAME_EXE_MIN {
        return (Some("exe_small"), None);
    }
    if read_exe_head(&exe) != ExeHead::Pe64 {
        return (Some("exe_unreadable"), None);
    }
    let missing: Vec<&str> = GAME_FILES.iter().copied().filter(|p| !dir.join(p).is_file()).collect();
    if !missing.is_empty() {
        return (Some("files_missing"), Some(missing.join(", ")));
    }
    (None, None)
}

/// The usual end of every reason: what to do.
const PICK_AGAIN: &str = "Escolha a pasta da sua cópia do jogo (com game_scarlett_master.exe).";

/// The reason of a [`verify`] code, in Portuguese, for an error message.
pub fn problem_text(code: &str, missing: Option<&str>) -> String {
    match code {
        "exe_missing" => format!("Esta pasta não tem o {TITLE_EXE}. {PICK_AGAIN}"),
        "exe_cloud" => format!("O {TITLE_EXE} desta pasta está só na nuvem (OneDrive, arquivo sob demanda). Marque a pasta como \"Sempre manter neste dispositivo\" ou copie o jogo para fora do OneDrive."),
        "exe_small" => format!("O {TITLE_EXE} desta pasta tem menos de 1 MB: não é o programa do jogo. {PICK_AGAIN}"),
        "exe_unreadable" => format!("Esta pasta não tem uma cópia do jogo que o ShieldSix consegue abrir. {PICK_AGAIN}"),
        "files_missing" => format!("Faltam arquivos do jogo nesta pasta: {}. Sem eles o jogo fecha ao abrir. {PICK_AGAIN}", missing.unwrap_or("")),
        "bracket" => "O jogo não abre de pastas com [ ou ] no caminho. Renomeie a pasta (sem colchetes) e escolha de novo.".to_string(),
        "launch_unreadable" => "A pasta do jogo foi salva num formato que o ShieldSix não lê direito. Escolha a pasta do jogo de novo para salvar outra vez.".to_string(),
        "not_set" => "A pasta do jogo não está configurada.".to_string(),
        _ => format!("A pasta do jogo não pode ser usada. {PICK_AGAIN}"),
    }
}

pub fn check(dir: &Path) -> GameCheck {
    let exe = dir.join(TITLE_EXE).is_file();
    let config = dir.join(TITLE_CONFIG).is_file();
    let (problem, missing) = verify(dir);
    GameCheck { dir: dir.to_string_lossy().into_owned(), exe, config, valid: problem.is_none(), problem: problem.map(str::to_string), missing }
}

/// A minimal x64 PE header padded with zeros to `len` bytes (tests: a game exe that passes [`verify`]).
#[cfg(test)]
pub fn fake_pe64(len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len.max(0x200)];
    b[..2].copy_from_slice(b"MZ");
    b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&PE_MACHINE_AMD64.to_le_bytes());
    b
}

/// Tests: makes `dir` a game folder that passes [`verify`] (a 1 MB x64 PE exe and [`GAME_FILES`]).
#[cfg(test)]
pub fn fake_game_dir(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(TITLE_EXE), fake_pe64(GAME_EXE_MIN as usize)).unwrap();
    for f in GAME_FILES {
        let p = dir.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }
}

/// A [`GameCheck`] with one more problem (when it had none).
fn with_problem(mut c: GameCheck, code: &str) -> GameCheck {
    if c.problem.is_none() {
        c.problem = Some(code.to_string());
        c.valid = false;
    }
    c
}

/// The saved game folder, ready for Jogar: Ok, or Err("[game_dir:<code>] <reason>") for the screen.
pub fn ready_to_play(larp: &Larp) -> Result<(), String> {
    let st = status(Some(larp));
    let c = match st.saved_check {
        Some(c) => c,
        None => return Err(format!("[game_dir:not_set] {} Escolha a pasta do jogo em Sobre.", problem_text("not_set", None))),
    };
    match c.problem.as_deref() {
        None => Ok(()),
        Some(code) => Err(format!("[game_dir:{code}] O jogo não foi aberto: {}", problem_text(code, c.missing.as_deref()))),
    }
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
        .then(|| format!("O jogo não abre de pastas com [ ou ] no caminho ({s}). Renomeie a pasta (sem colchetes) e escolha de novo."))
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
            if bracket_problem(&l.root).is_some() {
                c = with_problem(c, "bracket");
            }
            if !readable {
                c = with_problem(c, "launch_unreadable");
            }
            c
        }),
        saved,
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct GameDetect {
    pub status: GameDirStatus,
    /// The saved folder when it passes the deep check (to confirm in the wizard). No disk search:
    /// the person always picks the game's folder with the button.
    pub candidates: Vec<GameCheck>,
    /// The saved folder when it does not pass, with its `problem`, to show why.
    pub rejected: Vec<GameCheck>,
    pub elapsed_ms: u64,
    pub timed_out: bool,
}

fn game_hit(p: &Path) -> bool {
    p.join(TITLE_EXE).is_file()
}

/// The saved game folder, checked (no search on the disks): prefilled for the person to confirm.
pub fn detect_game(larp: Option<&Larp>) -> GameDetect {
    let t0 = Instant::now();
    let st = status(larp);
    let (candidates, rejected) = split_checks(st.saved_check.clone().into_iter().collect());
    GameDetect { status: st, candidates, rejected, elapsed_ms: t0.elapsed().as_millis() as u64, timed_out: false }
}

/// Valid folders and the others (each keeps its order).
pub fn split_checks(all: Vec<GameCheck>) -> (Vec<GameCheck>, Vec<GameCheck>) {
    all.into_iter().partition(|c| c.valid)
}

/// A folder picked by the user, checked deep without refusing it: only a path that is not a folder
/// is an error; a folder that does not serve comes back with `problem` (the assistant shows why).
pub fn check_picked(raw: &str) -> Result<GameCheck, String> {
    game_dir_path(raw).map(|p| check(&p))
}

/// The picked text as a folder that exists (no deep check).
fn game_dir_path(raw: &str) -> Result<PathBuf, String> {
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
        return Err("Essa pasta não existe.".into());
    }
    Ok(p)
}

/// A folder typed or picked by the user: absolute, no control characters, existing, with the game's program.
/// Returns it as LARP stores it (no quotes, no trailing backslash except on a drive root).
pub fn validate_game_dir(raw: &str) -> Result<PathBuf, String> {
    let p = game_dir_path(raw)?;
    if !game_hit(&p) {
        return Err(format!("Essa pasta não tem o {TITLE_EXE}."));
    }
    if let Some(why) = bracket_problem(&p) {
        return Err(why);
    }
    // the deep check: an exe that exists is not enough (placeholder, unreadable copy, files missing)
    if let (Some(code), missing) = verify(&p) {
        return Err(problem_text(code, missing.as_deref()));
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

    /// A game folder that passes the deep check: a 1 MB x64 PE exe and the files of GAME_FILES.
    fn fake_game(dir: &Path, config: bool) {
        fake_game_dir(dir);
        if config {
            std::fs::write(dir.join(TITLE_CONFIG), b"<x/>").unwrap();
        }
    }

    fn code(dir: &Path) -> Option<&'static str> {
        verify(dir).0
    }

    #[test]
    fn deep_check_refuses_placeholders_and_non_programs() {
        let base = tmp("deep");
        // a valid dump: exe x64 PE >= 1 MB and the files the title asserts on
        let g = base.join("Valido");
        fake_game(&g, false);
        assert_eq!(verify(&g), (None, None));
        let c = check(&g);
        assert!(c.valid && c.problem.is_none() && c.missing.is_none());

        // no exe
        let e = base.join("Vazio");
        std::fs::create_dir_all(&e).unwrap();
        assert_eq!(code(&e), Some("exe_missing"));

        // a small fake exe (a placeholder): exists, but under 1 MB
        let s = base.join("Pequeno");
        fake_game(&s, false);
        std::fs::write(s.join(TITLE_EXE), b"MZ tiny").unwrap();
        assert_eq!(code(&s), Some("exe_small"));
        assert!(!check(&s).valid && check(&s).exe, "the exe is there, the folder is still not valid");

        // 1 MB of bytes that are not a program (another file renamed, unreadable data)
        let n = base.join("NaoPe");
        fake_game(&n, false);
        std::fs::write(n.join(TITLE_EXE), vec![0xA5u8; GAME_EXE_MIN as usize]).unwrap();
        assert_eq!(code(&n), Some("exe_unreadable"));
        // MZ with no PE signature, and PE with another machine (x86)
        let mut mz = vec![0u8; GAME_EXE_MIN as usize];
        mz[..2].copy_from_slice(b"MZ");
        mz[0x3c] = 0x80;
        std::fs::write(n.join(TITLE_EXE), &mz).unwrap();
        assert_eq!(code(&n), Some("exe_unreadable"));
        let mut x86 = fake_pe64(GAME_EXE_MIN as usize);
        x86[0x84..0x86].copy_from_slice(&0x014cu16.to_le_bytes());
        std::fs::write(n.join(TITLE_EXE), &x86).unwrap();
        assert_eq!(code(&n), Some("exe_unreadable"));
        assert!(validate_game_dir(n.to_str().unwrap()).unwrap_err().contains("consegue abrir"));

        // GAME_FILES missing: named
        let m = base.join("Incompleto");
        fake_game(&m, false);
        std::fs::remove_file(m.join("appdata0.rpf")).unwrap();
        let c = check(&m);
        assert_eq!((c.valid, c.problem.as_deref(), c.missing.as_deref()), (false, Some("files_missing"), Some("appdata0.rpf")));

        // [ ] in the path
        let b = base.join("Jogo [PC]");
        fake_game(&b, false);
        assert_eq!(code(&b), Some("bracket"));

        // every code has its own reason in Portuguese
        // and none names a store, an app or encryption
        for k in ["exe_missing", "exe_cloud", "exe_small", "exe_unreadable", "files_missing", "bracket", "launch_unreadable", "not_set"] {
            let t = problem_text(k, Some("a"));
            assert_ne!(t, problem_text("?", None), "{k}");
            let low = t.to_lowercase();
            assert!(!["xbox", "cript", "windowsapps", "store"].iter().any(|w| low.contains(w)), "{k}: {t}");
            assert!(!t.contains('\u{2014}'));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn package_store_paths_refused() {
        assert!(in_package_store(Path::new(r"C:\Program Files\WindowsApps\Game_1.0_x64__abc")));
        assert!(!in_package_store(Path::new(r"D:\Jogos\Larp")));
        assert_eq!(code(Path::new(r"C:\Program Files\WindowsApps\Game_1.0_x64__abc")), Some("exe_unreadable"));
    }

    #[test]
    fn pe_header_read_past_the_first_block() {
        // e_lfanew beyond the bytes read: the 6 bytes are read at the offset
        let mut b = vec![0u8; 0x40];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&0x2000u32.to_le_bytes());
        let mut sig = *b"PE\0\0\0\0";
        sig[4..].copy_from_slice(&0x8664u16.to_le_bytes());
        assert_eq!(pe_head(&b, &mut |off| (off == 0x2000).then_some(sig)), ExeHead::Pe64);
        assert_eq!(pe_head(&b, &mut |_| None), ExeHead::NotPe);
        assert_eq!(pe_head(b"MZ", &mut |_| None), ExeHead::NotPe);
        // a missing file reads as unreadable
        assert_eq!(read_exe_head(Path::new(r"C:\nao\existe\game_scarlett_master.exe")), ExeHead::Unreadable);
    }

    #[test]
    fn detect_only_reads_the_saved_folder() {
        let base = tmp("saved-only");
        let larp_root = base.join("Larp");
        fake_larp(&larp_root);
        let l = Larp::new(&larp_root);
        // a game beside it is never searched for: nothing saved, nothing offered
        fake_game(&base.join("Jogo"), false);
        let d = detect_game(Some(&l));
        assert!(d.candidates.is_empty() && d.rejected.is_empty() && !d.timed_out);
        // saved and valid: offered to confirm
        set_game_dir(&l, base.join("Jogo").to_str().unwrap()).unwrap();
        let d = detect_game(Some(&l));
        assert_eq!((d.candidates.len(), d.rejected.len()), (1, 0));
        // saved but broken afterwards: shown with its reason, never as ok
        std::fs::write(base.join("Jogo").join(TITLE_EXE), vec![1u8; GAME_EXE_MIN as usize]).unwrap();
        let d = detect_game(Some(&l));
        assert!(d.candidates.is_empty());
        assert_eq!(d.rejected[0].problem.as_deref(), Some("exe_unreadable"));
        assert!(detect_game(None).candidates.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn play_refused_with_a_code_when_the_saved_folder_is_bad() {
        let base = tmp("ready");
        let larp_root = base.join("Larp");
        fake_larp(&larp_root);
        let l = Larp::new(&larp_root);
        assert!(ready_to_play(&l).unwrap_err().starts_with("[game_dir:not_set]"));
        let g = base.join("Jogo");
        fake_game(&g, false);
        set_game_dir(&l, g.to_str().unwrap()).unwrap();
        assert_eq!(ready_to_play(&l), Ok(()));
        // the folder breaks after it was saved (a placeholder copied over it)
        std::fs::write(g.join(TITLE_EXE), b"x").unwrap();
        let e = ready_to_play(&l).unwrap_err();
        assert!(e.starts_with("[game_dir:exe_small] "), "{e}");
        let s = status(Some(&l)).saved_check.unwrap();
        assert_eq!((s.valid, s.problem.as_deref()), (false, Some("exe_small")));
        let _ = std::fs::remove_dir_all(&base);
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
        assert_eq!(check(&g1), GameCheck { dir: g1.to_string_lossy().into_owned(), exe: true, config: true, valid: true, problem: None, missing: None });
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
        // the assistant's check: a folder that does not serve comes back with the reason, not an error
        let empty = base.join("vazia");
        std::fs::create_dir_all(&empty).unwrap();
        let c = check_picked(empty.to_str().unwrap()).unwrap();
        assert!(!c.valid && !c.exe && c.problem.as_deref() == Some("exe_missing"));
        assert!(check_picked(base.join("missing").to_str().unwrap()).is_err());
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
        assert!(s.saved_check.as_ref().is_some_and(|c| c.exe && !c.valid && c.problem.as_deref() == Some("launch_unreadable")));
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
