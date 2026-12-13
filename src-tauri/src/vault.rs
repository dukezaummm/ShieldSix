//! The vault ("Cofre"): a copy of the kit folder and of the owner's settings
//! that matter, kept in %LOCALAPPDATA%\ShieldSix\cofre (or a folder chosen), so the setup
//! comes back on another PC with ShieldSix installed: the saved profile, and the settings the
//! profile does not manage (only after the owner confirms them). The restore writes only into
//! the build that came with the launcher (`<install>\game`), never into another folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kit::{self, ActionResult};
use crate::larp::{self, Larp};
use crate::prefs::{self, Prefs};

const MANIFEST: &str = "manifest.json";
const SNAPSHOT: &str = "snapshot.json";
const KIT_DIR: &str = "kit";
/// Diagnostics files older than this stay out of the vault.
const DIAG_DAYS: u64 = 30;
/// Settings the profile does not manage: restored only after the owner confirms.
pub const RESTORABLE: [&str; 3] = ["object_detail_distance", "upscaler_mode", "reflex"];
const SETTINGS_KEYS: [&str; 6] = ["upscaler", "upscaler_mode", "frame_generation", "frame_generator", "reflex", "object_detail_distance"];
const UNLOCKER_KEYS: [&str; 3] = ["xemfgStandalone", "xemfgFrames", "latencyPacing"];

static VAULT: Mutex<()> = Mutex::new(());
static BUSY: AtomicBool = AtomicBool::new(false);
static RESTORING: AtomicBool = AtomicBool::new(false);

/// True while a sync or a restore runs.
pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// True while a restore runs (the game may not start meanwhile).
pub fn restoring() -> bool {
    RESTORING.load(Ordering::SeqCst)
}

