//! Saves and settings brought over from another install of the game, without deleting anything.
//!
//! The owner picks the other install's folder, its data folder, a title's folder, its saves folder
//! or the folder above it: [`resolve_source`] finds the data folder (`<install>\data`, the one with
//! `<TITLEID as 8 hex>\` folders). Per title, `saves\`, `storage\`, `settings.ini` and `menu_style.ini`
//! are copied; from the install's root, `controls.ini`. What the current install already has is kept:
//! renamed beside it to `<name>-before-copy` (`settings-before-copy.ini`), with the time added when
//! that name is taken. [`plan`] lists all of it before anything is done; [`apply`] makes a saves
//! backup first (Sobre > Saves), copies each item beside its target and swaps it in by rename.
//! [`undo`] puts the kept ones back, and moves the copied ones aside (`<name>-imported`), again
//! without deleting.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::larp::Larp;

/// What is copied from each title folder: (name, is a folder).
pub const TITLE_ITEMS: &[(&str, bool)] = &[("saves", true), ("storage", true), ("settings.ini", false), ("menu_style.ini", false)];
/// What is copied from the install's root.
pub const ROOT_ITEMS: &[&str] = &["controls.ini"];
const RECORD: &str = "last.json";

/// The other install, as found from the folder the owner picked.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The folder with the title folders.
    pub data: PathBuf,
    /// The install's root (data's parent), when the pick went through a folder named data.
    pub root: Option<PathBuf>,
}

fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase()
}

/// A data folder with at least one title folder that has something to copy.
fn has_titles(data: &Path) -> bool {
    crate::saves::titles(data).iter().any(|t| TITLE_ITEMS.iter().any(|(n, _)| data.join(t).join(n).exists()))
}

/// The other install's data folder around `picked` (itself, up to three folders above it, its
/// subfolders), never the data folder `exclude` (the current install's).
pub fn resolve_source(picked: &Path, exclude: &Path) -> Option<Source> {
    let ex = key(exclude);
    for c in crate::onboard::around(picked, 3) {
        let data = c.join("data");
        if key(&data) != ex && has_titles(&data) {
            return Some(Source { data, root: Some(c) });
        }
        if key(&c) != ex && has_titles(&c) {
            let root = c.file_name().filter(|n| n.to_string_lossy().eq_ignore_ascii_case("data")).and(c.parent()).map(Path::to_path_buf);
            return Some(Source { data: c, root });
        }
    }
    None
}

/// The name an item is kept under beside itself: `saves-before-copy`, `settings-before-copy.ini`
/// (`tag` "before-copy"); with `-<stamp>` when taken, then `-2`, `-3`...
pub fn aside_name(target: &Path, tag: &str, stamp: &str) -> PathBuf {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, ext) = if target.is_dir() {
        (name.as_str(), None)
    } else {
        match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s, Some(e)),
            _ => (name.as_str(), None),
        }
    };
    let make = |suffix: &str| {
        let base = format!("{stem}-{tag}{suffix}");
        target.with_file_name(match ext {
            Some(e) => format!("{base}.{e}"),
            None => base,
        })
    };
    let first = make("");
    if !first.exists() {
        return first;
    }
    let with_time = make(&format!("-{stamp}"));
    if !with_time.exists() {
        return with_time;
    }
    (2..).map(|n| make(&format!("-{stamp}-{n}"))).find(|p| !p.exists()).unwrap_or(with_time)
}

