//! Remote update channel for the kit's mods: a `catalog.json` on GitHub lists the newest version of each
//! mod with its package (a zip holding `<id>\manifest.json` and the files, laid out like the kit folder).
//!
//! - The catalog is read only from GitHub hosts (github.com, api.github.com, *.githubusercontent.com), over
//!   https, and kept in `%LOCALAPPDATA%\ShieldSix\mods\catalog-cache.json`: offline or rate-limited, the last
//!   good copy is used and nothing fails.
//! - An update downloads the zip to `%LOCALAPPDATA%\ShieldSix\mods\downloads`, checks its size and SHA-256,
//!   unpacks it into `Mods\.staging-<id>` (no absolute or `..` entry), checks the manifest (id, version, every
//!   file's size and SHA-256, every path inside the LARP folder), keeps the kit's current package as
//!   `Mods\<id>.prev-<version>` and runs the usual install ([`mods::install_in`]): backups, files of the old
//!   version the new one dropped removed (a file another mod uses stays), the user's changed settings kept.
//!   Any failure puts the kit folder and the LARP folder back as they were.
//!
//! Messages never carry a path of this computer.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::kit::ActionResult;
use crate::larp::{self, Larp};
use crate::mods::{self, CompatStatus, CompatView, Hotkeys, ModResult, ModState, ModView, ModsList};
use crate::update::{self, Version};

/// Where the catalog lives: an asset of the launcher's own latest release (prefs `mods_catalog_url` overrides it).
/// A GitHub release asset: `https://github.com/<owner>/<repo>/releases/latest/download/catalog.json`,
/// or a raw file: `https://raw.githubusercontent.com/<owner>/<repo>/main/catalog.json`.
pub const DEFAULT_CATALOG_URL: &str = "https://github.com/dukezaummm/ShieldSix/releases/latest/download/mods.json";
/// An address still holding this placeholder is never asked of the network.
const PLACEHOLDER: &str = "CHANGE-ME";
/// A catalog larger than this is refused.
const MAX_CATALOG: u64 = 1 << 20;
/// A package larger than this is refused.
const MAX_PACKAGE: u64 = 1 << 30;
/// An automatic check (tab opened, the 6 h timer) asks the network at most this often.
const THROTTLE_SECS: i64 = 10 * 60;
const SCHEMA: u32 = 1;

// ------------------------------------------------------------------ the catalog

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Package {
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub title: String,
    /// The oldest launcher that can install it ("0.4.0"); none = any.
    #[serde(default)]
    pub min_launcher: Option<String>,
    /// `"any"` or the LARP versions it was made for (a note, never a refusal).
    #[serde(default)]
    pub larp_compat: Value,
    #[serde(default)]
    pub notes_pt: Option<String>,
    #[serde(default)]
    pub notes_en: Option<String>,
    pub package: Package,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub schema: u32,
    #[serde(default)]
    pub mods: Vec<Entry>,
}

impl Catalog {
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.mods.iter().find(|e| e.id == id)
    }
}

/// GitHub's hosts: the only ones the catalog and the packages may come from (redirects included).
pub fn allowed_host(host: &str) -> bool {
    host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com")
}

/// An https address on an allowed host, no user name, no other port.
pub fn url_ok(u: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(u.trim()) else { return false };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none_or(|p| p == 443)
        && url.host_str().is_some_and(allowed_host)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// A version as semver, lenient: "v1.2" is 1.2.0, "0.10.1-ss1" a pre-release of 0.10.1.
pub fn version(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    if let Some(v) = Version::parse(s) {
        return Some(v);
    }
    let (core, rest) = match s.find(['-', '+']) {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    };
    let dots = core.matches('.').count();
    if dots >= 2 || core.is_empty() {
        return None;
    }
    Version::parse(&format!("{core}{}{rest}", ".0".repeat(2 - dots)))
}

/// `a` is a newer version than `b` (false when either is not a version).
pub fn newer(a: &str, b: &str) -> bool {
    matches!((version(a), version(b)), (Some(x), Some(y)) if x > y)
}

/// Same version ("v0.11.0" and "0.11.0").
pub fn same_version(a: &str, b: &str) -> bool {
    match (version(a), version(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a.trim().eq_ignore_ascii_case(b.trim()),
    }
}

/// Reads a catalog: schema 1, every entry checked; a bad entry is skipped with the reason,
/// a repeated id keeps the newest version.
pub fn parse_catalog(text: &str) -> Result<(Catalog, Vec<String>), String> {
    let raw: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("catálogo de mods ilegível: {e}"))?;
    let schema = raw.get("schema").and_then(Value::as_u64).ok_or("catálogo de mods sem \"schema\"")?;
    if schema != u64::from(SCHEMA) {
        return Err(format!("catálogo de mods com schema {schema}; este launcher lê o schema {SCHEMA}"));
    }
    let list = raw.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out: Vec<Entry> = Vec::new();
    let mut errors = Vec::new();
    for v in list {
        let e: Entry = match serde_json::from_value(v) {
            Ok(e) => e,
            Err(e) => {
                errors.push(format!("entrada do catálogo ilegível: {e}"));
                continue;
            }
        };
        let why = if !mods::valid_id(&e.id) {
            Some("id inválido")
        } else if version(&e.version).is_none() || update::safe_tag(&e.version).is_err() {
            Some("versão inválida")
        } else if !url_ok(&e.package.url) {
            Some("endereço do pacote fora do GitHub ou sem https")
        } else if !is_hex64(&e.package.sha256) {
            Some("SHA-256 do pacote inválido")
        } else if e.package.bytes == 0 || e.package.bytes > MAX_PACKAGE {
            Some("tamanho do pacote inválido")
        } else if e.min_launcher.as_deref().is_some_and(|m| version(m).is_none()) {
            Some("min_launcher inválido")
        } else {
            None
        };
        if let Some(w) = why {
            errors.push(format!("{}: {w}", if mods::valid_id(&e.id) { e.id.as_str() } else { "?" }));
            continue;
        }
        match out.iter_mut().find(|o| o.id == e.id) {
            Some(o) if newer(&e.version, &o.version) => *o = e,
            Some(_) => {}
            None => out.push(e),
        }
    }
    Ok((Catalog { schema: SCHEMA, mods: out }, errors))
}

// ------------------------------------------------------------------ cache and check

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct CatalogStatus {
    /// A catalog address is set (the default is still a placeholder until the owner picks one).
    pub configured: bool,
    /// When the catalog in use was read from the network (local time).
    pub checked_at: Option<String>,
    /// The last network read failed (offline, rate limit): the cached copy is in use.
    pub stale: bool,
    /// Why, in one line (shown small, never as an error toast).
    pub error: Option<String>,
    /// Entries of the catalog that were skipped.
    pub skipped: Vec<String>,
    /// What kind of failure `error` is, for the screen: "offline" (no answer), "not_found" (the
    /// address answered 404/403/410), "rate" (GitHub asked for a pause) or "other".
    pub error_kind: Option<&'static str>,
    /// No copy was ever read from the network: the list the launcher ships with is in use.
    pub seeded: bool,
}

/// The catalog this launcher was built with (`release\mods.json`): the list shown before the first
/// good read from the network (offline, blocked), so the catalog's mods still show as available.
const SEED: &str = include_str!("../../release/mods.json");

/// The kind of a catalog read failure, from its message.
pub fn error_kind(e: &str) -> &'static str {
    if e.contains("limite de consultas") || e.contains("pediu uma pausa") {
        "rate"
    } else if e.contains("sem resposta") {
        "offline"
    } else if ["respondeu 404", "respondeu 403", "respondeu 410"].iter().any(|c| e.contains(c)) {
        "not_found"
    } else {
        "other"
    }
}