struct Flag(&'static AtomicBool);
impl Flag {
    fn set(f: &'static AtomicBool) -> Flag {
        f.store(true, Ordering::SeqCst);
        Flag(f)
    }
}
impl Drop for Flag {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

// ------------------------------------------------------------------ types

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct FileEntry {
    pub sha256: String,
    pub size: u64,
    /// Seconds since 1970 (the source file's last write).
    pub mtime: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Manifest {
    pub synced_at: String,
    pub larp_dir: String,
    pub bytes: u64,
    /// Path inside the kit folder (backslashes) to its entry.
    pub files: BTreeMap<String, FileEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    pub taken_at: String,
    pub larp_version: Option<String>,
    pub native_stage: Option<String>,
    pub native_sha256: Option<String>,
    pub profile: Option<String>,
    pub heap_mb: Option<u32>,
    /// data\<id>\settings.ini: upscaler, upscaler_mode, frame_generation, frame_generator, reflex, object_detail_distance.
    pub settings: BTreeMap<String, Option<String>>,
    /// data\<id>\menu_style.ini, every key.
    pub menu_style: BTreeMap<String, String>,
    /// options.ini: stream_budget.
    pub options: BTreeMap<String, Option<String>>,
    /// bin\RTXMFG-Universal.json: xemfgStandalone, xemfgFrames, latencyPacing.
    pub unlocker: BTreeMap<String, Value>,
    /// SHA-256 of bin\larp.exe and what it is (official, native, unknown); older snapshots have none.
    #[serde(default)]
    pub exe_sha256: Option<String>,
    #[serde(default)]
    pub build_kind: Option<crate::build_id::BuildKind>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct VaultStatus {
    pub dir: String,
    /// "prefs" (chosen), "exe" (beside the launcher) or "localappdata".
    pub source: String,
    pub writable: bool,
    pub last_sync: Option<String>,
    pub files: u32,
    pub bytes: u64,
    pub larp_dir: Option<String>,
    pub snapshot: Option<Snapshot>,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SyncResult {
    pub ok: bool,
    pub copied: u32,
    pub removed: u32,
    pub unchanged: u32,
    pub files: u32,
    pub bytes: u64,
    pub synced_at: String,
    pub dir: String,
    pub output: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Step {
    pub id: String,
    /// "ok", "warn", "fail" or "skip".
    pub status: String,
    pub text: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SettingDiff {
    pub key: String,
    pub current: Option<String>,
    pub saved: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RestoreReport {
    pub ok: bool,
    pub larp_dir: String,
    pub steps: Vec<Step>,
    pub settings_diff: Vec<SettingDiff>,
    pub heap_saved: Option<u32>,
    pub heap_current: Option<u32>,
    pub profile_applied: Option<String>,
    pub output: String,
}

// ------------------------------------------------------------------ where

fn writable(d: &Path) -> bool {
    if std::fs::create_dir_all(d).is_err() {
        return false;
    }
    let probe = d.join(format!(".shieldsix-probe-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// The vault folder and where it came from: the one chosen in the preferences, else
/// `%LOCALAPPDATA%\ShieldSix\cofre` (the same on every PC, whatever folder the launcher runs from).
/// A vault an older version kept beside the launcher (`<exe folder>\cofre`) is copied in once,
/// every file checked by hash ([`migrate`]); that old folder is never changed or deleted, and it
/// stays the vault while the copy cannot be made whole.
pub fn locate(p: &Prefs) -> (PathBuf, &'static str) {
    if let Some(d) = p.vault_dir.as_deref().filter(|d| !d.trim().is_empty()) {
        return (PathBuf::from(d.trim()), "prefs");
    }
    let legacy = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("cofre")));
    default_vault(&prefs::data_dir().join("cofre"), legacy.as_deref())
}

static MIGRATING: Mutex<()> = Mutex::new(());
/// Old vaults a copy was already tried from in this run (a failed copy is not retried on every call).
static MIGRATION_TRIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/'])),
    }
}

/// The default vault `new`, after copying in the old one at `legacy` when that has a vault and
/// `new` has none yet. Returns the old one ("exe") when the copy did not succeed.
pub fn default_vault(new: &Path, legacy: Option<&Path>) -> (PathBuf, &'static str) {
    let Some(old) = legacy.filter(|o| !same_dir(o, new) && load_manifest(o).is_some()) else {
        return (new.to_path_buf(), "localappdata");
    };
    let _g = MIGRATING.lock().unwrap_or_else(|p| p.into_inner());
    if load_manifest(new).is_some() {
        return (new.to_path_buf(), "localappdata");
    }
    let first = MIGRATION_TRIED.lock().map(|mut t| {
        let seen = t.iter().any(|x| x == old);
        if !seen {
            t.push(old.to_path_buf());
        }
        !seen
    });
    if first.unwrap_or(false) && migrate(old, new).is_ok() {
        return (new.to_path_buf(), "localappdata");
    }
    (old.to_path_buf(), "exe")
}

/// Copies the vault at `old` into `new`, file by file, each copy read back and checked against
/// its source by SHA-256, through a side folder renamed into place only when whole. `old` is only
/// read. Something already at `new` (a vault without manifest, left by a cut copy) is moved aside,
/// not deleted. Returns the number of files copied.
pub fn migrate(old: &Path, new: &Path) -> Result<u32, String> {
    let parent = new.parent().ok_or("pasta do cofre sem pasta acima")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("nao consegui criar {}: {e}", parent.display()))?;
    let stage = parent.join(format!("cofre.copiando-{}", std::process::id()));
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(|e| format!("nao consegui limpar a copia anterior: {e}"))?;
    }
    let mut files = Vec::new();
    let mut bad = Vec::new();
    walk(old, old, &mut files, &mut bad);
    if !bad.is_empty() {
        // a copy missing what could not be read would not be the whole vault: the old one stays in use
        return Err(format!("nao consegui ler tudo no cofre antigo ({})", bad.join(", ")));
    }
    let mut copied = 0u32;
    let result = (|| -> Result<(), String> {
        for (rel, _) in &files {
            let name = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with(".shieldsix-probe") || name.contains(".shieldsix-part-") {
                continue;
            }
            let from = old.join(rel);
            let to = stage.join(rel);
            copy_file(&from, &to)?;
            let a = larp::sha256_file(&from).map_err(|e| format!("nao consegui ler {}: {e}", from.display()))?;
            let b = larp::sha256_file(&to).map_err(|e| format!("nao consegui ler {}: {e}", to.display()))?;
            if a != b {
                return Err(format!("a copia de {} saiu diferente do original", rel.display()));
            }
            copied += 1;
        }
        if load_manifest(&stage).is_none() {
            return Err("a copia do cofre ficou sem manifest.json".into());
        }
        let note = format!("Copiado de {} em {} ({copied} arquivos, conferidos por SHA-256). A pasta antiga nao foi alterada.\r\n", old.display(), now_iso());
        std::fs::write(stage.join("MIGRADO.txt"), note).map_err(|e| e.to_string())?;
        if new.exists() {
            let aside = parent.join(format!("cofre.anterior-{}", chrono::Local::now().format("%Y%m%d-%H%M%S")));
            std::fs::rename(new, &aside).map_err(|e| format!("nao consegui afastar {}: {e}", new.display()))?;
        }
        std::fs::rename(&stage, new).map_err(|e| format!("nao consegui gravar {}: {e}", new.display()))
    })();
    if let Err(e) = result {
        // only the side folder this copy made goes away; the old vault is untouched
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    Ok(copied)
}

fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn mtime(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    let t = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

pub fn load_manifest(vault: &Path) -> Option<Manifest> {
    read_json(&vault.join(MANIFEST))
}

pub fn load_snapshot(vault: &Path) -> Option<Snapshot> {
    read_json(&vault.join(SNAPSHOT))
}

pub fn status() -> VaultStatus {
    let p = prefs::load();
    let (dir, source) = locate(&p);
    let w = writable(&dir);
    let m = load_manifest(&dir);
    VaultStatus {
        dir: dir.to_string_lossy().into_owned(),
        source: source.into(),
        writable: w,
        last_sync: m.as_ref().map(|m| m.synced_at.clone()),
        files: m.as_ref().map(|m| m.files.len() as u32).unwrap_or(0),
        bytes: m.as_ref().map(|m| m.bytes).unwrap_or(0),
        larp_dir: m.as_ref().map(|m| m.larp_dir.clone()),
        snapshot: load_snapshot(&dir),
        busy: busy(),
        error: (!w).then(|| format!("A pasta do cofre nao aceita gravacao: {}", dir.display())),
    }
}

// ------------------------------------------------------------------ what goes in

/// `yyyymmdd-hhmmss`, the name of a kit backup folder.
fn is_stamp(s: &str) -> bool {
    s.len() == 15 && s.as_bytes()[8] == b'-' && s.chars().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
}

/// What the kit's records say must be kept: the first backup and the baseline audit.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Keep {
    pub first_backup: Option<String>,
    pub baseline: Option<String>,
}

pub fn keep_of(kit_dir: &Path) -> Keep {
    let st: Option<Value> = read_json(&kit_dir.join("Backups").join("state.json"));
    let get = |k: &str| st.as_ref().and_then(|v| v.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let mut first_backup = get("originalBackup");
    if first_backup.is_none() {
        // No record: the oldest stamp folder is the first.
        let mut stamps: Vec<String> = std::fs::read_dir(kit_dir.join("Backups"))
            .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| is_stamp(n)).collect())
            .unwrap_or_default();
        stamps.sort();
        first_backup = stamps.into_iter().next();
    }
    Keep { first_backup, baseline: get("baseline") }
}

/// Whether a file of the kit (path relative to the kit folder) stays out of the vault.
pub fn excluded(rel: &Path, file_mtime: u64, now: u64, keep: &Keep) -> bool {
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let Some(top) = parts.first() else { return true };
    let name = parts.last().cloned().unwrap_or_default();
    if name.ends_with(".duke-new") || name.starts_with(".shieldsix-probe") {
        return true;
    }
    if top.eq_ignore_ascii_case("Backups") && parts.len() > 2 && is_stamp(&parts[1]) {
        return keep.first_backup.as_deref() != Some(parts[1].as_str());
    }
    if top.eq_ignore_ascii_case("Diagnostics") {
        let old = now.saturating_sub(file_mtime) > DIAG_DAYS * 24 * 3600;
        return old && keep.baseline.as_deref() != Some(name.as_str());
    }
    false
}

/// Every file under `dir`; what could not be read (a folder, an entry, a file's metadata) goes to
/// `bad` as its key relative to `base` ("" for `base` itself), so it is not taken as deleted.
fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, std::fs::Metadata)>, bad: &mut Vec<String>) {
    let key = |p: &Path| p.strip_prefix(base).map(rel_key).unwrap_or_default();
    let Ok(rd) = std::fs::read_dir(dir) else {
        bad.push(key(dir));
        return;
    };
    for e in rd {
        let Ok(e) = e else {
            // an entry Windows would not list: the whole folder is unsure
            bad.push(key(dir));
            continue;
        };
        let p = e.path();
        let Ok(ft) = e.file_type() else {
            bad.push(key(&p));
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(&p, base, out, bad);
        } else {
            match (p.strip_prefix(base), e.metadata()) {
                (Ok(r), Ok(m)) => out.push((r.to_path_buf(), m)),
                _ => bad.push(key(&p)),
            }
        }
    }
}

/// `k` is `b` or inside it ("" is the whole kit). Keys use '\', compared without case (Windows).
fn under(k: &str, b: &str) -> bool {
    if b.is_empty() {
        return true;
    }
    let (k, b) = (k.to_lowercase(), b.to_lowercase());
    k == b || k.starts_with(&format!("{b}\\"))
}

fn rel_key(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("\\")
}

/// Copies through a temporary name, so a cut copy never looks whole.
fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("nao consegui criar {}: {e}", p.display()))?;
    }
    let tmp = to.with_extension(format!("shieldsix-part-{}", std::process::id()));
    std::fs::copy(from, &tmp).map_err(|e| format!("nao consegui copiar {}: {e}", from.display()))?;
    let _ = std::fs::remove_file(to);
    std::fs::rename(&tmp, to).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("nao consegui gravar {}: {e}", to.display())
    })
}

