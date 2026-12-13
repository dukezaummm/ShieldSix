//! Backup of the game's saves before each Jogar, and their restore.
//!
//! Where LARP 1.3.0 keeps them: `bin\launch.ps1` sets `LARP_DATA_DIR = <Larp>\data`, and the
//! runtime keeps a title's persistent data in `<data>\<TITLEID as 8 hex>\` (`apps/larp/src/run.rs`
//! `data_subdir("{:08X}/storage")`): `saves\` (XGameSave containers, `runtime::Title::saves`) and
//! `storage\` (persistent local storage). Both are copied; settings.ini and temp\ are not.
//!
//! A backup is `%LOCALAPPDATA%\ShieldSix\saves-backup\<yyyymmdd-hhmmss>\<TITLEID>\{saves,storage}`
//! plus `manifest.json` (what, when, a fingerprint of names+sizes+times). Made only when the
//! fingerprint differs from the newest backup's; the newest [`KEEP`] are kept. Before Jogar it
//! gets [`PLAY_BUDGET`]: a bigger or slower copy is dropped and done after the game closes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::larp::Larp;

/// Backups kept.
pub const KEEP: usize = 10;
/// The most a backup may hold Jogar.
pub const PLAY_BUDGET: Duration = Duration::from_secs(2);
/// More than this to copy before Jogar: left for after the game closes.
pub const PLAY_MAX_BYTES: u64 = 256 << 20;
/// The folders of a title that are copied.
pub const SUBS: &[&str] = &["saves", "storage"];
const MANIFEST: &str = "manifest.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Backup {
    /// The folder's name (yyyymmdd-hhmmss, maybe with -2...).
    #[serde(default)]
    pub id: String,
    /// Local time, yyyy-mm-ddThh:mm:ss.
    pub created: String,
    /// play (before Jogar), after (after the game closed), restore (before a restore).
    pub reason: String,
    pub files: u64,
    pub bytes: u64,
    pub titles: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done(Backup),
    /// Same names, sizes and times as the newest backup.
    Unchanged,
    /// No save files at all.
    Empty,
    /// Over [`PLAY_MAX_BYTES`] with a time budget.
    TooBig(u64),
    /// The time budget ran out mid-copy (the partial copy was removed).
    Late,
}

/// `<Larp>\data` (launch.ps1's LARP_DATA_DIR).
pub fn data_root(larp: &Larp) -> PathBuf {
    larp.root.join("data")
}

/// %LOCALAPPDATA%\ShieldSix\saves-backup
pub fn backup_root() -> PathBuf {
    crate::prefs::data_dir().join("saves-backup")
}

fn is_title(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The title folders in a data root (8 hex digits), sorted.
pub fn titles(data: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(data)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_title(n))
        .collect();
    out.sort();
    out
}

/// One file under a source: path relative to the data root, size, modified time (ns).
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    rel: PathBuf,
    size: u64,
    mtime: u128,
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<Entry>) -> std::io::Result<()> {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for e in rd {
        let e = e?;
        let t = e.file_type()?;
        let p = e.path();
        if t.is_dir() {
            walk(base, &p, out)?;
        } else if t.is_file() {
            let m = e.metadata()?;
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
            out.push(Entry { rel: p.strip_prefix(base).unwrap_or(&p).to_path_buf(), size: m.len(), mtime });
        }
    }
    Ok(())
}

/// Every file to back up under a data root, sorted by path.
fn entries(data: &Path) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for t in titles(data) {
        for sub in SUBS {
            walk(data, &data.join(&t).join(sub), &mut out)?;
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

fn fingerprint(list: &[Entry]) -> String {
    let mut h = Sha256::new();
    for e in list {
        h.update(e.rel.to_string_lossy().to_lowercase().as_bytes());
        h.update(format!("\0{}\0{}\n", e.size, e.mtime).as_bytes());
    }
    crate::larp::hex(&h.finalize())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// The backups in `root`, newest first (folders with a readable manifest only).
pub fn list(root: &Path) -> Vec<Backup> {
    let mut out: Vec<Backup> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) || !e.path().is_dir() {
                return None;
            }
            let mut b: Backup = serde_json::from_slice(&std::fs::read(e.path().join(MANIFEST)).ok()?).ok()?;
            b.id = id;
            Some(b)
        })
        .collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Removes the oldest backups past `keep` (never `protect`), and leftover partial copies.
fn prune(root: &Path, keep: usize, protect: Option<&str>) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().ends_with(".partial") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    for b in list(root).into_iter().skip(keep) {
        if Some(b.id.as_str()) != protect {
            let _ = std::fs::remove_dir_all(root.join(&b.id));
        }
    }
}

