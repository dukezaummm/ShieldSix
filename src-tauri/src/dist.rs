//! The ShieldSix build ("dist própria"): ShieldSix ships its own build of the layer, as VODKA and
//! Clancy do. The build lives inside the folder ShieldSix was installed to, in `<install>\game\`,
//! beside shieldsix.exe (Clancy's zip model: `bin\clancy.exe` with `data\` next to it; VODKA's
//! per-user install with its data next to vodka.exe). The user never picks nor prepares a folder for
//! it: they only point to their own copy of the game. No official LarpCity package is installed,
//! updated or switched anywhere.
//!
//! - `<install>\game` has the layout the kit and the options screen know (`bin\larp.exe`,
//!   `bin\launch.ps1`, `data\`, `cache\`, `logs\`, `game-dir.txt`, `options.ini`) and the kit in
//!   `DUKE-LARP-XESS\`, so `larp::is_larp_dir` and every kit call work unchanged.
//! - The installer puts the payload (`resources\larp\payload.zip`, `MANIFEST.json`, `SHA256SUMS`, made
//!   by scripts\build-larp-payload.ps1) in the install folder; the launcher lays it out in `game\` by
//!   itself at start (a progress line, never a choice) and after each update, when its SHA-256 changed:
//!   every file checked against the manifest, staged, then renamed into place (the whole
//!   `bin\shader-replace` folder as one), with every rename undone when one fails. User data (`data`,
//!   `cache`, `logs`, `game-dir.txt`, `options.ini`, `controls.ini`, `user.env`, `user.ps1`), the kit
//!   and the runtime folders are never touched; nothing is synced while the game runs.
//! - Uninstall: the Tauri NSIS uninstaller deletes only the files it installed and `RMDir`s without /r;
//!   our hook (`windows\hooks.nsh`) deletes the payload's own files listed in `game\uninstall-files.txt`,
//!   so saves, cache, logs, settings and the kit stay (VODKA cb3fe31's uninstall-files model).
//! - Optional: the cache (several GB) can move to another disk, `game\cache` then being a junction.
//!
//! Staging and the atomic swap follow VODKA's runtimes.rs `stage`/`commit` (GPL-3.0-or-later).

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::larp;

/// The record of the payload in the root (written last, after every file is in place).
pub const INSTALLED: &str = "SHIELDSIX-PAYLOAD.json";
/// Where a sync stages the new files and keeps the old ones until it is done (inside the root, so
/// every rename stays on one volume).
const STAGE: &str = ".payload-new";
const OLD: &str = ".payload-old";
/// The folder synced as one (a mirror: files the new pack lacks go away with the old folder).
const MIRROR: &str = "bin\\shader-replace";
/// The build's folder inside the install folder (beside shieldsix.exe).
pub const ROOT_DIR: &str = "game";
/// The list of the payload's own files the uninstaller deletes (windows\hooks.nsh reads it).
pub const UNINSTALL_LIST: &str = "uninstall-files.txt";
/// The folder the cache moves to on another disk (Avançado), under the folder picked there.
pub const CACHE_AWAY: &str = "ShieldSix-cache";
/// The shader and texture caches grow past this (a warning under it, never a refusal).
pub const CACHE_SPACE_MB: u64 = 8 * 1024;

/// Paths of the root a payload may never write: the user's data, the kit, the runtime DLLs.
const PROTECTED_DIRS: &[&str] = &["data", "cache", "logs", "DUKE-LARP-XESS", "bin\\D3D12", "bin\\dlss", "bin\\fsr", "bin\\xess", "bin\\streamline", "bin\\mfg", "bin\\optiscaler", "bin\\scripts"];
const PROTECTED_FILES: &[&str] = &["game-dir.txt", "options.ini", "controls.ini", "user.env", "user.ps1", INSTALLED, UNINSTALL_LIST, crate::runtimes::RECORD];