/// Mirrors `kit_dir` into `vault\kit`, copying only what changed. Pure file
/// work (no PowerShell), so it can be tested on a temporary folder.
pub fn mirror(kit_dir: &Path, vault: &Path, old: &Manifest, now: u64) -> Result<(Manifest, u32, u32, u32), String> {
    let mut found = Vec::new();
    let mut bad = Vec::new();
    walk(kit_dir, kit_dir, &mut found, &mut bad);
    mirror_found(kit_dir, vault, old, now, found, &bad)
}

/// [`mirror`] over a walk already done; `bad` = what could not be read (kept as it was in the vault).
fn mirror_found(kit_dir: &Path, vault: &Path, old: &Manifest, now: u64, found: Vec<(PathBuf, std::fs::Metadata)>, bad: &[String]) -> Result<(Manifest, u32, u32, u32), String> {
    let keep = keep_of(kit_dir);
    let dest_root = vault.join(KIT_DIR);
    let mut files = BTreeMap::new();
    let (mut copied, mut unchanged, mut removed) = (0u32, 0u32, 0u32);
    let mut bytes = 0u64;
    for (rel, meta) in found {
        let mt = mtime(&meta);
        if excluded(&rel, mt, now, &keep) {
            continue;
        }
        let key = rel_key(&rel);
        let dest = dest_root.join(&rel);
        let size = meta.len();
        let dest_size = std::fs::metadata(&dest).map(|m| m.len()).ok();
        let entry = match old.files.get(&key) {
            Some(e) if e.size == size && e.mtime == mt && dest_size == Some(size) => {
                unchanged += 1;
                e.clone()
            }
            prev => {
                let sha = larp::sha256_file(&kit_dir.join(&rel)).map_err(|e| format!("nao consegui ler {key}: {e}"))?;
                if prev.is_some_and(|p| p.sha256 == sha) && dest_size == Some(size) {
                    unchanged += 1;
                } else {
                    copy_file(&kit_dir.join(&rel), &dest)?;
                    copied += 1;
                }
                FileEntry { sha256: sha, size, mtime: mt }
            }
        };
        bytes += entry.size;
        files.insert(key, entry);
    }
    // What could not be read is not "gone": its vault copy and manifest entry stay as they were.
    let unsure: Vec<(String, FileEntry)> =
        old.files.iter().filter(|(k, _)| !files.contains_key(*k) && bad.iter().any(|b| under(k, b))).map(|(k, e)| (k.clone(), e.clone())).collect();
    for (k, e) in unsure {
        bytes += e.size;
        files.insert(k, e);
    }
    // What left the kit (or is excluded now) leaves the vault copy too.
    for k in old.files.keys().filter(|k| !files.contains_key(*k)) {
        if let Some(rel) = crate::update::safe_entry(k) {
            if std::fs::remove_file(dest_root.join(rel)).is_ok() {
                removed += 1;
            }
        }
    }
    Ok((Manifest { synced_at: now_iso(), larp_dir: String::new(), bytes, files }, copied, unchanged, removed))
}

// ------------------------------------------------------------------ the owner's settings

/// The game's settings.ini: the newest data\<id>\settings.ini.
pub fn settings_file(larp: &Larp) -> Option<PathBuf> {
    let rd = std::fs::read_dir(larp.root.join("data")).ok()?;
    rd.flatten()
        .map(|e| e.path().join("settings.ini"))
        .filter(|p| p.is_file())
        .max_by_key(|p| std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH))
}

/// `key = value` pairs of an ini text (first one of each key wins).
pub fn ini_pairs(text: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        let t = l.trim().trim_start_matches('\u{feff}');
        if t.is_empty() || t.starts_with([';', '#', '[']) {
            continue;
        }
        if let Some((k, val)) = t.split_once('=') {
            let k = k.trim().to_string();
            if !k.is_empty() && !v.iter().any(|(x, _)| *x == k) {
                v.push((k, val.trim().to_string()));
            }
        }
    }
    v
}