#[derive(Debug, Clone)]
struct Move {
    src: PathBuf,
    dest: PathBuf,
    rel: String,
    dir: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ImportItem {
    /// Path inside the install (`data\7952987A\saves`, `controls.ini`).
    pub rel: String,
    pub dir: bool,
    pub files: u64,
    pub bytes: u64,
    /// The current install has it: it is kept under `keep_as` (a name beside it).
    pub keep_as: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ImportPlan {
    /// Short form of the other install's folder (no owner path).
    pub source_short: String,
    pub titles: Vec<String>,
    pub items: Vec<ImportItem>,
    /// Items the current install has (renamed, never deleted).
    pub renames: u32,
}

fn size_of(p: &Path) -> (u64, u64) {
    if p.is_file() {
        return (1, std::fs::metadata(p).map(|m| m.len()).unwrap_or(0));
    }
    let mut n = (0, 0);
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        let (a, b) = size_of(&e.path());
        n = (n.0 + a, n.1 + b);
    }
    n
}

fn moves(src: &Source, dest_root: &Path) -> Vec<Move> {
    let mut v = Vec::new();
    let data = crate::saves::data_root(&Larp::new(dest_root));
    for t in crate::saves::titles(&src.data) {
        for (n, dir) in TITLE_ITEMS {
            let s = src.data.join(&t).join(n);
            if (*dir && s.is_dir()) || (!*dir && s.is_file()) {
                v.push(Move { src: s, dest: data.join(&t).join(n), rel: format!("data\\{t}\\{n}"), dir: *dir });
            }
        }
    }
    if let Some(r) = src.root.as_deref() {
        for n in ROOT_ITEMS {
            let s = r.join(n);
            if s.is_file() {
                v.push(Move { src: s, dest: dest_root.join(n), rel: n.to_string(), dir: false });
            }
        }
    }
    v
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn source_of(larp: &Larp, picked: &str) -> Result<Source, String> {
    let p = PathBuf::from(picked.trim().trim_matches('"'));
    if p.as_os_str().is_empty() {
        return Err("Escolha a pasta da outra instalação do jogo.".into());
    }
    let own = crate::saves::data_root(larp);
    resolve_source(&p, &own).ok_or_else(|| {
        if crate::onboard::around(&p, 3).iter().any(|c| key(&c.join("data")) == key(&own) || key(c) == key(&own)) {
            "Essa é a pasta do jogo atual: escolha a outra instalação.".to_string()
        } else {
            "Não achei saves nem ajustes do jogo nessa pasta (procurei data\\<título> nela, até três pastas acima e nas pastas dentro dela).".to_string()
        }
    })
}

/// What would be copied and what would be renamed (nothing is written).
pub fn plan_in(larp: &Larp, picked: &str) -> Result<ImportPlan, String> {
    let src = source_of(larp, picked)?;
    let st = stamp();
    let mv = moves(&src, &larp.root);
    let items: Vec<ImportItem> = mv
        .iter()
        .map(|m| {
            let (files, bytes) = size_of(&m.src);
            let keep_as = m.dest.exists().then(|| name_of(&aside_name(&m.dest, "before-copy", &st)));
            ImportItem { rel: m.rel.clone(), dir: m.dir, files, bytes, keep_as }
        })
        .collect();
    let renames = items.iter().filter(|i| i.keep_as.is_some()).count() as u32;
    Ok(ImportPlan {
        source_short: crate::pcsetup::short_path(src.root.as_deref().unwrap_or(&src.data)),
        titles: crate::saves::titles(&src.data),
        items,
        renames,
    })
}

// ------------------------------------------------------------------ the copy

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Done {
    dest: PathBuf,
    /// Where the item the install had went (None: it had none).
    before: Option<PathBuf>,
    /// The undo already put this item back (an undo cut short is repeated from the next one).
    #[serde(default)]
    undone: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Record {
    at: String,
    larp_root: PathBuf,
    source_short: String,
    moves: Vec<Done>,
    #[serde(default)]
    undone: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ImportDone {
    pub copied: u32,
    /// Names the current install's items were kept under (`data\7952987A\saves-before-copy`).
    pub kept: Vec<String>,
    /// The saves backup made first (Sobre > Saves), when the saves had anything.
    pub backup: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ImportLast {
    pub at: String,
    pub source_short: String,
    pub items: u32,
    pub undone: bool,
}

fn rel_to(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_else(|_| name_of(p))
}

/// Undoes the moves of a copy that failed halfway: the fresh copies go (they were made just now
/// from the other install, which still has them), the kept items come back.
fn roll_back(done: &[Done]) {
    for d in done.iter().rev() {
        if d.dest.is_dir() {
            let _ = std::fs::remove_dir_all(&d.dest);
        } else {
            let _ = std::fs::remove_file(&d.dest);
        }
        if let Some(b) = d.before.as_deref() {
            let _ = std::fs::rename(b, &d.dest);
        }
    }
}

fn copy_one(m: &Move, st: &str) -> Result<Done, String> {
    let fresh = m.dest.with_file_name(format!("{}.import-new", name_of(&m.dest)));
    // a leftover of ours from a copy cut short
    let _ = if fresh.is_dir() { std::fs::remove_dir_all(&fresh) } else { std::fs::remove_file(&fresh) };
    if let Some(p) = m.dest.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("não consegui criar a pasta de {}: {e}", m.rel))?;
    }
    let copied = if m.dir { crate::saves::copy_tree(&m.src, &fresh) } else { std::fs::copy(&m.src, &fresh).map(|_| ()) };
    let drop_fresh = || {
        let _ = if fresh.is_dir() { std::fs::remove_dir_all(&fresh) } else { std::fs::remove_file(&fresh) };
    };
    if let Err(e) = copied {
        drop_fresh();
        return Err(format!("não consegui copiar {}: {e}", m.rel));
    }
    let before = if m.dest.exists() {
        let aside = aside_name(&m.dest, "before-copy", st);
        if let Err(e) = std::fs::rename(&m.dest, &aside) {
            drop_fresh();
            return Err(format!("não consegui renomear {} (está em uso?): {e}", m.rel));
        }
        Some(aside)
    } else {
        None
    };
    if let Err(e) = std::fs::rename(&fresh, &m.dest) {
        if let Some(b) = before.as_deref() {
            let _ = std::fs::rename(b, &m.dest);
        }
        drop_fresh();
        return Err(format!("não consegui pôr {} no lugar: {e}", m.rel));
    }
    Ok(Done { dest: m.dest.clone(), before, undone: false })
}

/// Copies into `larp` with the record in `record_dir` and the saves backup in `backup_root`.
pub fn apply_in(larp: &Larp, picked: &str, record_dir: &Path, backup_root: &Path) -> Result<ImportDone, String> {
    let src = source_of(larp, picked)?;
    let mv = moves(&src, &larp.root);
    if mv.is_empty() {
        return Err("A outra instalação não tem saves nem ajustes para copiar.".into());
    }
    let backup = match crate::saves::backup_with(&crate::saves::data_root(larp), backup_root, "import", None, None)? {
        crate::saves::Outcome::Done(b) => Some(b.id),
        _ => None,
    };
    let st = stamp();
    let mut done: Vec<Done> = Vec::new();
    for m in &mv {
        match copy_one(m, &st) {
            Ok(d) => done.push(d),
            Err(e) => {
                roll_back(&done);
                return Err(format!("{e} Nada foi mudado."));
            }
        }
    }
    let rec = Record {
        at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        larp_root: larp.root.clone(),
        source_short: crate::pcsetup::short_path(src.root.as_deref().unwrap_or(&src.data)),
        moves: done.clone(),
        undone: false,
    };
    std::fs::create_dir_all(record_dir).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&record_dir.join(RECORD), &serde_json::to_vec_pretty(&rec).map_err(|e| e.to_string())?)?;
    Ok(ImportDone {
        copied: done.len() as u32,
        kept: done.iter().filter_map(|d| d.before.as_deref()).map(|b| rel_to(&larp.root, b)).collect(),
        backup,
    })
}

fn load(record_dir: &Path) -> Option<Record> {
    serde_json::from_slice(&std::fs::read(record_dir.join(RECORD)).ok()?).ok()
}

/// The last copy into this install (for the Desfazer button).
pub fn last_in(larp: &Larp, record_dir: &Path) -> Option<ImportLast> {
    let r = load(record_dir)?;
    (key(&r.larp_root) == key(&larp.root)).then_some(ImportLast { at: r.at, source_short: r.source_short, items: r.moves.len() as u32, undone: r.undone })
}

/// Puts back what the last copy kept aside; what it copied goes aside as `<name>-imported`.
pub fn undo_in(larp: &Larp, record_dir: &Path) -> Result<ImportDone, String> {
    undo_with(larp, record_dir, &|a, b| std::fs::rename(a, b))
}

/// An item an older undo already put back: its kept copy is gone and the install's item is there.
fn put_back_already(d: &Done) -> bool {
    d.undone || d.before.as_deref().is_some_and(|b| !b.exists() && d.dest.exists())
}

/// As [`undo_in`], renaming through `rename`. Each item put back is written to the record at once,
/// so an undo cut short (a file in use) and clicked again never moves the install's own items aside.
fn undo_with(larp: &Larp, record_dir: &Path, rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<ImportDone, String> {
    let mut r = load(record_dir).filter(|r| key(&r.larp_root) == key(&larp.root)).ok_or("Não há cópia para desfazer nesta pasta do jogo.")?;
    if r.undone {
        return Err("Essa cópia já foi desfeita.".into());
    }
    let save = |r: &Record| crate::prefs::write_atomic(&record_dir.join(RECORD), &serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?);
    let st = stamp();
    let mut kept = Vec::new();
    for i in (0..r.moves.len()).rev() {
        let d = r.moves[i].clone();
        if put_back_already(&d) {
            continue;
        }
        if d.dest.exists() {
            let aside = aside_name(&d.dest, "imported", &st);
            rename(&d.dest, &aside).map_err(|e| format!("não consegui renomear {} (está em uso?): {e}", rel_to(&larp.root, &d.dest)))?;
            kept.push(rel_to(&larp.root, &aside));
        }
        if let Some(b) = d.before.as_deref().filter(|b| b.exists()) {
            rename(b, &d.dest).map_err(|e| format!("não consegui pôr {} de volta: {e}", rel_to(&larp.root, &d.dest)))?;
        }
        r.moves[i].undone = true;
        save(&r)?;
    }
    r.undone = true;
    save(&r)?;
    Ok(ImportDone { copied: r.moves.len() as u32, kept, backup: None })
}

// ------------------------------------------------------------------ the app's side

static LOCK: Mutex<()> = Mutex::new(());
static IMPORTING: AtomicBool = AtomicBool::new(false);

/// True while a copy or its undo runs (the game may not start meanwhile).
pub fn importing() -> bool {
    IMPORTING.load(Ordering::SeqCst)
}

fn record_dir() -> PathBuf {
    crate::prefs::data_dir().join("saves-import")
}

fn guarded<T>(f: impl FnOnce(&Larp) -> Result<T, String>) -> Result<T, String> {
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            IMPORTING.store(false, Ordering::SeqCst);
        }
    }
    let l = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or("Escolha a pasta do jogo primeiro.")?;
    let _g = LOCK.try_lock().map_err(|_| "Uma cópia de saves já está rodando.")?;
    // the flag first, then the checks (as saves::restore): a Jogar in between sees one or the other
    IMPORTING.store(true, Ordering::SeqCst);
    let _f = Flag;
    if crate::game::running() || crate::game::starting() {
        return Err("Feche o jogo antes de copiar saves e ajustes.".into());
    }
    if crate::saves::restoring() || crate::vault::restoring() {
        return Err("Outra ação está mexendo na pasta do jogo: espere terminar.".into());
    }
    f(&l)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// What a copy from `path` would do (nothing is written).
// ------------------------------------------------------------------ where saves may be (first run)

/// Another install found on this PC whose saves can be brought over (only read).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Candidate {
    /// The folder to pass to `saves_import_plan` (the install's root, or its data folder).
    pub path: String,
    /// Short form for the screen.
    pub short: String,
    /// larpcity (the folder an older ShieldSix used), vodka, clancy, larp_data, other.
    pub kind: &'static str,
    /// Titles with something to copy.
    pub titles: u32,
    /// The install has a cache folder (offered too: dist::import_cache).
    pub has_cache: bool,
}

fn kind_of(p: &Path, legacy: Option<&Path>) -> &'static str {
    if legacy.is_some_and(|l| key(l) == key(p)) {
        return "larpcity";
    }
    let low = key(p);
    if low.contains("vodka") {
        "vodka"
    } else if low.contains("clancy") {
        "clancy"
    } else if low.ends_with("\\larp\\data") || low.ends_with("\\larp") {
        "larp_data"
    } else {
        "other"
    }
}