// ------------------------------------------------------------------ manifest

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PayloadFile {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    /// Written only when the root has none (options.ini): the user's own copy is never replaced.
    #[serde(default)]
    pub seed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct PayloadBuild {
    pub id: String,
    pub stage: String,
    #[serde(default)]
    pub folder: String,
    #[serde(rename = "forBuild")]
    pub for_build: String,
    pub sha256: String,
    #[serde(rename = "acceptedSha256", default)]
    pub accepted_sha256: Vec<String>,
    #[serde(default)]
    pub bytes: u64,
    #[serde(rename = "requiresCpu", default)]
    pub requires_cpu: Vec<String>,
    #[serde(rename = "cpuLevel", default)]
    pub cpu_level: String,
    #[serde(default)]
    pub features: Option<String>,
    #[serde(rename = "upstreamTag", default)]
    pub upstream_tag: String,
    #[serde(rename = "upstreamCommit", default)]
    pub upstream_commit: String,
    #[serde(rename = "replacesSha256", default)]
    pub replaces_sha256: String,
}

impl PayloadBuild {
    /// The build as the kit's manifests describe one (`larp::NativeBuild`), for the gate and the
    /// build identity: the payload is a native build whose BUILD-NATIVA.json may not be in the kit.
    pub fn as_native(&self) -> larp::NativeBuild {
        larp::NativeBuild {
            stage: self.stage.clone(),
            for_build: self.for_build.clone(),
            sha256: self.sha256.clone(),
            replaces_sha256: self.replaces_sha256.clone(),
            accepted_sha256: self.accepted_sha256.iter().filter(|s| !s.trim().is_empty()).cloned().collect(),
            features: self.features.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    pub schema: u32,
    #[serde(rename = "buildLine")]
    pub build_line: String,
    pub build: PayloadBuild,
    pub files: Vec<PayloadFile>,
}

/// What the root holds, written after a sync (`SHIELDSIX-PAYLOAD.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Installed {
    /// SHA-256 of the payload.zip that was synced.
    pub payload_sha256: String,
    pub synced_at: String,
    pub build: PayloadBuild,
    #[serde(default)]
    pub build_line: String,
    /// The payload's own files (not the seeds): the next sync removes those the new payload lacks.
    pub files: Vec<String>,
}

pub fn read_installed(root: &Path) -> Option<Installed> {
    let t = std::fs::read_to_string(root.join(INSTALLED)).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// A ShieldSix root: a LARP folder whose payload record is there.
pub fn is_root(p: &Path) -> bool {
    larp::is_larp_dir(p) && read_installed(p).is_some()
}

/// The kit's state on a ShieldSix root: the exe came with the launcher, not from `duke native
/// install`, so the kit's state.json has no record of it. The stage and hash come from the payload
/// record, and the screen hides the swaps (install, back to official, rebuild). Pure.
pub fn kit_overlay(st: &mut crate::kit::KitStatus, inst: &Installed) {
    st.dist = true;
    if st.native_stage.is_none() && !inst.build.stage.trim().is_empty() {
        st.native_stage = Some(inst.build.stage.clone());
    }
    if st.native_sha256.is_none() && !inst.build.sha256.trim().is_empty() {
        st.native_sha256 = Some(inst.build.sha256.to_uppercase());
    }
}

/// The kit actions that swap the exe (install the native build, back to the official one, rebuild
/// for an official exe): refused on a ShieldSix root, whose one build comes with the launcher.
pub fn refuses_swap(root: &Path) -> Option<String> {
    is_root(root).then(|| "A build do ShieldSix ja vem com o launcher: nao ha outra versao para trocar nem executavel original para voltar.".to_string())
}


// ------------------------------------------------------------------ paths

/// A manifest path: relative, no drive, no `..`; backslashes.
pub fn safe_rel(p: &str) -> Option<String> {
    let norm = p.replace('/', "\\");
    if norm.is_empty() || norm.starts_with('\\') || norm.contains(':') {
        return None;
    }
    let mut parts = Vec::new();
    for c in Path::new(&norm).components() {
        match c {
            Component::Normal(x) => parts.push(x.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("\\"))
}

fn under(rel: &str, dir: &str) -> bool {
    let r = rel.to_ascii_lowercase();
    let d = dir.to_ascii_lowercase();
    r == d || r.starts_with(&format!("{d}\\"))
}

/// Whether a payload may write `rel` (a seed may name a protected user file: it is written only
/// when absent). A DLL anywhere is refused: no third-party binary travels in the payload.
pub fn may_write(rel: &str, seed: bool) -> bool {
    let low = rel.to_ascii_lowercase();
    if low.ends_with(".dll") || PROTECTED_DIRS.iter().any(|d| under(rel, d)) || low.starts_with(".payload") {
        return false;
    }
    if PROTECTED_FILES.iter().any(|f| f.eq_ignore_ascii_case(rel)) {
        return seed && rel.eq_ignore_ascii_case("options.ini");
    }
    true
}

/// The same folder (case and a trailing separator aside). Pure.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

/// `<exe_dir>\game`: the build's folder for a launcher in `exe_dir`.
pub fn root_for(exe_dir: &Path) -> PathBuf {
    exe_dir.join(ROOT_DIR)
}

/// The build's folder of this launcher (`<folder of shieldsix.exe>\game`): the install folder when
/// installed, `target\<profile>` in a dev run (where tauri-build copies the resources too).
pub fn install_root() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|e| e.parent().map(root_for))
}

/// The OneDrive folders of this user (environment), lower case, without the trailing separator.
fn onedrive_dirs() -> Vec<String> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|k| std::env::var_os(k))
        .map(|v| PathBuf::from(v).to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Inside a OneDrive folder (by the environment, or a path component named OneDrive / "OneDrive - x"):
/// the cache (several GB, rewritten while playing) would be uploaded and its files put "online only".
pub fn in_onedrive(p: &Path, onedrive: &[String]) -> bool {
    let s = p.to_string_lossy().to_lowercase();
    let s = s.trim_end_matches(['\\', '/']);
    onedrive.iter().any(|o| s == o || s.starts_with(&format!("{o}\\"))) || p.components().any(|c| matches!(c, Component::Normal(x) if { let n = x.to_string_lossy().to_lowercase(); n == "onedrive" || n.starts_with("onedrive - ") }))
}

/// Warnings about where ShieldSix was installed (never a refusal: the folder is the installer's).
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct RootHealth {
    /// The install folder is in OneDrive: the cache would be uploaded (move the cache, Avançado).
    pub onedrive: bool,
    /// The path has [ or ]: PowerShell scripts of the kit do not open there.
    pub brackets: bool,
    pub free_mb: Option<u64>,
    /// Less free space than the caches need ([`CACHE_SPACE_MB`]).
    pub low_space: bool,
    /// The cache is on another disk (a junction): short form of where.
    pub cache_away: Option<String>,
}

/// The warnings for a root, from what is known of it (pure).
pub fn judge_root(p: &Path, onedrive: &[String], free_mb: Option<u64>, cache_away: Option<String>) -> RootHealth {
    let s = p.to_string_lossy();
    RootHealth {
        // a cache moved out of OneDrive is no longer uploaded
        onedrive: in_onedrive(p, onedrive) && cache_away.is_none(),
        brackets: s.contains('[') || s.contains(']'),
        free_mb,
        low_space: cache_away.is_none() && free_mb.is_some_and(|f| f < CACHE_SPACE_MB),
        cache_away,
    }
}

/// The nearest folder that exists (for the free space of a folder not made yet).
fn existing_ancestor(p: &Path) -> Option<PathBuf> {
    p.ancestors().find(|a| a.is_dir()).map(Path::to_path_buf)
}

pub fn root_health(root: &Path) -> RootHealth {
    let away = cache_target(root).map(|t| crate::pcsetup::short_path(&t));
    let free = existing_ancestor(root).and_then(|a| crate::pcsetup::disk_free_mb(&a));
    judge_root(root, &onedrive_dirs(), free, away)
}

// ------------------------------------------------------------------ the payload in the resources

/// `<resource_dir>\resources\larp` (tauri.conf.json `resources/larp/*`).
pub fn resource_payload_dir(resource_dir: Option<&Path>) -> Option<PathBuf> {
    resource_dir.map(|d| d.join("resources").join("larp")).filter(|d| d.join("payload.zip").is_file())
}

/// SHA-256 of a payload file, kept by size and modification time (the screen asks every second).
fn sha_of_file(p: &Path) -> Result<String, String> {
    crate::build_id::sha_cached(p).map(|s| s.to_ascii_lowercase()).map_err(|e| format!("nao consegui ler {}: {e}", p.display()))
}

/// SHA256SUMS lines (`<sha>  <name>`): the hash named for `name`.
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let h = it.next()?;
        let n = it.next()?.trim_start_matches('*');
        (n.eq_ignore_ascii_case(name) && h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
    })
}

/// The payload of a resource folder, checked: payload.zip and MANIFEST.json against SHA256SUMS,
/// every manifest path safe and writable ([`may_write`]).
pub fn load_payload(dir: &Path) -> Result<(Manifest, String), String> {
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).map_err(|_| "o launcher esta sem o SHA256SUMS da build: reinstale o ShieldSix.".to_string())?;
    let zip_sha = sha_of_file(&dir.join("payload.zip"))?;
    if sum_for(&sums, "payload.zip").as_deref() != Some(zip_sha.as_str()) {
        return Err("a build que veio com o launcher nao confere com o SHA256SUMS (payload.zip): reinstale o ShieldSix.".into());
    }
    let man_sha = sha_of_file(&dir.join("MANIFEST.json"))?;
    if sum_for(&sums, "MANIFEST.json").as_deref() != Some(man_sha.as_str()) {
        return Err("o MANIFEST.json da build nao confere com o SHA256SUMS: reinstale o ShieldSix.".into());
    }
    let text = std::fs::read_to_string(dir.join("MANIFEST.json")).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("MANIFEST.json ilegivel: {e}"))?;
    if !m.build_line.starts_with(larp::DIST_LINE_PREFIX) {
        return Err("o MANIFEST.json nao descreve uma build do ShieldSix.".into());
    }
    for f in &m.files {
        let rel = safe_rel(&f.path).ok_or_else(|| format!("caminho inseguro no MANIFEST.json: {}", f.path))?;
        if !may_write(&rel, f.seed) {
            return Err(format!("o MANIFEST.json quer gravar {rel}, que e do usuario, do kit ou dos runtimes: recusado."));
        }
    }
    Ok((m, zip_sha))
}

// ------------------------------------------------------------------ sync

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct SyncReport {
    /// Nothing to do: the root already has this payload.
    pub up_to_date: bool,
    pub written: u32,
    pub removed: u32,
    /// Seeds written (options.ini when the root had none).
    pub seeded: u32,
    pub build: String,
}

/// Syncs running or waiting for the lock: [`syncing`] while any is (one counter, so two syncs that
/// overlap can never leave the flag down while one of them runs).
static SYNC_WAITING: AtomicU32 = AtomicU32::new(0);
/// A move, return or import of the cache is copying (the game may not start meanwhile).
static CACHE_BUSY: AtomicBool = AtomicBool::new(false);

/// True while the cache is moved, brought back or imported.
pub fn cache_busy() -> bool {
    CACHE_BUSY.load(Ordering::SeqCst)
}