fn ini_value(path: &Path, key: &str) -> Option<String> {
    let t = std::fs::read_to_string(path).ok()?;
    ini_pairs(&t).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The settings that matter, read from the LARP folder (and, for profile,
/// heap and native build, from the kit's status when it answers).
pub fn snapshot(larp: &Larp) -> Snapshot {
    let mut s = Snapshot { taken_at: now_iso(), ..Snapshot::default() };
    let (_, native) = larp::installed(larp);
    // the version of the build by its hash; a build of unknown origin keeps none (BUILD.txt alone is not trusted)
    let id = crate::build_id::identify(larp);
    s.larp_version = id.trusted_version().map(str::to_string);
    s.exe_sha256 = id.sha256.clone();
    s.build_kind = Some(id.kind);
    if let Some(n) = native {
        s.native_stage = Some(n.stage);
        s.native_sha256 = Some(n.sha256);
    }
    if let Ok((st, _)) = kit::status(larp) {
        s.profile = st.profile;
        s.heap_mb = st.heap_mb;
        if s.native_stage.is_none() {
            s.native_stage = st.native_stage;
        }
    }
    if let Some(f) = settings_file(larp) {
        let pairs = std::fs::read_to_string(&f).map(|t| ini_pairs(&t)).unwrap_or_default();
        for k in SETTINGS_KEYS {
            s.settings.insert(k.to_string(), pairs.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()));
        }
        if let Ok(t) = std::fs::read_to_string(f.with_file_name("menu_style.ini")) {
            s.menu_style = ini_pairs(&t).into_iter().collect();
        }
    }
    s.options.insert("stream_budget".into(), ini_value(&larp.root.join("options.ini"), "stream_budget"));
    let unl: Option<Value> = read_json(&larp.bin().join("RTXMFG-Universal.json"));
    for k in UNLOCKER_KEYS {
        if let Some(v) = unl.as_ref().and_then(|u| u.get(k)) {
            s.unlocker.insert(k.to_string(), v.clone());
        }
    }
    s
}

// ------------------------------------------------------------------ sync

/// Copies the kit and the settings into the vault (only what changed).
pub fn sync(larp: &Larp, emit: &(dyn Fn(String) + Sync)) -> Result<SyncResult, String> {
    let _v = VAULT.try_lock().map_err(|_| "O cofre ja esta sendo sincronizado ou restaurado.")?;
    if !larp.kit_found() {
        return Err("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.".into());
    }
    let _held = kit::hold().ok_or("Outra acao do kit ainda esta rodando. Espere ela terminar.")?;
    let _flag = Flag::set(&BUSY);
    let (dir, _) = locate(&prefs::load());
    if !writable(&dir) {
        return Err(format!("A pasta do cofre nao aceita gravacao: {}", dir.display()));
    }
    let mut out = String::new();
    let mut say = |l: String| {
        out.push_str(&l);
        out.push('\n');
        emit(l);
    };
    say(format!("Cofre: {}", dir.display()));
    let old = load_manifest(&dir).unwrap_or_default();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (mut m, copied, unchanged, removed) = mirror(&larp.kit(), &dir, &old, now)?;
    m.larp_dir = larp.root.to_string_lossy().into_owned();
    say(format!("{copied} arquivos copiados, {unchanged} iguais, {removed} retirados ({} arquivos, {} MB).", m.files.len(), m.bytes / (1024 * 1024)));
    let snap = snapshot(larp);
    say(format!(
        "Ajustes guardados: perfil {}, versão {}, heap {}.",
        snap.profile.as_deref().unwrap_or("-"),
        snap.larp_version.as_deref().unwrap_or("-"),
        snap.heap_mb.map(|h| format!("{h} MB")).unwrap_or_else(|| "-".into())
    ));
    prefs::write_atomic(&dir.join(SNAPSHOT), serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?.as_bytes())?;
    prefs::write_atomic(&dir.join(MANIFEST), serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?.as_bytes())?;
    say("Cofre em dia.".into());
    Ok(SyncResult {
        ok: true,
        copied,
        removed,
        unchanged,
        files: m.files.len() as u32,
        bytes: m.bytes,
        synced_at: m.synced_at.clone(),
        dir: dir.to_string_lossy().into_owned(),
        output: out,
    })
}

/// Whether the daily sync is due (none yet, or the last one a day old).
pub fn due() -> bool {
    let (dir, _) = locate(&prefs::load());
    let Some(m) = load_manifest(&dir) else { return true };
    let Ok(t) = chrono::NaiveDateTime::parse_from_str(&m.synced_at, "%Y-%m-%dT%H:%M:%S") else { return true };
    chrono::Local::now().naive_local().signed_duration_since(t) > chrono::Duration::hours(24)
}

// ------------------------------------------------------------------ restore

/// Refused restore target: the vault restores only into the build that came with this launcher.
pub const ONLY_ROOT: &str = "O cofre restaura so na pasta do jogo que veio com o ShieldSix: nao ha outra pasta para escolher.";

/// Whether `target` is the build folder of this launcher (`root`, `<install>\game`): the same gate
/// as `set_larp_dir`. Other installs are only read, never written.
pub fn check_target(target: &Path, root: Option<&Path>) -> Result<(), String> {
    if root.is_some_and(|r| crate::dist::is_root(target) && crate::dist::same_dir(r, target)) {
        Ok(())
    } else {
        Err(ONLY_ROOT.into())
    }
}

/// The build folder of this launcher, when it is there: the only folder the vault restores into.
pub fn restore_root() -> Result<PathBuf, String> {
    crate::dist::install_root().filter(|r| crate::dist::is_root(r)).ok_or_else(|| ONLY_ROOT.to_string())
}

/// The native build to install on a PC whose official exe has hash `exe_sha`:
/// one made for that exe, the saved stage first, else the most complete (C before A).
#[cfg(test)]
pub fn pick_stage(manifests: &[(String, larp::NativeBuild)], exe_sha: &str, saved: Option<&str>) -> Option<String> {
    kit::pick_native(manifests, exe_sha, saved).map(|(_, stage)| stage)
}

/// The profile to apply: the saved one when available, else 7, then 6, then 5.
pub fn pick_profile(profiles: &[kit::Profile], saved: Option<&str>) -> Option<String> {
    if let Some(p) = saved.and_then(|s| profiles.iter().find(|p| p.id == s && p.available)) {
        return Some(p.id.clone());
    }
    ["7-", "6-", "5-"].iter().find_map(|pre| profiles.iter().find(|p| p.id.starts_with(pre) && p.available).map(|p| p.id.clone()))
}

/// Saved values of the restorable keys that differ from the target's.
pub fn settings_diff(saved: &Snapshot, current_ini: &str) -> Vec<SettingDiff> {
    let cur = ini_pairs(current_ini);
    RESTORABLE
        .iter()
        .filter_map(|k| {
            let s = saved.settings.get(*k).cloned().flatten()?;
            let c = cur.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
            (c.as_deref() != Some(s.as_str()) && valid_value(&s)).then(|| SettingDiff { key: k.to_string(), current: c, saved: s })
        })
        .collect()
}

fn valid_value(v: &str) -> bool {
    !v.is_empty() && v.len() <= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Rewrites the `key = value` lines named in `set` (only lines already there), keeping the rest byte for byte.
pub fn edit_ini(text: &str, set: &[(String, String)]) -> (String, Vec<String>) {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut done: Vec<String> = Vec::new();
    let lines: Vec<String> = text
        .split(nl)
        .map(|l| {
            let t = l.trim();
            if t.starts_with([';', '#', '[']) {
                return l.to_string();
            }
            if let Some((k, _)) = t.split_once('=') {
                let k = k.trim();
                if let Some((_, v)) = set.iter().find(|(x, _)| x == k) {
                    if !done.iter().any(|d| d == k) {
                        done.push(k.to_string());
                        let indent: String = l.chars().take_while(|c| c.is_whitespace()).collect();
                        return format!("{indent}{k} = {v}");
                    }
                }
            }
            l.to_string()
        })
        .collect();
    (lines.join(nl), done)
}

pub fn restore(target: &Path, emit: &(dyn Fn(String) + Sync)) -> Result<RestoreReport, String> {
    restore_in(target, crate::dist::install_root().as_deref(), emit)
}

/// Brings the saved setup back into the build that came with the launcher (`root`): the saved
/// profile, then the saved settings (listed, written only after the owner confirms) and the driver
/// heap (offered). Nothing else is written: no kit files are copied (the kit comes with the
/// launcher), no setup or exe swap runs, and the launcher's game folder is not changed.
pub fn restore_in(target: &Path, root: Option<&Path>, emit: &(dyn Fn(String) + Sync)) -> Result<RestoreReport, String> {
    check_target(target, root)?;
    let _v = VAULT.try_lock().map_err(|_| "O cofre ja esta sendo sincronizado ou restaurado.")?;
    let l = Larp::new(target);
    if !l.kit_found() {
        return Err("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.".into());
    }
    if kit::game_running() {
        return Err("Feche o jogo antes de restaurar.".into());
    }
    let held = kit::hold().ok_or("Outra acao do ShieldSix ainda esta rodando. Espere ela terminar.")?;
    let (dir, _) = locate(&prefs::load());
    load_manifest(&dir).ok_or("O cofre esta vazio: salve no outro PC primeiro.")?;
    let snap = load_snapshot(&dir).unwrap_or_default();
    let _flag = Flag::set(&BUSY);
    let _restoring = Flag::set(&RESTORING);
    let mut rep = RestoreReport {
        ok: true,
        larp_dir: target.to_string_lossy().into_owned(),
        steps: Vec::new(),
        settings_diff: Vec::new(),
        heap_saved: snap.heap_mb,
        heap_current: None,
        profile_applied: None,
        output: String::new(),
    };
    let log = std::sync::Mutex::new(String::new());
    let say = |s: String| {
        if let Ok(mut o) = log.lock() {
            o.push_str(&s);
            o.push('\n');
        }
        emit(s);
    };
    let step = |rep: &mut RestoreReport, id: &str, status: &str, text: String| {
        say(format!("[{status}] {text}"));
        rep.steps.push(Step { id: id.into(), status: status.into(), text });
    };

    // 1. The profile.
    say("=== 1/3 perfil".into());
    match kit::status(&l) {
        Ok((ks, profiles)) => {
            rep.heap_current = ks.heap_mb;
            match pick_profile(&profiles, snap.profile.as_deref()) {
                Some(id) => {
                    let r = kit::apply_profile_held(&l, &id, &say, &held);
                    let saved = snap.profile.as_deref() == Some(id.as_str());
                    if r.outcome != kit::Outcome::Fail {
                        rep.profile_applied = Some(id.clone());
                        let why = if saved { "o mesmo do cofre" } else { "o melhor disponivel neste PC" };
                        let st = if saved && r.outcome == kit::Outcome::Ok { "ok" } else { "warn" };
                        let rest = r.note.as_deref().map(|n| format!(" Falta um passo: {n}")).unwrap_or_default();
                        step(&mut rep, "profile", st, format!("Perfil {id} aplicado ({why}).{rest}"));
                    } else {
                        step(&mut rep, "profile", "fail", format!("Perfil {id} nao aplicou (codigo {}).", r.exit_code.map(|c| c.to_string()).unwrap_or("?".into())));
                    }
                }
                None => step(&mut rep, "profile", "warn", "Nenhum dos perfis 7, 6 ou 5 roda neste PC.".into()),
            }
        }
        Err(e) => step(&mut rep, "profile", "fail", format!("Nao consegui ler os perfis: {e}")),
    }

    // 2. Settings the profile does not manage: only listed here, written after the owner confirms.
    say("=== 2/3 ajustes salvos".into());
    let cur = settings_file(&l).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    rep.settings_diff = settings_diff(&snap, &cur);
    if cur.is_empty() {
        step(&mut rep, "settings", "skip", "O jogo ainda nao criou o settings.ini: abra o jogo uma vez e restaure de novo.".into());
    } else if rep.settings_diff.is_empty() {
        step(&mut rep, "settings", "ok", "Distancia de objetos, modo do upscaler e latencia ja estao como no cofre.".into());
    } else {
        let n = rep.settings_diff.len();
        step(&mut rep, "settings", "warn", format!("{n} valores diferentes do cofre esperam sua confirmacao."));
    }

    // 3. Driver heap: offered, never set here (it asks for administrator).
    say("=== 3/3 heap do driver".into());
    match (rep.heap_saved, rep.heap_current) {
        (Some(a), Some(b)) if a != b => step(&mut rep, "heap", "warn", format!("Heap do driver {b} MB aqui, {a} MB no cofre: use o botao do heap.")),
        (Some(a), _) => step(&mut rep, "heap", "ok", format!("Heap do driver {a} MB, como no cofre.")),
        _ => step(&mut rep, "heap", "skip", "O cofre nao guarda o heap.".into()),
    }
    drop(held);
    rep.ok = !rep.steps.iter().any(|s| s.status == "fail");
    rep.output = log.into_inner().unwrap_or_default();
    Ok(rep)
}

/// Writes the confirmed saved values (only the restorable keys) into the target's settings.ini.
pub fn apply_settings(target: &Path, keys: &[String], emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    apply_settings_in(target, crate::dist::install_root().as_deref(), keys, emit)
}

/// As [`apply_settings`], with the launcher's build folder given (`root`): any other folder is refused.
pub fn apply_settings_in(target: &Path, root: Option<&Path>, keys: &[String], emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    let run = || -> Result<ActionResult, String> {
        check_target(target, root)?;
        if kit::game_running() {
            return Err("Feche o jogo antes: o jogo regrava as configurações ao sair.".into());
        }
        let _held = kit::hold().ok_or("Outra acao do ShieldSix ainda esta rodando. Espere ela terminar.")?;
        let (dir, _) = locate(&prefs::load());
        let snap = load_snapshot(&dir).ok_or("O cofre nao tem os ajustes salvos.")?;
        let l = Larp::new(target);
        let f = settings_file(&l).ok_or("Ainda nao ha settings.ini nesta pasta.")?;
        let text = std::fs::read_to_string(&f).map_err(|e| format!("nao consegui ler {}: {e}", f.display()))?;
        let set: Vec<(String, String)> = settings_diff(&snap, &text).into_iter().filter(|d| keys.contains(&d.key)).map(|d| (d.key, d.saved)).collect();
        if set.is_empty() {
            return Ok(ActionResult::done(true, Some(0), "Nada a mudar.".into()));
        }
        let backup = prefs::data_dir().join("cofre-backups").join(format!("settings-{}.ini", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        std::fs::create_dir_all(backup.parent().ok_or("pasta invalida")?).map_err(|e| e.to_string())?;
        std::fs::copy(&f, &backup).map_err(|e| format!("nao consegui guardar uma copia do settings.ini: {e}"))?;
        let (new, done) = edit_ini(&text, &set);
        prefs::write_atomic(&f, new.as_bytes())?;
        let mut out = String::new();
        for (k, v) in set.iter().filter(|(k, _)| done.contains(k)) {
            let l = format!("{k} = {v}");
            emit(l.clone());
            out.push_str(&l);
            out.push('\n');
        }
        let l = "Ajustes gravados (uma copia dos anteriores foi guardada).".to_string();
        emit(l.clone());
        out.push_str(&l);
        Ok(ActionResult::done(true, Some(0), out))
    };
    run().unwrap_or_else(|e| {
        emit(e.clone());
        ActionResult::refused(e)
    })
}

/// The daily run: once the game is closed and nothing else runs.
pub fn daily_loop() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(120));
        loop {
            let ready = !kit::game_running() && !kit::rebuilding() && !busy();
            if ready && due() {
                if let Some(l) = larp::resolve(prefs::load().larp_dir.as_deref()).filter(|l| l.kit_found()) {
                    let _ = sync(&l, &|_| {});
                }
            }
            std::thread::sleep(Duration::from_secs(30 * 60));
        }
    });
}