/// The folders to look in, in order: the LarpCity folder an older ShieldSix used (prefs
/// `legacy_larp_dir`), `%LOCALAPPDATA%\larp\data` (LARP's default), VODKA's and Clancy's homes and
/// any `%LOCALAPPDATA%` folder named after one of them (data at depth 1 or 2, as VODKA looks).
pub fn candidate_dirs(legacy: Option<&Path>, local: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(l) = legacy {
        v.push(l.to_path_buf());
    }
    if let Some(local) = local {
        v.push(local.join("larp"));
        if let Ok(rd) = std::fs::read_dir(local) {
            let mut kids: Vec<PathBuf> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.path()).filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                ["vodka", "clancy", "larp", "americas", "gta"].iter().any(|w| n.contains(w)) && n != "shieldsix"
            }).collect();
            kids.sort();
            for k in kids {
                v.push(k.clone());
                if let Ok(rd) = std::fs::read_dir(&k) {
                    let mut sub: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("data").is_dir()).collect();
                    sub.sort();
                    v.extend(sub);
                }
            }
        }
    }
    v
}

/// Installs with saves among `dirs`, never the root `exclude` (the ShieldSix one), each once.
pub fn candidates_in(dirs: &[PathBuf], exclude: &Path, legacy: Option<&Path>) -> Vec<Candidate> {
    let ex = key(&exclude.join("data"));
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for d in dirs {
        let data = if has_titles(&d.join("data")) { d.join("data") } else if has_titles(d) { d.clone() } else { continue };
        let k = key(&data);
        if k == ex || seen.contains(&k) {
            continue;
        }
        seen.push(k);
        let root = if data.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("data")) { data.parent().map(Path::to_path_buf).unwrap_or_else(|| data.clone()) } else { data.clone() };
        let titles = crate::saves::titles(&data).iter().filter(|t| TITLE_ITEMS.iter().any(|(n, _)| data.join(t).join(n).exists())).count() as u32;
        out.push(Candidate {
            path: root.to_string_lossy().into_owned(),
            short: crate::pcsetup::short_path(&root),
            kind: kind_of(&root, legacy),
            titles,
            has_cache: root.join("cache").is_dir() && root != data,
        });
    }
    out
}