/// Runs a cache operation with [`cache_busy`] on, then the game checked again: a Jogar that got in
/// before the flag has the game open (or starting) by now, and the copy is refused.
pub fn with_cache_busy<T>(f: impl FnOnce(bool) -> Result<T, String>) -> Result<T, String> {
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            CACHE_BUSY.store(false, Ordering::SeqCst);
        }
    }
    if CACHE_BUSY.swap(true, Ordering::SeqCst) {
        return Err("O cache ja esta sendo copiado: espere terminar.".into());
    }
    let _f = Flag;
    f(crate::game::running() || crate::game::starting())
}
static SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Files checked and staged by the running sync, of how many (the progress line on screen).
static PROG_DONE: AtomicU32 = AtomicU32::new(0);
static PROG_TOTAL: AtomicU32 = AtomicU32::new(0);
/// Why the last automatic sync failed (said on screen with a Try again), None when it went through.
static LAST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A sync is running (the game may not start meanwhile).
pub fn syncing() -> bool {
    SYNC_WAITING.load(Ordering::SeqCst) > 0
}

/// (done, total) of the running sync, None when none runs.
pub fn progress() -> Option<(u32, u32)> {
    syncing().then(|| (PROG_DONE.load(Ordering::SeqCst), PROG_TOTAL.load(Ordering::SeqCst)))
}

pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_last_error(e: Option<String>) {
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = e;
}

fn hash_bytes(b: &[u8]) -> String {
    larp::hex(&Sha256::digest(b))
}

/// Whether the root already has the payload of hash `zip_sha`: the record says so and each of its
/// files is there with the size the manifest gives (no hashing on a normal start).
pub fn up_to_date(root: &Path, m: &Manifest, zip_sha: &str) -> bool {
    let Some(i) = read_installed(root) else { return false };
    i.payload_sha256.eq_ignore_ascii_case(zip_sha) && m.files.iter().filter(|f| !f.seed).all(|f| std::fs::metadata(root.join(f.path.replace('/', "\\"))).map(|md| md.len() == f.bytes).unwrap_or(false))
}

#[derive(Debug)]
enum Op {
    /// `dest` was moved to `old` (None: there was nothing), then `new` put in at `dest`.
    Swap { dest: PathBuf, old: Option<PathBuf> },
    /// A file the new payload lacks went to `old`.
    Removed { dest: PathBuf, old: PathBuf },
}

fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for i in 0..6 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(20 * (i + 1)));
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("rename")))
}

fn roll_back(ops: &[Op]) {
    for op in ops.iter().rev() {
        match op {
            Op::Swap { dest, old } => {
                if dest.is_dir() {
                    let _ = std::fs::remove_dir_all(dest);
                } else {
                    let _ = std::fs::remove_file(dest);
                }
                if let Some(o) = old {
                    let _ = rename_retry(o, dest);
                }
            }
            Op::Removed { dest, old } => {
                let _ = rename_retry(old, dest);
            }
        }
    }
}

/// Extracts the payload into `stage`, each file checked against the manifest (path, size, SHA-256).
fn stage_payload(zip_file: &Path, m: &Manifest, stage: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("payload.zip invalido: {e}"))?;
    let mut want: std::collections::HashMap<String, &PayloadFile> = m.files.iter().map(|f| (safe_rel(&f.path).unwrap_or_default().to_ascii_lowercase(), f)).collect();
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| format!("payload.zip invalido: {e}"))?;
        if e.is_dir() {
            continue;
        }
        let rel = safe_rel(e.name()).ok_or_else(|| format!("entrada insegura no payload: {}", e.name()))?;
        let Some(pf) = want.remove(&rel.to_ascii_lowercase()) else {
            return Err(format!("o payload tem um arquivo fora do MANIFEST.json: {rel}"));
        };
        if e.size() != pf.bytes {
            return Err(format!("{rel}: tamanho diferente do MANIFEST.json"));
        }
        let mut buf = Vec::with_capacity(pf.bytes as usize);
        (&mut e).take(pf.bytes + 1).read_to_end(&mut buf).map_err(|e| format!("{rel}: {e}"))?;
        if !hash_bytes(&buf).eq_ignore_ascii_case(&pf.sha256) {
            return Err(format!("{rel}: SHA-256 diferente do MANIFEST.json"));
        }
        let out = stage.join(&rel);
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::write(&out, &buf).map_err(|e| format!("{rel}: {e}"))?;
        PROG_DONE.fetch_add(1, Ordering::SeqCst);
    }
    if let Some(missing) = want.keys().next() {
        return Err(format!("o payload nao tem {missing}, que o MANIFEST.json lista"));
    }
    Ok(())
}