fn new_id(root: &Path, now: chrono::DateTime<chrono::Local>) -> String {
    let base = now.format("%Y%m%d-%H%M%S").to_string();
    let mut id = base.clone();
    let mut n = 2;
    while root.join(&id).exists() || root.join(format!("{id}.partial")).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Backs up `data` into `root` when it changed since the newest backup. `budget`: give up (and
/// remove the partial copy) past it, and do not start over [`PLAY_MAX_BYTES`].
pub fn backup_with(data: &Path, root: &Path, reason: &str, budget: Option<Duration>, protect: Option<&str>) -> Result<Outcome, String> {
    let t0 = Instant::now();
    let list_now = entries(data).map_err(|e| format!("não consegui ler os saves: {e}"))?;
    if list_now.is_empty() {
        return Ok(Outcome::Empty);
    }
    let fp = fingerprint(&list_now);
    if list(root).first().is_some_and(|b| b.fingerprint == fp) {
        return Ok(Outcome::Unchanged);
    }
    let bytes: u64 = list_now.iter().map(|e| e.size).sum();
    if budget.is_some() && bytes > PLAY_MAX_BYTES {
        return Ok(Outcome::TooBig(bytes));
    }
    std::fs::create_dir_all(root).map_err(|e| format!("não consegui criar a pasta de backups: {e}"))?;
    let now = chrono::Local::now();
    let id = new_id(root, now);
    let partial = root.join(format!("{id}.partial"));
    let copy = || -> Result<bool, String> {
        for e in &list_now {
            if budget.is_some_and(|b| t0.elapsed() > b) {
                return Ok(false);
            }
            let to = partial.join(&e.rel);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|err| format!("não consegui criar {}: {err}", p.display()))?;
            }
            std::fs::copy(data.join(&e.rel), &to).map_err(|err| format!("não consegui copiar {}: {err}", e.rel.display()))?;
        }
        Ok(true)
    };
    match copy() {
        Ok(true) => {}
        Ok(false) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Ok(Outcome::Late);
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(e);
        }
    }
    let b = Backup {
        id: id.clone(),
        created: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
        reason: reason.to_string(),
        files: list_now.len() as u64,
        bytes,
        titles: titles(data),
        fingerprint: fp,
    };
    let text = serde_json::to_vec_pretty(&b).map_err(|e| e.to_string())?;
    let done = std::fs::write(partial.join(MANIFEST), text).and_then(|_| std::fs::rename(&partial, root.join(&id)));
    if let Err(e) = done {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(format!("não consegui fechar o backup: {e}"));
    }
    prune(root, KEEP, protect);
    Ok(Outcome::Done(b))
}

/// Restores backup `id` from `root` into `data`: the current saves are backed up first (reason
/// "restore"), then each title's saves\ and storage\ in the backup replace the current ones
/// (copied beside, swapped by rename; a title or folder not in the backup is left alone).
pub fn restore_with(data: &Path, root: &Path, id: &str) -> Result<Option<Backup>, String> {
    if !valid_id(id) {
        return Err("Backup inválido.".into());
    }
    let src = root.join(id);
    if !src.join(MANIFEST).is_file() {
        return Err("Esse backup não existe mais.".into());
    }
    let before = match backup_with(data, root, "restore", None, Some(id))? {
        Outcome::Done(b) => Some(b),
        _ => None,
    };
    for t in titles(&src) {
        for sub in SUBS {
            let from = src.join(&t).join(sub);
            if !from.is_dir() {
                continue;
            }
            let dir = data.join(&t);
            swap_in(&from, &dir, sub)?;
        }
    }
    Ok(before)
}