/// With no cached copy of the default catalog, the shipped list stands in (marked `seeded`).
fn with_seed(cat: Option<Catalog>, mut status: CatalogStatus, url: &str, seed: &str) -> (Option<Catalog>, CatalogStatus) {
    if cat.is_some() || url != DEFAULT_CATALOG_URL {
        return (cat, status);
    }
    match parse_catalog(seed) {
        Ok((c, _)) if !c.mods.is_empty() => {
            status.seeded = true;
            (Some(c), status)
        }
        _ => (None, status),
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    url: String,
    saved_at: String,
    catalog: Catalog,
    #[serde(default)]
    skipped: Vec<String>,
}

/// `%LOCALAPPDATA%\ShieldSix\mods`.
pub fn data_dir() -> PathBuf {
    let d = crate::prefs::data_dir().join("mods");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn cache_path() -> PathBuf {
    data_dir().join("catalog-cache.json")
}

fn load_cache(p: &Path, url: &str) -> Option<Cache> {
    let c: Cache = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    (c.url == url).then_some(c)
}

/// The catalog address in use and whether it can be asked.
pub fn catalog_url() -> (String, Result<(), String>) {
    resolve_catalog_url(crate::prefs::load().mods_catalog_url.as_deref())
}

/// The address from the prefs value (empty or blank = the default) and whether it can be asked.
/// While it is the placeholder, nothing is asked of the network.
pub(crate) fn resolve_catalog_url(pref: Option<&str>) -> (String, Result<(), String>) {
    let url = pref.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(DEFAULT_CATALOG_URL).to_string();
    let ok = if url.contains(PLACEHOLDER) {
        Err("catálogo de mods ainda não configurado".to_string())
    } else if !url_ok(&url) {
        Err("endereço do catálogo de mods recusado (só https no GitHub)".to_string())
    } else {
        Ok(())
    };
    (url, ok)
}

/// The last network attempt: address, when (Unix seconds), the error.
static LAST: Mutex<Option<(String, i64, Option<String>)>> = Mutex::new(None);

/// GETs `url` (an allowed host) into text, at most `max` bytes. A raw GitHub file that does not come
/// (raw.githubusercontent.com blocked by the provider or its DNS) is asked again through the contents API.
fn fetch_text(url: &str, max: u64) -> Result<String, String> {
    match fetch_text_once(url, max, false) {
        Ok(t) => Ok(t),
        Err(first) => match update::github_api_raw(url) {
            Some(api) => fetch_text_once(&api, max, true).map_err(|second| format!("{first} (outro caminho pelo GitHub: {second})")),
            None => Err(first),
        },
    }
}

fn fetch_text_once(url: &str, max: u64, raw_api: bool) -> Result<String, String> {
    // The API's request window is shared with the updates check (update::api_allowed).
    let api = url.starts_with("https://api.github.com/");
    if api && !update::api_allowed(update::API_MIN) {
        return Err("o GitHub pediu uma pausa nas consultas".into());
    }
    let accept = if raw_api { "application/vnd.github.raw" } else { "application/json, application/octet-stream;q=0.9, */*;q=0.5" };
    let r = update::client_for(Some(Duration::from_secs(30)), allowed_host)?
        .get(url)
        .header("Accept", accept)
        .send()
        .map_err(|e| format!("sem resposta do GitHub: {}", update::net_plain(&e)))?;
    let status = r.status().as_u16();
    if api || r.url().host_str() == Some("api.github.com") {
        update::note_api_response(status, r.headers());
    }
    let h = |n: &str| r.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
    if let Some(m) = update::rate_limited(status, h("x-ratelimit-remaining").as_deref(), h("x-ratelimit-reset").as_deref(), h("retry-after").as_deref(), chrono::Utc::now().timestamp()) {
        return Err(m);
    }
    if !(200..300).contains(&status) {
        return Err(format!("o GitHub respondeu {status} ao catálogo de mods"));
    }
    let mut buf = Vec::new();
    r.take(max + 1).read_to_end(&mut buf).map_err(|e| format!("catálogo de mods cortado: {e}"))?;
    if buf.len() as u64 > max {
        return Err("catálogo de mods grande demais: recusado".into());
    }
    String::from_utf8(buf).map_err(|_| "catálogo de mods não é texto UTF-8".to_string())
}

fn now_local() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// The catalog to use: from the network when `net` (and, unless `force`, not asked in the last
/// minutes), else the cached copy. Never an error: a failed read only marks the status stale.
pub fn check(net: bool, force: bool) -> (Option<Catalog>, CatalogStatus) {
    let (url, usable) = catalog_url();
    if let Err(e) = usable {
        let configured = !url.contains(PLACEHOLDER);
        return (None, CatalogStatus { configured, error: configured.then_some(e), ..Default::default() });
    }
    let (cat, status) = check_with(&url, &cache_path(), net, force, &|u| fetch_text(u, MAX_CATALOG));
    let (cat, status) = with_seed(cat, status, &url, SEED);
    // Lafy Music from its author's release: a zip of the mod there takes the catalog's lafy entry
    (crate::lafy::merge(cat, crate::lafy::check(net, force).as_ref()), status)
}

pub(crate) fn check_with(url: &str, cache: &Path, net: bool, force: bool, get: &dyn Fn(&str) -> Result<String, String>) -> (Option<Catalog>, CatalogStatus) {
    let now = chrono::Utc::now().timestamp();
    let last = LAST.lock().ok().and_then(|g| g.clone()).filter(|(u, _, _)| u == url);
    let due = force || last.as_ref().is_none_or(|(_, t, _)| now - t >= THROTTLE_SECS);
    let mut error = last.as_ref().and_then(|(_, _, e)| e.clone());
    if net && due {
        let got = get(url).and_then(|t| parse_catalog(&t));
        error = match got {
            Ok((cat, skipped)) => {
                let c = Cache { url: url.to_string(), saved_at: now_local(), catalog: cat, skipped };
                if let Ok(b) = serde_json::to_vec_pretty(&c) {
                    let _ = crate::prefs::write_atomic(cache, &b);
                }
                None
            }
            Err(e) => Some(e),
        };
        if let Ok(mut g) = LAST.lock() {
            *g = Some((url.to_string(), now, error.clone()));
        }
    }
    let c = load_cache(cache, url);
    let status = CatalogStatus {
        configured: true,
        checked_at: c.as_ref().map(|c| c.saved_at.clone()),
        stale: error.is_some(),
        error_kind: error.as_deref().map(error_kind),
        error,
        skipped: c.as_ref().map(|c| c.skipped.clone()).unwrap_or_default(),
        seeded: false,
    };
    (c.map(|c| c.catalog), status)
}

/// The cached catalog, no network (the screen's list, an update's entry).
pub fn cached() -> (Option<Catalog>, CatalogStatus) {
    check(false, false)
}

// ------------------------------------------------------------------ what the screen gets

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RemoteView {
    pub version: String,
    pub title: String,
    pub notes_pt: Option<String>,
    pub notes_en: Option<String>,
    pub min_launcher: Option<String>,
    /// This launcher can install it (min_launcher).
    pub launcher_ok: bool,
    pub larp_any: bool,
    pub larp_compat: Vec<String>,
    pub bytes: u64,
    /// Newer than the package in the kit (installing downloads it first).
    pub newer_than_kit: bool,
    /// Installed and the catalog has a newer version: the card offers "Atualizar".
    pub update: bool,
}

fn compat_list(v: &Value) -> (bool, Vec<String>) {
    match v {
        Value::Array(a) => (false, a.iter().filter_map(Value::as_str).map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).collect()),
        Value::String(s) if !s.trim().eq_ignore_ascii_case("any") && !s.trim().is_empty() => (false, vec![s.trim().trim_start_matches(['v', 'V']).to_string()]),
        _ => (true, Vec::new()),
    }
}

pub fn launcher_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn remote_view(e: &Entry, kit_version: Option<&str>, installed: Option<&str>, launcher: &str) -> RemoteView {
    let (larp_any, larp_compat) = compat_list(&e.larp_compat);
    let newer_than_kit = kit_version.is_none_or(|k| newer(&e.version, k));
    RemoteView {
        version: e.version.clone(),
        title: mods::scrub(&e.title),
        notes_pt: e.notes_pt.as_deref().filter(|n| !n.trim().is_empty()).map(mods::scrub),
        notes_en: e.notes_en.as_deref().filter(|n| !n.trim().is_empty()).map(mods::scrub),
        min_launcher: e.min_launcher.clone(),
        launcher_ok: e.min_launcher.as_deref().is_none_or(|m| !newer(m, launcher)),
        larp_any,
        larp_compat,
        bytes: e.package.bytes,
        newer_than_kit,
        update: installed.is_some_and(|i| newer(&e.version, i)) && newer_than_kit,
    }
}

/// A card for a mod only the catalog has (installing downloads it).
fn remote_only_view(larp: &Larp, e: &Entry, launcher: &str, larp_version: Option<&str>) -> ModView {
    let rec = mods::read_record(larp, &e.id).filter(|r| r.status != mods::RecStatus::Removed);
    let r = remote_view(e, None, rec.as_ref().map(|r| r.version.as_str()), launcher);
    let status = if r.larp_any { CompatStatus::Unknown } else { mods::compat_eval(&r.larp_compat, larp_version) };
    ModView {
        id: e.id.clone(),
        title: if r.title.is_empty() { e.id.clone() } else { r.title.clone() },
        version: e.version.clone(),
        base: String::new(),
        license: String::new(),
        description: None,
        origin: Vec::new(),
        hotkeys: Hotkeys::default(),
        guide: Vec::new(),
        controls: Vec::new(),
        controls_note: None,
        compat: CompatView {
            any: r.larp_any,
            larp: r.larp_compat.clone(),
            tested: Vec::new(),
            game_build: None,
            notes: None,
            installed: larp_version.map(str::to_string),
            ok: (status != CompatStatus::Unknown).then_some(status == CompatStatus::Listed),
            status,
        },
        conflicts: Vec::new(),
        state: if rec.is_some() { ModState::Partial } else { ModState::NotInstalled },
        files: Vec::new(),
        package_ok: true,
        package_error: None,
        installed_version: rec.as_ref().map(|r| r.version.clone()),
        installed_at: rec.as_ref().map(|r| r.installed_at.clone()),
        has_licenses: false,
        left: Vec::new(),
        builtin_loader: None,
        remote: Some(r),
        prev_version: prev_of(larp, &e.id).map(|(_, v)| v),
        remote_only: true,
        draft: None,
    }
}

/// The kit's list with the catalog: each package's catalog entry, and the mods only the catalog has.
pub fn decorate(list: &mut ModsList, larp: &Larp, cat: Option<&Catalog>, status: CatalogStatus) {
    list.catalog = status;
    let Some(cat) = cat else { return };
    let launcher = launcher_version();
    for p in &mut list.packages {
        if let Some(e) = cat.entry(&p.id) {
            p.remote = Some(remote_view(e, Some(&p.version), p.installed_version.as_deref(), launcher));
        }
    }
    // no kit: the screen offers to install it first; catalog mods go into the kit's Mods folder
    if !list.kit_found {
        return;
    }
    for e in &cat.mods {
        // a kit component a profile manages (OptiScaler) has a catalog entry too, but is never a mod of the tab
        let managed = mods::valid_id(&e.id) && mods::read_manifest(&mods::mods_dir(larp).join(&e.id)).is_ok_and(|m| m.managed_by.is_some());
        if !managed && !list.packages.iter().any(|p| p.id == e.id) && !list.errors.iter().any(|x| x.starts_with(&format!("Mods\\{}:", e.id))) {
            list.packages.push(remote_only_view(larp, e, launcher, list.larp_version.as_deref()));
        }
    }
}

/// Installed mods the catalog has a newer version of (light: records and manifests only, no hashing).
pub fn pending(larp: &Larp, cat: &Catalog) -> Vec<String> {
    let launcher = launcher_version();
    cat.mods
        .iter()
        .filter(|e| {
            let Some(rec) = mods::read_record(larp, &e.id).filter(|r| r.status != mods::RecStatus::Removed) else { return false };
            let kit = mods::read_manifest(&mods::mods_dir(larp).join(&e.id)).ok().map(|m| m.version);
            let r = remote_view(e, kit.as_deref(), Some(&rec.version), launcher);
            r.update && r.launcher_ok
        })
        .map(|e| e.id.clone())
        .collect()
}

#[derive(Serialize, Clone, Debug)]
pub struct CatalogInfo {
    pub catalog: CatalogStatus,
    /// Installed mods with an update (the dock's dot).
    pub updates: Vec<String>,
}

pub fn info(larp: Option<&Larp>, net: bool, force: bool) -> CatalogInfo {
    let (cat, status) = check(net, force);
    let updates = match (larp, cat.as_ref()) {
        (Some(l), Some(c)) => pending(l, c),
        _ => Vec::new(),
    };
    CatalogInfo { catalog: status, updates }
}

// ------------------------------------------------------------------ kit side folders

/// `<id>.prev-<v>` and the launcher's own work folders (`.staging-<id>`, ...): not packages.
pub fn is_side_dir(name: &str) -> bool {
    name.starts_with('.') || name.contains(".prev-")
}

/// The previous version kept by the last update: its folder and version (the newest when several).
pub fn prev_of(larp: &Larp, id: &str) -> Option<(PathBuf, String)> {
    let pre = format!("{id}.prev-");
    let rd = std::fs::read_dir(mods::mods_dir(larp)).ok()?;
    let mut found: Vec<(PathBuf, String)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let v = n.strip_prefix(&pre)?.to_string();
            let p = e.path();
            p.join("manifest.json").is_file().then_some((p, v))
        })
        .collect();
    found.sort_by_key(|x| std::cmp::Reverse(version(&x.1)));
    found.into_iter().next()
}