/// Syncs the payload of `res_dir` into `root` (made if missing). `running`: the game is open (refused).
/// Atomic: on any failure every file already swapped goes back and the record is not written.
pub fn sync(root: &Path, res_dir: &Path, running: bool) -> Result<SyncReport, String> {
    // on before the payload is read and the game checked: a Jogar meanwhile is refused, not let
    // through while the files are swapped (a second sync waits on the lock with its own flag up)
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            SYNC_WAITING.fetch_sub(1, Ordering::SeqCst);
        }
    }
    SYNC_WAITING.fetch_add(1, Ordering::SeqCst);
    let _flag = Flag;
    let (m, zip_sha) = load_payload(res_dir)?;
    if up_to_date(root, &m, &zip_sha) {
        return Ok(SyncReport { up_to_date: true, build: m.build.id.clone(), ..Default::default() });
    }
    if running || crate::game::running() || crate::game::starting() {
        return Err("Feche o jogo: a build do ShieldSix e atualizada com o jogo fechado.".into());
    }
    // one sync at a time (a second one waits, then finds the root up to date)
    let _one = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if up_to_date(root, &m, &zip_sha) {
        return Ok(SyncReport { up_to_date: true, build: m.build.id.clone(), ..Default::default() });
    }
    PROG_DONE.store(0, Ordering::SeqCst);
    PROG_TOTAL.store(m.files.len() as u32, Ordering::SeqCst);
    std::fs::create_dir_all(root).map_err(|e| format!("nao consegui criar {}: {e}", root.display()))?;
    let stage = root.join(STAGE);
    let old = root.join(OLD);
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&old);
    let res = (|| {
        stage_payload(&res_dir.join("payload.zip"), &m, &stage)?;
        std::fs::create_dir_all(&old).map_err(|e| e.to_string())?;
        let mut ops: Vec<Op> = Vec::new();
        let mut report = SyncReport { build: m.build.id.clone(), ..Default::default() };
        let commit = (|| -> Result<(), String> {
            // the mirror folder first, as one
            let mirror_new = stage.join(MIRROR);
            if mirror_new.is_dir() {
                let dest = root.join(MIRROR);
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let keep = dest.exists().then(|| old.join(MIRROR));
                if let Some(k) = &keep {
                    std::fs::create_dir_all(k.parent().unwrap_or(&old)).map_err(|e| e.to_string())?;
                    rename_retry(&dest, k).map_err(|e| format!("{MIRROR}: {e}"))?;
                }
                ops.push(Op::Swap { dest: dest.clone(), old: keep });
                rename_retry(&mirror_new, &dest).map_err(|e| format!("{MIRROR}: {e}"))?;
                report.written += 1;
            }
            for f in &m.files {
                let rel = safe_rel(&f.path).unwrap_or_default();
                if under(&rel, MIRROR) {
                    continue;
                }
                let dest = root.join(&rel);
                let new = stage.join(&rel);
                if f.seed {
                    if dest.exists() {
                        continue;
                    }
                    if let Some(p) = dest.parent() {
                        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                    }
                    ops.push(Op::Swap { dest: dest.clone(), old: None });
                    rename_retry(&new, &dest).map_err(|e| format!("{rel}: {e}"))?;
                    report.seeded += 1;
                    continue;
                }
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let keep = dest.exists().then(|| old.join(&rel));
                if let Some(k) = &keep {
                    std::fs::create_dir_all(k.parent().unwrap_or(&old)).map_err(|e| e.to_string())?;
                    rename_retry(&dest, k).map_err(|e| format!("{rel}: o arquivo esta em uso? {e}"))?;
                }
                ops.push(Op::Swap { dest: dest.clone(), old: keep });
                rename_retry(&new, &dest).map_err(|e| format!("{rel}: {e}"))?;
                report.written += 1;
            }
            // files of the previous payload the new one lacks (never a seed, never outside the payload's own)
            if let Some(prev) = read_installed(root) {
                let now: std::collections::HashSet<String> = m.files.iter().map(|f| safe_rel(&f.path).unwrap_or_default().to_ascii_lowercase()).collect();
                for p in prev.files {
                    let Some(rel) = safe_rel(&p) else { continue };
                    if now.contains(&rel.to_ascii_lowercase()) || under(&rel, MIRROR) || !may_write(&rel, false) {
                        continue;
                    }
                    let dest = root.join(&rel);
                    if dest.is_file() {
                        let o = old.join(&rel);
                        std::fs::create_dir_all(o.parent().unwrap_or(&old)).map_err(|e| e.to_string())?;
                        rename_retry(&dest, &o).map_err(|e| format!("{rel}: {e}"))?;
                        ops.push(Op::Removed { dest, old: o });
                        report.removed += 1;
                    }
                }
            }
            // the game's exe was bin\larp.exe up to 0.6.1: with the new name in, the old one goes
            // (a root synced before the record listed it, or put there by hand, alike)
            let new_exe = format!("bin\\{}", crate::larp::GAME_EXE);
            if m.files.iter().any(|f| safe_rel(&f.path).is_some_and(|r| r.eq_ignore_ascii_case(&new_exe))) {
                let rel = format!("bin\\{}", crate::larp::LEGACY_GAME_EXE);
                let dest = root.join(&rel);
                if dest.is_file() {
                    let o = old.join(&rel);
                    std::fs::create_dir_all(o.parent().unwrap_or(&old)).map_err(|e| e.to_string())?;
                    rename_retry(&dest, &o).map_err(|e| format!("{rel}: {e}"))?;
                    ops.push(Op::Removed { dest, old: o });
                    report.removed += 1;
                }
            }
            let rec = Installed {
                payload_sha256: zip_sha.clone(),
                synced_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                build: m.build.clone(),
                build_line: m.build_line.clone(),
                files: m.files.iter().filter(|f| !f.seed).map(|f| safe_rel(&f.path).unwrap_or_default()).collect(),
            };
            // the uninstaller's list first (a record without it would leave files behind)
            crate::prefs::write_atomic(&root.join(UNINSTALL_LIST), uninstall_list(&rec.files).as_bytes())?;
            let text = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
            crate::prefs::write_atomic(&root.join(INSTALLED), text.as_bytes())
        })();
        if let Err(e) = commit {
            roll_back(&ops);
            return Err(e);
        }
        Ok(report)
    })();
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&old);
    for d in ["data", "cache", "logs"] {
        let _ = std::fs::create_dir_all(root.join(d));
    }
    res
}

/// What the uninstaller deletes (windows\hooks.nsh): the payload's own files, one relative path a
/// line, then their folders deepest first with a trailing `\` (removed only when empty). Seeds
/// (options.ini) are the user's and never listed; `bin\shader-replace` is the payload's as a whole.
pub fn uninstall_list(files: &[String]) -> String {
    let mut out = String::new();
    let mut dirs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for f in files {
        let Some(rel) = safe_rel(f) else { continue };
        if !may_write(&rel, false) {
            continue;
        }
        out.push_str(&rel);
        out.push_str("\r\n");
        let mut p = Path::new(&rel).parent();
        while let Some(d) = p.filter(|d| !d.as_os_str().is_empty()) {
            dirs.insert(d.to_string_lossy().into_owned());
            p = d.parent();
        }
    }
    let mut dirs: Vec<String> = dirs.into_iter().collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('\\').count()));
    for d in dirs {
        out.push_str(&d);
        out.push_str("\\\r\n");
    }
    out
}

// ------------------------------------------------------------------ the launcher's preferences

/// Points the preferences at the build's folder `root` (inside the install folder). A launcher that
/// pointed at another folder (a LarpCity install in 0.4.2 and before) keeps it as `legacy_larp_dir`
/// (offered for saves and cache, only read, never written) and the first-run steps open again, so the
/// saves can be brought over. Pure.
pub fn migrate_prefs(mut p: crate::prefs::Prefs, root: &Path) -> (crate::prefs::Prefs, bool) {
    match p.larp_dir.clone() {
        Some(d) if same_dir(Path::new(d.trim()), root) => return (p, false),
        Some(d) => {
            if p.legacy_larp_dir.is_none() {
                p.legacy_larp_dir = Some(d);
            }
            p.onboarded = false;
        }
        None => {}
    }
    p.larp_dir = Some(root.to_string_lossy().into_owned());
    (p, true)
}

/// The upgrade from a LarpCity folder: its game-dir.txt (only read) is written into the new root when
/// the root names no game folder yet and the folder the old file names still has the game. The old
/// folder is never written. Returns whether the root got the file.
pub fn carry_game_dir(legacy: &Path, root: &Path) -> bool {
    use crate::onboard;
    if same_dir(legacy, root) || onboard::read_game_dir(root).is_some() || onboard::bracket_problem(root).is_some() {
        return false;
    }
    let Some(saved) = onboard::read_game_dir(legacy) else { return false };
    let Ok(dir) = onboard::validate_game_dir(&saved) else { return false };
    onboard::write_game_dir(root, &dir).is_ok_and(|(_, written)| written)
}

// ------------------------------------------------------------------ cache from another install

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CacheImport {
    pub copied_files: u64,
    pub copied_mb: u64,
    /// The root already had a cache with files: nothing was copied.
    pub skipped: bool,
}

fn copy_tree(from: &Path, to: &Path, n: &mut (u64, u64)) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &t, n)?;
        } else {
            let b = std::fs::copy(e.path(), &t)?;
            n.0 += 1;
            n.1 += b;
        }
    }
    Ok(())
}

fn has_files(d: &Path) -> bool {
    std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| e.path().is_file() || (e.path().is_dir() && has_files(&e.path())))
}

/// Copies `<from>\cache` into `<root>\cache` when the root's cache is empty (a first run): copied to a
/// side folder, then renamed in. The other install is only read. The texture cache (dstorage) is kept
/// by the ShieldSix build; the shaders are translated again once (another release).
pub fn import_cache(from_install: &Path, root: &Path, running: bool) -> Result<CacheImport, String> {
    if running {
        return Err("Feche o jogo antes de copiar o cache.".into());
    }
    let src = from_install.join("cache");
    if !src.is_dir() {
        return Err("A outra instalacao nao tem a pasta cache.".into());
    }
    let dest = root.join("cache");
    if cache_target(root).is_some() {
        return Err("O cache esta em outro disco: traga ele de volta (Avancado) antes de copiar outro.".into());
    }
    if dest.is_dir() && has_files(&dest) {
        return Ok(CacheImport { copied_files: 0, copied_mb: 0, skipped: true });
    }
    let side = root.join(".cache-importing");
    let _ = std::fs::remove_dir_all(&side);
    let mut n = (0u64, 0u64);
    if let Err(e) = copy_tree(&src, &side, &mut n) {
        let _ = std::fs::remove_dir_all(&side);
        return Err(format!("A copia do cache parou: {e}. Nada mudou na pasta do ShieldSix."));
    }
    if dest.is_dir() {
        let _ = std::fs::remove_dir(&dest);
    }
    rename_retry(&side, &dest).map_err(|e| {
        let _ = std::fs::remove_dir_all(&side);
        format!("nao consegui por o cache no lugar: {e}")
    })?;
    Ok(CacheImport { copied_files: n.0, copied_mb: n.1 >> 20, skipped: false })
}