pub fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        } else if t.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// `dir\sub` becomes a copy of `from`: copied to `sub.restore-new`, the old one renamed to
/// `sub.restore-old`, the new one renamed in, the old one removed. Any failure puts the old back.
fn swap_in(from: &Path, dir: &Path, sub: &str) -> Result<(), String> {
    let target = dir.join(sub);
    let new = dir.join(format!("{sub}.restore-new"));
    let old = dir.join(format!("{sub}.restore-old"));
    let _ = std::fs::remove_dir_all(&new);
    let _ = std::fs::remove_dir_all(&old);
    if let Err(e) = copy_tree(from, &new) {
        let _ = std::fs::remove_dir_all(&new);
        return Err(format!("não consegui copiar o backup ({sub}): {e}"));
    }
    let had = target.exists();
    if had {
        if let Err(e) = std::fs::rename(&target, &old) {
            let _ = std::fs::remove_dir_all(&new);
            return Err(format!("não consegui trocar a pasta {sub} (está em uso?): {e}"));
        }
    }
    if let Err(e) = std::fs::rename(&new, &target) {
        if had {
            let _ = std::fs::rename(&old, &target);
        }
        let _ = std::fs::remove_dir_all(&new);
        return Err(format!("não consegui trocar a pasta {sub}: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

// ------------------------------------------------------------------ the app's side

static LOCK: Mutex<()> = Mutex::new(());
static RESTORING: AtomicBool = AtomicBool::new(false);
/// A backup before Jogar was too big or too slow: done after the game closes.
static PENDING: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// True while a restore runs (the game may not start meanwhile).
pub fn restoring() -> bool {
    RESTORING.load(Ordering::SeqCst)
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1u64 << 20) as f64).replace('.', ",")
}

fn line(o: &Result<Outcome, String>, after: bool) -> Option<String> {
    Some(match o {
        Ok(Outcome::Done(b)) => format!("Saves: backup feito ({} arquivos, {} MB).", b.files, mb(b.bytes)),
        Ok(Outcome::Unchanged) if !after => "Saves: sem mudança desde o último backup.".into(),
        Ok(Outcome::Unchanged) | Ok(Outcome::Empty) => return None,
        Ok(Outcome::TooBig(b)) => format!("Saves: {} MB, grande demais para copiar antes de jogar. O backup fica para quando o jogo fechar.", mb(*b)),
        Ok(Outcome::Late) => "Saves: a cópia passou de 2 s e foi deixada para quando o jogo fechar.".into(),
        Err(e) => format!("Saves: backup não foi feito ({e})."),
    })
}

/// Before Jogar (with the preference on): at most [`PLAY_BUDGET`]. Returns the line for the log.
pub fn before_play(larp: &Larp) -> Option<String> {
    if !crate::prefs::load().save_backup {
        return None;
    }
    let _g = lock();
    let o = backup_with(&data_root(larp), &backup_root(), "play", Some(PLAY_BUDGET), None);
    PENDING.store(matches!(o, Ok(Outcome::TooBig(_)) | Ok(Outcome::Late)), Ordering::SeqCst);
    line(&o, false)
}

/// After the game closed: the backup Jogar left for later, without a time limit.
pub fn after_exit(larp: &Larp) -> Option<String> {
    if !PENDING.swap(false, Ordering::SeqCst) || !crate::prefs::load().save_backup {
        return None;
    }
    let _g = lock();
    line(&backup_with(&data_root(larp), &backup_root(), "after", None, None), true)
}

#[derive(Serialize)]
pub struct SavesStatus {
    pub enabled: bool,
    /// The LARP folder has data\<titulo>\saves or storage.
    pub found: bool,
    /// Short form of the saves folder (no owner path).
    pub source_short: Option<String>,
    pub backups: Vec<Backup>,
    /// A backup is waiting for the game to close.
    pub pending: bool,
}

pub fn status(larp: Option<&Larp>) -> SavesStatus {
    let data = larp.map(data_root);
    let found = data.as_deref().is_some_and(|d| titles(d).iter().any(|t| SUBS.iter().any(|s| d.join(t).join(s).is_dir())));
    SavesStatus {
        enabled: crate::prefs::load().save_backup,
        found,
        source_short: data.filter(|_| found).map(|d| crate::pcsetup::short_path(&d)),
        backups: list(&backup_root()),
        pending: PENDING.load(Ordering::SeqCst),
    }
}

/// Restore from the screen: refused while the game runs or starts.
pub fn restore(larp: &Larp, id: &str) -> Result<Option<Backup>, String> {
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            RESTORING.store(false, Ordering::SeqCst);
        }
    }
    if RESTORING.swap(true, Ordering::SeqCst) {
        return Err("Uma restauração de saves já está rodando.".into());
    }
    let _f = Flag;
    if crate::game::running() || crate::game::starting() {
        return Err("Feche o jogo antes de restaurar os saves.".into());
    }
    let _g = lock();
    restore_with(&data_root(larp), &backup_root(), id)
}