/// The background sync of [`sync_soon`]: one at a time; changes while it waits or runs ask for one more.
#[derive(Default, Debug, PartialEq)]
struct Soon {
    scheduled: bool,
    again: bool,
}

static SOON: Mutex<Soon> = Mutex::new(Soon { scheduled: false, again: false });

/// A change asks for a sync: true when a new background thread is to run it (none is scheduled).
fn soon_enter(s: &mut Soon) -> bool {
    if s.scheduled {
        s.again = true;
        return false;
    }
    s.scheduled = true;
    true
}

/// The thread's sync ended: true when another change came meanwhile (it runs once more).
fn soon_leave(s: &mut Soon) -> bool {
    if s.again {
        s.again = false;
        return true;
    }
    s.scheduled = false;
    false
}

/// The thread died (a panic in the sync): nothing is scheduled any more, so the next change starts
/// a new thread instead of waiting on a dead one.
fn soon_abort(s: &mut Soon) {
    s.scheduled = false;
    s.again = false;
}

fn soon_lock() -> std::sync::MutexGuard<'static, Soon> {
    SOON.lock().unwrap_or_else(|p| p.into_inner())
}

/// Lives in the background thread: a panic unwinding through it frees [`SOON`] ([`soon_abort`]).
struct SoonThread;