// ------------------------------------------------------------------ the cache on another disk (Avançado)

/// Where `<root>\cache` points when it is a junction to another disk (None: a plain folder, or none).
pub fn cache_target(root: &Path) -> Option<PathBuf> {
    let c = root.join("cache");
    let md = std::fs::symlink_metadata(&c).ok()?;
    if !md.file_type().is_symlink() && std::fs::read_link(&c).is_err() {
        return None;
    }
    let t = std::fs::read_link(&c).ok()?;
    // \??\D:\x or \\?\D:\x as Windows gives it
    let s = t.to_string_lossy();
    let s = s.trim_start_matches(r"\??\").trim_start_matches(r"\\?\");
    Some(PathBuf::from(s))
}

fn make_junction(link: &Path, target: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let (l, t) = (link.to_string_lossy(), target.to_string_lossy());
    if l.contains('"') || t.contains('"') {
        return Err("caminho invalido".into());
    }
    let out = std::process::Command::new("cmd")
        .raw_arg(format!("/D /C mklink /J \"{l}\" \"{t}\""))
        .creation_flags(larp::CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() && std::fs::read_link(link).is_ok() {
        Ok(())
    } else {
        Err(format!("o Windows nao criou o atalho da pasta ({})", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CacheMove {
    pub moved_files: u64,
    pub moved_mb: u64,
    /// Short form of where the cache is now.
    pub now: String,
}

/// Moves `<root>\cache` to `<dest_parent>\ShieldSix-cache` (copied, then `<root>\cache` becomes a
/// junction to it, then the old copy goes). Optional, for a disk short of space; never required.
/// The game must be closed. Any failure leaves the cache where it was.
pub fn move_cache(root: &Path, dest_parent: &Path, running: bool) -> Result<CacheMove, String> {
    if running {
        return Err("Feche o jogo antes de mover o cache.".into());
    }
    if cache_target(root).is_some() {
        return Err("O cache ja esta em outro disco: traga ele de volta antes de mover de novo.".into());
    }
    if !dest_parent.is_absolute() || !dest_parent.is_dir() {
        return Err("Escolha uma pasta que exista (com a letra do disco).".into());
    }
    if in_onedrive(dest_parent, &onedrive_dirs()) {
        return Err("Essa pasta fica no OneDrive: o cache tem varios GB. Escolha outra.".into());
    }
    let key = |p: &Path| p.to_string_lossy().to_lowercase().trim_end_matches('\\').to_string();
    if key(dest_parent).starts_with(&key(root)) {
        return Err("Escolha uma pasta fora da pasta do ShieldSix.".into());
    }
    let target = dest_parent.join(CACHE_AWAY);
    if target.exists() && has_files(&target) {
        return Err(format!("{} ja existe e tem arquivos: escolha outra pasta.", crate::pcsetup::short_path(&target)));
    }
    let cache = root.join("cache");
    let mut n = (0u64, 0u64);
    if cache.is_dir() {
        if let Err(e) = copy_tree(&cache, &target, &mut n) {
            let _ = std::fs::remove_dir_all(&target);
            return Err(format!("A copia do cache parou: {e}. Nada mudou."));
        }
    } else {
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    }
    let side = root.join(".cache-moving");
    let _ = std::fs::remove_dir_all(&side);
    if cache.exists() {
        if let Err(e) = rename_retry(&cache, &side) {
            let _ = std::fs::remove_dir_all(&target);
            return Err(format!("O cache esta em uso? {e}. Nada mudou."));
        }
    }
    if let Err(e) = make_junction(&cache, &target) {
        let _ = std::fs::remove_dir(&cache);
        let _ = rename_retry(&side, &cache);
        let _ = std::fs::remove_dir_all(&target);
        return Err(format!("{e}. Nada mudou."));
    }
    let _ = std::fs::remove_dir_all(&side);
    Ok(CacheMove { moved_files: n.0, moved_mb: n.1 >> 20, now: crate::pcsetup::short_path(&target) })
}

/// Brings the cache back into `<root>\cache` (copied back, the junction removed, the other disk's
/// `ShieldSix-cache` folder deleted). The game must be closed.
pub fn restore_cache(root: &Path, running: bool) -> Result<CacheMove, String> {
    if running {
        return Err("Feche o jogo antes de trazer o cache de volta.".into());
    }
    let Some(target) = cache_target(root) else {
        return Err("O cache ja esta na pasta do ShieldSix.".into());
    };
    let cache = root.join("cache");
    let side = root.join(".cache-back");
    let _ = std::fs::remove_dir_all(&side);
    let mut n = (0u64, 0u64);
    if target.is_dir() {
        if let Err(e) = copy_tree(&target, &side, &mut n) {
            let _ = std::fs::remove_dir_all(&side);
            return Err(format!("A copia do cache parou: {e}. Nada mudou."));
        }
    } else {
        std::fs::create_dir_all(&side).map_err(|e| e.to_string())?;
    }
    // remove_dir on a junction removes the link only, never what it points to
    std::fs::remove_dir(&cache).map_err(|e| {
        let _ = std::fs::remove_dir_all(&side);
        format!("O cache esta em uso? {e}. Nada mudou.")
    })?;
    if let Err(e) = rename_retry(&side, &cache) {
        let _ = make_junction(&cache, &target);
        return Err(format!("nao consegui por o cache no lugar: {e}"));
    }
    if target.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(CACHE_AWAY)) {
        let _ = std::fs::remove_dir_all(&target);
    }
    Ok(CacheMove { moved_files: n.0, moved_mb: n.1 >> 20, now: crate::pcsetup::short_path(&cache) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_flag_holds_the_game_back_and_is_one_at_a_time() {
        assert!(!cache_busy());
        let r = with_cache_busy(|running| {
            assert!(!running);
            assert!(cache_busy(), "a Jogar now is refused");
            // a second copy meanwhile is refused, the first one goes on
            let again = with_cache_busy(|_| Ok(()));
            assert!(again.is_err());
            assert!(cache_busy());
            Ok(5)
        });
        assert_eq!(r, Ok(5));
        assert!(!cache_busy(), "down after it ends");
        // an error takes the flag down too
        assert!(with_cache_busy(|_| Err::<(), _>("x".to_string())).is_err());
        assert!(!cache_busy());
    }
    use std::io::Write;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let d = std::env::temp_dir().join(format!("ss-dist-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A resource folder with a payload of `files` (path, bytes, seed), its manifest and SHA256SUMS.
    fn make_payload(dir: &Path, files: &[(&str, &[u8], bool)], build_sha: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join("payload.zip")).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        let mut list = Vec::new();
        for (p, b, seed) in files {
            z.start_file(p.replace('\\', "/"), opts).unwrap();
            z.write_all(b).unwrap();
            list.push(PayloadFile { path: p.to_string(), sha256: hash_bytes(b).to_uppercase(), bytes: b.len() as u64, seed: *seed });
        }
        z.finish().unwrap();
        let m = Manifest {
            schema: 1,
            build_line: format!("{}v1.3.1 - Windows (build v1.3.1-duke-z)", larp::DIST_LINE_PREFIX),
            build: PayloadBuild { id: "v1.3.1-duke-z".into(), stage: "Z".into(), for_build: "LarpCity v1.3.1 - Windows NVIDIA".into(), sha256: build_sha.into(), ..Default::default() },
            files: list,
        };
        std::fs::write(dir.join("MANIFEST.json"), serde_json::to_string_pretty(&m).unwrap()).unwrap();
        let sums = format!("{}  payload.zip\n{}  MANIFEST.json\n", sha_of_file(&dir.join("payload.zip")).unwrap(), sha_of_file(&dir.join("MANIFEST.json")).unwrap());
        std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
    }

    fn v1() -> Vec<(&'static str, &'static [u8], bool)> {
        vec![
            ("bin\\larp.exe", b"MZ build one", false),
            ("bin\\launch.ps1", b"param([switch]$Intro, [switch]$SeriesS)", false),
            ("bin\\shader-replace\\a.dxil", b"A1", false),
            ("bin\\shader-replace\\old\\b.dxil", b"B1", false),
            ("BUILD.txt", b"ShieldSix LARP v1.3.1 - Windows (build v1.3.1-duke-z)\r\n", false),
            ("gone-next.txt", b"only in v1", false),
            ("options.ini", b"frame_rate = 60\r\n", true),
        ]
    }

    #[test]
    fn a_payload_with_shield_exe_takes_the_old_larp_exe_away() {
        let t = Tmp::new("rename");
        let root = t.0.join("root");
        let r1 = t.0.join("res1");
        make_payload(&r1, &v1(), "AA");
        sync(&root, &r1, false).unwrap();
        assert!(root.join("bin\\larp.exe").is_file() && larp::is_larp_dir(&root));
        let r2 = t.0.join("res2");
        let mut files = v1();
        files[0] = ("bin\\shield.exe", b"MZ build two", false);
        make_payload(&r2, &files, "BB");
        let rep = sync(&root, &r2, false).unwrap();
        assert!(rep.removed >= 1, "{rep:?}");
        assert_eq!(std::fs::read(root.join("bin\\shield.exe")).unwrap(), b"MZ build two");
        assert!(!root.join("bin\\larp.exe").exists(), "the old name is gone");
        assert!(larp::is_larp_dir(&root));
        assert_eq!(larp::Larp::new(&root).exe(), root.join("bin").join("shield.exe"));
        let list = std::fs::read_to_string(root.join(UNINSTALL_LIST)).unwrap();
        assert!(list.contains("bin\\shield.exe\r\n") && !list.contains("larp.exe"), "{list}");
        // a larp.exe the record never listed (put there by hand, or by an older launcher) goes too
        std::fs::write(root.join("bin\\larp.exe"), b"stray").unwrap();
        let r3 = t.0.join("res3");
        files[0] = ("bin\\shield.exe", b"MZ build three", false);
        make_payload(&r3, &files, "CC");
        sync(&root, &r3, false).unwrap();
        assert!(!root.join("bin\\larp.exe").exists());
        assert_eq!(std::fs::read(root.join("bin\\shield.exe")).unwrap(), b"MZ build three");
    }

    #[test]
    fn sync_installs_then_updates_atomically_and_keeps_user_data() {
        let t = Tmp::new("sync");
        let root = t.0.join("root");
        let r1 = t.0.join("res1");
        make_payload(&r1, &v1(), "AA");
        let rep = sync(&root, &r1, false).unwrap();
        assert!(!rep.up_to_date && rep.written >= 5 && rep.seeded == 1, "{rep:?}");
        assert!(is_root(&root));
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build one");
        let list = std::fs::read_to_string(root.join(UNINSTALL_LIST)).unwrap();
        assert!(list.contains("bin\\larp.exe\r\n") && !list.contains("options.ini"), "{list}");
        assert!(root.join("data").is_dir() && root.join("cache").is_dir() && root.join("logs").is_dir());
        // the user's data, the kit, the runtimes and their own options
        std::fs::write(root.join("options.ini"), "frame_rate = 40\r\n").unwrap();
        std::fs::create_dir_all(root.join("data\\7952987A\\saves")).unwrap();
        std::fs::write(root.join("data\\7952987A\\saves\\slot1"), "save").unwrap();
        std::fs::write(root.join("cache\\c.bin"), "cache").unwrap();
        std::fs::write(root.join("game-dir.txt"), "D:\\Game").unwrap();
        std::fs::create_dir_all(root.join("bin\\D3D12")).unwrap();
        std::fs::write(root.join("bin\\D3D12\\D3D12Core.dll"), "agility").unwrap();
        std::fs::create_dir_all(root.join("DUKE-LARP-XESS")).unwrap();
        std::fs::write(root.join("DUKE-LARP-XESS\\VERSION"), "1").unwrap();
        // same payload again: nothing to do, no hashing
        assert!(sync(&root, &r1, true).unwrap().up_to_date, "an unchanged payload never needs the game closed");
        // a new payload: refused with the game open, nothing changed
        let r2 = t.0.join("res2");
        let mut files = v1();
        files[0] = ("bin\\larp.exe", b"MZ build two", false);
        files[2] = ("bin\\shader-replace\\a.dxil", b"A2", false);
        files.retain(|f| f.0 != "bin\\shader-replace\\old\\b.dxil" && f.0 != "gone-next.txt");
        files.push(("NOTICE.txt", b"notice", false));
        let i = files.iter().position(|f| f.0 == "options.ini").unwrap();
        files[i] = ("options.ini", b"frame_rate = 30\r\n", true);
        make_payload(&r2, &files, "BB");
        assert!(sync(&root, &r2, true).is_err());
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build one");
        let rep = sync(&root, &r2, false).unwrap();
        assert_eq!(rep.removed, 1, "{rep:?}");
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build two");
        assert_eq!(std::fs::read(root.join("bin\\shader-replace\\a.dxil")).unwrap(), b"A2");
        assert!(!root.join("bin\\shader-replace\\old").exists(), "mirror: files the new pack lacks are gone");
        assert!(!root.join("gone-next.txt").exists());
        assert!(root.join("NOTICE.txt").is_file());
        assert_eq!(std::fs::read_to_string(root.join("options.ini")).unwrap(), "frame_rate = 40\r\n", "a seed never replaces the user's file");
        assert_eq!(std::fs::read_to_string(root.join("data\\7952987A\\saves\\slot1")).unwrap(), "save");
        assert_eq!(std::fs::read_to_string(root.join("cache\\c.bin")).unwrap(), "cache");
        assert_eq!(std::fs::read_to_string(root.join("game-dir.txt")).unwrap(), "D:\\Game");
        assert_eq!(std::fs::read_to_string(root.join("bin\\D3D12\\D3D12Core.dll")).unwrap(), "agility");
        assert_eq!(std::fs::read_to_string(root.join("DUKE-LARP-XESS\\VERSION")).unwrap(), "1");
        assert!(!root.join(STAGE).exists() && !root.join(OLD).exists());
        assert_eq!(read_installed(&root).unwrap().build.sha256, "BB");
    }

    #[test]
    fn a_bad_payload_changes_nothing() {
        let t = Tmp::new("bad");
        let root = t.0.join("root");
        let r1 = t.0.join("res1");
        make_payload(&r1, &v1(), "AA");
        sync(&root, &r1, false).unwrap();
        let before = std::fs::read(root.join(INSTALLED)).unwrap();
        // payload.zip altered after SHA256SUMS: refused before anything is staged
        let r2 = t.0.join("res2");
        let mut files = v1();
        files[0] = ("bin\\larp.exe", b"MZ build two", false);
        make_payload(&r2, &files, "BB");
        let mut zf = std::fs::OpenOptions::new().append(true).open(r2.join("payload.zip")).unwrap();
        zf.write_all(b"junk").unwrap();
        drop(zf);
        assert!(sync(&root, &r2, false).unwrap_err().contains("SHA256SUMS"));
        // a manifest whose hash does not match the zip's file: refused while staging, root unchanged
        let r3 = t.0.join("res3");
        make_payload(&r3, &files, "CC");
        let mut m: Manifest = serde_json::from_str(&std::fs::read_to_string(r3.join("MANIFEST.json")).unwrap()).unwrap();
        m.files[0].sha256 = "00".repeat(32);
        std::fs::write(r3.join("MANIFEST.json"), serde_json::to_string(&m).unwrap()).unwrap();
        let sums = format!("{}  payload.zip\n{}  MANIFEST.json\n", sha_of_file(&r3.join("payload.zip")).unwrap(), sha_of_file(&r3.join("MANIFEST.json")).unwrap());
        std::fs::write(r3.join("SHA256SUMS"), sums).unwrap();
        assert!(sync(&root, &r3, false).unwrap_err().contains("SHA-256"));
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build one");
        assert_eq!(std::fs::read(root.join(INSTALLED)).unwrap(), before);
        assert!(!root.join(STAGE).exists() && !root.join(OLD).exists());
    }

    #[test]
    fn a_file_in_use_rolls_every_rename_back() {
        let t = Tmp::new("busy");
        let root = t.0.join("root");
        let r1 = t.0.join("res1");
        make_payload(&r1, &v1(), "AA");
        sync(&root, &r1, false).unwrap();
        let r2 = t.0.join("res2");
        let mut files = v1();
        files[0] = ("bin\\larp.exe", b"MZ build two", false);
        files[4] = ("BUILD.txt", b"ShieldSix LARP v1.3.1 - new\r\n", false);
        make_payload(&r2, &files, "BB");
        // BUILD.txt held open without delete sharing: its rename fails after larp.exe was swapped
        use std::os::windows::fs::OpenOptionsExt;
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0x1).open(root.join("BUILD.txt")).unwrap();
        assert!(sync(&root, &r2, false).is_err());
        drop(hold);
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build one", "rolled back");
        assert_eq!(std::fs::read(root.join("bin\\shader-replace\\a.dxil")).unwrap(), b"A1");
        assert!(root.join("bin\\shader-replace\\old\\b.dxil").is_file());
        assert_eq!(read_installed(&root).unwrap().build.sha256, "AA");
        // and the next try goes through
        assert_eq!(sync(&root, &r2, false).unwrap().build, "v1.3.1-duke-z");
        assert_eq!(std::fs::read(root.join("bin\\larp.exe")).unwrap(), b"MZ build two");
    }

    #[test]
    fn a_payload_may_not_write_user_data_or_dlls() {
        for (p, seed) in [("data\\x", false), ("cache\\a", false), ("logs\\play.log", false), ("game-dir.txt", false), ("options.ini", false), ("controls.ini", true), ("user.ps1", false), ("DUKE-LARP-XESS\\Installer\\duke.ps1", false), ("bin\\dlss\\nvngx_dlss.dll", false), ("bin\\SDL3.dll", false), ("bin\\xess\\x.txt", false), (INSTALLED, false), (".payload-new\\x", false)] {
            assert!(!may_write(p, seed), "{p}");
        }
        for (p, seed) in [("bin\\larp.exe", false), ("bin\\launch.ps1", false), ("bin\\shader-replace\\x.dxil", false), ("options.ini", true), ("BUILD.txt", false), ("LICENSES\\GPL-3.0.txt", false), ("database\\x", false)] {
            assert!(may_write(p, seed), "{p}");
        }
        assert_eq!(safe_rel("bin/larp.exe").as_deref(), Some("bin\\larp.exe"));
        for bad in ["", "\\x", "C:\\x", "..\\x", "bin\\..\\..\\x"] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        let t = Tmp::new("prot");
        let r = t.0.join("res");
        make_payload(&r, &[("bin\\larp.exe", b"x", false), ("data\\7952987A\\settings.ini", b"x", false)], "AA");
        assert!(load_payload(&r).unwrap_err().contains("data\\7952987A"));
    }

    #[test]
    fn the_root_is_inside_the_install_folder_and_only_warned_about() {
        assert_eq!(root_for(Path::new(r"C:\Users\u\AppData\Local\ShieldSix")), PathBuf::from(r"C:\Users\u\AppData\Local\ShieldSix\game"));
        assert!(!ROOT_DIR.to_ascii_lowercase().contains("larp"), "no LARP in a folder the user sees");
        let od = vec![r"c:\users\u\onedrive".to_string()];
        let ok = judge_root(Path::new(r"D:\Jogos\ShieldSix\game"), &od, Some(50_000), None);
        assert!(!ok.onedrive && !ok.brackets && !ok.low_space);
        assert!(judge_root(Path::new(r"C:\Users\u\OneDrive\Desktop\ShieldSix\game"), &od, None, None).onedrive);
        assert!(judge_root(Path::new(r"D:\OneDrive - Empresa\ShieldSix\game"), &[], None, None).onedrive);
        assert!(judge_root(Path::new(r"D:\Jogos [2]\ShieldSix\game"), &[], None, None).brackets);
        assert!(judge_root(Path::new(r"D:\S\game"), &[], Some(2000), None).low_space);
        // the cache on another disk: neither OneDrive nor the space of this disk matter any more
        let away = judge_root(Path::new(r"C:\Users\u\OneDrive\S\game"), &od, Some(2000), Some(r"E:\ShieldSix-cache".into()));
        assert!(!away.onedrive && !away.low_space && away.cache_away.is_some());
    }

    #[test]
    fn prefs_point_at_the_install_folder_and_keep_the_old_folder_for_saves() {
        use crate::prefs::Prefs;
        let root = Path::new(r"C:\Users\u\AppData\Local\ShieldSix\game");
        let old = Prefs { larp_dir: Some(r"D:\Larp".into()), onboarded: true, ..Prefs::default() };
        let (p, changed) = migrate_prefs(old, root);
        assert!(changed);
        assert_eq!(p.larp_dir.as_deref(), Some(r"C:\Users\u\AppData\Local\ShieldSix\game"));
        assert_eq!(p.legacy_larp_dir.as_deref(), Some(r"D:\Larp"));
        assert!(!p.onboarded, "the first-run steps open again, to bring the saves over");
        // already there (any case, trailing separator): unchanged
        let there = Prefs { larp_dir: Some(r"c:\users\u\appdata\local\shieldsix\GAME\".into()), onboarded: true, ..Prefs::default() };
        let (p, changed) = migrate_prefs(there.clone(), root);
        assert!(!changed && p == there);
        // a new install: pointed there, nothing legacy, the steps not marked done
        let (p, changed) = migrate_prefs(Prefs::default(), root);
        assert!(changed && p.legacy_larp_dir.is_none() && !p.onboarded && p.larp_dir.is_some());
        // a legacy folder already kept is not overwritten by a second migration
        let twice = Prefs { larp_dir: Some(r"E:\Outro".into()), legacy_larp_dir: Some(r"D:\Larp".into()), ..Prefs::default() };
        assert_eq!(migrate_prefs(twice, root).0.legacy_larp_dir.as_deref(), Some(r"D:\Larp"));
    }

    #[test]
    fn the_game_folder_comes_over_from_the_old_folder_only_when_the_root_has_none() {
        let base = std::env::temp_dir().join(format!("shieldsix-dist-gamedir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, root, game) = (base.join("old"), base.join("root"), base.join("gta"));
        for d in [&old, &root, &game] {
            std::fs::create_dir_all(d).unwrap();
        }
        // a real-looking dump (the carry runs the same deep check as the wizard)
        crate::onboard::fake_game_dir(&game);
        let line = format!("{}\r\n", game.display());
        std::fs::write(old.join("game-dir.txt"), &line).unwrap();
        let before = std::fs::read(old.join("game-dir.txt")).unwrap();
        assert!(carry_game_dir(&old, &root));
        assert_eq!(crate::onboard::read_game_dir(&root).as_deref(), Some(game.to_string_lossy().as_ref()));
        assert_eq!(std::fs::read(old.join("game-dir.txt")).unwrap(), before, "the old folder is only read");
        assert_eq!(std::fs::read_dir(&old).unwrap().count(), 1);
        // the root already names one: untouched
        std::fs::write(root.join("game-dir.txt"), "E:\\Outro\r\n").unwrap();
        assert!(!carry_game_dir(&old, &root));
        assert_eq!(crate::onboard::read_game_dir(&root).as_deref(), Some("E:\\Outro"));
        // the old file names a folder without the game: nothing written
        let _ = std::fs::remove_file(root.join("game-dir.txt"));
        std::fs::remove_file(game.join(crate::onboard::TITLE_EXE)).unwrap();
        assert!(!carry_game_dir(&old, &root));
        assert!(!root.join("game-dir.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn on_our_root_the_kit_shows_the_payload_build_and_refuses_swaps() {
        let inst = Installed {
            payload_sha256: "AA".into(),
            synced_at: "now".into(),
            build: PayloadBuild { id: "v1.3.1-duke-z".into(), stage: "Z".into(), sha256: "e03d".into(), ..Default::default() },
            build_line: String::new(),
            files: Vec::new(),
        };
        let mut st = crate::kit::KitStatus::default();
        kit_overlay(&mut st, &inst);
        assert!(st.dist);
        assert_eq!(st.native_stage.as_deref(), Some("Z"));
        assert_eq!(st.native_sha256.as_deref(), Some("E03D"));
        // a stage the kit itself recorded wins
        let mut kept = crate::kit::KitStatus { native_stage: Some("Y".into()), ..Default::default() };
        kit_overlay(&mut kept, &inst);
        assert_eq!(kept.native_stage.as_deref(), Some("Y"));
        // a folder that is not our root: no refusal
        assert!(refuses_swap(Path::new(r"Z:\nao-existe-shieldsix")).is_none());
    }

    #[test]
    fn the_uninstall_list_has_only_payload_files_and_their_folders_deepest_first() {
        let l = uninstall_list(&["bin\\larp.exe".into(), "bin\\shader-replace\\a\\x.dxil".into(), "BUILD.txt".into(), "data\\x".into(), "options.ini".into(), "..\\evil".into()]);
        let lines: Vec<&str> = l.lines().collect();
        assert_eq!(lines, vec!["bin\\larp.exe", "bin\\shader-replace\\a\\x.dxil", "BUILD.txt", "bin\\shader-replace\\a\\", "bin\\shader-replace\\", "bin\\"]);
        assert!(l.ends_with("\r\n"));
    }

    #[test]
    fn the_cache_moves_to_another_folder_and_back() {
        let t = Tmp::new("away");
        let root = t.0.join("ShieldSix\\game");
        std::fs::create_dir_all(root.join("cache\\shaders")).unwrap();
        std::fs::write(root.join("cache\\shaders\\s.bin"), vec![1u8; 2048]).unwrap();
        let other = t.0.join("D");
        std::fs::create_dir_all(&other).unwrap();
        assert!(move_cache(&root, &other, true).is_err(), "never with the game open");
        assert!(move_cache(&root, &root.join("x"), false).is_err());
        let m = move_cache(&root, &other, false).unwrap();
        assert_eq!(m.moved_files, 1);
        assert!(cache_target(&root).is_some());
        assert_eq!(std::fs::read(root.join("cache\\shaders\\s.bin")).unwrap().len(), 2048, "the game sees the cache through the junction");
        assert!(other.join(CACHE_AWAY).join("shaders\\s.bin").is_file());
        assert!(import_cache(&t.0, &root, false).is_err(), "no cache import over a moved cache");
        let b = restore_cache(&root, false).unwrap();
        assert_eq!(b.moved_files, 1);
        assert!(cache_target(&root).is_none());
        assert_eq!(std::fs::read(root.join("cache\\shaders\\s.bin")).unwrap().len(), 2048);
        assert!(!other.join(CACHE_AWAY).exists());
        assert!(!root.join(".cache-back").exists() && !root.join(".cache-moving").exists());
    }

    #[test]
    fn cache_is_copied_once_and_the_source_only_read() {
        let t = Tmp::new("cache");
        let other = t.0.join("other");
        std::fs::create_dir_all(other.join("cache\\dstorage")).unwrap();
        std::fs::write(other.join("cache\\dstorage\\t.bin"), vec![7u8; 4096]).unwrap();
        let root = t.0.join("root");
        std::fs::create_dir_all(root.join("cache")).unwrap();
        assert!(import_cache(&other, &root, true).is_err());
        let r = import_cache(&other, &root, false).unwrap();
        assert!(!r.skipped && r.copied_files == 1);
        assert_eq!(std::fs::read(root.join("cache\\dstorage\\t.bin")).unwrap().len(), 4096);
        assert!(other.join("cache\\dstorage\\t.bin").is_file(), "the other install keeps its cache");
        assert!(import_cache(&other, &root, false).unwrap().skipped, "a cache with files is never replaced");
        assert!(!root.join(".cache-importing").exists());
    }

    #[test]
    fn sums_are_read_by_name() {
        let s = format!("{}  payload.zip\n{} *MANIFEST.json\n", "a".repeat(64), "B".repeat(64));
        assert_eq!(sum_for(&s, "payload.zip"), Some("a".repeat(64)));
        assert_eq!(sum_for(&s, "manifest.json"), Some("b".repeat(64)));
        assert_eq!(sum_for(&s, "other"), None);
        assert_eq!(sum_for("xyz  payload.zip", "payload.zip"), None);
    }

    /// The payload this repository ships, when it was built (scripts\build-larp-payload.ps1): its
    /// hashes hold, its first line is ours, and it carries no DLL nor user data.
    #[test]
    fn the_shipped_payload_is_consistent() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("larp");
        if !dir.join("payload.zip").is_file() {
            return;
        }
        let (m, _) = load_payload(&dir).expect("shipped payload");
        assert!(m.build_line.starts_with(larp::DIST_LINE_PREFIX));
        assert!(!m.build_line.contains("LarpCity v"), "never named as an official LarpCity build: {}", m.build_line);
        // bin\shield.exe from 0.6.2 on; a payload built before carries bin\larp.exe
        assert!(m.files.iter().any(|f| larp::GAME_EXES.iter().any(|n| f.path.eq_ignore_ascii_case(&format!("bin\\{n}")))
            && f.sha256.eq_ignore_ascii_case(&m.build.sha256)));
        assert!(m.files.iter().any(|f| f.path.eq_ignore_ascii_case("bin\\launch.ps1")));
        assert!(m.files.iter().any(|f| f.path.eq_ignore_ascii_case("source\\changes.diff")));
        assert!(m.files.iter().all(|f| !f.path.to_ascii_lowercase().ends_with(".dll")));
    }
}