/// The folder to open: one backup, or all of them.
pub fn folder(id: Option<&str>) -> Result<PathBuf, String> {
    let root = backup_root();
    let p = match id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(i) if valid_id(i) => root.join(i),
        Some(_) => return Err("Backup inválido.".into()),
        None => root,
    };
    std::fs::create_dir_all(backup_root()).map_err(|e| e.to_string())?;
    if !p.is_dir() {
        return Err("Esse backup não existe mais.".into());
    }
    Ok(p)
}

// ------------------------------------------------------------------ commands

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

fn current() -> Option<Larp> {
    crate::larp::resolve(crate::prefs::load().larp_dir.as_deref())
}

#[tauri::command]
pub async fn saves_status() -> Result<SavesStatus, String> {
    blocking(|| Ok(status(current().as_ref()))).await
}

/// Restores backup `id` (the screen confirmed). Returns the backup made of the saves before it.
#[tauri::command]
pub async fn saves_restore(id: String) -> Result<Option<Backup>, String> {
    blocking(move || {
        let l = current().ok_or("Escolha a pasta do jogo primeiro.")?;
        restore(&l, id.trim())
    })
    .await
}

/// Opens the backups folder, or one backup (id).
#[tauri::command]
pub async fn saves_open(app: tauri::AppHandle, id: Option<String>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = blocking(move || folder(id.as_deref())).await?;
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("shieldsix-saves-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// The real layout: data\7952987A\saves\<xuid>\<config>\<container>\v<N>\{0,1,manifest}.
    fn game_data(root: &Path) -> PathBuf {
        let data = root.join("data");
        let c = data.join("7952987A").join("saves").join("0009000000000001").join("00000000-0000-0000-0000-00007952987a").join("Player~0000000000000001").join("v135");
        put(&c.join("0"), "progresso");
        put(&c.join("manifest"), "Player");
        put(&data.join("7952987A").join("storage").join("x.bin"), "local");
        put(&data.join("7952987A").join("settings.ini"), "frame_rate=60");
        put(&data.join("7952987A").join("temp").join("t"), "tmp");
        put(&data.join("stalls.log"), "log");
        data
    }

    fn done(o: Outcome) -> Backup {
        match o {
            Outcome::Done(b) => b,
            other => panic!("expected a backup, got {other:?}"),
        }
    }

    #[test]
    fn only_saves_and_storage_are_copied() {
        let t = Tmp::new("copy");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        let b = done(backup_with(&data, &root, "play", Some(PLAY_BUDGET), None).unwrap());
        assert_eq!(b.files, 3);
        assert_eq!(b.titles, ["7952987A"]);
        let d = root.join(&b.id).join("7952987A");
        assert!(d.join("storage").join("x.bin").is_file());
        assert!(d.join("saves").join("0009000000000001").is_dir());
        assert!(!d.join("settings.ini").exists() && !d.join("temp").exists());
        assert!(!root.join(&b.id).join("stalls.log").exists());
        assert_eq!(list(&root), vec![b]);
    }

    #[test]
    fn unchanged_saves_are_skipped_and_changes_are_caught() {
        let t = Tmp::new("skip");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        done(backup_with(&data, &root, "play", None, None).unwrap());
        assert_eq!(backup_with(&data, &root, "play", None, None).unwrap(), Outcome::Unchanged);
        // a new container: a new backup
        put(&data.join("7952987A").join("saves").join("a").join("v1").join("0"), "novo");
        done(backup_with(&data, &root, "play", None, None).unwrap());
        // the same size, a new time: also caught
        std::thread::sleep(Duration::from_millis(30));
        put(&data.join("7952987A").join("storage").join("x.bin"), "LOCAL");
        done(backup_with(&data, &root, "play", None, None).unwrap());
        assert_eq!(list(&root).len(), 3);
    }

    #[test]
    fn no_saves_no_backup() {
        let t = Tmp::new("empty");
        let data = t.0.join("data");
        put(&data.join("7952987A").join("settings.ini"), "x");
        assert_eq!(backup_with(&data, &t.0.join("bk"), "play", None, None).unwrap(), Outcome::Empty);
        assert_eq!(backup_with(&t.0.join("nada"), &t.0.join("bk"), "play", None, None).unwrap(), Outcome::Empty);
        assert!(!t.0.join("bk").exists());
    }

    #[test]
    fn keeps_the_newest_ten() {
        let t = Tmp::new("keep");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        for i in 0..13 {
            put(&data.join("7952987A").join("storage").join("n"), &"x".repeat(i + 1));
            done(backup_with(&data, &root, "play", None, None).unwrap());
        }
        let l = list(&root);
        assert_eq!(l.len(), KEEP);
        // newest first; ids are unique within the same second
        let mut ids: Vec<&str> = l.iter().map(|b| b.id.as_str()).collect();
        ids.dedup();
        assert_eq!(ids.len(), KEEP);
        assert!(std::fs::read_dir(&root).unwrap().count() == KEEP);
    }

    #[test]
    fn budget_gives_up_cleanly() {
        let t = Tmp::new("late");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        assert_eq!(backup_with(&data, &root, "play", Some(Duration::ZERO), None).unwrap(), Outcome::Late);
        assert!(list(&root).is_empty());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "no partial copy left");
        // without a budget it goes through
        done(backup_with(&data, &root, "after", None, None).unwrap());
    }

    #[test]
    fn restore_backs_up_current_then_swaps() {
        let t = Tmp::new("restore");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        let old = done(backup_with(&data, &root, "play", None, None).unwrap());
        let save = data.join("7952987A").join("saves").join("0009000000000001").join("00000000-0000-0000-0000-00007952987a").join("Player~0000000000000001").join("v135").join("0");
        put(&save, "progresso ruim");
        put(&data.join("7952987A").join("saves").join("extra").join("0"), "so depois");
        let before = restore_with(&data, &root, &old.id).unwrap().expect("current saves backed up first");
        assert_eq!(before.reason, "restore");
        assert_eq!(std::fs::read_to_string(&save).unwrap(), "progresso");
        assert!(!data.join("7952987A").join("saves").join("extra").exists());
        // settings and the swap folders are untouched or gone
        assert_eq!(std::fs::read_to_string(data.join("7952987A").join("settings.ini")).unwrap(), "frame_rate=60");
        assert!(!data.join("7952987A").join("saves.restore-old").exists() && !data.join("7952987A").join("saves.restore-new").exists());
        // the pre-restore backup holds the "bad" state, so the restore can be undone
        let undo = before.id.clone();
        restore_with(&data, &root, &undo).unwrap();
        assert_eq!(std::fs::read_to_string(&save).unwrap(), "progresso ruim");
    }

    #[test]
    fn restore_protects_the_chosen_backup_from_pruning() {
        let t = Tmp::new("protect");
        let data = game_data(&t.0);
        let root = t.0.join("bk");
        let first = done(backup_with(&data, &root, "play", None, None).unwrap());
        for i in 0..(KEEP - 1) {
            put(&data.join("7952987A").join("storage").join("n"), &"y".repeat(i + 1));
            done(backup_with(&data, &root, "play", None, None).unwrap());
        }
        put(&data.join("7952987A").join("storage").join("n"), "mudou");
        restore_with(&data, &root, &first.id).unwrap();
        assert!(!data.join("7952987A").join("storage").join("n").exists(), "restored the first state");
        assert_eq!(std::fs::read_to_string(data.join("7952987A").join("storage").join("x.bin")).unwrap(), "local");
    }

    #[test]
    fn bad_ids_refused() {
        let t = Tmp::new("ids");
        for id in ["", "..", "..\\x", "a/b", "20261210-120000x"] {
            assert!(restore_with(&t.0, &t.0, id).is_err(), "{id}");
        }
        assert!(restore_with(&t.0, &t.0, "20261210-120000").is_err(), "missing");
    }

    #[test]
    fn log_lines_read_well() {
        let b = Backup { id: "x".into(), created: "c".into(), reason: "play".into(), files: 12, bytes: 700_000, titles: vec![], fingerprint: "f".into() };
        assert_eq!(line(&Ok(Outcome::Done(b)), false).unwrap(), "Saves: backup feito (12 arquivos, 0,7 MB).");
        assert!(line(&Ok(Outcome::Unchanged), false).is_some());
        assert!(line(&Ok(Outcome::Unchanged), true).is_none());
        assert!(line(&Ok(Outcome::Empty), false).is_none());
        assert!(line(&Ok(Outcome::Late), false).unwrap().contains("quando o jogo fechar"));
    }
}
