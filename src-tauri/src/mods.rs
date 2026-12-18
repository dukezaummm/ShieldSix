//! Optional mods the owner installs from the kit: `DUKE-LARP-XESS\Mods\<id>\manifest.json` plus
//! the files laid out relative to the LARP folder. Every file has its version, origin, SHA-256 and
//! role in the manifest; an install keeps a copy of every file it replaces under
//! `<LARP>\Backups\mods\<id>\<timestamp>\` and writes what it did to
//! `<LARP>\Backups\mods\<id>\installed.json`, so a removal puts the LARP folder back as it was.
//! A file of another component (the LARP's own, the kit's, another mod's) is never overwritten.
//!
//! Messages never carry a path of this computer: only paths relative to the LARP folder.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kit::{self, ActionResult, Outcome};
use crate::larp::{self, Larp};

// ------------------------------------------------------------------ the package

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
pub struct Hotkeys {
    #[serde(default)]
    pub keyboard: Option<String>,
    #[serde(default)]
    pub controller: Option<String>,
}

/// One in-game control the launcher shows as key caps: keyboard alternatives and controller alternatives.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
pub struct Control {
    pub action: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub pad: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Compat {
    /// `"any"`, or the LARP versions the package is made for.
    #[serde(default)]
    pub larp: Value,
    /// Versions it was run on in game (may be empty).
    #[serde(default)]
    pub tested: Vec<String>,
    #[serde(default)]
    pub game_build: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Compat {
    /// `larp` is "any" (or missing).
    pub fn any(&self) -> bool {
        match &self.larp {
            Value::String(s) => s.trim().eq_ignore_ascii_case("any"),
            Value::Null => true,
            _ => false,
        }
    }
    /// The versions `larp` lists (empty for "any").
    pub fn listed(&self) -> Vec<String> {
        match &self.larp {
            Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            Value::String(s) if !self.any() => vec![s.clone()],
            _ => Vec::new(),
        }
    }
    /// Listed and tested versions together: a version in either is a known one.
    pub fn known(&self) -> Vec<String> {
        let mut v = self.listed();
        v.extend(self.tested.iter().cloned());
        v
    }
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Clone, Debug)]
pub struct PkgFile {
    /// Where it goes, relative to the LARP folder.
    pub path: String,
    /// Where it is in the package (default: `path`).
    #[serde(default)]
    pub src: Option<String>,
    pub sha256: String,
    pub bytes: u64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub origin: String,
    /// False: kept in the package only (licences, docs), or the optional loader (see [`wanted`]).
    #[serde(default = "yes")]
    pub install: bool,
    #[serde(default)]
    pub optional: bool,
    /// A config file the new version must overwrite even when the user changed it (default: the user's copy stays).
    #[serde(default)]
    pub replace: bool,
    /// Never goes over another file of that name (a proxy DLL such as bin\xinput1_4.dll): a
    /// different file there, not put there by this mod, refuses the install instead of being backed up.
    #[serde(default)]
    pub exclusive: bool,
}

/// A mod that may not be installed together with this one (both directions: either manifest may say it).
#[derive(Deserialize, Clone, Debug)]
pub struct Exclusion {
    #[serde(rename = "mod", alias = "id")]
    pub id: String,
    #[serde(default)]
    pub reason: String,
}

impl PkgFile {
    pub fn src_rel(&self) -> Result<PathBuf, String> {
        rel_of(self.src.as_deref().unwrap_or(&self.path))
    }
    /// The optional loader (bin\xinput1_4.dll): only for a larp.exe without a mods loader of its own.
    pub fn is_loader(&self) -> bool {
        self.role.eq_ignore_ascii_case("loader") && !self.install
    }
    /// A settings file the user may edit (role "config"/"settings", or an `.ini` without a role):
    /// a reinstall or an update keeps the user's changed copy unless the manifest marks it `replace`.
    pub fn is_user_config(&self) -> bool {
        let role = self.role.trim().to_ascii_lowercase();
        let ini = self.path.to_ascii_lowercase().ends_with(".ini");
        !self.replace && (role == "config" || role == "settings" || (role.is_empty() && ini))
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub title: String,
    pub version: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub origin: Value,
    #[serde(default)]
    pub hotkeys: Hotkeys,
    /// Plain-language steps ("how to use"), shown as a numbered list.
    #[serde(default)]
    pub guide: Vec<String>,
    /// In-game controls table.
    #[serde(default)]
    pub controls: Vec<Control>,
    /// One line under the controls table.
    #[serde(default)]
    pub controls_note: Option<String>,
    #[serde(default)]
    pub compat: Compat,
    #[serde(default)]
    pub conflicts: Vec<Value>,
    /// Mods that never go in beside this one (same hotkey, two loaders): installing either one while
    /// the other is installed is refused, whichever manifest names the other.
    #[serde(default)]
    pub excludes: Vec<Exclusion>,
    pub files: Vec<PkgFile>,
    /// "profile:<id>": a component the kit installs and removes with that profile (OptiScaler, profile 9).
    /// Not a mod of the Mods tab: not listed there, and never installed or removed from it.
    #[serde(default, rename = "managedBy")]
    pub managed_by: Option<String>,
    /// "DRAFT: <why>": a package the kit's export leaves out (licence or test still open). The Mods
    /// tab still installs it on this PC, marked "rascunho: só neste PC" and confirmed with the why.
    #[serde(default)]
    pub status: Option<String>,
}

impl Manifest {
    /// The why of a DRAFT package (the text after "DRAFT", without the ':'), or None for a finished one.
    /// A bare "DRAFT" gives an empty why.
    pub fn draft(&self) -> Option<String> {
        let s = self.status.as_deref()?.trim();
        let head = s.get(..5)?;
        if !head.eq_ignore_ascii_case("draft") {
            return None;
        }
        Some(s[5..].trim_start_matches([':', ' ', '-']).trim().to_string())
    }
}

/// `<kit>\Mods`.
pub fn mods_dir(larp: &Larp) -> PathBuf {
    larp.kit().join("Mods")
}

/// The Lafy Music mod's music folder: the asi reads its data folder by that fixed name (never shown).
pub fn lafy_music_dir(larp: &Larp) -> PathBuf {
    larp.root.join("mods").join("gta6-custom-radio").join("music")
}

/// Folder names a mod needs on disk but the screen never shows (the Lafy Music data folder): each
/// becomes the mod's own short name in any text the screen gets.
const HIDDEN_NAMES: [(&str, &str); 1] = [("gta6-custom-radio", "lafy")];

/// `s` with every hidden folder name replaced (any case).
pub fn hide_names(s: &str) -> String {
    let mut out = s.to_string();
    for (from, to) in HIDDEN_NAMES {
        loop {
            let low = out.to_ascii_lowercase();
            let Some(i) = low.find(from) else { break };
            out.replace_range(i..i + from.len(), to);
        }
    }
    out
}

fn hide_value(v: &mut Value) {
    match v {
        Value::String(s) => *s = hide_names(s),
        Value::Array(a) => a.iter_mut().for_each(hide_value),
        Value::Object(o) => o.values_mut().for_each(hide_value),
        _ => {}
    }
}

/// What a mods command sends to the screen: the result (or the error) with no hidden folder name in it.
pub fn for_screen<T: Serialize>(r: Result<T, String>) -> Result<Value, String> {
    let x = r.map_err(|e| hide_names(&e))?;
    let mut v = serde_json::to_value(x).map_err(|e| e.to_string())?;
    hide_value(&mut v);
    Ok(v)
}

/// `<LARP>\Backups\mods\<id>`: the install record and the copies of what an install replaced.
pub fn backup_root(larp: &Larp, id: &str) -> PathBuf {
    larp.root.join("Backups").join("mods").join(id)
}

fn record_path(larp: &Larp, id: &str) -> PathBuf {
    backup_root(larp, id).join("installed.json")
}

/// A package id: letters, digits, `-` and `_`, never read as a path.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Top folders of the LARP a mod may never write: the kit, the backups, the saves, the caches, the logs.
const FORBIDDEN_TOP: [&str; 5] = ["duke-larp-xess", "backups", "data", "cache", "logs"];

/// A manifest path (`bin/xinput1_4.dll`, `mods\Kerosene\x.ini`) as a relative path inside the LARP
/// folder: no drive, no root, no `..`, no odd characters, not in a forbidden top folder.
pub fn rel_of(s: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = s.split(['/', '\\']).collect();
    let bad = |why: &str| format!("caminho inválido no manifesto ({why}): {s}");
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return Err(bad("vazio ou absoluto"));
    }
    for p in &parts {
        if *p == "." || *p == ".." {
            return Err(bad("sobe de pasta"));
        }
        if p.chars().any(|c| matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control()) || p.ends_with(['.', ' ']) {
            return Err(bad("caractere proibido"));
        }
    }
    if FORBIDDEN_TOP.contains(&parts[0].to_ascii_lowercase().as_str()) {
        return Err(bad("pasta reservada"));
    }
    Ok(parts.iter().collect())
}

/// A relative path as the screen shows it (forward slashes).
pub fn shown(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

fn key_of(rel: &Path) -> String {
    shown(rel).to_ascii_lowercase()
}

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|e| format!("manifest.json ilegível: {e}"))?;
    let m: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("manifest.json inválido: {e}"))?;
    if !valid_id(&m.id) {
        return Err(format!("id inválido no manifesto: {}", m.id));
    }
    if m.files.is_empty() {
        return Err("o manifesto não lista nenhum arquivo".into());
    }
    let mut seen = BTreeSet::new();
    for f in &m.files {
        let rel = rel_of(&f.path)?;
        f.src_rel()?;
        if !seen.insert(key_of(&rel)) {
            return Err(format!("arquivo repetido no manifesto: {}", f.path));
        }
        if f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("SHA-256 inválido no manifesto para {}", f.path));
        }
    }
    Ok(m)
}

/// The package `id` from the kit, its folder name equal to its id.
pub fn package(larp: &Larp, id: &str) -> Result<(PathBuf, Manifest), String> {
    if !valid_id(id) {
        return Err(format!("Pacote de mod inválido: {id}"));
    }
    let dir = mods_dir(larp).join(id);
    if !dir.join("manifest.json").is_file() {
        return Err(format!("O pacote de mod {id} não está no kit (Mods\\{id})."));
    }
    let m = read_manifest(&dir).map_err(|e| format!("Mods\\{id}: {e}"))?;
    if m.id != id {
        return Err(format!("Mods\\{id}: o manifesto diz id {}, não {id}.", m.id));
    }
    Ok((dir, m))
}