fn dir_tag(v: &str) -> String {
    update::safe_tag(v.trim()).map(str::to_string).unwrap_or_else(|_| "anterior".to_string())
}

fn empty_dir(p: &Path) -> bool {
    std::fs::read_dir(p).is_ok_and(|mut r| r.next().is_none())
}

/// Folders `Backups`, `Backups\mods`, `Backups\mods\<id>` that do not exist now: a failed install removes them again when empty.
fn absent_backup_dirs(larp: &Larp, id: &str) -> Vec<PathBuf> {
    let b = larp.root.join("Backups");
    [mods::backup_root(larp, id), b.join("mods"), b].into_iter().filter(|p| !p.exists()).collect()
}

fn drop_if_empty(dirs: &[PathBuf]) {
    for d in dirs {
        if empty_dir(d) {
            let _ = std::fs::remove_dir(d);
        }
    }
}

// ------------------------------------------------------------------ download

pub fn downloads_dir() -> PathBuf {
    let d = data_dir().join("downloads");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The file has exactly `bytes` and that SHA-256.
pub fn check_file(p: &Path, bytes: u64, sha: &str) -> Result<(), String> {
    let len = std::fs::metadata(p).map_err(|_| "o pacote baixado sumiu".to_string())?.len();
    if len != bytes {
        return Err(format!("o pacote tem {len} bytes, o catálogo diz {bytes}: recusado"));
    }
    let h = larp::sha256_file(p).map_err(|e| format!("não consegui ler o pacote baixado: {e}"))?;
    if !h.eq_ignore_ascii_case(sha) {
        return Err("o SHA-256 do pacote não confere com o catálogo: recusado".into());
    }
    Ok(())
}

/// Downloads the entry's zip (kept when it already checks out). The file is deleted when it does not match.
pub fn download(e: &Entry) -> Result<PathBuf, String> {
    if !url_ok(&e.package.url) {
        return Err("endereço do pacote fora do GitHub: recusado".into());
    }
    let path = downloads_dir().join(format!("{}-{}.zip", e.id, dir_tag(&e.version)));
    if check_file(&path, e.package.bytes, &e.package.sha256).is_ok() {
        return Ok(path);
    }
    let part = path.with_extension("part");
    let mut resp = match open_package(&e.package.url, false) {
        Ok(r) => r,
        Err(first) => match update::github_api_raw(&e.package.url) {
            Some(api) if update::api_allowed(update::API_MIN) => open_package(&api, true).map_err(|second| format!("{first} (outro caminho pelo GitHub: {second})"))?,
            _ => return Err(first),
        },
    };
    let mut f = std::fs::File::create(&part).map_err(|x| format!("não consegui gravar o download do mod: {x}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(|x| format!("download do mod interrompido: {x}"))?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > e.package.bytes {
            drop(f);
            let _ = std::fs::remove_file(&part);
            return Err("o pacote é maior que o catálogo diz: download recusado".into());
        }
        f.write_all(&buf[..n]).map_err(|x| format!("disco: {x}"))?;
        h.update(&buf[..n]);
    }
    drop(f);
    let sha = larp::hex(&h.finalize());
    if got != e.package.bytes || !sha.eq_ignore_ascii_case(&e.package.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err("o pacote baixado não confere com o catálogo (tamanho ou SHA-256): apagado".into());
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|x| format!("não consegui guardar o pacote: {x}"))?;
    Ok(path)
}

/// The answer to a package download (a raw file through the contents API when `raw_api`), or why not.
fn open_package(url: &str, raw_api: bool) -> Result<reqwest::blocking::Response, String> {
    let mut req = update::client_for(Some(Duration::from_secs(20 * 60)), allowed_host)?.get(url);
    if raw_api {
        req = req.header("Accept", "application/vnd.github.raw");
    }
    let resp = req.send().map_err(|x| format!("download do mod falhou: {}", update::net_plain(&x)))?;
    if raw_api {
        update::note_api_response(resp.status().as_u16(), resp.headers());
    }
    if !resp.status().is_success() {
        return Err(format!("o GitHub respondeu {} ao download do mod", resp.status()));
    }
    Ok(resp)
}

// ------------------------------------------------------------------ apply

/// Unpacks `zip` and checks it is the package `id` at `version`: one top folder `<id>`, a valid manifest
/// with that id and version, every file with the manifest's size and SHA-256. Returns the staging folder.
fn stage(larp: &Larp, id: &str, zip: &Path, version_want: &str) -> Result<PathBuf, String> {
    let mods_dir = mods::mods_dir(larp);
    std::fs::create_dir_all(&mods_dir).map_err(|e| format!("não consegui criar a pasta Mods do kit: {e}"))?;
    let staging = mods_dir.join(format!(".staging-{id}"));
    let checked = (|| {
        update::extract(zip, &staging).map_err(|e| format!("pacote recusado: {e}"))?;
        let top: Vec<String> = std::fs::read_dir(&staging).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        if top != [id.to_string()] || !staging.join(id).is_dir() {
            return Err(format!("pacote recusado: o zip deve ter só a pasta {id}\\ (tem: {})", top.join(", ")));
        }
        let dir = staging.join(id);
        let m = mods::read_manifest(&dir).map_err(|e| format!("pacote recusado: {e}"))?;
        if m.id != id {
            return Err(format!("pacote recusado: o manifesto diz id {}, não {id}", m.id));
        }
        if !same_version(&m.version, version_want) {
            return Err(format!("pacote recusado: o manifesto diz versão {}, o catálogo {version_want}", m.version));
        }
        mods::verify_package(&dir, &m).map_err(|e| format!("pacote recusado: {e}"))?;
        Ok(())
    })();
    if let Err(e) = checked {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(staging)
}

/// The kit folder before a swap, to put back on failure.
struct Swap {
    kit: PathBuf,
    /// Where the kit's package went (`<id>.prev-<v>`), when there was one.
    prev: Option<PathBuf>,
    /// An older `<id>.prev-<same v>` moved aside to make room.
    aside: Option<(PathBuf, PathBuf)>,
}

impl Swap {
    fn undo(&self) -> Result<(), String> {
        if self.kit.exists() {
            std::fs::remove_dir_all(&self.kit).map_err(|e| format!("não consegui tirar a versão nova do kit: {e}"))?;
        }
        if let Some(p) = &self.prev {
            std::fs::rename(p, &self.kit).map_err(|e| format!("não consegui devolver a versão anterior ao kit: {e}"))?;
        }
        if let Some((from, to)) = &self.aside {
            std::fs::rename(to, from).map_err(|e| format!("não consegui devolver a cópia anterior do kit: {e}"))?;
        }
        Ok(())
    }
    fn commit(&self, larp: &Larp, id: &str) {
        if let Some((_, to)) = &self.aside {
            let _ = std::fs::remove_dir_all(to);
        }
        // Only the newest previous version is kept.
        let pre = format!("{id}.prev-");
        if let Ok(rd) = std::fs::read_dir(mods::mods_dir(larp)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(&pre) && self.prev.as_deref() != Some(e.path().as_path()) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    }
}

/// Puts `new_dir` in place of the kit's `Mods\<id>`, which becomes `Mods\<id>.prev-<its version>`.
fn swap_in(larp: &Larp, id: &str, new_dir: &Path) -> Result<Swap, String> {
    let mods_dir = mods::mods_dir(larp);
    let kit = mods_dir.join(id);
    let mut s = Swap { kit: kit.clone(), prev: None, aside: None };
    if kit.exists() {
        let v = mods::read_manifest(&kit).map(|m| m.version).unwrap_or_else(|_| "anterior".into());
        let prev = mods_dir.join(format!("{id}.prev-{}", dir_tag(&v)));
        if prev.exists() {
            let aside = mods_dir.join(format!(".aside-{id}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&aside);
            std::fs::rename(&prev, &aside).map_err(|e| format!("não consegui guardar a versão anterior do kit: {e}"))?;
            s.aside = Some((prev.clone(), aside));
        }
        if let Err(e) = std::fs::rename(&kit, &prev) {
            let _ = s.undo();
            return Err(format!("não consegui guardar a versão atual do pacote no kit (feche o que estiver usando a pasta Mods): {e}"));
        }
        s.prev = Some(prev);
    }
    if let Err(e) = std::fs::rename(new_dir, &kit) {
        let _ = s.undo();
        return Err(format!("não consegui pôr a versão nova no kit: {e}"));
    }
    Ok(s)
}

fn plain(msg: String, larp: &Larp, id: &str) -> ModResult {
    ModResult {
        result: ActionResult::done(true, Some(0), msg),
        copied: Vec::new(),
        backed_up: Vec::new(),
        left: Vec::new(),
        restored: Vec::new(),
        shared: Vec::new(),
        preserved: Vec::new(),
        package: mods::package(larp, id).ok().map(|(d, m)| mods::view(larp, &d, &m, mods::larp_version(larp).as_deref())),
    }
}

/// Installs the checked package in `zip` (the catalog's `version` of mod `id`): staged, swapped into the kit
/// (old one kept as `.prev`), installed over the LARP folder. Any failure leaves the kit and the LARP as before.
/// No lock or game check: see [`update`].
pub fn apply_zip(larp: &Larp, id: &str, zip: &Path, version_want: &str) -> Result<ModResult, String> {
    if !mods::valid_id(id) {
        return Err(format!("Pacote de mod inválido: {id}"));
    }
    let from = mods::read_record(larp, id).filter(|r| r.status != mods::RecStatus::Removed).map(|r| r.version);
    let staging = stage(larp, id, zip, version_want)?;
    let fresh = absent_backup_dirs(larp, id);
    let swap = swap_in(larp, id, &staging.join(id));
    let _ = std::fs::remove_dir_all(&staging);
    let swap = swap?;
    match mods::install_in(larp, id) {
        Ok(mut r) => {
            swap.commit(larp, id);
            let line = match &from {
                Some(v) if !same_version(v, version_want) => format!("Mod atualizado: v{v} -> v{version_want}."),
                _ => format!("Mod v{version_want} instalado do catálogo."),
            };
            r.result.output = format!("{line}\n{}", r.result.output);
            if let Some(p) = &swap.prev {
                let v = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                r.result.output.push_str(&format!("\nVersão anterior guardada no kit (Mods\\{v}): dá para voltar a ela."));
            }
            Ok(r)
        }
        Err(e) => {
            let back = swap.undo();
            drop_if_empty(&fresh);
            Err(match back {
                Ok(()) => format!("{e} O pacote anterior voltou para o kit."),
                Err(b) => format!("{e} Também falhou devolver o pacote anterior ao kit: {b}."),
            })
        }
    }
}

/// Downloads and installs the catalog's version of `id` (update, or install from the catalog).
pub fn update(larp: &Larp, id: &str) -> Result<ModResult, String> {
    if !mods::valid_id(id) {
        return Err(format!("Pacote de mod inválido: {id}"));
    }
    if crate::game::running() {
        return Err("Feche o jogo antes de atualizar um mod.".into());
    }
    let (cat, _) = cached();
    let e = cat.as_ref().and_then(|c| c.entry(id)).cloned().ok_or_else(|| format!("O catálogo de mods não tem {id}: procure atualizações de novo."))?;
    if let Some(m) = e.min_launcher.as_deref().filter(|m| newer(m, launcher_version())) {
        return Err(format!("Esta versão do mod pede o launcher {m} ou mais novo (este é {}). Atualize o launcher primeiro.", launcher_version()));
    }
    // The download runs before the lock (it can take a while); the swap and the install under it.
    let zip = download(&e)?;
    let _held = mods::guard()?;
    check_file(&zip, e.package.bytes, &e.package.sha256).inspect_err(|_| {
        let _ = std::fs::remove_file(&zip);
    })?;
    apply_zip(larp, id, &zip, &e.version)
}

/// Puts back the version kept by the last update (`Mods\<id>.prev-<v>`), reinstalling it when the mod is installed.
/// No lock or game check: see [`rollback`].
pub fn rollback_in(larp: &Larp, id: &str) -> Result<ModResult, String> {
    if !mods::valid_id(id) {
        return Err(format!("Pacote de mod inválido: {id}"));
    }
    let (prev, v) = prev_of(larp, id).ok_or_else(|| format!("Não há versão anterior de {id} guardada no kit."))?;
    let m = mods::read_manifest(&prev).map_err(|e| format!("A versão anterior guardada não serve: {e}"))?;
    if m.id != id {
        return Err(format!("A versão anterior guardada diz id {}, não {id}.", m.id));
    }
    mods::verify_package(&prev, &m).map_err(|e| format!("A versão anterior guardada não confere: {e}"))?;
    let mods_dir = mods::mods_dir(larp);
    let kit = mods_dir.join(id);
    let out = mods_dir.join(format!(".rollback-{id}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let had = kit.exists();
    if had {
        std::fs::rename(&kit, &out).map_err(|e| format!("não consegui tirar a versão atual do kit: {e}"))?;
    }
    let undo = || {
        let _ = std::fs::rename(&kit, &prev);
        if had {
            let _ = std::fs::rename(&out, &kit);
        }
    };
    if let Err(e) = std::fs::rename(&prev, &kit) {
        undo();
        return Err(format!("não consegui devolver a versão anterior ao kit: {e}"));
    }
    let installed = mods::read_record(larp, id).is_some_and(|r| r.status != mods::RecStatus::Removed);
    if !installed {
        let _ = std::fs::remove_dir_all(&out);
        return Ok(plain(format!("O kit voltou para a versão v{v} de {}.", m.title), larp, id));
    }
    let fresh = absent_backup_dirs(larp, id);
    match mods::install_in(larp, id) {
        Ok(mut r) => {
            let _ = std::fs::remove_dir_all(&out);
            r.result.output = format!("Voltou para v{v}.\n{}", r.result.output);
            Ok(r)
        }
        Err(e) => {
            undo();
            drop_if_empty(&fresh);
            Err(format!("{e} A versão atual continua no kit."))
        }
    }
}

pub fn rollback(larp: &Larp, id: &str) -> Result<ModResult, String> {
    let _held = mods::guard()?;
    rollback_in(larp, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{fixture, put, tmp};
    use crate::mods::{read_record, FileAction};

    fn sha(b: &[u8]) -> String {
        larp::hex(&Sha256::digest(b))
    }

    const V1: [(&str, &[u8], &str); 4] = [
        ("bin/xinput1_4.dll", b"loader-v1", "loader"),
        ("mods/ViceHook.dll", b"vicehook", "hook"),
        ("mods/Kerosene.asi", b"kerosene", "menu"),
        ("mods/Kerosene/locales/en-US.ini", b"[en]", "data"),
    ];

    /// A zip holding `<top>/manifest.json` and the files, like a package from the catalog.
    fn pack(dir: &Path, top: &str, id: &str, ver: &str, files: &[(&str, &[u8], &str)]) -> PathBuf {
        let list: Vec<Value> = files.iter().map(|(p, b, r)| serde_json::json!({"path": p, "sha256": sha(b), "bytes": b.len(), "role": r, "origin": "rebuilt"})).collect();
        let m = serde_json::json!({"id": id, "title": "Menu de mods", "version": ver, "license": "MIT", "compat": {"larp": ["1.3.0"]}, "files": list});
        let zp = dir.join(format!("{top}-{ver}.zip"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file(format!("{top}/manifest.json"), o).unwrap();
        z.write_all(serde_json::to_string_pretty(&m).unwrap().as_bytes()).unwrap();
        for (p, b, _) in files {
            z.start_file(format!("{top}/{p}"), o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        zp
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

    fn entry(id: &str, ver: &str, url: &str) -> Value {
        serde_json::json!({"id": id, "version": ver, "title": "Menu", "package": {"url": url, "sha256": "a".repeat(64), "bytes": 10}})
    }

    #[test]
    fn catalog_parse_keeps_good_entries_only() {
        let text = serde_json::json!({"schema": 1, "mods": [
            entry("menu", "0.11.0", "https://github.com/o/r/releases/download/v1/menu.zip"),
            entry("menu", "0.10.0", "https://github.com/o/r/releases/download/v1/old.zip"),
            entry("../x", "1.0.0", "https://github.com/o/r/x.zip"),
            entry("evil", "1.0.0", "https://evil.example.com/x.zip"),
            entry("plain", "1.0.0", "http://github.com/o/r/x.zip"),
            entry("raw", "1.2", "https://raw.githubusercontent.com/o/r/main/raw.zip"),
            entry("badver", "latest", "https://github.com/o/r/x.zip"),
            {"id": "nosize", "version": "1.0.0", "package": {"url": "https://github.com/o/r/x.zip", "sha256": "a".repeat(64), "bytes": 0}},
            {"id": "nopkg", "version": "1.0.0"},
        ]})
        .to_string();
        let (c, skipped) = parse_catalog(&text).unwrap();
        let ids: Vec<&str> = c.mods.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["menu", "raw"]);
        assert_eq!(c.entry("menu").unwrap().version, "0.11.0", "the newest of a repeated id");
        assert_eq!(skipped.len(), 6, "{skipped:?}");
        assert!(parse_catalog(r#"{"schema":2,"mods":[]}"#).is_err());
        assert!(parse_catalog("not json").is_err());
        assert!(parse_catalog("\u{feff}{\"schema\":1}").unwrap().0.mods.is_empty());
    }

    #[test]
    fn urls_only_github_https() {
        assert!(url_ok("https://github.com/o/r/releases/latest/download/catalog.json"));
        assert!(url_ok("https://raw.githubusercontent.com/o/r/main/catalog.json"));
        assert!(url_ok("https://api.github.com/repos/o/r/releases"));
        for bad in ["http://github.com/x", "https://github.com.evil.com/x", "https://user@github.com/x", "https://github.com:8443/x", "file:///c:/x", "https://evilgithubusercontent.com/x", ""] {
            assert!(!url_ok(bad), "{bad}");
        }
        assert!(!DEFAULT_CATALOG_URL.contains(PLACEHOLDER) && url_ok(DEFAULT_CATALOG_URL));
        assert!(DEFAULT_CATALOG_URL.ends_with("/releases/latest/download/mods.json"));
    }

    #[test]
    fn placeholder_catalog_asks_nothing() {
        // Default (no pref), empty or blank pref: the project's catalog, usable.
        for pref in [None, Some(""), Some("   ")] {
            let (url, ok) = resolve_catalog_url(pref);
            assert_eq!(url, DEFAULT_CATALOG_URL, "{pref:?}");
            assert!(ok.is_ok(), "{pref:?}");
        }
        // A placeholder address in the prefs is refused before any request.
        let (_, ok) = resolve_catalog_url(Some("https://github.com/CHANGE-ME/shieldsix-mods/releases/latest/download/catalog.json"));
        assert!(ok.is_err());
        // A real address in the prefs is used as is.
        let (url, ok) = resolve_catalog_url(Some(" https://github.com/o/r/releases/latest/download/catalog.json "));
        assert_eq!(url, "https://github.com/o/r/releases/latest/download/catalog.json");
        assert!(ok.is_ok());
    }

    #[test]
    fn release_catalog_parses_clean() {
        // release\mods.json (made by scripts\pack-mod.ps1 for the release): every entry kept, on GitHub
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("release").join("mods.json");
        let Ok(text) = std::fs::read_to_string(&p) else { return };
        let (cat, skipped) = parse_catalog(&text).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        for id in ["lafy", "menu", "optiscaler"] {
            let e = cat.entry(id).unwrap_or_else(|| panic!("{id}"));
            assert!(url_ok(&e.package.url) && e.package.url.contains("/dukezaummm/ShieldSix/"), "{id}");
        }
    }

    #[test]
    fn seed_stands_in_only_for_the_default_catalog_without_cache() {
        let seed = include_str!("../../release/mods.json");
        let st = CatalogStatus { configured: true, stale: true, error: Some("o GitHub respondeu 404 ao catálogo de mods".into()), ..Default::default() };
        let (c, s) = with_seed(None, st.clone(), DEFAULT_CATALOG_URL, seed);
        assert!(s.seeded && c.is_some_and(|c| c.entry("lafy").is_some()));
        // a cached copy wins, another address never gets the seed
        let cached = Catalog { schema: 1, mods: Vec::new() };
        let (c, s) = with_seed(Some(cached.clone()), st.clone(), DEFAULT_CATALOG_URL, seed);
        assert!(!s.seeded && c == Some(cached));
        let (c, s) = with_seed(None, st.clone(), "https://github.com/o/r/releases/latest/download/mods.json", seed);
        assert!(!s.seeded && c.is_none());
        // a broken seed changes nothing
        let (c, s) = with_seed(None, st, DEFAULT_CATALOG_URL, "{");
        assert!(!s.seeded && c.is_none());
    }

    #[test]
    fn catalog_errors_have_a_kind() {
        assert_eq!(error_kind("sem resposta do GitHub: tempo esgotado"), "offline");
        assert_eq!(error_kind("o GitHub respondeu 404 ao catálogo de mods"), "not_found");
        assert_eq!(error_kind("o GitHub respondeu 403 ao catálogo de mods"), "not_found");
        assert_eq!(error_kind("limite de consultas ao GitHub atingido (403)"), "rate");
        assert_eq!(error_kind("o GitHub pediu uma pausa nas consultas"), "rate");
        assert_eq!(error_kind("catálogo de mods ilegível: x"), "other");
    }

    #[test]
    fn semver_compare() {
        assert!(newer("0.11.0", "0.10.1"));
        assert!(newer("0.10.1", "0.10.1-ss1"), "a release is newer than its pre-release");
        assert!(newer("0.10.1-ss2", "0.10.1-ss1"));
        // the 0.4.1 catalog: a manifest that changed gets a suffix that sorts above the old one
        assert!(newer("0.10.1-ss6", "0.10.1-ss5"));
        assert!(newer("0.9.5-final.20261116-ss1", "0.9.5-final.20261116"));
        assert!(!newer("0.9.5-final.20261116-ss1", "0.9.5"), "still a pre-release of 0.9.5");
        assert!(newer("v1.0.0", "0.99.99"));
        assert!(newer("1.10.0", "1.9.0"), "numeric, not text");
        assert!(newer("1.2", "1.1.9"));
        assert!(!newer("0.10.1", "0.10.1") && !newer("0.10.0", "0.10.1"));
        assert!(!newer("latest", "0.1.0") && !newer("0.1.0", "x"));
        assert!(same_version("v0.11.0", "0.11.0") && same_version("1.2", "1.2.0"));
        let e: Entry = serde_json::from_value(serde_json::json!({"id": "menu", "version": "0.11.0", "min_launcher": "9.0.0", "larp_compat": ["1.3.0"], "package": {"url": "https://github.com/x", "sha256": "a".repeat(64), "bytes": 1}})).unwrap();
        let r = remote_view(&e, Some("0.10.1-ss1"), Some("0.10.1-ss1"), "0.4.0");
        assert!(r.update && r.newer_than_kit && !r.launcher_ok);
        assert_eq!(r.larp_compat, ["1.3.0"]);
        let r = remote_view(&e, Some("0.11.0"), Some("0.10.1"), "9.1.0");
        assert!(!r.update && !r.newer_than_kit && r.launcher_ok, "the kit already has it: a reinstall, not an update");
        assert!(!remote_view(&e, Some("0.10.0"), None, "1.0.0").update, "not installed: no update dot");
    }

    #[test]
    fn offline_uses_the_cache_quietly() {
        let d = tmp("catalog-cache");
        let cache = d.join("catalog-cache.json");
        let url = "https://raw.githubusercontent.com/test/offline/main/catalog.json";
        let good = serde_json::json!({"schema": 1, "mods": [entry("menu", "0.11.0", "https://github.com/o/r/x.zip")]}).to_string();
        let (c, s) = check_with(url, &cache, true, true, &|_| Ok(good.clone()));
        assert_eq!(c.unwrap().mods.len(), 1);
        assert!(!s.stale && s.error.is_none() && s.checked_at.is_some());
        let (c, s) = check_with(url, &cache, true, true, &|_| Err("limite de consultas ao GitHub atingido (403)".into()));
        assert_eq!(c.unwrap().mods[0].version, "0.11.0", "the last good copy");
        assert!(s.stale && s.error.as_deref().is_some_and(|e| e.contains("403")));
        // Not due (asked a moment ago): no network call at all.
        let (c, _) = check_with(url, &cache, true, false, &|_| panic!("asked the network inside the throttle"));
        assert!(c.is_some());
        // Another address: the cache of the first is not used.
        let (c, _) = check_with("https://github.com/other/x/catalog.json", &cache, false, false, &|_| unreachable!());
        assert!(c.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zip_slip_and_absolute_entries_are_refused() {
        let l = fixture("upd-slip", &V1);
        let d = tmp("upd-slip-zips");
        for evil in ["../evil.txt", "menu/../../evil.txt", "/abs.txt", "C:/abs.txt", "menu\\..\\..\\evil.txt"] {
            let zp = d.join("evil.zip");
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("menu/manifest.json", o).unwrap();
            z.write_all(b"{}").unwrap();
            z.start_file(evil, o).unwrap();
            z.write_all(b"pwned").unwrap();
            z.finish().unwrap();
            let before = tree(&l.root);
            let e = apply_zip(&l, "menu", &zp, "0.11.0").unwrap_err();
            assert!(e.contains("insegura"), "{evil}: {e}");
            assert_eq!(tree(&l.root), before, "{evil}");
            assert!(!l.root.parent().unwrap().join("evil.txt").exists());
        }
        // A zip with another top folder, or a manifest path outside the LARP's allowed folders.
        let zp = pack(&d, "other", "menu", "0.11.0", &V1);
        assert!(apply_zip(&l, "menu", &zp, "0.11.0").unwrap_err().contains("só a pasta"));
        let zp = pack(&d, "menu", "menu", "0.11.0", &[("Backups/mods/x.dll", b"x", "hook")]);
        assert!(apply_zip(&l, "menu", &zp, "0.11.0").unwrap_err().contains("pasta reservada"));
        let zp = pack(&d, "menu", "menu", "0.11.0", &[("DUKE-LARP-XESS/duke.ps1", b"x", "hook")]);
        assert!(apply_zip(&l, "menu", &zp, "0.11.0").unwrap_err().contains("reservada"));
        assert!(!mods::mods_dir(&l).join(".staging-menu").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sha_or_size_mismatch_is_refused() {
        let d = tmp("upd-sha");
        let f = d.join("p.zip");
        put(&f, b"0123456789");
        assert!(check_file(&f, 10, &sha(b"0123456789")).is_ok());
        assert!(check_file(&f, 10, &sha(b"other")).unwrap_err().contains("SHA-256"));
        assert!(check_file(&f, 11, &sha(b"0123456789")).unwrap_err().contains("bytes"));
        // A package whose file does not match its own manifest: refused, nothing touched.
        let l = fixture("upd-sha-pkg", &V1);
        mods::install_in(&l, "menu").unwrap();
        let zp = pack(&d, "menu", "menu", "0.11.0", &V1);
        // Rewrite one entry with other bytes after the manifest was written.
        let bad = d.join("bad.zip");
        {
            let mut r = zip::ZipArchive::new(std::fs::File::open(&zp).unwrap()).unwrap();
            let mut w = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            for i in 0..r.len() {
                let mut e = r.by_index(i).unwrap();
                let name = e.name().to_string();
                let mut b = Vec::new();
                e.read_to_end(&mut b).unwrap();
                w.start_file(name.as_str(), o).unwrap();
                w.write_all(if name.ends_with("Kerosene.asi") { &b"tampered"[..] } else { &b[..] }).unwrap();
            }
            w.finish().unwrap();
        }
        let before = tree(&l.root);
        let e = apply_zip(&l, "menu", &bad, "0.11.0").unwrap_err();
        assert!(e.contains("SHA-256") || e.contains("bytes"), "{e}");
        assert_eq!(tree(&l.root), before);
        // The catalog's version must be the manifest's.
        let e = apply_zip(&l, "menu", &zp, "0.12.0").unwrap_err();
        assert!(e.contains("versão"), "{e}");
        assert_eq!(tree(&l.root), before);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn update_replaces_files_and_removes_stale_ones() {
        let l = fixture("upd-basic", &V1);
        mods::install_in(&l, "menu").unwrap();
        let d = tmp("upd-basic-zips");
        // v0.11.0: a new Kerosene.asi, a new file, no locale any more, same loader and hook.
        let v2: [(&str, &[u8], &str); 4] = [
            ("bin/xinput1_4.dll", b"loader-v1", "loader"),
            ("mods/ViceHook.dll", b"vicehook", "hook"),
            ("mods/Kerosene.asi", b"kerosene-v2", "menu"),
            ("mods/Kerosene/themes/dark.json", b"{}", "theme"),
        ];
        let zp = pack(&d, "menu", "menu", "0.11.0", &v2);
        let r = apply_zip(&l, "menu", &zp, "0.11.0").unwrap();
        assert!(r.result.ok, "{}", r.result.output);
        assert!(r.result.output.contains("0.10.1-ss1 -> v0.11.0"), "{}", r.result.output);
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene.asi")).unwrap(), b"kerosene-v2");
        assert!(l.root.join("mods/Kerosene/themes/dark.json").is_file());
        assert!(!l.root.join("mods/Kerosene/locales/en-US.ini").exists(), "the file the new version dropped is gone");
        assert!(!l.root.join("mods/Kerosene/locales").exists(), "and its empty folder");
        let rec = read_record(&l, "menu").unwrap();
        assert_eq!(rec.version, "0.11.0");
        assert!(!rec.files.iter().any(|f| f.path.contains("locales")));
        // The kit has the new version and keeps the old one for "Voltar para".
        let v = mods::list(&l).packages.into_iter().find(|p| p.id == "menu").unwrap();
        assert_eq!(v.version, "0.11.0");
        assert_eq!(v.state, ModState::Installed);
        assert_eq!(v.prev_version.as_deref(), Some("0.10.1-ss1"));
        assert_eq!(mods::list(&l).packages.len(), 1, "the .prev folder is not a package of its own");
        assert!(mods::list(&l).errors.is_empty());

        // Rollback: v0.10.1-ss1 back, in the kit and in the LARP folder.
        let r = rollback_in(&l, "menu").unwrap();
        assert!(r.result.ok);
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene.asi")).unwrap(), b"kerosene");
        assert!(l.root.join("mods/Kerosene/locales/en-US.ini").is_file());
        assert!(!l.root.join("mods/Kerosene/themes").exists());
        assert_eq!(read_record(&l, "menu").unwrap().version, "0.10.1-ss1");
        assert!(prev_of(&l, "menu").is_none());
        assert!(rollback_in(&l, "menu").is_err(), "nothing more to go back to");
        assert!(!std::fs::read_dir(mods::mods_dir(&l)).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with('.')), "no work folder left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn update_keeps_a_file_another_mod_shares() {
        let l = fixture("upd-shared", &V1);
        let probe = mods::mods_dir(&l).join("probe");
        let list = serde_json::json!([
            {"path": "mods/probe.asi", "sha256": sha(b"probe"), "bytes": 5, "role": "probe", "origin": "added"},
            {"path": "mods/ViceHook.dll", "sha256": sha(b"vicehook"), "bytes": 8, "role": "scripthook", "origin": "added"},
        ]);
        put(&probe.join("mods/probe.asi"), b"probe");
        put(&probe.join("mods/ViceHook.dll"), b"vicehook");
        put(&probe.join("manifest.json"), serde_json::json!({"id": "probe", "title": "Probe", "version": "0.1.0", "files": list}).to_string().as_bytes());
        mods::install_in(&l, "menu").unwrap();
        mods::install_in(&l, "probe").unwrap();
        let d = tmp("upd-shared-zips");
        // The new menu no longer ships ViceHook.dll: it stays for the other mod, which now owns it.
        let zp = pack(&d, "menu", "menu", "0.11.0", &[("mods/Kerosene.asi", b"kerosene-v2", "menu")]);
        let r = apply_zip(&l, "menu", &zp, "0.11.0").unwrap();
        assert_eq!(r.shared.len(), 1);
        assert_eq!(r.shared[0].path, "mods/ViceHook.dll");
        assert_eq!(std::fs::read(l.root.join("mods/ViceHook.dll")).unwrap(), b"vicehook");
        assert!(!l.root.join("bin/xinput1_4.dll").exists(), "a dropped file no one else uses is removed");
        assert_eq!(read_record(&l, "probe").unwrap().files.iter().find(|f| f.path == "mods/ViceHook.dll").unwrap().action, FileAction::Added);
        assert_eq!(mods::list(&l).packages.iter().find(|p| p.id == "probe").unwrap().state, ModState::Installed);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn update_preserves_user_config() {
        let v1: [(&str, &[u8], &str); 3] = [
            ("mods/Kerosene.asi", b"kerosene", "menu"),
            ("mods/Kerosene/settings.ini", b"volume=5", "config"),
            ("mods/Kerosene/theme.ini", b"color=red", "config"),
        ];
        let l = fixture("upd-config", &v1);
        mods::install_in(&l, "menu").unwrap();
        // The user edits settings.ini; theme.ini stays as installed.
        put(&l.root.join("mods/Kerosene/settings.ini"), b"volume=9");
        assert_eq!(mods::list(&l).packages[0].state, ModState::Installed, "a changed config is not 'modified'");
        let d = tmp("upd-config-zips");
        let v2: [(&str, &[u8], &str); 3] = [
            ("mods/Kerosene.asi", b"kerosene-v2", "menu"),
            ("mods/Kerosene/settings.ini", b"volume=5\nnew=1", "config"),
            ("mods/Kerosene/theme.ini", b"color=blue", "config"),
        ];
        let zp = pack(&d, "menu", "menu", "0.11.0", &v2);
        let r = apply_zip(&l, "menu", &zp, "0.11.0").unwrap();
        assert_eq!(r.preserved, ["mods/Kerosene/settings.ini"]);
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene/settings.ini")).unwrap(), b"volume=9", "the user's copy stays");
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene/theme.ini")).unwrap(), b"color=blue", "an untouched default follows the new version");
        assert_eq!(mods::list(&l).packages[0].state, ModState::Installed);
        // A manifest that marks the config `replace` overwrites it (the user's copy goes to the mod's backups).
        let mut m: Value = serde_json::from_str(&std::fs::read_to_string(mods::mods_dir(&l).join("menu/manifest.json")).unwrap()).unwrap();
        m["files"][1]["replace"] = Value::Bool(true);
        put(&mods::mods_dir(&l).join("menu/manifest.json"), m.to_string().as_bytes());
        let r = mods::install_in(&l, "menu").unwrap();
        assert!(r.preserved.is_empty());
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene/settings.ini")).unwrap(), b"volume=5\nnew=1");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_update_leaves_the_tree_identical() {
        let l = fixture("upd-fail", &V1);
        put(&l.root.join("bin/xinput1_4.dll"), b"the owner's loader");
        mods::install_in(&l, "menu").unwrap();
        // A plain file where the new version needs a folder: the last copy fails after the others were written.
        put(&l.root.join("mods/Extra"), b"in the way");
        let before = tree(&l.root);
        let d = tmp("upd-fail-zips");
        let v2: [(&str, &[u8], &str); 4] = [
            ("bin/xinput1_4.dll", b"loader-v2", "loader"),
            ("mods/ViceHook.dll", b"vicehook-v2", "hook"),
            ("mods/Kerosene.asi", b"kerosene-v2", "menu"),
            ("mods/Extra/x.dat", b"x", "data"),
        ];
        let zp = pack(&d, "menu", "menu", "0.11.0", &v2);
        let e = apply_zip(&l, "menu", &zp, "0.11.0").unwrap_err();
        assert!(e.contains("desfeita") && e.contains("voltou para o kit"), "{e}");
        assert_eq!(tree(&l.root), before, "LARP folder and kit byte for byte as before");
        assert_eq!(std::fs::read(l.root.join("mods/Kerosene.asi")).unwrap(), b"kerosene");
        assert_eq!(read_record(&l, "menu").unwrap().version, "0.10.1-ss1");

        // Same from a mod that was not installed yet (installed from the catalog).
        let n = fixture("upd-fail-new", &V1);
        put(&n.root.join("mods/Extra"), b"in the way");
        let before = tree(&n.root);
        let zp = pack(&d, "menu", "menu", "0.11.0", &v2);
        assert!(apply_zip(&n, "menu", &zp, "0.11.0").is_err());
        assert_eq!(tree(&n.root), before);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_mod_only_in_the_catalog_is_listed_and_installed() {
        let l = fixture("upd-remote-only", &V1);
        let cat: Catalog = serde_json::from_value(serde_json::json!({"schema": 1, "mods": [
            {"id": "camera", "version": "1.0.0", "title": "Câmera livre", "larp_compat": "any", "notes_pt": "Primeira versão.", "package": {"url": "https://github.com/o/r/c.zip", "sha256": "a".repeat(64), "bytes": 3}},
            {"id": "menu", "version": "0.11.0", "title": "Menu", "notes_pt": "Novo tema.", "package": {"url": "https://github.com/o/r/m.zip", "sha256": "a".repeat(64), "bytes": 3}},
        ]}))
        .unwrap();
        mods::install_in(&l, "menu").unwrap();
        let mut ls = mods::list(&l);
        decorate(&mut ls, &l, Some(&cat), CatalogStatus { configured: true, ..Default::default() });
        let menu = ls.packages.iter().find(|p| p.id == "menu").unwrap();
        assert!(menu.remote.as_ref().is_some_and(|r| r.update && r.version == "0.11.0" && r.notes_pt.as_deref() == Some("Novo tema.")));
        let cam = ls.packages.iter().find(|p| p.id == "camera").unwrap();
        assert!(cam.remote_only && cam.state == ModState::NotInstalled && cam.remote.as_ref().is_some_and(|r| r.newer_than_kit && !r.update));
        assert_eq!(pending(&l, &cat), ["menu"]);
        let d = tmp("upd-remote-only-zips");
        let zp = pack(&d, "camera", "camera", "1.0.0", &[("mods/camera.asi", b"cam", "menu")]);
        let r = apply_zip(&l, "camera", &zp, "1.0.0").unwrap();
        assert_eq!(r.copied, ["mods/camera.asi"]);
        assert!(prev_of(&l, "camera").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