impl Drop for SoonThread {
    fn drop(&mut self) {
        if std::thread::panicking() {
            soon_abort(&mut soon_lock());
        }
    }
}

/// After a profile change or a native install that worked: one sync in the background. Many
/// changes in a row make one sync (and one more if a change came while it ran), not one each.
pub fn sync_soon() {
    if !soon_enter(&mut soon_lock()) {
        return;
    }
    std::thread::spawn(|| loop {
        let _alive = SoonThread;
        std::thread::sleep(Duration::from_secs(2));
        soon_lock().again = false;
        if let Some(l) = larp::resolve(prefs::load().larp_dir.as_deref()).filter(|l| l.kit_found()) {
            for _ in 0..10 {
                match sync(&l, &|_| {}) {
                    Err(e) if e.contains("Outra acao") || e.contains("ja esta") => std::thread::sleep(Duration::from_secs(30)),
                    _ => break,
                }
            }
        }
        if !soon_leave(&mut soon_lock()) {
            return;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_changes_make_one_background_sync() {
        let mut s = Soon::default();
        // the first change starts a thread; the next ones only ask for one more run
        assert!(soon_enter(&mut s));
        assert!(!soon_enter(&mut s));
        assert!(!soon_enter(&mut s));
        // the thread's run ends with a change pending: it runs once more, still the only thread
        assert!(soon_leave(&mut s));
        assert!(s.scheduled);
        assert!(!soon_enter(&mut s));
        assert!(soon_leave(&mut s));
        // nothing pending: the thread ends and the next change starts a new one
        assert!(!soon_leave(&mut s));
        assert_eq!(s, Soon::default());
        assert!(soon_enter(&mut s));
    }

    #[test]
    fn a_background_sync_that_died_lets_the_next_change_start_a_new_one() {
        let mut s = Soon::default();
        assert!(soon_enter(&mut s));
        assert!(!soon_enter(&mut s));
        // the thread panicked inside sync: soon_leave never ran, the guard freed the state
        soon_abort(&mut s);
        assert_eq!(s, Soon::default());
        assert!(soon_enter(&mut s), "a new thread runs the next change");
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-vault-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: &Path, b: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    #[test]
    fn old_vault_beside_the_exe_is_copied_in_and_kept() {
        let base = tmp("migrate");
        let old = base.join("exe").join("cofre");
        let new = base.join("Local").join("ShieldSix").join("cofre");
        put(&old.join("manifest.json"), br#"{"synced_at":"2026-12-01T10:00:00","larp_dir":"X","bytes":4,"files":{}}"#);
        put(&old.join("snapshot.json"), b"{}");
        put(&old.join("kit").join("Installer").join("duke.ps1"), b"duke");
        put(&old.join("kit").join("XeSS").join("big.dll"), &vec![7u8; 300_000]);
        put(&old.join(".shieldsix-probe-1"), b"ok");
        let before: Vec<(PathBuf, String)> = {
            let mut f = Vec::new();
            walk(&old, &old, &mut f, &mut Vec::new());
            f.into_iter().map(|(r, _)| (r.clone(), larp::sha256_file(&old.join(r)).unwrap())).collect()
        };
        // no vault there yet: copied in, every file the same
        assert_eq!(default_vault(&new, Some(&old)), (new.clone(), "localappdata"));
        for (r, sha) in &before {
            if r.to_string_lossy().starts_with(".shieldsix-probe") {
                assert!(!new.join(r).exists());
                continue;
            }
            assert_eq!(&larp::sha256_file(&new.join(r)).unwrap(), sha, "{}", r.display());
            // the old vault is left exactly as it was
            assert_eq!(&larp::sha256_file(&old.join(r)).unwrap(), sha);
        }
        assert!(new.join("MIGRADO.txt").is_file());
        assert!(!base.join("Local").join("ShieldSix").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("cofre.copiando")));
        // a second call changes nothing
        std::fs::write(new.join("kit").join("Installer").join("duke.ps1"), b"synced later").unwrap();
        assert_eq!(default_vault(&new, Some(&old)).0, new);
        assert_eq!(std::fs::read(new.join("kit").join("Installer").join("duke.ps1")).unwrap(), b"synced later");
        assert_eq!(std::fs::read(old.join("kit").join("Installer").join("duke.ps1")).unwrap(), b"duke");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn vault_location_without_an_old_one() {
        let base = tmp("locate");
        let new = base.join("Local").join("cofre");
        // no old vault, or an old folder without a manifest: the per-user folder
        assert_eq!(default_vault(&new, None), (new.clone(), "localappdata"));
        std::fs::create_dir_all(base.join("exe").join("cofre")).unwrap();
        assert_eq!(default_vault(&new, Some(&base.join("exe").join("cofre"))), (new.clone(), "localappdata"));
        // the same folder twice is not copied onto itself
        put(&new.join("manifest.json"), br#"{"synced_at":"x","larp_dir":"","bytes":0,"files":{}}"#);
        assert_eq!(default_vault(&new, Some(&new)), (new.clone(), "localappdata"));
        // a half-made folder at the new place is moved aside, not deleted
        let new2 = base.join("Local2").join("cofre");
        put(&new2.join("leftover.txt"), b"x");
        let old = base.join("old").join("cofre");
        put(&old.join("manifest.json"), br#"{"synced_at":"x","larp_dir":"","bytes":0,"files":{}}"#);
        migrate(&old, &new2).unwrap();
        assert!(new2.join("manifest.json").is_file() && !new2.join("leftover.txt").exists());
        let aside = base.join("Local2").read_dir().unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("cofre.anterior-")).unwrap();
        assert!(aside.path().join("leftover.txt").is_file());
        // a vault in the preferences wins
        let p = Prefs { vault_dir: Some(base.join("x").to_string_lossy().into_owned()), ..Prefs::default() };
        assert_eq!(locate(&p).1, "prefs");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn exclusions() {
        let keep = Keep { first_backup: Some("20261209-033019".into()), baseline: Some("audit-20261209-071433.json".into()) };
        let now = 100 * 24 * 3600;
        let old = 10;
        let p = |s: &str| PathBuf::from(s);
        assert!(!excluded(&p("Backups\\20261209-033019\\options.ini"), old, now, &keep));
        assert!(excluded(&p("Backups\\20261209-060800\\options.ini"), now, now, &keep));
        assert!(!excluded(&p("Backups\\larp-exe-original\\486050EC3B81A468\\larp.exe"), old, now, &keep));
        assert!(!excluded(&p("Backups\\state.json"), old, now, &keep));
        assert!(!excluded(&p("Backups\\saves-20261209-031517\\x.sav"), old, now, &keep));
        assert!(excluded(&p("Diagnostics\\20261001-101010\\play.log"), old, now, &keep));
        assert!(!excluded(&p("Diagnostics\\20261001-101010\\play.log"), now - 3600, now, &keep));
        assert!(!excluded(&p("Diagnostics\\audit-20261209-071433.json"), old, now, &keep));
        assert!(!excluded(&p("Installer\\duke.ps1"), old, now, &keep));
        assert!(excluded(&p("x.zip.duke-new"), old, now, &keep));
        assert!(is_stamp("20261209-033019") && !is_stamp("saves-20261209") && !is_stamp("2026120a-033019"));
    }

    #[test]
    fn unreadable_subfolder_is_not_taken_as_deleted() {
        let base = tmp("mirror-bad");
        let kit = base.join("DUKE-LARP-XESS");
        put(&kit.join("Installer").join("duke.ps1"), b"duke");
        put(&kit.join("Profiles").join("p5.json"), b"p5");
        put(&kit.join("Profiles").join("p7.json"), b"p7");
        let vault = base.join("cofre");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let (m, ..) = mirror(&kit, &vault, &Manifest::default(), now).unwrap();
        assert_eq!(m.files.len(), 3);
        // Profiles could not be read this time (locked, permissions): the walk sees only Installer
        let mut found = Vec::new();
        let mut bad = Vec::new();
        walk(&kit.join("Installer"), &kit, &mut found, &mut bad);
        assert!(bad.is_empty());
        let (m2, _, _, removed) = mirror_found(&kit, &vault, &m, now, found, &["profiles".to_string()]).unwrap();
        assert_eq!(removed, 0);
        assert!(m2.files.contains_key("Profiles\\p5.json") && m2.files.contains_key("Profiles\\p7.json"));
        assert_eq!(m2.bytes, m.bytes);
        assert!(vault.join("kit").join("Profiles").join("p5.json").is_file());
        // a folder that cannot be listed at all lands in `bad`
        let (mut f, mut b) = (Vec::new(), Vec::new());
        walk(&kit.join("nao-existe"), &kit, &mut f, &mut b);
        assert_eq!(b, ["nao-existe"]);
        // the root unreadable: nothing is removed
        let (m3, _, _, removed) = mirror_found(&kit, &vault, &m, now, Vec::new(), &[String::new()]).unwrap();
        assert_eq!((removed, m3.files.len()), (0, 3));
        assert!(under("Profiles\\p5.json", "profiles") && !under("ProfilesX\\a", "Profiles"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn mirror_is_incremental() {
        let base = tmp("mirror");
        let kit = base.join("Larp").join("DUKE-LARP-XESS");
        put(&kit.join("Installer").join("duke.ps1"), b"duke");
        put(&kit.join("Backups").join("state.json"), br#"{"originalBackup":"20260101-000000","baseline":""}"#);
        put(&kit.join("Backups").join("20260101-000000").join("a.ini"), b"first");
        put(&kit.join("Backups").join("20260202-000000").join("a.ini"), b"later");
        let vault = base.join("cofre");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let (m, copied, unchanged, removed) = mirror(&kit, &vault, &Manifest::default(), now).unwrap();
        assert_eq!((copied, unchanged, removed), (3, 0, 0));
        assert!(m.files.contains_key("Backups\\20260101-000000\\a.ini"));
        assert!(!m.files.contains_key("Backups\\20260202-000000\\a.ini"));
        assert_eq!(m.bytes, 4 + 50 + 5);
        // Second run: nothing copied.
        let (m2, copied, unchanged, _) = mirror(&kit, &vault, &m, now).unwrap();
        assert_eq!((copied, unchanged), (0, 3));
        // A changed file is copied again; a deleted one leaves the vault.
        std::thread::sleep(Duration::from_millis(1100));
        put(&kit.join("Installer").join("duke.ps1"), b"duke v2");
        std::fs::remove_file(kit.join("Backups").join("20260101-000000").join("a.ini")).unwrap();
        let (_, copied, _, removed) = mirror(&kit, &vault, &m2, now).unwrap();
        assert_eq!((copied, removed), (1, 1));
        assert_eq!(std::fs::read(vault.join("kit").join("Installer").join("duke.ps1")).unwrap(), b"duke v2");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// A ShieldSix build folder: a game folder with the payload record.
    fn fake_root(d: &Path) {
        put(&d.join("bin").join(crate::larp::GAME_EXE), b"exe");
        put(&d.join("bin").join("launch.ps1"), b"ps");
        let inst = crate::dist::Installed {
            payload_sha256: "AA".into(),
            synced_at: "now".into(),
            build: crate::dist::PayloadBuild::default(),
            build_line: String::new(),
            files: Vec::new(),
        };
        put(&d.join(crate::dist::INSTALLED), serde_json::to_string(&inst).unwrap().as_bytes());
    }

    fn tree(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut bad = Vec::new();
        walk(d, d, &mut found, &mut bad);
        let mut v: Vec<(PathBuf, Vec<u8>)> = found.into_iter().map(|(r, _)| (r.clone(), std::fs::read(d.join(&r)).unwrap())).collect();
        v.sort();
        v
    }

    #[test]
    fn restore_refuses_any_folder_but_the_launchers_build() {
        let base = tmp("only-root");
        let root = base.join("ShieldSix").join("game");
        fake_root(&root);
        // another install (a plain game folder, even one with the kit) is only read
        let other = base.join("OutraInstalacao");
        put(&other.join("bin").join(crate::larp::GAME_EXE), b"exe");
        put(&other.join("bin").join("launch.ps1"), b"ps");
        put(&other.join("DUKE-LARP-XESS").join("Installer").join("duke.ps1"), b"duke");
        // a second ShieldSix build folder that is not this launcher's
        let other_root = base.join("OutroShieldSix").join("game");
        fake_root(&other_root);
        let before = (tree(&other), tree(&other_root));
        for t in [&other, &other_root] {
            assert_eq!(restore_in(t, Some(&root), &|_| {}).unwrap_err(), ONLY_ROOT);
            let r = apply_settings_in(t, Some(&root), &["reflex".to_string()], &|_| {});
            assert!(!r.ok);
            assert_eq!(r.output.trim(), ONLY_ROOT);
        }
        // no launcher build at all: refused too
        assert_eq!(restore_in(&root, None, &|_| {}).unwrap_err(), ONLY_ROOT);
        assert_eq!((tree(&other), tree(&other_root)), before);
        assert!(check_target(&root, Some(&root)).is_ok());
        assert!(check_target(&root.join("."), Some(&base.join("x"))).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn restore_never_changes_the_launchers_game_folder() {
        let base = tmp("keep-dir");
        let root = base.join("ShieldSix").join("game");
        fake_root(&root);
        let other = base.join("OutraInstalacao");
        put(&other.join("bin").join(crate::larp::GAME_EXE), b"exe");
        put(&other.join("bin").join("launch.ps1"), b"ps");
        let before = prefs::load().larp_dir;
        // refused (another folder) and stopped early (the root without the kit): the preference stays
        let _ = restore_in(&other, Some(&root), &|_| {});
        let _ = restore_in(&root, Some(&root), &|_| {});
        assert_eq!(prefs::load().larp_dir, before);
        // the source holds no write of the preference: the restore never points the launcher elsewhere
        let src = include_str!("vault.rs");
        let body = &src[src.find("pub fn restore_in(").unwrap()..src.find("/// Writes the confirmed saved values").unwrap()];
        assert!(!body.contains("larp_dir = "), "restore must not write prefs.larp_dir");
        assert!(!body.contains("prefs::save"), "restore must not save the preferences");
        assert!(!body.contains("\"native\""), "restore must not swap the exe");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ini_read_diff_and_edit() {
        let ini = "[video]\r\nupscaler = xess\r\n; reflex = off\r\nreflex = boost\r\nobject_detail_distance = 0.5\r\nupscaler_mode = quality\r\n";
        let pairs = ini_pairs(ini);
        assert_eq!(pairs.iter().find(|(k, _)| k == "reflex").unwrap().1, "boost");
        let mut s = Snapshot::default();
        s.settings.insert("object_detail_distance".into(), Some("1.0".into()));
        s.settings.insert("upscaler_mode".into(), Some("quality".into()));
        s.settings.insert("reflex".into(), Some("on; rm -rf".into()));
        s.settings.insert("upscaler".into(), Some("dlss".into()));
        let d = settings_diff(&s, ini);
        assert_eq!(d, vec![SettingDiff { key: "object_detail_distance".into(), current: Some("0.5".into()), saved: "1.0".into() }]);
        let (out, done) = edit_ini(ini, &[("object_detail_distance".into(), "1.0".into()), ("missing".into(), "x".into())]);
        assert_eq!(done, vec!["object_detail_distance".to_string()]);
        assert_eq!(out, ini.replace("object_detail_distance = 0.5", "object_detail_distance = 1.0"));
        assert!(out.contains("; reflex = off\r\n"));
    }

    /// Read-only on the real kit: mirrors it into a temp folder and the snapshot is taken.
    /// `cargo test -- --ignored real_mirror --nocapture`.
    #[test]
    #[ignore]
    fn real_mirror() {
        let l = Larp::new(crate::larp::default_dir().unwrap());
        let v = tmp("real");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let (m, copied, unchanged, removed) = mirror(&l.kit(), &v, &Manifest::default(), now).unwrap();
        let tops: std::collections::BTreeSet<String> =
            m.files.keys().filter(|k| k.starts_with("Backups\\")).filter_map(|k| k.split('\\').nth(1).map(str::to_string)).collect();
        println!("files={} MB={} copied={copied} unchanged={unchanged} removed={removed}", m.files.len(), m.bytes >> 20);
        println!("Backups kept: {tops:?}");
        let (_, c2, u2, _) = mirror(&l.kit(), &v, &m, now).unwrap();
        println!("second run copied={c2} unchanged={u2}");
        println!("{:?}", snapshot(&l));
        let _ = std::fs::remove_dir_all(&v);
    }

    fn nb(stage: &str, sha: &str, rep: &str) -> (String, larp::NativeBuild) {
        (
            format!("etapa-{stage}"),
            larp::NativeBuild { stage: stage.into(), for_build: "x".into(), sha256: sha.into(), replaces_sha256: rep.into(), accepted_sha256: Vec::new(), features: None },
        )
    }

    #[test]
    fn stage_and_profile_choice() {
        let ms = vec![nb("A", "AA", "OFF1"), nb("C", "CC", "OFF1"), nb("C", "C2", "OFF2")];
        assert_eq!(pick_stage(&ms, "off1", None).as_deref(), Some("C"));
        assert_eq!(pick_stage(&ms, "OFF1", Some("A")).as_deref(), Some("A"));
        assert_eq!(pick_stage(&ms, "OFF3", Some("C")), None);
        let bad = vec![nb("-DryRun", "X", "OFF1")];
        assert_eq!(pick_stage(&bad, "OFF1", None), None);
        let prof = |id: &str, av: bool| kit::Profile {
            id: id.into(),
            name: id.into(),
            notes: String::new(),
            requires: vec![],
            available: av,
            blocked_reason: None,
            active: false,
            tech: kit::ProfileTech::default(),
            warnings: vec![],
            unread: false,
        };
        let ps = vec![prof("1-sem-fg", true), prof("5-xess-fg", true), prof("6-xess-sr", false), prof("7-intel-nativo", false)];
        assert_eq!(pick_profile(&ps, Some("7-intel-nativo")).as_deref(), Some("5-xess-fg"));
        assert_eq!(pick_profile(&ps, Some("1-sem-fg")).as_deref(), Some("1-sem-fg"));
        let ps2 = vec![prof("6-xess-sr", true), prof("7-intel-nativo", true)];
        assert_eq!(pick_profile(&ps2, None).as_deref(), Some("7-intel-nativo"));
        assert_eq!(pick_profile(&[prof("1-sem-fg", false)], None), None);
    }
}