/// Every package file against the manifest (size and SHA-256). Nothing is copied from a package that fails.
pub fn verify_package(dir: &Path, m: &Manifest) -> Result<(), String> {
    for f in &m.files {
        let rel = f.src_rel()?;
        let p = dir.join(&rel);
        let meta = std::fs::metadata(&p).map_err(|_| format!("o pacote não tem {}", f.path))?;
        if !meta.is_file() {
            return Err(format!("o pacote não tem {}", f.path));
        }
        if meta.len() != f.bytes {
            return Err(format!("{} no pacote tem {} bytes, o manifesto diz {}", f.path, meta.len(), f.bytes));
        }
        let h = larp::sha256_file(&p).map_err(|e| format!("não consegui ler {} no pacote: {e}", f.path))?;
        if !h.eq_ignore_ascii_case(&f.sha256) {
            return Err(format!("{} no pacote não confere com o SHA-256 do manifesto", f.path));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ which files go in

/// The text larp.exe carries when it has a mods loader of its own (1.3.x loads mods\ViceHook.dll itself).
const BUILTIN_LOADER_MARK: &[u8] = b"LARP_NO_MODS";

type ExeKey = (PathBuf, u64, Option<std::time::SystemTime>);
static BUILTIN: std::sync::Mutex<Option<(ExeKey, bool)>> = std::sync::Mutex::new(None);

/// Some(true) when the game's exe (bin\shield.exe) has its own mods loader; None when it cannot be read.
/// Read again whenever the exe changes (an update or a rollback replaces it).
pub fn builtin_loader(larp: &Larp) -> Option<bool> {
    let exe = larp.exe();
    let meta = std::fs::metadata(&exe).ok()?;
    let key: ExeKey = (exe.clone(), meta.len(), meta.modified().ok());
    if let Ok(c) = BUILTIN.lock() {
        if let Some((k, v)) = c.as_ref() {
            if *k == key {
                return Some(*v);
            }
        }
    }
    let bytes = std::fs::read(&exe).ok()?;
    let has = bytes.windows(BUILTIN_LOADER_MARK.len()).any(|w| w == BUILTIN_LOADER_MARK);
    if let Ok(mut c) = BUILTIN.lock() {
        *c = Some((key, has));
    }
    Some(has)
}

/// The package files that go into the LARP folder: those marked to install, plus the optional
/// loader only when larp.exe has no loader of its own (unknown: not installed).
pub fn wanted(m: &Manifest, builtin: Option<bool>) -> Vec<&PkgFile> {
    m.files.iter().filter(|f| f.install || (f.is_loader() && builtin == Some(false))).collect()
}

// ------------------------------------------------------------------ the install record

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileAction {
    /// Was not there before the mod: a removal deletes it.
    Added,
    /// Another file was there: kept in `backup`, put back by a removal.
    Replaced,
    /// The very same file was there already (not put there by this install): a removal leaves it.
    Kept,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecFile {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub origin: String,
    pub action: FileAction,
    /// The file that was there before the mod, relative to `Backups\mods\<id>\`.
    #[serde(default)]
    pub backup: Option<String>,
    #[serde(default)]
    pub backup_sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecStatus {
    /// Written before the first file is copied: a crash leaves a record a removal can use.
    Installing,
    Installed,
    Removed,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Record {
    pub id: String,
    pub title: String,
    pub version: String,
    pub status: RecStatus,
    pub installed_at: String,
    #[serde(default)]
    pub removed_at: Option<String>,
    #[serde(default)]
    pub larp_version: Option<String>,
    pub files: Vec<RecFile>,
    /// Folders the mod made (relative): removed again when empty.
    #[serde(default)]
    pub created_dirs: Vec<String>,
    /// Every copy taken before a file was written (relative to `Backups\mods\<id>\`), originals or not.
    #[serde(default)]
    pub saves: Vec<String>,
    /// Files a removal left in place because they changed after the install.
    #[serde(default)]
    pub left: Vec<String>,
}

pub fn read_record(larp: &Larp, id: &str) -> Option<Record> {
    let t = std::fs::read_to_string(record_path(larp, id)).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// A record of a mod in place (installed, or an install that stopped half-way).
fn live_record(larp: &Larp, id: &str) -> Option<Record> {
    read_record(larp, id).filter(|r| r.status != RecStatus::Removed)
}

fn write_record(larp: &Larp, rec: &Record) -> Result<(), String> {
    let text = serde_json::to_string_pretty(rec).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&record_path(larp, &rec.id), text.as_bytes()).map_err(|_| format!("não consegui gravar o registro do mod {} (Backups\\mods\\{}\\installed.json)", rec.id, rec.id))
}

// ------------------------------------------------------------------ files of other components

#[derive(Deserialize, Default)]
struct KitState {
    #[serde(default)]
    added: Vec<Value>,
    #[serde(default)]
    replaced: Vec<Value>,
    /// The kit's OptiScaler (profile 9): `files` in bin\optiscaler, `active` in bin\ (dxgi.dll, OptiScaler.ini).
    #[serde(default)]
    optiscaler: Value,
}

/// Paths the kit's `Backups\state.json` says it put in the LARP folder.
fn kit_paths(larp: &Larp) -> BTreeSet<String> {
    let Ok(t) = std::fs::read_to_string(larp.kit().join("Backups").join("state.json")) else { return BTreeSet::new() };
    let st: KitState = serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or_default();
    let opti = |k: &str| st.optiscaler.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (opti_files, opti_active) = (opti("files"), opti("active"));
    st.added
        .iter()
        .chain(st.replaced.iter())
        .chain(opti_files.iter())
        .chain(opti_active.iter())
        .filter_map(|v| v.get("path").and_then(Value::as_str))
        .filter_map(|p| rel_of(p).ok())
        .map(|p| key_of(&p))
        .collect()
}

/// Which other component `rel` belongs to, when it does: the LARP's own files and folders,
/// the kit's, another installed mod's. Such a file is never overwritten by a mod.
pub fn owner_of(larp: &Larp, rel: &Path, own_id: &str) -> Option<String> {
    let k = key_of(rel);
    let parts: Vec<&str> = k.split('/').collect();
    const CORE: [&str; 10] =
        ["bin/shield.exe", "bin/larp.exe", "bin/launch.ps1", "bin/configure.ps1", "options.ini", "controls.ini", "game-dir.txt", "build.txt", "series-s.cmd", "series-x.cmd"];
    if CORE.contains(&k.as_str()) {
        return Some("arquivo do jogo".into());
    }
    if parts.len() > 2 && parts[0] == "bin" {
        return Some(format!("componente do jogo em bin/{}", parts[1]));
    }
    if parts.len() == 2 && parts[0] == "bin" {
        let n = parts[1];
        if n.ends_with(".exe") || n.ends_with(".ps1") || n.starts_with("msvcp") || n.starts_with("vcruntime") || n.starts_with("rtx") {
            return Some("arquivo do jogo".into());
        }
    }
    if kit_paths(larp).contains(&k) {
        return Some("arquivo do kit".into());
    }
    if let Ok(rd) = std::fs::read_dir(larp.root.join("Backups").join("mods")) {
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if id == own_id || !valid_id(&id) {
                continue;
            }
            if let Some(r) = live_record(larp, &id) {
                if r.files.iter().any(|f| f.action != FileAction::Kept && rel_of(&f.path).is_ok_and(|p| key_of(&p) == k)) {
                    return Some(format!("arquivo do mod {}", r.title));
                }
            }
        }
    }
    None
}

// ------------------------------------------------------------------ what the screen gets

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModState {
    NotInstalled,
    Installed,
    Modified,
    Partial,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    Ok,
    Missing,
    Differs,
}

#[derive(Serialize, Clone, Debug)]
pub struct FileView {
    pub path: String,
    pub role: String,
    pub origin: String,
    pub sha256: String,
    pub bytes: u64,
    pub state: FileState,
    /// What was there before is kept in the mod's backups.
    pub backed_up: bool,
    /// Other installed mods that use this very file (path and SHA-256): it stays when this mod is removed.
    pub shared_with: Vec<String>,
    /// Goes into the LARP folder (false: licences and docs, or the loader a larp.exe with its own does not need).
    pub installs: bool,
    pub optional: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct CompatView {
    /// Made for any LARP version.
    pub any: bool,
    /// Versions `larp` lists (empty for any).
    pub larp: Vec<String>,
    /// Versions run in game (empty: not tested in game yet).
    pub tested: Vec<String>,
    /// The game build it depends on ("1.0.2.1"), when the manifest names one.
    pub game_build: Option<String>,
    pub notes: Option<String>,
    /// The LARP version in the folder ("1.3.0"), when known.
    pub installed: Option<String>,
    /// Listed in `larp`; null when the installed version is unknown.
    pub ok: Option<bool>,
    /// listed (tested on it), untested (another version: allowed, with a note), unknown (version not known: allowed).
    pub status: CompatStatus,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompatStatus {
    Listed,
    Untested,
    Unknown,
}

/// A LARP version against the versions a package was tested on. Never blocks an install.
pub fn compat_eval(tested: &[String], installed: Option<&str>) -> CompatStatus {
    match installed.map(bare) {
        None => CompatStatus::Unknown,
        Some(v) if v.is_empty() => CompatStatus::Unknown,
        Some(v) if tested.iter().any(|c| bare(c) == v) => CompatStatus::Listed,
        Some(_) => CompatStatus::Untested,
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ConflictView {
    pub text: String,
    pub path: Option<String>,
    /// That file is in the LARP folder now (install refused while it is).
    pub present: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OriginItem {
    pub key: String,
    pub value: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct ModView {
    pub id: String,
    pub title: String,
    pub version: String,
    pub base: String,
    pub license: String,
    pub description: Option<String>,
    pub origin: Vec<OriginItem>,
    pub hotkeys: Hotkeys,
    pub guide: Vec<String>,
    pub controls: Vec<Control>,
    pub controls_note: Option<String>,
    pub compat: CompatView,
    pub conflicts: Vec<ConflictView>,
    pub state: ModState,
    pub files: Vec<FileView>,
    /// Every package file matches the manifest.
    pub package_ok: bool,
    pub package_error: Option<String>,
    pub installed_version: Option<String>,
    pub installed_at: Option<String>,
    pub has_licenses: bool,
    /// Files the last removal left in place (changed after the install).
    pub left: Vec<String>,
    /// larp.exe has its own mods loader (the optional loader is not installed); null = unknown.
    pub builtin_loader: Option<bool>,
    /// The mods catalog's entry for this id (last catalog read), when it has one.
    pub remote: Option<crate::mods_remote::RemoteView>,
    /// The version kept in `Mods\<id>.prev-<v>` by the last update ("Voltar para vX").
    pub prev_version: Option<String>,
    /// Only in the catalog (no package in the kit yet): installing downloads it.
    pub remote_only: bool,
    /// A DRAFT package ([`Manifest::draft`]): the why, shown as "rascunho: só neste PC". Installs on
    /// this PC; the kit's export leaves it out. None for a finished package.
    pub draft: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ModsList {
    pub kit_found: bool,
    /// The version of the build in bin\larp.exe by its hash (official or native); None for a build of
    /// unknown origin, whatever BUILD.txt says.
    pub larp_version: Option<String>,
    /// bin\larp.exe is a build of unknown origin: compatibility "não verificada nesta build" (a warning, never a block).
    pub build_custom: bool,
    pub packages: Vec<ModView>,
    /// Packages that could not be read ("Mods\x: why").
    pub errors: Vec<String>,
    /// The mods catalog: configured, when it was read, offline.
    pub catalog: crate::mods_remote::CatalogStatus,
}

/// Free text from a manifest without a path of this computer (`C:\...`, `\\server\...`): such a word becomes its last part.
pub fn scrub(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let abs = w.as_bytes().get(1) == Some(&b':') && w.as_bytes().get(2).is_some_and(|c| *c == b'\\' || *c == b'/') || w.starts_with("\\\\");
            if abs {
                w.rsplit(['\\', '/']).find(|p| !p.is_empty()).unwrap_or("").to_string()
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn origin_items(v: &Value) -> Vec<OriginItem> {
    match v {
        Value::String(s) if !s.trim().is_empty() => vec![OriginItem { key: "source".into(), value: scrub(s.trim()) }],
        Value::Object(m) => m
            .iter()
            .filter_map(|(k, v)| {
                let s = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
                    _ => return None,
                };
                (!s.trim().is_empty()).then(|| OriginItem { key: k.clone(), value: scrub(s.trim()) })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The kit's packages that may not go in beside `m`: those `m` excludes and those that exclude `m`,
/// each once, as (id, title, reason). A package missing from the kit shows by its id.
fn exclusions(larp: &Larp, m: &Manifest) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut add = |id: &str, title: String, reason: &str| {
        if valid_id(id) && id != m.id && !out.iter().any(|(i, _, _)| i == id) {
            out.push((id.to_string(), title, reason.trim().to_string()));
        }
    };
    let pkgs: Vec<Manifest> = std::fs::read_dir(mods_dir(larp))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| !crate::mods_remote::is_side_dir(&n.to_string_lossy())))
                .filter_map(|p| read_manifest(&p).ok().filter(|x| p.file_name().is_some_and(|n| n.to_string_lossy() == x.id)))
                .collect()
        })
        .unwrap_or_default();
    let title_of = |id: &str| pkgs.iter().find(|p| p.id == id).map(|p| scrub(&p.title)).unwrap_or_else(|| id.to_string());
    for x in &m.excludes {
        add(&x.id, title_of(&x.id), &x.reason);
    }
    for p in &pkgs {
        if let Some(x) = p.excludes.iter().find(|x| x.id == m.id) {
            add(&p.id, scrub(&p.title), &x.reason);
        }
    }
    out
}

/// The text of an exclusion as the screen and the refusal show it.
fn exclusion_text(title: &str, reason: &str, installed: bool) -> String {
    match (installed, reason.is_empty()) {
        (true, false) => format!("{title} está instalado: {reason}"),
        (true, true) => format!("{title} está instalado e não fica junto com este mod: remova o outro pela aba Mods antes"),
        (false, false) => format!("não fica junto com {title}: {reason}"),
        (false, true) => format!("não fica junto com {title}"),
    }
}

/// A file of `m` marked `exclusive` whose place holds another file that this mod did not put there.
fn foreign_exclusive(larp: &Larp, m: &Manifest, rec: Option<&Record>, rel: &Path) -> bool {
    let k = key_of(rel);
    let Some(f) = m.files.iter().find(|f| f.exclusive && rel_of(&f.path).is_ok_and(|p| key_of(&p) == k)) else { return false };
    if rec.is_some_and(|r| r.files.iter().any(|x| x.action != FileAction::Kept && rel_of(&x.path).is_ok_and(|p| key_of(&p) == k))) {
        return false;
    }
    let p = larp.root.join(rel);
    p.exists() && !larp::sha256_file(&p).is_ok_and(|h| h.eq_ignore_ascii_case(&f.sha256))
}

fn conflict_views(larp: &Larp, m: &Manifest, rec: Option<&Record>) -> Vec<ConflictView> {
    let mut out = conflict_list(larp, m, rec);
    // An exclusive file of this mod with another file in its place (no conflicts entry for it in the manifest).
    for f in m.files.iter().filter(|f| f.exclusive) {
        let Ok(rel) = rel_of(&f.path) else { continue };
        if foreign_exclusive(larp, m, rec, &rel) && !out.iter().any(|c| c.path.as_deref() == Some(shown(&rel).as_str())) {
            out.push(ConflictView { text: "já há outro arquivo com esse nome (outro carregador ou mod); nunca é sobrescrito".into(), path: Some(shown(&rel)), present: true });
        }
    }
    for (id, title, reason) in exclusions(larp, m) {
        let installed = live_record(larp, &id).is_some();
        out.push(ConflictView { text: scrub(&exclusion_text(&title, &reason, installed)), path: None, present: installed });
    }
    out
}

fn conflict_list(larp: &Larp, m: &Manifest, rec: Option<&Record>) -> Vec<ConflictView> {
    let ours: BTreeSet<String> = m.files.iter().filter_map(|f| rel_of(&f.path).ok()).map(|p| key_of(&p)).collect();
    let present_ok = |p: &Path| !p.to_string_lossy().contains('*');
    let recorded: BTreeSet<String> = rec.map(|r| r.files.iter().filter_map(|f| rel_of(&f.path).ok()).map(|p| key_of(&p)).collect()).unwrap_or_default();
    let field = |o: &serde_json::Map<String, Value>, keys: &[&str]| keys.iter().find_map(|k| o.get(*k).and_then(Value::as_str)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    m.conflicts
        .iter()
        .filter_map(|c| {
            let (text, path) = match c {
                Value::String(s) => {
                    let p = (!s.trim().is_empty() && !s.contains(char::is_whitespace)).then(|| rel_of(s.trim()).ok()).flatten();
                    (s.trim().to_string(), p)
                }
                Value::Object(o) => {
                    let p = field(o, &["path", "file"]).and_then(|p| rel_of(&p).ok());
                    let name = field(o, &["name", "title", "what", "component", "id"]);
                    let why = field(o, &["note", "notes", "reason", "why", "text", "detail", "policy", "action", "status"]);
                    let text = match (name, why) {
                        (Some(n), Some(w)) => format!("{n}: {w}"),
                        (Some(n), None) => n,
                        (None, Some(w)) => w,
                        (None, None) => p.as_deref().map(shown).unwrap_or_default(),
                    };
                    (text, p)
                }
                _ => return None,
            };
            if text.is_empty() && path.is_none() {
                return None;
            }
            let present = path.as_ref().is_some_and(|p| {
                let k = key_of(p);
                if m.files.iter().any(|f| f.exclusive && rel_of(&f.path).is_ok_and(|q| key_of(&q) == k)) {
                    // This mod's own exclusive file: only another file in its place is a conflict.
                    return foreign_exclusive(larp, m, rec, p);
                }
                present_ok(p) && !ours.contains(&k) && !recorded.contains(&k) && larp.root.join(p).exists()
            });
            Some(ConflictView { text: scrub(&text), path: path.as_deref().map(shown), present })
        })
        .collect()
}

/// "v1.3.0" or "1.3.0" -> "1.3.0".
fn bare(v: &str) -> String {
    v.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase()
}

/// The LARP version mods are checked against: the build's by its hash (official or native), never
/// BUILD.txt's alone (a build of unknown origin has none: compatibility not verified).
pub fn larp_version(larp: &Larp) -> Option<String> {
    crate::build_id::identify(larp).trusted_version().map(bare)
}

/// The first dotted number of a text ("Xbox Series 1.0.2.1 (...)" -> "1.0.2.1").
fn dotted(s: &str) -> Option<String> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|w| w.contains('.') && w.split('.').filter(|p| !p.is_empty()).count() >= 2).map(|w| w.trim_matches('.').to_string())
}

pub(crate) fn compat_view(m: &Manifest, installed: Option<&str>) -> CompatView {
    let status = compat_eval(&m.compat.known(), installed);
    let ok = (status != CompatStatus::Unknown).then_some(status == CompatStatus::Listed);
    CompatView {
        any: m.compat.any(),
        larp: m.compat.listed().iter().map(|c| bare(c)).collect(),
        tested: m.compat.tested.iter().map(|c| bare(c)).collect(),
        game_build: m.compat.game_build.as_deref().and_then(dotted),
        notes: m.compat.notes.as_deref().map(scrub),
        installed: installed.map(str::to_string),
        ok,
        status,
    }
}

fn file_state(root: &Path, rel: &Path, want: &str) -> FileState {
    let p = root.join(rel);
    if !p.is_file() {
        return FileState::Missing;
    }
    match larp::sha256_file(&p) {
        Ok(h) if h.eq_ignore_ascii_case(want) => FileState::Ok,
        _ => FileState::Differs,
    }
}

/// The package's state in the LARP folder from its files and its record.
pub fn state_of(states: &[FileState], has_record: bool) -> ModState {
    let ok = states.iter().filter(|s| **s == FileState::Ok).count();
    let differs = states.iter().filter(|s| **s == FileState::Differs).count();
    if !states.is_empty() && ok == states.len() {
        ModState::Installed
    } else if !has_record && ok == 0 {
        // Another file where the mod goes (another loader, say) is not this mod: it is backed up by an install.
        ModState::NotInstalled
    } else if differs > 0 {
        ModState::Modified
    } else {
        ModState::Partial
    }
}

pub fn view(larp: &Larp, dir: &Path, m: &Manifest, installed_larp: Option<&str>) -> ModView {
    let rec = live_record(larp, &m.id);
    let last = read_record(larp, &m.id);
    let builtin = builtin_loader(larp);
    let other = others(larp, &m.id);
    let want: BTreeSet<String> = wanted(m, builtin).iter().map(|f| f.path.to_ascii_lowercase()).collect();
    let mut files = Vec::new();
    let mut states = Vec::new();
    for f in &m.files {
        let Ok(rel) = rel_of(&f.path) else { continue };
        let installs = want.contains(&f.path.to_ascii_lowercase());
        let mut st = if installs { file_state(&larp.root, &rel, &f.sha256) } else { FileState::Missing };
        // A settings file the user changed after the install is theirs: it stays and is not "modified".
        if st == FileState::Differs && f.is_user_config() && rec.as_ref().is_some_and(|r| r.files.iter().any(|x| rel_of(&x.path).is_ok_and(|p| key_of(&p) == key_of(&rel)))) {
            st = FileState::Ok;
        }
        if installs {
            states.push(st);
        }
        let backed_up = rec.as_ref().is_some_and(|r| r.files.iter().any(|x| x.backup.is_some() && rel_of(&x.path).is_ok_and(|p| key_of(&p) == key_of(&rel))));
        files.push(FileView {
            path: shown(&rel),
            role: f.role.clone(),
            origin: f.origin.clone(),
            sha256: f.sha256.to_ascii_lowercase(),
            bytes: f.bytes,
            state: st,
            backed_up,
            shared_with: other
                .iter()
                .filter(|r| r.files.iter().any(|y| y.sha256.eq_ignore_ascii_case(&f.sha256) && rel_of(&y.path).is_ok_and(|q| key_of(&q) == key_of(&rel))))
                .map(|r| r.title.clone())
                .collect(),
            installs,
            optional: f.optional || f.is_loader(),
        });
    }
    let package_error = verify_package(dir, m).err();
    ModView {
        id: m.id.clone(),
        title: scrub(&m.title),
        version: m.version.clone(),
        base: scrub(&m.base),
        license: m.license.clone(),
        description: m.description.as_deref().map(scrub),
        origin: origin_items(&m.origin),
        hotkeys: m.hotkeys.clone(),
        guide: m.guide.iter().map(|x| scrub(x)).collect(),
        controls: m.controls.clone(),
        controls_note: m.controls_note.as_deref().map(scrub),
        compat: compat_view(m, installed_larp),
        conflicts: conflict_views(larp, m, rec.as_ref()),
        state: state_of(&states, rec.is_some()),
        files,
        package_ok: package_error.is_none(),
        package_error,
        installed_version: rec.as_ref().map(|r| r.version.clone()),
        installed_at: rec.as_ref().map(|r| r.installed_at.clone()),
        has_licenses: dir.join("licenses").is_dir(),
        left: last.filter(|r| r.status == RecStatus::Removed).map(|r| r.left).unwrap_or_default(),
        builtin_loader: builtin,
        remote: None,
        prev_version: crate::mods_remote::prev_of(larp, &m.id).map(|(_, v)| v),
        remote_only: false,
        draft: m.draft().map(|d| scrub(&d)),
    }
}

pub fn list(larp: &Larp) -> ModsList {
    let installed = larp_version(larp);
    let mut packages = Vec::new();
    let mut errors = Vec::new();
    if let Ok(rd) = std::fs::read_dir(mods_dir(larp)) {
        // `<id>.prev-<v>` (the version before an update) and `.staging-<id>` are not packages of their own.
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("manifest.json").is_file())
            .filter(|p| p.file_name().is_some_and(|n| !crate::mods_remote::is_side_dir(&n.to_string_lossy())))
            .collect();
        dirs.sort();
        for d in dirs {
            let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match read_manifest(&d) {
                Ok(m) if m.managed_by.is_some() => {}
                Ok(m) if m.id == name => packages.push(view(larp, &d, &m, installed.as_deref())),
                Ok(m) => errors.push(format!("Mods\\{name}: o manifesto diz id {}", m.id)),
                Err(e) => errors.push(format!("Mods\\{name}: {e}")),
            }
        }
    }
    let build_custom = crate::build_id::identify(larp).is_custom();
    ModsList { kit_found: larp.kit_found(), larp_version: installed, build_custom, packages, errors, catalog: Default::default() }
}

// ------------------------------------------------------------------ install and remove

#[derive(Serialize, Clone, Debug)]
pub struct ModResult {
    #[serde(flatten)]
    pub result: ActionResult,
    /// Files copied into the LARP folder (relative).
    pub copied: Vec<String>,
    /// Files that were there and were kept in the mod's backups before being replaced.
    pub backed_up: Vec<String>,
    /// Remove: files left in place (changed since the install).
    pub left: Vec<String>,
    /// Remove: files put back from the backups.
    pub restored: Vec<String>,
    /// Remove: files that stay because another installed mod uses the very same file.
    pub shared: Vec<SharedFile>,
    /// Reinstall or update: settings files the user changed, kept as they were.
    pub preserved: Vec<String>,
    #[serde(rename = "mod")]
    pub package: Option<ModView>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SharedFile {
    pub path: String,
    /// Titles of the other installed mods that use it.
    pub with: Vec<String>,
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// A free `<timestamp>` folder name under the mod's backups.
fn stamp_dir(root: &Path) -> String {
    let base = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = base.clone();
    let mut n = 2;
    while root.join(&name).exists() {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

fn tmp_beside(dst: &Path) -> PathBuf {
    let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dst.with_file_name(format!(".{name}.ss-{}.tmp", std::process::id()))
}

/// Copies `src` to `dst` through a temporary file beside it (renamed over `dst`), checking the SHA-256 on the way and after.
fn put_atomic(src: &Path, dst: &Path, want: &str, shown_as: &str) -> Result<(), String> {
    let tmp = tmp_beside(dst);
    std::fs::copy(src, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("não consegui copiar {shown_as}: {e}")
    })?;
    let h = larp::sha256_file(&tmp).map_err(|e| format!("não consegui ler a cópia de {shown_as}: {e}"))?;
    if !h.eq_ignore_ascii_case(want) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("a cópia de {shown_as} não confere com o SHA-256 esperado"));
    }
    std::fs::rename(&tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("não consegui gravar {shown_as}: {e}")
    })?;
    let h = larp::sha256_file(dst).map_err(|e| format!("não consegui ler {shown_as}: {e}"))?;
    if !h.eq_ignore_ascii_case(want) {
        return Err(format!("{shown_as} não confere com o SHA-256 depois de copiado"));
    }
    Ok(())
}

/// Copies `src` into the backups (`root\rel_save`), checked against `src`. Returns its SHA-256.
fn save_copy(src: &Path, root: &Path, rel_save: &Path, shown_as: &str) -> Result<String, String> {
    let to = root.join(rel_save);
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("não consegui criar a pasta de backup do mod: {e}"))?;
    }
    std::fs::copy(src, &to).map_err(|e| format!("não consegui guardar {shown_as}: {e}"))?;
    let a = larp::sha256_file(src).map_err(|e| format!("não consegui ler {shown_as}: {e}"))?;
    let b = larp::sha256_file(&to).map_err(|e| format!("não consegui ler a cópia de {shown_as}: {e}"))?;
    if !a.eq_ignore_ascii_case(&b) {
        return Err(format!("a cópia de {shown_as} não confere com o original: nada foi mudado na pasta do jogo"));
    }
    Ok(b)
}

/// The folders of `rel` (parents first) that do not exist under `root`.
fn missing_dirs(root: &Path, rel: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut cur = PathBuf::new();
    if let Some(parent) = rel.parent() {
        for c in parent.components() {
            cur.push(c);
            if !root.join(&cur).is_dir() {
                out.push(cur.clone());
            }
        }
    }
    out
}

/// Deletes the folders in `dirs` that are empty, deepest first. Returns the ones that stayed.
fn remove_empty_dirs(root: &Path, dirs: &[String]) -> Vec<String> {
    let mut v: Vec<&String> = dirs.iter().collect();
    v.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    let mut stayed = Vec::new();
    for d in v {
        let Ok(rel) = rel_of(d) else { continue };
        let p = root.join(rel);
        if p.is_dir() {
            let empty = std::fs::read_dir(&p).map(|mut r| r.next().is_none()).unwrap_or(false);
            if !(empty && std::fs::remove_dir(&p).is_ok()) {
                stayed.push(d.clone());
            }
        }
    }
    stayed
}

enum Op {
    /// Copy the package file over `rel`; `prior` = the copy of what was there (for a rollback), None = nothing was there.
    Write { rel: PathBuf, src: PathBuf, sha: String, prior: Option<String> },
}

/// Installs package `id` from the kit into the LARP folder (no lock or game check: see [`install`]).
pub fn install_in(larp: &Larp, id: &str) -> Result<ModResult, String> {
    let (dir, m) = package(larp, id)?;
    if let Some(by) = &m.managed_by {
        return Err(format!("{} não se instala pela aba Mods: é parte do {} (Tecnologias).", m.title, by.replace("profile:", "perfil ")));
    }
    let mut log: Vec<String> = Vec::new();
    // 1. The package as the manifest has it, every file.
    verify_package(&dir, &m).map_err(|e| format!("Pacote {} recusado: {e}.", m.title))?;
    log.push(format!("Pacote {} {}: {} arquivos conferidos (SHA-256).", m.title, m.version, m.files.len()));
    // 2. The LARP version against the tested ones: a note, never a refusal (the owner removes it if it fails).
    let installed = larp_version(larp);
    let tested = m.compat.known().join(", ");
    let untested = match (compat_eval(&m.compat.known(), installed.as_deref()), installed.as_deref()) {
        (CompatStatus::Listed, Some(v)) => {
            log.push(format!("Versão {v}: compatível."));
            None
        }
        _ if m.compat.any() && m.compat.tested.is_empty() => {
            Some("Funciona com qualquer versão. Se algo falhar, remova pelo botão.".to_string())
        }
        (CompatStatus::Untested, Some(v)) => Some(format!("Feito para a versão {tested}. Na sua versão ({v}) deve funcionar; se algo falhar, remova pelo botão.")),
        _ if crate::build_id::identify(larp).is_custom() => {
            Some(format!("Feito para a versão {tested}. Com um executável personalizado o ShieldSix não conhece a compatibilidade; se algo falhar remova pelo botão."))
        }
        _ => Some(format!("Feito para a versão {tested}. Não consegui saber a versão desta pasta; se algo falhar remova pelo botão.")),
    };
    // The optional loader only for a larp.exe without a mods loader of its own.
    let builtin = builtin_loader(larp);
    if m.files.iter().any(PkgFile::is_loader) {
        log.push(match builtin {
            Some(true) => "O jogo tem o próprio carregador de mods: bin/xinput1_4.dll não é instalado.".to_string(),
            Some(false) => "O jogo não tem carregador de mods próprio: o carregador opcional vai junto.".to_string(),
            None => "Não consegui ler o exe do jogo: o carregador opcional não é instalado.".to_string(),
        });
    }
    if let Some(n) = &untested {
        log.push(n.clone());
    }
    let prev = live_record(larp, id);
    let conflicts: Vec<ConflictView> = conflict_views(larp, &m, prev.as_ref()).into_iter().filter(|c| c.present).collect();
    // A mod that does not go in beside this one: refused first, with its reason.
    let excluded: Vec<&ConflictView> = conflicts.iter().filter(|c| c.path.is_none()).collect();
    if !excluded.is_empty() {
        let l: Vec<String> = excluded.iter().map(|c| c.text.clone()).collect();
        return Err(format!("Instalação de {} recusada: {}.", m.title, l.join("; ")));
    }
    if !conflicts.is_empty() {
        let l: Vec<String> = conflicts.iter().map(|c| format!("{} ({})", c.path.clone().unwrap_or_default(), c.text)).collect();
        return Err(format!("Conflito: já há na pasta do jogo {}. Tire antes de instalar {}.", l.join("; "), m.title));
    }
    // 3. The plan, and a copy of every file that will be replaced. Nothing in the LARP folder is written yet.
    let broot = backup_root(larp, id);
    let stamp = stamp_dir(&broot);
    let mut ops: Vec<Op> = Vec::new();
    let mut files: Vec<RecFile> = Vec::new();
    let mut saves: Vec<String> = prev.as_ref().map(|r| r.saves.clone()).unwrap_or_default();
    let mut backed_up = Vec::new();
    let mut preserved: Vec<String> = Vec::new();
    let mut refused = Vec::new();
    let mut created: BTreeSet<String> = prev.as_ref().map(|r| r.created_dirs.iter().cloned().collect()).unwrap_or_default();
    for f in wanted(&m, builtin) {
        let rel = rel_of(&f.path)?;
        let name = shown(&rel);
        let dst = larp.root.join(&rel);
        let before = prev.as_ref().and_then(|r| r.files.iter().find(|x| x.path.eq_ignore_ascii_case(&f.path) || rel_of(&x.path).is_ok_and(|p| key_of(&p) == key_of(&rel))));
        let mut entry = RecFile {
            path: name.clone(),
            sha256: f.sha256.to_ascii_lowercase(),
            bytes: f.bytes,
            role: f.role.clone(),
            origin: f.origin.clone(),
            action: FileAction::Added,
            backup: None,
            backup_sha256: None,
        };
        if let Some(b) = before {
            entry.action = b.action;
            entry.backup = b.backup.clone();
            entry.backup_sha256 = b.backup_sha256.clone();
        }
        let src = dir.join(f.src_rel()?);
        if !dst.exists() {
            for d in missing_dirs(&larp.root, &rel) {
                created.insert(shown(&d));
            }
            ops.push(Op::Write { rel: rel.clone(), src, sha: entry.sha256.clone(), prior: None });
            files.push(entry);
            continue;
        }
        if !dst.is_file() {
            refused.push(format!("{name} é uma pasta na pasta do jogo"));
            continue;
        }
        let have = larp::sha256_file(&dst).map_err(|e| format!("não consegui ler {name}: {e}"))?;
        if have.eq_ignore_ascii_case(&f.sha256) {
            // The same file is there: nothing to write. Put there by someone else, it stays at removal.
            if before.is_none() {
                entry.action = FileAction::Kept;
            }
            files.push(entry);
            continue;
        }
        if let Some(b) = before.filter(|b| f.is_user_config() && !have.eq_ignore_ascii_case(&b.sha256)) {
            // A settings file the user changed after the install: their copy stays (the manifest can say `replace`).
            entry.sha256 = b.sha256.to_ascii_lowercase();
            entry.bytes = b.bytes;
            log.push(format!("{name}: suas configurações foram mantidas (o arquivo foi mudado depois da instalação)."));
            preserved.push(name.clone());
            files.push(entry);
            continue;
        }
        if f.exclusive && before.is_none_or(|b| b.action == FileAction::Kept) {
            // The manifest's rule: never over another file of that name (another loader or mod).
            refused.push(format!("{name} (já há outro arquivo com esse nome, que não é deste mod; nunca é sobrescrito)"));
            continue;
        }
        if before.is_none() && f.is_loader() {
            // The manifest's rule: another loader of that name is never overwritten.
            log.push(format!("{name}: já há outro arquivo com esse nome (não é deste mod); ficou como estava e o carregador opcional não foi instalado."));
            continue;
        }
        if before.is_none() {
            if let Some(owner) = owner_of(larp, &rel, id) {
                refused.push(format!("{name} ({owner}, outro arquivo)"));
                continue;
            }
        }
        let save_rel = format!("{stamp}/{name}");
        let sha = save_copy(&dst, &broot, &rel_of(&save_rel)?, &name)?;
        saves.push(save_rel.clone());
        if before.is_none() {
            // Another file was there (not this mod's): the original, put back by a removal.
            entry.action = FileAction::Replaced;
            entry.backup = Some(save_rel.clone());
            entry.backup_sha256 = Some(sha);
            backed_up.push(name.clone());
        } else {
            log.push(format!("{name}: a versão que estava (mudada desde a instalação, ou anterior) ficou guardada nos backups do mod."));
        }
        ops.push(Op::Write { rel: rel.clone(), src, sha: entry.sha256.clone(), prior: Some(save_rel) });
        files.push(entry);
    }
    if !refused.is_empty() {
        let _ = std::fs::remove_dir_all(broot.join(&stamp));
        return Err(format!("Instalação recusada: estes arquivos são de outro componente e não são sobrescritos: {}.", refused.join("; ")));
    }
    // Files of the previous version that the new one does not have.
    let dropped: Vec<RecFile> = prev
        .as_ref()
        .map(|r| r.files.iter().filter(|x| !files.iter().any(|f| f.path.eq_ignore_ascii_case(&x.path))).cloned().collect())
        .unwrap_or_default();
    if ops.is_empty() && dropped.is_empty() && prev.as_ref().is_some_and(|r| r.status == RecStatus::Installed && r.version == m.version) {
        let _ = std::fs::remove_dir(broot.join(&stamp));
        log.push("Tudo já estava no lugar: nada copiado.".into());
        let output = log.join("\n");
        return Ok(ModResult {
            result: ActionResult::done(true, Some(0), output),
            copied: Vec::new(),
            backed_up: Vec::new(),
            left: Vec::new(),
            restored: Vec::new(),
            shared: Vec::new(),
            preserved,
            package: Some(view(larp, &dir, &m, installed.as_deref())),
        });
    }
    let mut rec = Record {
        id: id.to_string(),
        title: m.title.clone(),
        version: m.version.clone(),
        status: RecStatus::Installing,
        installed_at: now(),
        removed_at: None,
        larp_version: installed.clone(),
        files: files.clone(),
        created_dirs: created.iter().cloned().collect(),
        saves: saves.clone(),
        left: Vec::new(),
    };
    // Keep the dropped entries in the record until they are handled, so a crash leaves them on record.
    rec.files.extend(dropped.iter().cloned());
    let prev_text = std::fs::read_to_string(record_path(larp, id)).ok();
    // 4. The record, before the LARP folder is touched.
    write_record(larp, &rec)?;
    // 5. The files, each through a temporary file, checked after.
    let mut done: Vec<&Op> = Vec::new();
    let mut copied = Vec::new();
    for op in &ops {
        let Op::Write { rel, src, sha, .. } = op;
        let name = shown(rel);
        let dst = larp.root.join(rel);
        let r = dst
            .parent()
            .map_or(Ok(()), |p| std::fs::create_dir_all(p).map_err(|e| format!("não consegui criar a pasta de {name}: {e}")))
            .and_then(|()| put_atomic(src, &dst, sha, &name));
        done.push(op);
        if let Err(e) = r {
            let back = rollback(larp, &broot, &done, &rec.created_dirs);
            match prev_text {
                Some(t) => {
                    let _ = crate::prefs::write_atomic(&record_path(larp, id), t.as_bytes());
                }
                None => {
                    let _ = std::fs::remove_file(record_path(larp, id));
                }
            }
            // The copies are dropped only when everything came back from them.
            if back.is_ok() {
                let _ = std::fs::remove_dir_all(broot.join(&stamp));
            }
            return Err(match back {
                Ok(()) => format!("Instalação de {} desfeita: {e}. A pasta do jogo voltou como estava.", m.title),
                Err(b) => format!("Instalação de {} falhou: {e}. Nem tudo voltou ({b}); as cópias estão em Backups\\mods\\{id}\\{stamp}.", m.title),
            });
        }
        copied.push(name);
    }
    // 6. The previous version's files the new one dropped (one another mod also uses stays, handed to it).
    let mut left = Vec::new();
    let mut shared = Vec::new();
    let mut other = others(larp, id);
    let mut dirty = BTreeSet::new();
    for x in &dropped {
        match hand_over(larp, &broot, x, &mut other, &mut dirty) {
            Ok(Some(with)) => {
                log.push(format!("{} fica (usado por: {}).", x.path, with.join(", ")));
                shared.push(SharedFile { path: x.path.clone(), with });
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                left.push(x.path.clone());
                log.push(e);
                continue;
            }
        }
        match remove_entry(larp, &broot, x) {
            Ok(Some(msg)) => log.push(msg),
            Ok(None) => {}
            Err(e) => {
                left.push(x.path.clone());
                log.push(e);
            }
        }
    }
    for i in &dirty {
        write_record(larp, &other[*i])?;
    }
    if !dropped.is_empty() {
        // Folders this mod made that only the dropped files were in go too.
        remove_empty_dirs(&larp.root, &rec.created_dirs);
        rec.created_dirs.retain(|d| rel_of(d).is_ok_and(|r| larp.root.join(r).is_dir()));
    }
    rec.files = files;
    rec.files.extend(dropped.into_iter().filter(|x| left.contains(&x.path)));
    rec.status = RecStatus::Installed;
    write_record(larp, &rec)?;
    if !broot.join(&stamp).exists() || std::fs::read_dir(broot.join(&stamp)).map(|mut r| r.next().is_none()).unwrap_or(false) {
        let _ = std::fs::remove_dir(broot.join(&stamp));
    }
    log.push(format!("{} arquivos copiados e conferidos.", copied.len()));
    if !backed_up.is_empty() {
        log.push(format!("Originais guardados antes de trocar: {}.", backed_up.join(", ")));
    }
    let mut result = ActionResult::done(true, Some(0), log.join("\n"));
    if !left.is_empty() {
        result.outcome = Outcome::Warn;
        result.note = Some(format!("Arquivos da versão anterior deixados no lugar (mudaram desde a instalação): {}", left.join(", ")));
    } else if let Some(n) = untested {
        result.note = Some(n);
    }
    Ok(ModResult { result, copied, backed_up, left, restored: Vec::new(), shared, preserved, package: Some(view(larp, &dir, &m, installed.as_deref())) })
}

/// Puts back what `done` replaced (from the copies) and deletes what it added, newest first.
fn rollback(larp: &Larp, broot: &Path, done: &[&Op], created: &[String]) -> Result<(), String> {
    let mut failed = Vec::new();
    for op in done.iter().rev() {
        let Op::Write { rel, prior, .. } = op;
        let dst = larp.root.join(rel);
        let ok = match prior {
            Some(save) => rel_of(save).ok().and_then(|s| {
                let from = broot.join(s);
                let want = larp::sha256_file(&from).ok()?;
                put_atomic(&from, &dst, &want, &shown(rel)).ok()
            }),
            None => (!dst.exists() || std::fs::remove_file(&dst).is_ok()).then_some(()),
        };
        if ok.is_none() {
            failed.push(shown(rel));
        }
        let _ = std::fs::remove_file(tmp_beside(&dst));
    }
    remove_empty_dirs(&larp.root, created);
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("não voltaram: {}", failed.join(", ")))
    }
}

/// The records of the other mods in place (any but `id`), by id.
fn others(larp: &Larp, id: &str) -> Vec<Record> {
    let Ok(rd) = std::fs::read_dir(larp.root.join("Backups").join("mods")) else { return Vec::new() };
    let mut v: Vec<Record> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (n != id && valid_id(&n)).then(|| live_record(larp, &n)).flatten()
        })
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// Same place in the LARP folder and same SHA-256.
fn same_file(a: &RecFile, b: &RecFile) -> bool {
    a.sha256.eq_ignore_ascii_case(&b.sha256) && rel_of(&a.path).ok().zip(rel_of(&b.path).ok()).is_some_and(|(p, q)| key_of(&p) == key_of(&q))
}

/// When another installed mod has the very same file as `x` and the file in the LARP folder is still it,
/// the file stays: the first such mod takes over what `x` owned (added, or replaced with its backup, moved
/// into that mod's own backups). Returns the titles of the mods that use it; None when no other mod has it.
fn hand_over(larp: &Larp, broot: &Path, x: &RecFile, others: &mut [Record], dirty: &mut BTreeSet<usize>) -> Result<Option<Vec<String>>, String> {
    let idx: Vec<usize> = others.iter().enumerate().filter(|(_, r)| r.files.iter().any(|y| same_file(x, y))).map(|(i, _)| i).collect();
    if idx.is_empty() {
        return Ok(None);
    }
    let rel = rel_of(&x.path)?;
    if !larp::sha256_file(&larp.root.join(&rel)).is_ok_and(|h| h.eq_ignore_ascii_case(&x.sha256)) {
        // Gone or changed: not the shared file any more; the usual removal decides.
        return Ok(None);
    }
    let titles: Vec<String> = idx.iter().map(|i| others[*i].title.clone()).collect();
    if x.action == FileAction::Kept || idx.iter().any(|i| others[*i].files.iter().any(|y| same_file(x, y) && y.action != FileAction::Kept)) {
        return Ok(Some(titles));
    }
    let i = idx[0];
    let mut moved: Option<String> = None;
    if x.action == FileAction::Replaced {
        if let Some(b) = x.backup.as_deref() {
            let from = broot.join(rel_of(b)?);
            let to_root = backup_root(larp, &others[i].id);
            let mut name = b.to_string();
            let mut n = 2;
            while to_root.join(rel_of(&name)?).exists() {
                name = format!("{b}.{n}");
                n += 1;
            }
            let to = to_root.join(rel_of(&name)?);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("{}: não consegui passar o backup para o outro mod ({e}); ficou no lugar.", shown(&rel)))?;
            }
            std::fs::rename(&from, &to)
                .or_else(|_| std::fs::copy(&from, &to).map(drop))
                .map_err(|e| format!("{}: não consegui passar o backup para o outro mod ({e}); ficou no lugar.", shown(&rel)))?;
            moved = Some(name);
        }
    }
    let o = &mut others[i];
    if let Some(y) = o.files.iter_mut().find(|y| same_file(x, y)) {
        y.action = x.action;
        if x.action == FileAction::Replaced {
            y.backup = moved.clone();
            y.backup_sha256 = x.backup_sha256.clone();
        }
    }
    if let Some(name) = moved {
        o.saves.push(name);
    }
    dirty.insert(i);
    Ok(Some(titles))
}

/// Undoes one recorded file: restores the original or deletes the mod's file, only when the file
/// is still what the mod put there. Ok(Some(msg)) for a note, Err(msg) when the file was left.
fn remove_entry(larp: &Larp, broot: &Path, x: &RecFile) -> Result<Option<String>, String> {
    let rel = rel_of(&x.path)?;
    let dst = larp.root.join(&rel);
    let name = shown(&rel);
    let backup = x.backup.as_deref().and_then(|b| rel_of(b).ok()).map(|b| broot.join(b));
    let backup_ok = |p: &Path| x.backup_sha256.as_deref().is_some_and(|want| larp::sha256_file(p).is_ok_and(|h| h.eq_ignore_ascii_case(want)));
    if x.action == FileAction::Kept {
        return Ok(None);
    }
    if dst.is_file() {
        let have = larp::sha256_file(&dst).map_err(|e| format!("{name}: não consegui ler ({e}), ficou no lugar."))?;
        if !have.eq_ignore_ascii_case(&x.sha256) {
            return Err(format!("{name} mudou depois da instalação: ficou no lugar."));
        }
    } else if dst.exists() {
        return Err(format!("{name} virou uma pasta: ficou no lugar."));
    }
    match (x.action, backup) {
        (FileAction::Replaced, Some(b)) if b.is_file() && backup_ok(&b) => {
            let want = x.backup_sha256.clone().unwrap_or_default();
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("{name}: não consegui recriar a pasta ({e})."))?;
            }
            put_atomic(&b, &dst, &want, &name).map_err(|e| format!("{e}; o arquivo do mod ficou no lugar."))?;
            Ok(Some(format!("{name}: o original voltou do backup.")))
        }
        (FileAction::Replaced, _) => {
            if dst.is_file() {
                Err(format!("{name}: a cópia do original sumiu ou mudou nos backups do mod; o arquivo do mod ficou no lugar."))
            } else {
                Err(format!("{name}: a cópia do original sumiu ou mudou nos backups do mod; nada restaurado."))
            }
        }
        (FileAction::Added, _) => {
            if dst.is_file() {
                std::fs::remove_file(&dst).map_err(|e| format!("{name}: não consegui apagar ({e})."))?;
            }
            Ok(None)
        }
        (FileAction::Kept, _) => Ok(None),
    }
}

/// Removes package `id` from the LARP folder by its record (no lock or game check: see [`remove`]).
pub fn remove_in(larp: &Larp, id: &str) -> Result<ModResult, String> {
    if !valid_id(id) {
        return Err(format!("Pacote de mod inválido: {id}"));
    }
    let mut rec = live_record(larp, id).ok_or_else(|| format!("O mod {id} não foi instalado pelo launcher: nada a remover."))?;
    let broot = backup_root(larp, id);
    let mut log = Vec::new();
    let mut left = Vec::new();
    let mut restored = Vec::new();
    let mut removed = 0;
    let mut shared: Vec<SharedFile> = Vec::new();
    let mut other = others(larp, id);
    let mut dirty = BTreeSet::new();
    for x in &rec.files {
        // A file another installed mod uses too stays; that mod takes it over (and its backup).
        match hand_over(larp, &broot, x, &mut other, &mut dirty) {
            Ok(Some(with)) => {
                log.push(format!("{} fica (usado por: {}).", x.path, with.join(", ")));
                shared.push(SharedFile { path: x.path.clone(), with });
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                left.push(x.path.clone());
                log.push(e);
                continue;
            }
        }
        match remove_entry(larp, &broot, x) {
            Ok(Some(msg)) => {
                restored.push(x.path.clone());
                log.push(msg);
            }
            Ok(None) => {
                if x.action == FileAction::Added {
                    removed += 1;
                }
            }
            Err(e) => {
                left.push(x.path.clone());
                log.push(e);
            }
        }
    }
    let stayed = remove_empty_dirs(&larp.root, &rec.created_dirs);
    // A folder this mod made that still holds another mod's files: that mod removes it when it goes.
    for d in &stayed {
        let pre = format!("{}/", d.to_ascii_lowercase());
        for (i, o) in other.iter_mut().enumerate() {
            let under = o.files.iter().any(|f| rel_of(&f.path).is_ok_and(|p| key_of(&p).starts_with(&pre)));
            if under && !o.created_dirs.iter().any(|c| c.eq_ignore_ascii_case(d)) {
                o.created_dirs.push(d.clone());
                dirty.insert(i);
            }
        }
    }
    // The other records first: a crash after this leaves the shared file owned twice, never by nobody.
    for i in &dirty {
        write_record(larp, &other[*i])?;
    }
    log.push(format!("{removed} arquivos do mod apagados, {} originais de volta.", restored.len()));
    let kept = rec.files.iter().filter(|f| f.action == FileAction::Kept && !shared.iter().any(|s| s.path == f.path)).count();
    if kept > 0 {
        log.push(format!("{kept} arquivos iguais aos do mod já estavam na pasta antes da instalação e ficaram."));
    }
    if !stayed.is_empty() {
        log.push(format!("Pastas que ficaram (não estão vazias): {}.", stayed.join(", ")));
    }
    rec.status = RecStatus::Removed;
    rec.removed_at = Some(now());
    rec.left = left.clone();
    // Copies of files the owner had changed (taken by a reinstall) are not originals: they stay with the record.
    let originals: BTreeSet<String> = rec.files.iter().filter_map(|f| f.backup.clone()).collect();
    let extra = rec.saves.iter().any(|sv| !originals.contains(sv) && rel_of(sv).is_ok_and(|p| broot.join(p).is_file()));
    if left.is_empty() && !extra {
        // A clean removal leaves nothing behind: the originals are back, so the record and its copies go too.
        std::fs::remove_dir_all(&broot).map_err(|e| format!("não consegui apagar os backups do mod {id}: {e}"))?;
        for d in [larp.root.join("Backups").join("mods"), larp.root.join("Backups")] {
            if std::fs::read_dir(&d).is_ok_and(|mut r| r.next().is_none()) {
                let _ = std::fs::remove_dir(&d);
            }
        }
    } else {
        if extra {
            log.push(format!("Cópias de arquivos do mod que você tinha mudado ficaram em Backups\\mods\\{id}."));
        }
        write_record(larp, &rec)?;
    }
    let mut result = ActionResult::done(true, Some(0), log.join("\n"));
    if !left.is_empty() {
        result.outcome = Outcome::Warn;
        result.note = Some(format!("Ficaram no lugar (mudaram depois da instalação): {}", left.join(", ")));
    }
    let package = package(larp, id).ok().map(|(d, m)| view(larp, &d, &m, larp_version(larp).as_deref()));
    Ok(ModResult { result, copied: Vec::new(), backed_up: Vec::new(), left, restored, shared, preserved: Vec::new(), package })
}

/// Why a mod may not be installed or removed now: the game, a LARP update, the kit, the vault restore.
pub(crate) fn guard() -> Result<kit::Held, String> {
    if crate::game::running() {
        return Err("Feche o jogo antes de instalar ou remover um mod.".into());
    }
    if kit::rebuilding() || crate::vault::restoring() {
        return Err("Uma restauração está mexendo na pasta do jogo: espere terminar.".into());
    }
    kit::hold_patient().ok_or_else(|| "Outra ação do kit ainda está rodando. Espere ela terminar.".to_string())
}

pub fn install(larp: &Larp, id: &str) -> Result<ModResult, String> {
    let _held = guard()?;
    install_in(larp, id)
}

pub fn remove(larp: &Larp, id: &str) -> Result<ModResult, String> {
    let _held = guard()?;
    remove_in(larp, id)
}

/// `Mods\<id>\licenses` of a listed package (nothing else is opened).
pub fn licenses_dir(larp: &Larp, id: &str) -> Result<PathBuf, String> {
    let (dir, _) = package(larp, id)?;
    let lic = dir.join("licenses");
    if !lic.is_dir() {
        return Err("O pacote não tem a pasta de licenças.".into());
    }
    let base = std::fs::canonicalize(mods_dir(larp)).map_err(|_| "Pasta de mods indisponível.".to_string())?;
    let real = std::fs::canonicalize(&lic).map_err(|_| "Pasta de licenças indisponível.".to_string())?;
    if !real.starts_with(&base) {
        return Err("A pasta de licenças não está dentro do pacote.".into());
    }
    Ok(lic)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub fn put(p: &Path, b: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    fn sha(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        larp::hex(&Sha256::digest(b))
    }

    const PKG: [(&str, &[u8], &str); 4] = [
        ("bin/xinput1_4.dll", b"loader-v1", "loader"),
        ("mods/ViceHook.dll", b"vicehook", "hook"),
        ("mods/Kerosene.asi", b"kerosene", "menu"),
        ("mods/Kerosene/locales/en-US.ini", b"[en]", "data"),
    ];

    /// A LARP folder (bin\larp.exe, launch.ps1, BUILD.txt v1.3.0) with the kit and package `menu`.
    pub fn fixture(name: &str, files: &[(&str, &[u8], &str)]) -> Larp {
        let root = tmp(name);
        put(&root.join("bin/larp.exe"), b"exe");
        put(&root.join("bin/launch.ps1"), b"ps1");
        put(&root.join("BUILD.txt"), b"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)\n");
        let l = Larp::new(&root);
        put(&l.duke_ps1(), b"#");
        let pkg = mods_dir(&l).join("menu");
        let list: Vec<Value> = files
            .iter()
            .map(|(p, b, role)| {
                put(&pkg.join(p), b);
                serde_json::json!({"path": p, "sha256": sha(b), "bytes": b.len(), "role": role, "origin": "rebuilt"})
            })
            .collect();
        put(&pkg.join("licenses/Kerosene-LICENSE.txt"), b"MIT");
        let m = serde_json::json!({
            "id": "menu", "title": "Menu de mods", "version": "0.10.1-ss1", "base": "Kerosene 0.10.1-alpha", "license": "MIT",
            "origin": {"project": "Kerosene", "built_in": "C:\\Users\\someone\\build"},
            "hotkeys": {"keyboard": "F5", "controller": "RB + d-pad left"},
            "compat": {"larp": ["1.3.0", "1.3.1"], "notes": "offline"},
            "conflicts": [{"path": "mods/ScriptHookV.dll", "name": "ScriptHookV", "note": "outro hook"}, "dinput8.dll de outro loader"],
            "files": list
        });
        put(&pkg.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap().as_bytes());
        l
    }

    fn state(l: &Larp) -> ModState {
        list(l).packages[0].state
    }

    #[test]
    fn hidden_folder_names_never_reach_the_screen() {
        assert_eq!(hide_names("mods/gta6-custom-radio/radio.ini"), "mods/lafy/radio.ini");
        assert_eq!(hide_names("A GTA6-Custom-Radio e gta6-custom-radio"), "A lafy e lafy");
        let v = for_screen(Ok(serde_json::json!({"a": ["mods\\gta6-custom-radio\\music"], "b": {"c": "x gta6-custom-radio"}}))).unwrap();
        assert!(!v.to_string().to_ascii_lowercase().contains("gta6"), "{v}");
        assert_eq!(for_screen::<Value>(Err("mods/gta6-custom-radio mudou".into())).unwrap_err(), "mods/lafy mudou");
        assert!(lafy_music_dir(&Larp::new(std::path::PathBuf::from(r"D:\L"))).ends_with(r"mods\gta6-custom-radio\music"));
    }

    #[test]
    fn paths_and_ids_are_checked() {
        assert!(rel_of("bin/xinput1_4.dll").is_ok());
        assert!(rel_of("mods\\Kerosene\\a.ini").is_ok());
        for bad in ["", "/bin/x.dll", "C:/x.dll", "c:x", "..\\x", "bin/../x", "DUKE-LARP-XESS/x", "Backups/mods/x", "data/x", "bin//x", "bin/x?"] {
            assert!(rel_of(bad).is_err(), "{bad}");
        }
        assert!(valid_id("menu") && valid_id("a-b_1") && !valid_id("../x") && !valid_id(""));
        assert_eq!(scrub("built in C:\\Users\\me\\out.dll here"), "built in out.dll here");
        assert_eq!(scrub("https://github.com/x"), "https://github.com/x");
    }

    #[test]
    fn compat_listed_untested_unknown() {
        let tested = vec!["1.3.0".to_string(), "v1.3.1".to_string()];
        assert_eq!(compat_eval(&tested, Some("1.3.0")), CompatStatus::Listed);
        assert_eq!(compat_eval(&tested, Some("v1.3.1")), CompatStatus::Listed);
        assert_eq!(compat_eval(&tested, Some("1.4.0")), CompatStatus::Untested);
        assert_eq!(compat_eval(&tested, Some("1.3.1-rc.2")), CompatStatus::Untested);
        assert_eq!(compat_eval(&tested, None), CompatStatus::Unknown);
        assert_eq!(compat_eval(&[], Some("1.3.0")), CompatStatus::Untested);
        // No BUILD.txt: unknown version, install still allowed.
        let l = fixture("nobuild", &PKG);
        std::fs::remove_file(l.root.join("BUILD.txt")).unwrap();
        assert_eq!(list(&l).packages[0].compat.status, CompatStatus::Unknown);
        assert!(install_in(&l, "menu").unwrap().result.note.is_some());
        // A larp.exe of unknown origin: BUILD.txt's v1.3.0 is not trusted, compat not verified (still installs).
        let c = fixture("custom", &PKG);
        put(&c.exe(), b"a larp.exe built by hand");
        let ls = list(&c);
        assert!(ls.build_custom);
        assert_eq!(ls.larp_version, None);
        assert_eq!(ls.packages[0].compat.status, CompatStatus::Unknown);
        let r = install_in(&c, "menu").unwrap();
        assert!(r.result.ok && r.result.note.as_deref().is_some_and(|n| n.contains("não conhece a compatibilidade")), "{:?}", r.result.note);
        assert!(!list(&fixture("official", &PKG)).build_custom);
    }

    /// The fixture's package with the optional loader (src under optional\, install false) and a licence file.
    fn with_optional_loader(l: &Larp) {
        let pkg = mods_dir(l).join("menu");
        put(&pkg.join("optional/bin/xinput1_4.dll"), b"opt-loader");
        let mut m: Value = serde_json::from_str(&std::fs::read_to_string(pkg.join("manifest.json")).unwrap()).unwrap();
        let files = m["files"].as_array_mut().unwrap();
        files.retain(|f| f["path"] != "bin/xinput1_4.dll");
        files.push(serde_json::json!({"path": "bin/xinput1_4.dll", "src": "optional/bin/xinput1_4.dll", "sha256": sha(b"opt-loader"), "bytes": 10, "role": "loader", "origin": "official", "install": false, "optional": true}));
        files.push(serde_json::json!({"path": "licenses/Kerosene-LICENSE.txt", "sha256": sha(b"MIT"), "bytes": 3, "role": "license", "origin": "official", "install": false}));
        m["compat"] = serde_json::json!({"larp": "any", "tested": [], "game_build": "Xbox Series 1.0.2.1 (PE timestamp 1)"});
        put(&pkg.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap().as_bytes());
    }

    #[test]
    fn the_loader_goes_in_only_without_larp_own_loader() {
        // larp.exe with its own loader (the LARP_NO_MODS text): no bin\xinput1_4.dll.
        let l = fixture("loader-own", &PKG);
        with_optional_loader(&l);
        put(&l.exe(), b"MZ...LARP_NO_MODS...");
        let v = &list(&l).packages[0];
        assert_eq!(v.builtin_loader, Some(true));
        assert!(v.compat.any && v.compat.tested.is_empty());
        assert_eq!(v.compat.game_build.as_deref(), Some("1.0.2.1"));
        assert!(v.files.iter().any(|f| f.path == "bin/xinput1_4.dll" && !f.installs && f.optional));
        assert!(v.files.iter().any(|f| f.path.starts_with("licenses/") && !f.installs));
        let r = install_in(&l, "menu").unwrap();
        assert!(r.result.note.as_deref().is_some_and(|n| n.contains("qualquer")));
        assert!(!l.root.join("bin/xinput1_4.dll").exists());
        assert!(!l.root.join("licenses").exists(), "licences stay in the package");
        assert_eq!(state(&l), ModState::Installed);

        // An update brings a larp.exe without its own loader: the mod asks for a reinstall, which adds the loader.
        put(&l.exe(), b"MZ...plain...");
        assert_eq!(state(&l), ModState::Partial);
        let r = install_in(&l, "menu").unwrap();
        assert_eq!(r.copied, ["bin/xinput1_4.dll"]);
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"opt-loader");
        assert_eq!(state(&l), ModState::Installed);
        remove_in(&l, "menu").unwrap();
        assert!(!l.root.join("bin/xinput1_4.dll").exists() && !l.root.join("mods").exists());

        // A foreign xinput1_4.dll is never overwritten by the optional loader.
        let f = fixture("loader-foreign", &PKG);
        with_optional_loader(&f);
        put(&f.exe(), b"MZ...plain...");
        put(&f.root.join("bin/xinput1_4.dll"), b"someone else's");
        install_in(&f, "menu").unwrap();
        assert_eq!(std::fs::read(f.root.join("bin/xinput1_4.dll")).unwrap(), b"someone else's");
        assert!(f.root.join("mods/Kerosene.asi").is_file());
    }

    /// The real package in the kit (read only): copied into a temp LARP layout, installed and removed there.
    #[test]
    fn guide_and_controls_are_optional_and_never_show_a_full_path() {
        let bare: Manifest = serde_json::from_str(r#"{"id":"x","title":"X","version":"1","files":[]}"#).unwrap();
        assert!(bare.guide.is_empty() && bare.controls.is_empty() && bare.controls_note.is_none());
        let m: Manifest = serde_json::from_str(
            r#"{"id":"x","title":"X","version":"1","files":[],
                "guide":["abra C:\\Jogos\\LARP\\mods\\x.log no Bloco de Notas"],
                "controls":[{"action":"Abrir","keys":["F5"],"pad":["RB + d-pad left"]},{"action":"Voltar","keys":["Backspace"]}]}"#,
        )
        .unwrap();
        assert_eq!(m.controls.len(), 2);
        assert!(m.controls[1].pad.is_empty());
        let shown: Vec<String> = m.guide.iter().map(|x| scrub(x)).collect();
        assert_eq!(shown[0], "abra x.log no Bloco de Notas");
    }

    #[test]
    fn real_package_installs_into_a_temp_copy() {
        let Some(real) = larp::default_dir().map(Larp::new) else { return };
        let src = mods_dir(&real).join("menu");
        if !src.join("manifest.json").is_file() {
            return;
        }
        fn copy_tree(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    copy_tree(&p, &to.join(e.file_name()));
                } else {
                    std::fs::copy(&p, to.join(e.file_name())).unwrap();
                }
            }
        }
        let root = tmp("real");
        let l = Larp::new(&root);
        put(&l.exe(), b"MZ LARP_NO_MODS");
        put(&root.join("bin/launch.ps1"), b"#");
        put(&root.join("BUILD.txt"), b"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)\n");
        put(&l.duke_ps1(), b"#");
        copy_tree(&src, &mods_dir(&l).join("menu"));
        let ls = list(&l);
        assert!(ls.errors.is_empty(), "{:?}", ls.errors);
        let v = &ls.packages[0];
        assert!(v.package_ok, "{:?}", v.package_error);
        assert_eq!(v.state, ModState::NotInstalled);
        assert!(v.has_licenses && v.compat.any);
        assert_eq!(v.hotkeys.keyboard.as_deref(), Some("F5"));
        // help text read from the manifest: steps and the controls table
        if !v.guide.is_empty() {
            let open = v.controls.iter().find(|c| c.keys.iter().any(|k| k == "F5")).expect("F5 opens the menu");
            assert!(open.pad.iter().any(|k| k.starts_with("RB")));
            assert!(v.controls.iter().all(|c| !c.keys.iter().any(|k| ["F6", "F7", "F9", "F10"].contains(&k.as_str()))), "larp keys stay untouched");
        }
        let n = v.files.iter().filter(|f| f.installs).count();
        let r = install_in(&l, "menu").unwrap();
        assert_eq!(r.copied.len(), n);
        assert!(!root.join("bin/xinput1_4.dll").exists(), "LARP 1.3.x has its own loader");
        assert!(root.join("mods/ViceHook.dll").is_file() && root.join("mods/Kerosene.asi").is_file());
        assert_eq!(state(&l), ModState::Installed);
        assert!(install_in(&l, "menu").unwrap().copied.is_empty());
        let out = remove_in(&l, "menu").unwrap();
        assert!(out.left.is_empty());
        assert!(!root.join("mods").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_radio_mod_keeps_the_players_music_and_settings() {
        let root = tmp("lafy");
        let l = Larp::new(&root);
        put(&l.exe(), b"MZ LARP_NO_MODS");
        put(&root.join("bin/launch.ps1"), b"#");
        put(&root.join("BUILD.txt"), b"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)\n");
        put(&l.duke_ps1(), b"#");
        add_package(&l, "lafy", "Lafy Music", &[
            ("mods/Lafy.asi", b"asi", "mod"),
            ("mods/gta6-custom-radio/radio.ini", b"station_name=Lafy Music\n", "config"),
            ("mods/gta6-custom-radio/youtube.txt", b"# links\n", "config"),
            ("mods/gta6-custom-radio/music/put your music here.txt", b"here", "data"),
        ]);
        install_in(&l, "lafy").unwrap();
        let data = root.join("mods/gta6-custom-radio");
        // the player's own: settings changed, a song added
        std::fs::write(data.join("radio.ini"), b"station_name=Minha\n").unwrap();
        std::fs::write(data.join("youtube.txt"), b"https://youtu.be/x\n").unwrap();
        std::fs::write(data.join("music/song.mp3"), b"mp3").unwrap();
        assert_eq!(lafy_music_dir(&l), data.join("music"));
        let again = install_in(&l, "lafy").unwrap();
        assert_eq!(again.preserved.len(), 2, "{:?}", again.preserved);
        assert_eq!(std::fs::read(data.join("radio.ini")).unwrap(), b"station_name=Minha\n");
        let out = remove_in(&l, "lafy").unwrap();
        assert!(!root.join("mods/Lafy.asi").exists());
        assert_eq!(std::fs::read(data.join("radio.ini")).unwrap(), b"station_name=Minha\n", "the player's settings stay");
        assert_eq!(std::fs::read(data.join("youtube.txt")).unwrap(), b"https://youtu.be/x\n");
        assert!(data.join("music/song.mp3").is_file(), "the player's music stays");
        assert!(!data.join("music/put your music here.txt").exists());
        assert!(out.left.len() == 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A second package `id` in the fixture's kit, with `files` (same schema).
    fn add_package(l: &Larp, id: &str, title: &str, files: &[(&str, &[u8], &str)]) {
        let pkg = mods_dir(l).join(id);
        let list: Vec<Value> = files
            .iter()
            .map(|(p, b, role)| {
                put(&pkg.join(p), b);
                serde_json::json!({"path": p, "sha256": sha(b), "bytes": b.len(), "role": role, "origin": "added"})
            })
            .collect();
        let m = serde_json::json!({"id": id, "title": title, "version": "0.1.0", "license": "MIT", "compat": {"larp": "any", "tested": []}, "files": list});
        put(&pkg.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap().as_bytes());
    }

    /// Every file under `root` with its bytes, and every folder.
    fn tree(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        fn walk(base: &Path, d: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                if p.is_dir() {
                    out.push((rel, None));
                    walk(base, &p, out);
                } else {
                    out.push((rel, Some(std::fs::read(&p).unwrap())));
                }
            }
        }
        let mut v = Vec::new();
        walk(root, root, &mut v);
        v.sort();
        v
    }

    fn state_of_id(l: &Larp, id: &str) -> ModState {
        list(l).packages.into_iter().find(|p| p.id == id).unwrap().state
    }

    #[test]
    fn a_shared_file_stays_for_the_other_mod_in_either_order() {
        for menu_first in [true, false] {
            let l = fixture(if menu_first { "shared-a" } else { "shared-b" }, &PKG);
            add_package(&l, "probe", "Probe (teste)", &[("mods/probe.asi", b"probe", "probe"), ("mods/ViceHook.dll", b"vicehook", "scripthook")]);
            let before = tree(&l.root);
            let (a, b) = if menu_first { ("menu", "probe") } else { ("probe", "menu") };
            install_in(&l, a).unwrap();
            install_in(&l, b).unwrap();
            assert_eq!(read_record(&l, b).unwrap().files.iter().find(|f| f.path == "mods/ViceHook.dll").unwrap().action, FileAction::Kept);
            let v = list(&l).packages.into_iter().find(|p| p.id == "menu").unwrap();
            assert_eq!(v.files.iter().find(|f| f.path == "mods/ViceHook.dll").unwrap().shared_with, ["Probe (teste)"]);

            // The first one out (each order): ViceHook stays, the other mod stays whole and now owns it.
            let (first, second) = if menu_first { ("menu", "probe") } else { ("probe", "menu") };
            let out = remove_in(&l, first).unwrap();
            assert_eq!(out.shared.len(), 1);
            assert_eq!(out.shared[0].path, "mods/ViceHook.dll");
            assert!(out.result.output.contains("fica (usado por:"));
            assert!(l.root.join("mods/ViceHook.dll").is_file());
            assert_eq!(state_of_id(&l, second), ModState::Installed);
            assert_eq!(read_record(&l, second).unwrap().files.iter().find(|f| f.path == "mods/ViceHook.dll").unwrap().action, FileAction::Added);

            // The last one out: nothing left, byte for byte.
            let out = remove_in(&l, second).unwrap();
            assert!(out.shared.is_empty() && out.left.is_empty());
            assert!(!l.root.join("mods").exists());
            assert_eq!(tree(&l.root), before, "the LARP folder is as before (order menu first = {menu_first})");
        }
    }

    #[test]
    fn a_shared_replaced_file_hands_over_its_backup() {
        let l = fixture("shared-replaced", &PKG);
        add_package(&l, "probe", "Probe (teste)", &[("mods/probe.asi", b"probe", "probe"), ("mods/ViceHook.dll", b"vicehook", "scripthook")]);
        put(&l.root.join("mods/ViceHook.dll"), b"the owner's own vicehook");
        let before = tree(&l.root);
        install_in(&l, "menu").unwrap();
        install_in(&l, "probe").unwrap();
        let out = remove_in(&l, "menu").unwrap();
        assert_eq!(out.shared.len(), 1);
        assert_eq!(std::fs::read(l.root.join("mods/ViceHook.dll")).unwrap(), b"vicehook");
        let y = read_record(&l, "probe").unwrap().files.into_iter().find(|f| f.path == "mods/ViceHook.dll").unwrap();
        assert_eq!(y.action, FileAction::Replaced);
        assert!(backup_root(&l, "probe").join(rel_of(y.backup.as_deref().unwrap()).unwrap()).is_file(), "backup moved to the other mod");
        assert!(!backup_root(&l, "menu").exists());
        remove_in(&l, "probe").unwrap();
        assert_eq!(std::fs::read(l.root.join("mods/ViceHook.dll")).unwrap(), b"the owner's own vicehook");
        assert_eq!(tree(&l.root), before);
    }

    /// A proxy package `proxy` in the fixture's kit: an exclusive proxy at bin\xinput1_4.dll, a core,
    /// a config the user may edit, and `excludes: menu` (the menu's manifest says nothing about it).
    /// A stand-in for the `excludes` mechanism.
    fn add_proxy(l: &Larp) {
        let pkg = mods_dir(l).join("proxy");
        let files: [(&str, &[u8], &str); 4] =
            [("bin/xinput1_4.dll", b"proxy-proxy", "proxy"), ("bin/proxy_core.dll", b"proxy-core", "runtime"), ("bin/proxy.ini", b"[proxy]\nenable_overlay = true\n", "config"), ("bin/scripts/probe.luau", b"-- probe", "script")];
        let list: Vec<Value> = files
            .iter()
            .map(|(p, b, role)| {
                put(&pkg.join(p), b);
                let mut e = serde_json::json!({"path": p, "sha256": sha(b), "bytes": b.len(), "role": role, "origin": "official"});
                if *p == "bin/xinput1_4.dll" {
                    e["exclusive"] = Value::Bool(true);
                }
                e
            })
            .collect();
        let m = serde_json::json!({
            "id": "proxy", "title": "Proxy (teste)", "version": "0.3.2", "license": "MIT",
            "compat": {"larp": "any", "tested": []},
            "excludes": [{"mod": "menu", "reason": "os dois usam F5"}],
            "conflicts": [{"file": "mods/Kerosene.asi", "name": "Kerosene", "policy": "F5 nos dois"}, {"file": "bin/xinput1_4.dll", "policy": "outro arquivo recusa a instalação"}],
            "files": list
        });
        put(&pkg.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap().as_bytes());
    }

    fn view_of(l: &Larp, id: &str) -> ModView {
        list(l).packages.into_iter().find(|p| p.id == id).unwrap()
    }

    #[test]
    fn excluded_mods_refuse_each_other_in_both_directions() {
        // The menu without its loader (larp 1.3.x loads ViceHook itself): no file in common with proxy.
        let menu_files: [(&str, &[u8], &str); 2] = [("mods/ViceHook.dll", b"vicehook", "hook"), ("mods/Kerosene.asi", b"kerosene", "menu")];
        let l = fixture("excl", &menu_files);
        add_proxy(&l);
        let empty = tree(&l.root);
        let v = view_of(&l, "proxy");
        assert!(v.conflicts.iter().any(|c| c.path.is_none() && !c.present && c.text.contains("Menu de mods")), "{:?}", v.conflicts);
        assert!(view_of(&l, "menu").conflicts.iter().any(|c| c.path.is_none() && !c.present && c.text.contains("Proxy (teste)")), "the menu shows it too");

        // Menu first: proxy is refused, with the reason, and nothing is written.
        install_in(&l, "menu").unwrap();
        let with_menu = tree(&l.root);
        let v = view_of(&l, "proxy");
        let c = v.conflicts.iter().find(|c| c.present && c.path.is_none()).expect("the exclusion shows on the card");
        assert!(c.text.contains("Menu de mods está instalado") && c.text.contains("F5"), "{}", c.text);
        let e = install_in(&l, "proxy").unwrap_err();
        assert!(e.contains("recusada") && e.contains("Menu de mods está instalado") && e.contains("F5"), "{e}");
        assert_eq!(tree(&l.root), with_menu, "a refused install writes nothing");
        remove_in(&l, "menu").unwrap();
        assert_eq!(tree(&l.root), empty);

        // proxy first: the menu is refused by proxy's manifest alone.
        install_in(&l, "proxy").unwrap();
        let with_vise = tree(&l.root);
        assert!(view_of(&l, "menu").conflicts.iter().any(|c| c.present && c.text.contains("Proxy (teste) está instalado")));
        let e = install_in(&l, "menu").unwrap_err();
        assert!(e.contains("Proxy (teste) está instalado"), "{e}");
        assert_eq!(tree(&l.root), with_vise);
        assert!(install_in(&l, "proxy").unwrap().copied.is_empty(), "a reinstall is not refused by its own files");
        remove_in(&l, "proxy").unwrap();
        assert_eq!(tree(&l.root), empty, "byte-identical after the removal");

        // A Kerosene.asi put there by hand (no record) blocks proxy too.
        put(&l.root.join("mods/Kerosene.asi"), b"by hand");
        assert!(install_in(&l, "proxy").unwrap_err().contains("mods/Kerosene.asi"));
        assert!(!l.root.join("bin/xinput1_4.dll").exists());
    }

    #[test]
    fn an_exclusive_proxy_never_goes_over_a_foreign_file() {
        let l = fixture("excl-foreign", &PKG[1..]);
        add_proxy(&l);
        // Another xinput1_4.dll (the ViceHook loader put by hand, say): refused, left as it was.
        put(&l.root.join("bin/xinput1_4.dll"), b"vicehook loader");
        let before = tree(&l.root);
        let v = view_of(&l, "proxy");
        assert!(v.conflicts.iter().any(|c| c.present && c.path.as_deref() == Some("bin/xinput1_4.dll")), "{:?}", v.conflicts);
        let e = install_in(&l, "proxy").unwrap_err();
        assert!(e.contains("bin/xinput1_4.dll"), "{e}");
        assert_eq!(tree(&l.root), before);
        assert!(read_record(&l, "proxy").is_none());

        // The very same proxy already there (proxy put by hand): kept, no conflict, left at removal.
        put(&l.root.join("bin/xinput1_4.dll"), b"proxy-proxy");
        let before = tree(&l.root);
        assert!(!view_of(&l, "proxy").conflicts.iter().any(|c| c.present));
        install_in(&l, "proxy").unwrap();
        assert_eq!(read_record(&l, "proxy").unwrap().files.iter().find(|f| f.path == "bin/xinput1_4.dll").unwrap().action, FileAction::Kept);
        remove_in(&l, "proxy").unwrap();
        assert_eq!(tree(&l.root), before);

        // Another file in a non-exclusive place is backed up and put back by hash.
        std::fs::remove_file(l.root.join("bin/xinput1_4.dll")).unwrap();
        put(&l.root.join("bin/proxy_core.dll"), b"an older core");
        let before = tree(&l.root);
        let r = install_in(&l, "proxy").unwrap();
        assert_eq!(r.backed_up, ["bin/proxy_core.dll"]);
        let out = remove_in(&l, "proxy").unwrap();
        assert_eq!(out.restored, ["bin/proxy_core.dll"]);
        assert_eq!(tree(&l.root), before);
    }

    #[test]
    fn user_data_and_config_edits_survive_update_and_removal() {
        let l = fixture("excl-user", &PKG[1..]);
        add_proxy(&l);
        install_in(&l, "proxy").unwrap();
        // What the game writes (the script's progress) and the user's own proxy.ini.
        put(&l.root.join("bin/scripts/.data/probe.json"), b"{\"probe\":{\"v\":1}}");
        put(&l.root.join("bin/proxy.ini"), b"[proxy]\nenable_overlay = true\nlog_level = debug\n");
        let r = install_in(&l, "proxy").unwrap();
        assert_eq!(r.preserved, ["bin/proxy.ini"]);
        assert_eq!(view_of(&l, "proxy").state, ModState::Installed, "a changed config is not 'modified'");
        let out = remove_in(&l, "proxy").unwrap();
        assert_eq!(out.left, ["bin/proxy.ini"]);
        assert_eq!(std::fs::read(l.root.join("bin/proxy.ini")).unwrap(), b"[proxy]\nenable_overlay = true\nlog_level = debug\n");
        assert_eq!(std::fs::read(l.root.join("bin/scripts/.data/probe.json")).unwrap(), b"{\"probe\":{\"v\":1}}");
        assert!(!l.root.join("bin/xinput1_4.dll").exists() && !l.root.join("bin/proxy_core.dll").exists() && !l.root.join("bin/scripts/probe.luau").exists());
    }

    #[test]
    fn draft_status_reads_its_why() {
        let with = |s: Option<&str>| Manifest { status: s.map(str::to_string), ..serde_json::from_value(serde_json::json!({"id": "x", "title": "X", "version": "1", "files": []})).unwrap() };
        assert_eq!(with(Some("DRAFT: sem licença")).draft().as_deref(), Some("sem licença"));
        assert_eq!(with(Some("  draft - falta testar")).draft().as_deref(), Some("falta testar"));
        assert_eq!(with(Some("DRAFT")).draft().as_deref(), Some(""));
        assert_eq!(with(Some("ok")).draft(), None);
        assert_eq!(with(Some("")).draft(), None);
        assert_eq!(with(Some("é")).draft(), None, "a short non-ASCII status is not a draft and does not panic");
        assert_eq!(with(None).draft(), None);
    }

    #[test]
    fn states_from_files() {
        use FileState::*;
        assert_eq!(state_of(&[Ok, Ok], false), ModState::Installed);
        assert_eq!(state_of(&[Missing, Missing], false), ModState::NotInstalled);
        assert_eq!(state_of(&[Differs, Missing], false), ModState::NotInstalled);
        assert_eq!(state_of(&[Ok, Differs], false), ModState::Modified);
        assert_eq!(state_of(&[Ok, Missing], true), ModState::Partial);
        assert_eq!(state_of(&[Missing, Missing], true), ModState::Partial);
    }

    #[test]
    fn install_reinstall_remove() {
        let l = fixture("basic", &PKG);
        let ls = list(&l);
        assert_eq!(ls.larp_version.as_deref(), Some("1.3.0"));
        let v = &ls.packages[0];
        assert_eq!(v.state, ModState::NotInstalled);
        assert!(v.package_ok && v.has_licenses);
        assert_eq!(v.compat.ok, Some(true));
        assert!(v.origin.iter().all(|o| !o.value.contains(":\\")), "no computer path in the view");
        assert_eq!(v.conflicts.len(), 2);
        assert!(v.conflicts.iter().all(|c| !c.present));

        let r = install_in(&l, "menu").unwrap();
        assert!(r.result.ok);
        assert_eq!(r.copied.len(), 4);
        assert!(r.backed_up.is_empty());
        assert_eq!(state(&l), ModState::Installed);
        let rec = read_record(&l, "menu").unwrap();
        assert_eq!(rec.status, RecStatus::Installed);
        assert!(rec.files.iter().all(|f| f.action == FileAction::Added));
        assert!(rec.created_dirs.contains(&"mods".to_string()) && rec.created_dirs.contains(&"mods/Kerosene/locales".to_string()));
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene.asi")).unwrap(), b"kerosene");
        assert!(r.result.output.lines().all(|x| !x.contains(&*l.root.to_string_lossy())), "no computer path in messages");

        // Again: nothing copied, no new backup folder.
        let again = install_in(&l, "menu").unwrap();
        assert!(again.copied.is_empty());
        let stamps = std::fs::read_dir(backup_root(&l, "menu")).unwrap().flatten().filter(|e| e.path().is_dir()).count();
        assert_eq!(stamps, 0);
        assert_eq!(state(&l), ModState::Installed);

        let out = remove_in(&l, "menu").unwrap();
        assert!(out.left.is_empty());
        assert!(!l.root.join("bin/xinput1_4.dll").exists());
        assert!(!l.root.join("mods").exists(), "folders it made are gone");
        assert!(l.root.join("bin/larp.exe").is_file());
        assert_eq!(state(&l), ModState::NotInstalled);
        assert!(read_record(&l, "menu").is_none(), "a clean removal leaves no record");
        assert!(!l.root.join("Backups").exists(), "nor the backups folder it made");
        assert!(remove_in(&l, "menu").is_err());
    }

    #[test]
    fn a_different_file_is_backed_up_and_restored() {
        let l = fixture("backup", &PKG);
        put(&l.root.join("bin/xinput1_4.dll"), b"another-loader");
        put(&l.root.join("mods/Other.asi"), b"other");
        assert_eq!(state(&l), ModState::NotInstalled);
        let r = install_in(&l, "menu").unwrap();
        assert_eq!(r.backed_up, ["bin/xinput1_4.dll"]);
        let rec = read_record(&l, "menu").unwrap();
        let x = rec.files.iter().find(|f| f.path == "bin/xinput1_4.dll").unwrap();
        assert_eq!(x.action, FileAction::Replaced);
        let b = backup_root(&l, "menu").join(rel_of(x.backup.as_deref().unwrap()).unwrap());
        assert_eq!(std::fs::read(&b).unwrap(), b"another-loader");
        assert!(!rec.created_dirs.contains(&"mods".to_string()), "mods existed before");
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"loader-v1");

        let out = remove_in(&l, "menu").unwrap();
        assert_eq!(out.restored, ["bin/xinput1_4.dll"]);
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"another-loader");
        assert_eq!(std::fs::read(l.root.join("mods/Other.asi")).unwrap(), b"other");
        assert!(l.root.join("mods").is_dir() && !l.root.join("mods/Kerosene").exists());
    }

    #[test]
    fn a_bad_package_is_refused_and_nothing_is_written() {
        let l = fixture("badpkg", &PKG);
        put(&mods_dir(&l).join("menu/mods/Kerosene.asi"), b"tampered");
        let e = install_in(&l, "menu").unwrap_err();
        assert!(e.contains("SHA-256") || e.contains("bytes"), "{e}");
        assert!(!l.root.join("bin/xinput1_4.dll").exists());
        assert!(!l.root.join("mods").exists());
        assert!(read_record(&l, "menu").is_none());
        assert!(!list(&l).packages[0].package_ok);
    }

    #[test]
    fn files_of_other_components_and_incompatible_versions_are_refused() {
        // A package that would overwrite larp.exe with another file.
        let l = fixture("owner", &[("bin/larp.exe", b"not-the-game", "x"), ("mods/A.asi", b"a", "menu")]);
        let e = install_in(&l, "menu").unwrap_err();
        assert!(e.contains("bin/larp.exe"), "{e}");
        assert_eq!(std::fs::read(l.root.join("bin/larp.exe")).unwrap(), b"exe");
        assert!(!l.root.join("mods/A.asi").exists());

        // The kit's own file (Backups\state.json) is not overwritten either.
        let k = fixture("kitfile", &[("bin/xinput1_4.dll", b"loader-v1", "loader")]);
        put(&k.root.join("bin/xinput1_4.dll"), b"kit-copy");
        put(&k.kit().join("Backups/state.json"), br#"{"added":[{"path":"bin\\xinput1_4.dll","sha256":"x"}]}"#);
        assert!(install_in(&k, "menu").unwrap_err().contains("kit"));
        assert_eq!(std::fs::read(k.root.join("bin/xinput1_4.dll")).unwrap(), b"kit-copy");

        // Another LARP version: allowed, with the untested note.
        let v = fixture("version", &PKG);
        put(&v.root.join("BUILD.txt"), b"LarpCity v1.4.0 - Windows NVIDIA\n");
        assert_eq!(list(&v).packages[0].compat.status, CompatStatus::Untested);
        let r = install_in(&v, "menu").unwrap();
        assert!(r.result.ok && r.result.note.as_deref().is_some_and(|n| n.contains("1.4.0") && n.contains("1.3.0")));
        // the note never says "testado" (the owner's rule for the screen)
        let n = r.result.note.as_deref().unwrap_or_default();
        assert!(n.starts_with("Feito para a versão") && !n.to_lowercase().contains("testad"), "{n}");
        assert_eq!(list(&v).packages[0].state, ModState::Installed);
        std::fs::remove_file(v.root.join("bin/xinput1_4.dll")).unwrap();
        assert_ne!(list(&v).packages[0].state, ModState::Installed, "a file gone: to check");

        // A conflicting file in place.
        let c = fixture("conflict", &PKG);
        put(&c.root.join("mods/ScriptHookV.dll"), b"x");
        assert!(list(&c).packages[0].conflicts[0].present);
        assert!(install_in(&c, "menu").unwrap_err().contains("ScriptHookV"));
        assert!(!c.root.join("bin/xinput1_4.dll").exists());
    }

    #[test]
    fn removal_leaves_files_changed_by_the_user() {
        let l = fixture("usermod", &PKG);
        put(&l.root.join("bin/xinput1_4.dll"), b"original");
        install_in(&l, "menu").unwrap();
        put(&l.root.join("mods/Kerosene.asi"), b"edited by the user");
        put(&l.root.join("bin/xinput1_4.dll"), b"user swapped the loader");
        assert_eq!(state(&l), ModState::Modified);
        let out = remove_in(&l, "menu").unwrap();
        assert_eq!(out.result.outcome, Outcome::Warn);
        let mut left = out.left.clone();
        left.sort();
        assert_eq!(left, ["bin/xinput1_4.dll", "mods/Kerosene.asi"]);
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene.asi")).unwrap(), b"edited by the user");
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"user swapped the loader");
        assert!(!l.root.join("mods/ViceHook.dll").exists());
        assert!(l.root.join("mods").is_dir(), "a folder with a file left stays");
        assert_eq!(list(&l).packages[0].left.len(), 2);
    }

    #[test]
    fn reinstall_over_a_modified_install_keeps_the_original_backup() {
        let l = fixture("reinst", &PKG);
        put(&l.root.join("bin/xinput1_4.dll"), b"original");
        install_in(&l, "menu").unwrap();
        put(&l.root.join("mods/Kerosene.asi"), b"broken");
        assert_eq!(state(&l), ModState::Modified);
        let r = install_in(&l, "menu").unwrap();
        assert_eq!(r.copied, ["mods/Kerosene.asi"]);
        assert!(r.backed_up.is_empty());
        assert_eq!(state(&l), ModState::Installed);
        let rec = read_record(&l, "menu").unwrap();
        assert_eq!(rec.saves.len(), 2, "the original and the broken copy are both kept");
        remove_in(&l, "menu").unwrap();
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"original");
    }

    #[test]
    fn a_failed_copy_rolls_back() {
        let l = fixture("rollback", &PKG);
        put(&l.root.join("bin/xinput1_4.dll"), b"original");
        // mods\Kerosene\locales exists as a file: the last copy cannot make its folder.
        put(&l.root.join("mods/Kerosene/locales"), b"in the way");
        let e = install_in(&l, "menu").unwrap_err();
        assert!(e.contains("desfeita"), "{e}");
        assert_eq!(std::fs::read(l.root.join("bin/xinput1_4.dll")).unwrap(), b"original");
        assert!(!l.root.join("mods/ViceHook.dll").exists());
        assert!(!l.root.join("mods/Kerosene.asi").exists());
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene/locales")).unwrap(), b"in the way");
        assert!(read_record(&l, "menu").is_none());
    }

    #[test]
    fn licenses_dir_of_a_mod() {
        let l = fixture("owned", &PKG);
        install_in(&l, "menu").unwrap();
        let p = licenses_dir(&l, "menu").unwrap();
        assert!(p.ends_with("licenses"));
        assert!(licenses_dir(&l, "..").is_err());
    }

    #[test]
    fn a_package_managed_by_a_profile_is_not_a_mod() {
        // OptiScaler: installed and removed by the kit's profile 9, never from the Mods tab.
        let l = fixture("managed", &PKG);
        let mf = mods_dir(&l).join("menu").join("manifest.json");
        let mut m: Value = serde_json::from_str(&std::fs::read_to_string(&mf).unwrap()).unwrap();
        m["managedBy"] = Value::String("profile:9-optiscaler-dlss-xefg".into());
        put(&mf, serde_json::to_string(&m).unwrap().as_bytes());
        assert!(list(&l).packages.is_empty());
        assert!(list(&l).errors.is_empty());
        let e = install_in(&l, "menu").unwrap_err();
        assert!(e.contains("perfil 9-optiscaler-dlss-xefg"), "{e}");
        assert!(!l.root.join("mods/ViceHook.dll").exists());
        // its files recorded by the kit are the kit's: a mod never overwrites them
        put(&l.kit().join("Backups/state.json"), br#"{"optiscaler":{"active":[{"path":"bin\\dxgi.dll","sha256":"x"}],"files":[{"path":"bin\\optiscaler\\OptiScaler.dll"}]}}"#);
        assert!(owner_of(&l, Path::new("bin/dxgi.dll"), "other").is_some_and(|o| o.contains("kit")));
    }
}