#[tauri::command]
pub async fn saves_import_candidates() -> Result<Vec<Candidate>, String> {
    blocking(|| {
        let p = crate::prefs::load();
        let legacy = p.legacy_larp_dir.as_deref().map(PathBuf::from);
        let root = crate::dist::install_root().or_else(|| p.larp_dir.as_deref().map(PathBuf::from)).unwrap_or_default();
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        Ok(candidates_in(&candidate_dirs(legacy.as_deref(), local.as_deref()), &root, legacy.as_deref()))
    })
    .await
}

#[tauri::command]
pub async fn saves_import_plan(path: String) -> Result<ImportPlan, String> {
    blocking(move || {
        let l = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or("Escolha a pasta do jogo primeiro.")?;
        plan_in(&l, &path)
    })
    .await
}

#[tauri::command]
pub async fn saves_import_apply(path: String) -> Result<ImportDone, String> {
    blocking(move || guarded(|l| apply_in(l, &path, &record_dir(), &crate::saves::backup_root()))).await
}

#[tauri::command]
pub async fn saves_import_undo() -> Result<ImportDone, String> {
    blocking(|| guarded(|l| undo_in(l, &record_dir()))).await
}

#[tauri::command]
pub async fn saves_import_last() -> Result<Option<ImportLast>, String> {
    blocking(|| Ok(crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).and_then(|l| last_in(&l, &record_dir())))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("shieldsix-import-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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

    /// An install: bin\larp.exe + launch.ps1, data\7952987A\{saves,storage,settings.ini}, controls.ini.
    fn install(root: &Path, tag: &str) -> Larp {
        put(&root.join("bin").join("larp.exe"), "x");
        put(&root.join("bin").join("launch.ps1"), "x");
        let t = root.join("data").join("7952987A");
        put(&t.join("saves").join("0009000000000001").join("v1").join("0"), &format!("save {tag}"));
        put(&t.join("storage").join("x.bin"), &format!("storage {tag}"));
        put(&t.join("settings.ini"), &format!("frame_rate={tag}"));
        put(&root.join("controls.ini"), &format!("keys {tag}"));
        Larp::new(root)
    }

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn source_found_from_root_data_saves_and_parent() {
        let t = Tmp::new("resolve");
        let old = t.0.join("Jogos").join("Larp-antigo");
        install(&old, "old");
        let cur = install(&t.0.join("Atual").join("Larp"), "new");
        let own = crate::saves::data_root(&cur);
        let want = Source { data: old.join("data"), root: Some(old.clone()) };
        assert_eq!(resolve_source(&old, &own), Some(want.clone()), "the install");
        assert_eq!(resolve_source(&old.join("data"), &own), Some(want.clone()), "its data folder");
        assert_eq!(resolve_source(&old.join("data").join("7952987A"), &own), Some(want.clone()), "a title folder");
        assert_eq!(resolve_source(&old.join("data").join("7952987A").join("saves"), &own), Some(want.clone()), "its saves folder");
        assert_eq!(resolve_source(&t.0.join("Jogos"), &own), Some(want.clone()), "the folder above");
        // a bare data folder copied somewhere (no install around it)
        let bare = t.0.join("copia");
        put(&bare.join("7952987A").join("saves").join("a").join("0"), "x");
        assert_eq!(resolve_source(&bare, &own), Some(Source { data: bare.clone(), root: None }));
        // the current install is never the source; an empty folder finds nothing
        assert_eq!(resolve_source(&cur.root, &own), None);
        assert_eq!(resolve_source(&own, &own), None);
        std::fs::create_dir_all(t.0.join("vazio")).unwrap();
        assert_eq!(resolve_source(&t.0.join("vazio"), &own), None);
        assert!(source_of(&cur, &cur.root.to_string_lossy()).unwrap_err().contains("pasta do jogo atual"));
    }

    #[test]
    fn aside_names_never_take_an_existing_one() {
        let t = Tmp::new("names");
        let d = t.0.join("saves");
        std::fs::create_dir_all(&d).unwrap();
        let f = t.0.join("settings.ini");
        put(&f, "x");
        let n = t.0.join("LEIAME");
        put(&n, "x");
        assert_eq!(aside_name(&d, "before-copy", "20261211-101500"), t.0.join("saves-before-copy"));
        assert_eq!(aside_name(&f, "before-copy", "20261211-101500"), t.0.join("settings-before-copy.ini"));
        assert_eq!(aside_name(&n, "before-copy", "20261211-101500"), t.0.join("LEIAME-before-copy"));
        std::fs::create_dir_all(t.0.join("saves-before-copy")).unwrap();
        assert_eq!(aside_name(&d, "before-copy", "20261211-101500"), t.0.join("saves-before-copy-20261211-101500"));
        std::fs::create_dir_all(t.0.join("saves-before-copy-20261211-101500")).unwrap();
        assert_eq!(aside_name(&d, "before-copy", "20261211-101500"), t.0.join("saves-before-copy-20261211-101500-2"));
        put(&t.0.join("settings-before-copy.ini"), "y");
        assert_eq!(aside_name(&f, "before-copy", "20261211-101500"), t.0.join("settings-before-copy-20261211-101500.ini"));
        assert_eq!(aside_name(&d, "imported", "1"), t.0.join("saves-imported"));
    }

    #[test]
    fn plan_lists_copies_and_renames_and_writes_nothing() {
        let t = Tmp::new("plan");
        let old = t.0.join("Larp-antigo");
        install(&old, "old");
        put(&old.join("data").join("7952987A").join("menu_style.ini"), "m");
        let cur = Larp::new(t.0.join("Larp"));
        put(&cur.root.join("bin").join("larp.exe"), "x");
        put(&cur.root.join("bin").join("launch.ps1"), "x");
        put(&cur.root.join("data").join("7952987A").join("settings.ini"), "frame_rate=new");
        let p = plan_in(&cur, &old.to_string_lossy()).unwrap();
        let rels: Vec<&str> = p.items.iter().map(|i| i.rel.as_str()).collect();
        assert_eq!(rels, ["data\\7952987A\\saves", "data\\7952987A\\storage", "data\\7952987A\\settings.ini", "data\\7952987A\\menu_style.ini", "controls.ini"]);
        assert_eq!(p.renames, 1);
        assert_eq!(p.items[2].keep_as.as_deref(), Some("settings-before-copy.ini"));
        assert!(p.items[0].keep_as.is_none() && p.items[0].files == 1);
        assert_eq!(p.titles, ["7952987A"]);
        assert!(!cur.root.join("data").join("7952987A").join("saves").exists(), "a plan writes nothing");
    }

    #[test]
    fn copy_keeps_what_was_there_and_undo_puts_it_back() {
        let t = Tmp::new("apply");
        let old = install(&t.0.join("Larp-antigo"), "old");
        let cur = install(&t.0.join("Larp"), "new");
        let rec = t.0.join("rec");
        let bk = t.0.join("bk");
        let td = cur.root.join("data").join("7952987A");
        // a name already taken: the time goes in
        std::fs::create_dir_all(td.join("saves-before-copy")).unwrap();
        let r = apply_in(&cur, &old.root.join("data").join("7952987A").join("saves").to_string_lossy(), &rec, &bk).unwrap();
        assert_eq!(r.copied, 4);
        assert!(r.backup.is_some(), "the saves were backed up first");
        assert_eq!(r.kept.len(), 4);
        assert_eq!(read(&td.join("saves").join("0009000000000001").join("v1").join("0")), "save old");
        assert_eq!(read(&td.join("settings.ini")), "frame_rate=old");
        assert_eq!(read(&cur.root.join("controls.ini")), "keys old");
        assert_eq!(read(&td.join("settings-before-copy.ini")), "frame_rate=new");
        assert_eq!(read(&cur.root.join("controls-before-copy.ini")), "keys new");
        let kept_saves = std::fs::read_dir(&td).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.starts_with("saves-before-copy-")).expect("timestamped name");
        assert_eq!(read(&td.join(&kept_saves).join("0009000000000001").join("v1").join("0")), "save new");
        assert!(!td.join("saves.import-new").exists());
        // the source is untouched
        assert_eq!(read(&old.root.join("data").join("7952987A").join("settings.ini")), "frame_rate=old");
        let last = last_in(&cur, &rec).unwrap();
        assert_eq!((last.items, last.undone), (4, false));
        assert!(last_in(&old, &rec).is_none(), "the record is for the install it copied into");
        // undo: the install's own back in place, the copies aside, nothing deleted
        let u = undo_in(&cur, &rec).unwrap();
        assert_eq!(u.kept.len(), 4);
        assert_eq!(read(&td.join("saves").join("0009000000000001").join("v1").join("0")), "save new");
        assert_eq!(read(&td.join("settings.ini")), "frame_rate=new");
        assert_eq!(read(&cur.root.join("controls.ini")), "keys new");
        assert_eq!(read(&td.join("settings-imported.ini")), "frame_rate=old");
        assert_eq!(read(&td.join("saves-imported").join("0009000000000001").join("v1").join("0")), "save old");
        assert!(td.join("saves-before-copy").is_dir(), "the folder that was there before stays");
        assert!(last_in(&cur, &rec).unwrap().undone);
        assert!(undo_in(&cur, &rec).is_err(), "only once");
    }

    #[test]
    fn an_undo_cut_short_and_repeated_never_moves_the_installs_own_items() {
        let t = Tmp::new("undo-twice");
        let old = install(&t.0.join("Larp-antigo"), "old");
        let cur = install(&t.0.join("Larp"), "new");
        let rec = t.0.join("rec");
        let td = cur.root.join("data").join("7952987A");
        apply_in(&cur, &old.root.join("data").join("7952987A").join("saves").to_string_lossy(), &rec, &t.0.join("bk")).unwrap();
        // the first undo stops at the saves folder (in use), after the later items were put back
        let fail_saves = |a: &Path, b: &Path| {
            if a == td.join("saves") {
                return Err(std::io::Error::other("em uso"));
            }
            std::fs::rename(a, b)
        };
        assert!(undo_with(&cur, &rec, &fail_saves).is_err());
        assert_eq!(read(&td.join("settings.ini")), "frame_rate=new");
        assert_eq!(read(&cur.root.join("controls.ini")), "keys new");
        assert!(!last_in(&cur, &rec).unwrap().undone);
        // clicked again: only the saves are left to do; the items already back stay where they are
        let u = undo_in(&cur, &rec).unwrap();
        assert_eq!(u.kept, vec!["data\\7952987A\\saves-imported".to_string()]);
        assert_eq!(read(&td.join("settings.ini")), "frame_rate=new");
        assert_eq!(read(&cur.root.join("controls.ini")), "keys new");
        assert_eq!(read(&td.join("saves").join("0009000000000001").join("v1").join("0")), "save new");
        assert_eq!(read(&td.join("saves-imported").join("0009000000000001").join("v1").join("0")), "save old");
        let names: Vec<String> = std::fs::read_dir(&td).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.iter().filter(|n| n.contains("imported")).count(), 3, "{names:?}");
        assert!(last_in(&cur, &rec).unwrap().undone);
    }

    #[test]
    fn an_old_record_without_marks_still_skips_items_already_put_back() {
        let t = Tmp::new("undo-old");
        let d = t.0.join("settings.ini");
        put(&d, "mine");
        // its kept copy is gone and the install's item is back: an earlier undo did it
        let back = Done { dest: d.clone(), before: Some(t.0.join("settings-before-copy.ini")), undone: false };
        assert!(put_back_already(&back));
        put(&t.0.join("settings-before-copy.ini"), "kept");
        assert!(!put_back_already(&back));
        // the install had none: nothing tells, the copy goes aside as usual
        assert!(!put_back_already(&Done { dest: d.clone(), before: None, undone: false }));
        assert!(put_back_already(&Done { dest: d, before: None, undone: true }));
        // a record written before the mark existed still reads
        let r: Done = serde_json::from_str(r#"{"dest":"C:\\x","before":null}"#).unwrap();
        assert!(!r.undone);
    }

    #[test]
    fn copy_into_an_install_without_saves() {
        let t = Tmp::new("fresh");
        let old = install(&t.0.join("Larp-antigo"), "old");
        let cur = Larp::new(t.0.join("Larp"));
        put(&cur.root.join("bin").join("larp.exe"), "x");
        put(&cur.root.join("bin").join("launch.ps1"), "x");
        let r = apply_in(&cur, &t.0.to_string_lossy(), &t.0.join("rec"), &t.0.join("bk")).unwrap();
        assert_eq!((r.copied, r.kept.len(), r.backup), (4, 0, None));
        assert_eq!(read(&cur.root.join("data").join("7952987A").join("storage").join("x.bin")), "storage old");
        let _ = old;
        // undo moves the copies aside (the install had none)
        undo_in(&cur, &t.0.join("rec")).unwrap();
        assert!(!cur.root.join("data").join("7952987A").join("storage").exists());
        assert!(cur.root.join("data").join("7952987A").join("storage-imported").is_dir());
    }

    #[test]
    fn candidates_find_other_installs_and_skip_the_root() {
        let base = std::env::temp_dir().join(format!("ss-cand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let local = base.join("Local");
        let mk = |d: &Path| {
            std::fs::create_dir_all(d.join("data\\7952987A\\saves")).unwrap();
            std::fs::write(d.join("data\\7952987A\\saves\\s1"), "x").unwrap();
        };
        let legacy = base.join("Jogos\\Larp");
        mk(&legacy);
        std::fs::create_dir_all(legacy.join("cache")).unwrap();
        mk(&local.join("larp"));
        mk(&local.join("VODKA"));
        mk(&local.join("ClancyLarp\\home"));
        let root = local.join("ShieldSix\\game");
        mk(&root);
        std::fs::create_dir_all(local.join("gta-empty")).unwrap();
        let dirs = candidate_dirs(Some(&legacy), Some(&local));
        let c = candidates_in(&dirs, &root, Some(&legacy));
        let kinds: Vec<&str> = c.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, vec!["larpcity", "larp_data", "clancy", "vodka"], "{c:?}");
        assert!(c[0].has_cache && c[0].titles == 1);
        assert!(c.iter().all(|c| !c.path.to_lowercase().contains("shieldsix")));
        // the same data folder twice (legacy is also found under LOCALAPPDATA) appears once
        let twice = candidates_in(&[legacy.clone(), legacy.join("data")], &root, None);
        assert_eq!(twice.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}
