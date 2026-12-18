//! Package versions on the Componentes page: the kit's validated catalog
//! (`<kit>\Installer\components-catalog.json`) names, for each runtime package (XeSS SDK, DLSS,
//! Streamline, FidelityFX, Agility, Visual C++, OptiScaler, fakenvapi, SDL, MFG Unlocker), its
//! upstream repository, the package version the kit validated and each file's version and SHA-256
//! inside that package. A package version is not a file version: XeSS SDK 3.0.2 ships
//! libxess.dll 2.0.2, libxess_fg.dll 1.3.1 and libxell.dll 1.3.2.
//!
//! Per package the screen gets the installed package version (every file present has the
//! catalog's hash), its files' own versions and one status: current, update (the kit validated a
//! newer one than installed: the kit's own install path puts it in, with a backup first), published
//! (GitHub has a newer release than the validated one: a notice only) or unknown.
//!
//! The GitHub check reads `api.github.com/repos/<repo>/releases/latest` without a token, at most
//! once in 24 hours, through the launcher's shared rate gate, with short timeouts; its answers are
//! kept in `%LOCALAPPDATA%\ShieldSix\components-upstream.json`. Failures are silent. The request
//! carries nothing but the repository name and the generic User-Agent "ShieldSix".

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::components::{self, Action, CompFile, CompPackage, ComponentsStatus, Gate, RestoreItem, RestoreReport, RestoreVia, Source, UndoRecord};
use crate::larp;

// ------------------------------------------------------------------ the catalog

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CatFile {
    pub name: String,
    /// Short name on screen ("SR", "FG", "XeLL"); none: the file is not listed on its own.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CatPackage {
    pub id: String,
    pub title: String,
    /// "owner/name" on GitHub; none: not on GitHub releases (no upstream check).
    #[serde(default)]
    pub repo: Option<String>,
    /// The package version the kit validated; none: not recorded.
    #[serde(default)]
    pub validated: Option<String>,
    /// The Componentes packages ("xess", "xemfg") whose files come from this package.
    #[serde(default)]
    pub screen: Vec<String>,
    #[serde(default)]
    pub files: Vec<CatFile>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    #[serde(default)]
    pub packages: Vec<CatPackage>,
}

pub fn catalog_path(kit: &Path) -> PathBuf {
    kit.join("Installer").join("components-catalog.json")
}

pub fn parse_catalog(text: &str) -> Option<Catalog> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn load_catalog(kit: &Path) -> Option<Catalog> {
    parse_catalog(&std::fs::read_to_string(catalog_path(kit)).ok()?)
}

// ------------------------------------------------------------------ versions

/// A tag or version as numbers, a rank for its suffix and the suffix's number:
/// "v3.0.2", "release-3.4.22", "0.4.3-bugfix2", "310.9.16", "0.9.5-final.20261116".
/// A pre-release suffix (rc, beta) sorts before the bare version, a fix suffix (bugfix, hotfix) after.
pub fn tag_key(s: &str) -> Option<(Vec<u64>, i8, u64)> {
    let s = s.trim();
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let rest = &s[start..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
    let nums: Vec<u64> = rest[..end].split('.').filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    if nums.is_empty() {
        return None;
    }
    let suffix = rest[end..].trim_start_matches(['-', '_', '+', '.', ' ']).to_ascii_lowercase();
    let word: String = suffix.chars().take_while(char::is_ascii_alphabetic).collect();
    let n: u64 = suffix[word.len()..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
    let rank: i8 = match word.as_str() {
        "alpha" | "a" | "beta" | "b" | "rc" | "pre" | "preview" | "dev" | "nightly" => -1,
        "bugfix" | "hotfix" | "fix" | "patch" | "p" => 1,
        _ => 0,
    };
    Some((nums, rank, if rank == 0 { 0 } else { n }))
}

/// a against b; missing parts count as 0 ("1.620.2" == "1.620.2.0"). None when either is no version.
pub fn tag_cmp(a: &str, b: &str) -> Option<Ordering> {
    let (mut x, rx, nx) = tag_key(a)?;
    let (mut y, ry, ny) = tag_key(b)?;
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    Some(x.cmp(&y).then(rx.cmp(&ry)).then(nx.cmp(&ny)))
}

/// "2.0.2.68" -> "2.0.2" (the first three numbers, as a package names it).
pub fn short_version(v: &str) -> String {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() > 3 && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
        parts[..3].join(".")
    } else {
        v.to_string()
    }
}

// ------------------------------------------------------------------ status

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpStatus {
    /// Installed is the validated package.
    Current,
    /// The kit validated a newer package than the one installed.
    Update,
    /// GitHub has a newer release than the validated one (not validated yet: notice only).
    Published,
    /// Nothing to compare (no validated version, or files of no known package version).
    #[default]
    Unknown,
}

/// What the files on disk are, against the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// Every file present has the catalog's SHA-256.
    Validated,
    /// A file present is an older version than the catalog's.
    Older,
    /// Another build (not older): left as it is.
    Other,
}

pub fn status_of(installed: Installed, validated: Option<&str>, latest: Option<&str>) -> UpStatus {
    let Some(v) = validated else { return UpStatus::Unknown };
    if installed == Installed::Older {
        return UpStatus::Update;
    }
    if latest.and_then(|l| tag_cmp(l, v)) == Some(Ordering::Greater) {
        return UpStatus::Published;
    }
    if installed == Installed::Validated {
        UpStatus::Current
    } else {
        UpStatus::Unknown
    }
}

fn cat_file<'a>(cat: &'a CatPackage, name: &str) -> Option<&'a CatFile> {
    cat.files.iter().find(|f| f.name.eq_ignore_ascii_case(name))
}

/// The files of a screen package that belong to `cat` and are on disk.
fn present_of<'a>(pkg: &'a CompPackage, cat: &CatPackage) -> Vec<&'a CompFile> {
    pkg.files.iter().filter(|f| f.sha256.is_some() && cat_file(cat, &f.name).is_some()).collect()
}

/// None: no file of `cat` is on disk in this package.
pub fn installed_of(files: &[&CompFile], cat: &CatPackage) -> Option<Installed> {
    if files.is_empty() {
        return None;
    }
    let same = files.iter().all(|f| {
        let c = cat_file(cat, &f.name);
        c.and_then(|c| c.sha256.as_deref()).is_some_and(|s| f.sha256.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(s)))
    });
    if same {
        return Some(Installed::Validated);
    }
    let older = files.iter().any(|f| {
        let want = cat_file(cat, &f.name).and_then(|c| c.version.as_deref());
        matches!((f.version.as_deref(), want), (Some(have), Some(w)) if tag_cmp(have, w) == Some(Ordering::Less))
    });
    Some(if older { Installed::Older } else { Installed::Other })
}

/// The kit's install path for a package's files: "native" (bin\xess of the native build),
/// "profile" (the kit's files of the recorded profile), "sdl3" (the kit's SDL3, recorded).
/// None: the kit does not install it (the official release, third party).
pub fn flow_of(pkg_id: &str, files: &[&CompFile]) -> Option<&'static str> {
    if pkg_id == "sdl3" {
        return files.iter().any(|f| f.source == Some(Source::Kit)).then_some("sdl3");
    }
    if files.iter().any(|f| f.restore == RestoreVia::NativeBuild) {
        return Some("native");
    }
    files.iter().any(|f| f.restore == RestoreVia::KitProfile).then_some("profile")
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Part {
    pub label: String,
    pub version: String,
}

/// One upstream package of a screen package.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Release {
    /// Catalog id ("xess").
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub validated: Option<String>,
    /// The installed package version, when every file present is the validated package's.
    #[serde(default)]
    pub installed: Option<String>,
    /// The files' own versions on disk ("SR" 2.0.2), in catalog order.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// GitHub's latest release tag, from the cache.
    #[serde(default)]
    pub latest: Option<String>,
    pub status: UpStatus,
    /// With status "update": the kit's path that puts it in ("native", "profile", "sdl3"); none: by hand in the Kit tab.
    #[serde(default)]
    pub flow: Option<String>,
}

/// The releases of `pkg` from `cat`, with GitHub's latest tags by catalog id. `profile`: the kit's
/// recorded profile (the profile and native paths need one).
pub fn releases_for(pkg: &CompPackage, cat: &Catalog, latest: &BTreeMap<String, String>, profile: Option<&str>) -> Vec<Release> {
    let mut out = Vec::new();
    for c in cat.packages.iter().filter(|c| c.screen.iter().any(|s| s == &pkg.id)) {
        let files = present_of(pkg, c);
        let Some(inst) = installed_of(&files, c) else { continue };
        let lt = latest.get(&c.id).cloned();
        let status = status_of(inst, c.validated.as_deref(), lt.as_deref());
        let flow = (status == UpStatus::Update)
            .then(|| flow_of(&pkg.id, &files))
            .flatten()
            .filter(|f| *f == "sdl3" || profile.is_some())
            .map(str::to_string);
        let parts = c
            .files
            .iter()
            .filter_map(|cf| {
                let label = cf.label.clone()?;
                let f = files.iter().find(|f| f.name.eq_ignore_ascii_case(&cf.name))?;
                Some(Part { label, version: short_version(f.version.as_deref()?) })
            })
            .collect();
        out.push(Release {
            id: c.id.clone(),
            title: c.title.clone(),
            repo: c.repo.clone(),
            validated: c.validated.clone(),
            installed: (inst == Installed::Validated).then(|| c.validated.clone()).flatten(),
            parts,
            latest: lt,
            status,
            flow,
        });
    }
    out
}

/// Fills `releases` of every package of `st` from the kit's catalog and the cached GitHub answers.
pub fn attach(st: &mut ComponentsStatus, kit: &Path) {
    let Some(cat) = load_catalog(kit) else { return };
    let latest = load_cache(&cache_path()).latest;
    let profile = st.profile.clone();
    for p in &mut st.packages {
        p.releases = releases_for(p, &cat, &latest, profile.as_deref());
    }
}

// ------------------------------------------------------------------ the GitHub check

/// GitHub is asked at most once in this many seconds.
pub const TTL_SECS: i64 = 24 * 3600;
/// Requests wanted left in GitHub's window before this check spends any (the update list comes first).
const UPSTREAM_MIN: u32 = 21;
const TIMEOUT: Duration = Duration::from_secs(6);
const USER_AGENT: &str = "ShieldSix";

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Cache {
    /// Unix seconds of the last check (tried, answered or not).
    #[serde(default)]
    pub checked: i64,
    /// Catalog id -> latest release tag.
    #[serde(default)]
    pub latest: BTreeMap<String, String>,
}

/// The last check is younger than 24 hours (a clock moved back counts as stale).
pub fn is_fresh(checked: i64, now: i64) -> bool {
    checked > 0 && now >= checked && now - checked < TTL_SECS
}

fn cache_path() -> PathBuf {
    crate::prefs::data_dir().join("components-upstream.json")
}

pub fn load_cache(p: &Path) -> Cache {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_cache(p: &Path, c: &Cache) {
    if let Ok(b) = serde_json::to_vec_pretty(c) {
        let _ = crate::prefs::write_atomic(p, &b);
    }
}

/// "owner/name" with GitHub's characters only.
pub fn valid_repo(r: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.len() <= 100 && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    matches!(r.split_once('/'), Some((o, n)) if ok(o) && ok(n))
}

/// The tag of a releases/latest answer.
pub fn tag_of(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let t = v.get("tag_name")?.as_str()?.trim();
    (!t.is_empty() && t.len() <= 64 && tag_key(t).is_some()).then(|| t.to_string())
}

fn fetch_latest(client: &reqwest::blocking::Client, repo: &str) -> Option<String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let r = client.get(&url).header("User-Agent", USER_AGENT).header("Accept", "application/vnd.github+json").send().ok()?;
    crate::update::note_api_response(r.status().as_u16(), r.headers());
    if !r.status().is_success() {
        return None;
    }
    tag_of(&r.text().ok()?)
}

static CHECKING: Mutex<()> = Mutex::new(());

/// Asks GitHub when the last check is 24 hours old. True when a latest tag changed.
fn check_now() -> bool {
    let prefs = crate::prefs::load();
    if !prefs.check_updates {
        return false;
    }
    let Some(l) = larp::resolve(prefs.larp_dir.as_deref()) else { return false };
    let Some(cat) = load_catalog(&l.kit()) else { return false };
    let Ok(_g) = CHECKING.try_lock() else { return false };
    let p = cache_path();
    let mut c = load_cache(&p);
    let now = chrono::Utc::now().timestamp();
    if is_fresh(c.checked, now) || !crate::update::api_allowed(UPSTREAM_MIN) {
        return false;
    }
    // the attempt counts: a failure waits 24 hours like an answer
    c.checked = now;
    save_cache(&p, &c);
    let Ok(client) = crate::update::client_for(Some(TIMEOUT), |h| h == "api.github.com") else { return false };
    let mut changed = false;
    let mut asked: BTreeMap<String, Option<String>> = BTreeMap::new();
    for pkg in &cat.packages {
        let Some(repo) = pkg.repo.as_deref().filter(|r| valid_repo(r)) else { continue };
        if !asked.contains_key(repo) {
            if !crate::update::api_allowed(crate::update::API_MIN) {
                break;
            }
            asked.insert(repo.to_string(), fetch_latest(&client, repo));
        }
        if let Some(Some(tag)) = asked.get(repo) {
            if c.latest.get(&pkg.id) != Some(tag) {
                c.latest.insert(pkg.id.clone(), tag.clone());
                changed = true;
            }
        }
    }
    save_cache(&p, &c);
    changed
}

/// The GitHub check (at most once a day, silent). True: the screen should read the status again.
#[tauri::command]
pub async fn components_upstream() -> Result<bool, String> {
    Ok(tauri::async_runtime::spawn_blocking(check_now).await.unwrap_or(false))
}

// ------------------------------------------------------------------ update

/// Puts in the kit's validated package: the game closed, the kit's lock free; each file of
/// `items` (path, the validated SHA-256) is copied first to `Backups\components\<id>` with an
/// `undo.json` (the page's Desfazer puts them back); the lock is let go and `run` runs the kit's own
/// install path (which records what it copies); then every file is checked by hash.
pub fn update_in(root: &Path, items: &[(String, String)], gate: &dyn Gate, id: &str, action: Action, run: &dyn Fn() -> Result<String, String>) -> RestoreReport {
    let mut rep = RestoreReport::default();
    if items.is_empty() {
        rep.refused = Some("nothing".into());
        return rep;
    }
    if gate.running() {
        rep.refused = Some("game_running".into());
        return rep;
    }
    let Some(held) = gate.hold() else {
        rep.refused = Some("busy".into());
        return rep;
    };
    if gate.running() {
        rep.refused = Some("game_running".into());
        return rep;
    }
    let fail = |rep: &mut RestoreReport, e: String| {
        rep.items.extend(items.iter().map(|(p, _)| RestoreItem { path: p.clone(), ok: false, action, code: "failed".into(), detail: Some(e.clone()) }));
    };
    let dir = components::comp_backups(root).join(id);
    let rels: Vec<String> = items.iter().map(|(p, _)| p.clone()).collect();
    let mut entries = match components::backup_first(root, &dir, &rels) {
        Ok(e) => e,
        Err(e) => {
            fail(&mut rep, e);
            return rep;
        }
    };
    let mut rec = UndoRecord { id: id.into(), at: components::now_iso(), entries: entries.clone(), undone: false };
    if let Err(e) = components::write_undo(&dir, &rec) {
        fail(&mut rep, e);
        return rep;
    }
    drop(held);
    let err = match run() {
        Ok(out) => {
            rep.output = out;
            None
        }
        Err(e) => Some(e),
    };
    for ((path, want), e) in items.iter().zip(entries.iter_mut()) {
        let now = larp::sha256_file(&root.join(path)).ok().map(|h| h.to_uppercase());
        e.after_sha256 = now.clone();
        let ok = now.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(want));
        let code = if ok { "updated" } else if err.is_some() { "failed" } else { "still_different" };
        rep.items.push(RestoreItem { path: path.clone(), ok, action, code: code.into(), detail: if ok { None } else { err.clone() } });
    }
    rec.entries = entries;
    let _ = components::write_undo(&dir, &rec);
    rep.undo_id = Some(id.into());
    rep.ok = rep.items.iter().all(|i| i.ok);
    rep
}

/// Updates one upstream package (`release`, a catalog id) of a screen package (`package`) through
/// the kit's own install path. Only when the screen offered it (status update, a known path).
#[tauri::command]
pub async fn components_update(app: tauri::AppHandle, package: String, release: String) -> Result<RestoreReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = components::current()?;
        if crate::kit::busy() || crate::vault::busy() {
            return Ok(RestoreReport { refused: Some("busy".into()), ..Default::default() });
        }
        let Some(cat) = load_catalog(&l.kit()) else {
            return Ok(RestoreReport { refused: Some("nothing".into()), ..Default::default() });
        };
        let st = components::status(&l);
        let pkg = st.packages.iter().find(|p| p.id == package);
        let rel = pkg.and_then(|p| p.releases.iter().find(|r| r.id == release));
        let c = cat.packages.iter().find(|c| c.id == release);
        let (Some(pkg), Some(rel), Some(c)) = (pkg, rel, c) else {
            return Ok(RestoreReport { refused: Some("nothing".into()), ..Default::default() });
        };
        let (UpStatus::Update, Some(flow)) = (rel.status, rel.flow.clone()) else {
            return Ok(RestoreReport { refused: Some("nothing".into()), ..Default::default() });
        };
        let items: Vec<(String, String)> = present_of(pkg, c)
            .iter()
            .filter(|f| components::inside(&f.path))
            .filter_map(|f| Some((f.path.clone(), cat_file(c, &f.name)?.sha256.clone()?.to_uppercase())))
            .collect();
        let profile = st.profile.clone().unwrap_or_default();
        let emit = move |line: String| {
            use tauri::Emitter;
            let _ = app.emit("kit-output", serde_json::json!({ "action": "components", "line": line }));
        };
        // a repair puts the profile's files back; the player's frame generation stays
        let keep_ctx = crate::options::Ctx::real(l.clone());
        let keep = crate::options::fg_keep(&keep_ctx);
        let run = || -> Result<String, String> {
            match flow.as_str() {
                "native" => components::done(crate::kit::native_install_apply(&l, &profile, &emit, &emit)),
                "profile" => components::done(crate::kit::apply_profile_with(&l, &profile, false, &emit)),
                "sdl3" => {
                    let held = crate::kit::hold_patient().ok_or_else(|| "Outra ação do kit está rodando.".to_string())?;
                    let off = components::done(crate::kit::run_duke_held(&l, &["sdl3", "-Off"], &emit, &held))?;
                    let on = components::done(crate::kit::run_duke_held(&l, &["sdl3", "-On"], &emit, &held))?;
                    Ok(off + &on)
                }
                _ => Err("sem caminho de instalação no kit".into()),
            }
        };
        let action = if flow == "native" { Action::Native } else { Action::Profile };
        let id = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let rep = update_in(&l.root, &items, &components::RealGate, &id, action, &run);
        if flow != "sdl3" {
            let _ = crate::options::fg_put_back(&keep_ctx, &keep);
        }
        crate::kit::invalidate_status();
        if rep.undo_id.is_some() {
            crate::vault::sync_soon();
        }
        Ok(rep)
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Origin;

    #[test]
    fn tags_compare_across_styles() {
        assert_eq!(tag_cmp("v3.0.2", "3.0.2"), Some(Ordering::Equal));
        assert_eq!(tag_cmp("release-3.4.22", "3.4.22"), Some(Ordering::Equal));
        assert_eq!(tag_cmp("release-3.4.22", "3.4.8"), Some(Ordering::Greater));
        assert_eq!(tag_cmp("310.9.16", "v310.9.16"), Some(Ordering::Equal));
        assert_eq!(tag_cmp("v310.10.0", "310.9.16"), Some(Ordering::Greater));
        assert_eq!(tag_cmp("1.620.2", "1.620.2.0"), Some(Ordering::Equal));
        assert_eq!(tag_cmp("2.0.2.68", "2.0.10"), Some(Ordering::Less));
        // fix suffixes come after the bare version, pre-releases before
        assert_eq!(tag_cmp("0.4.3-bugfix2", "0.4.3"), Some(Ordering::Greater));
        assert_eq!(tag_cmp("0.4.3-bugfix2", "0.4.3-bugfix10"), Some(Ordering::Less));
        assert_eq!(tag_cmp("0.4.3-bugfix2", "0.4.4"), Some(Ordering::Less));
        assert_eq!(tag_cmp("v1.0.0-rc1", "1.0.0"), Some(Ordering::Less));
        assert_eq!(tag_cmp("0.9.5-final.20261116", "v0.9.5"), Some(Ordering::Equal));
        assert_eq!(tag_cmp("latest", "1.0"), None);
        assert_eq!(tag_cmp("1.0", ""), None);
    }

    #[test]
    fn short_versions() {
        assert_eq!(short_version("2.0.2.68"), "2.0.2");
        assert_eq!(short_version("310.9.16.0"), "310.9.16");
        assert_eq!(short_version("3.0.2"), "3.0.2");
        assert_eq!(short_version("v1.7.3"), "1.7.3");
    }

    #[test]
    fn status_selection() {
        use Installed::*;
        assert_eq!(status_of(Validated, Some("3.0.2"), Some("v3.0.2")), UpStatus::Current);
        assert_eq!(status_of(Validated, Some("3.0.2"), None), UpStatus::Current);
        assert_eq!(status_of(Validated, Some("3.0.2"), Some("v3.1.0")), UpStatus::Published);
        // the kit's newer package wins over a notice: it can be put in
        assert_eq!(status_of(Older, Some("3.0.2"), Some("v3.1.0")), UpStatus::Update);
        assert_eq!(status_of(Older, Some("3.0.2"), None), UpStatus::Update);
        // GitHub older than validated (or unreadable): no notice
        assert_eq!(status_of(Validated, Some("3.0.2"), Some("v2.1.0")), UpStatus::Current);
        assert_eq!(status_of(Validated, Some("3.0.2"), Some("nightly")), UpStatus::Current);
        assert_eq!(status_of(Other, Some("3.0.2"), None), UpStatus::Unknown);
        assert_eq!(status_of(Other, Some("3.0.2"), Some("v4.0.0")), UpStatus::Published);
        // nothing validated: nothing compared
        assert_eq!(status_of(Validated, None, Some("v9.0.0")), UpStatus::Unknown);
        assert_eq!(status_of(Older, None, None), UpStatus::Unknown);
    }

    #[test]
    fn cache_expiry() {
        let now = 1_800_000_000;
        assert!(!is_fresh(0, now), "never checked");
        assert!(is_fresh(now, now));
        assert!(is_fresh(now - TTL_SECS + 1, now));
        assert!(!is_fresh(now - TTL_SECS, now), "24 h old");
        assert!(!is_fresh(now + 60, now), "a clock moved back");
        let p = std::env::temp_dir().join(format!("shieldsix-compcat-cache-{}.json", std::process::id()));
        let c = Cache { checked: now, latest: BTreeMap::from([("xess".to_string(), "v3.0.2".to_string())]) };
        save_cache(&p, &c);
        assert_eq!(load_cache(&p), c);
        std::fs::write(&p, "nao e json").unwrap();
        assert_eq!(load_cache(&p), Cache::default());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn repos_and_tags() {
        assert!(valid_repo("intel/xess"));
        assert!(valid_repo("GPUOpen-LibrariesAndSDKs/FidelityFX-SDK"));
        assert!(!valid_repo("intel"));
        assert!(!valid_repo("../x"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("a/b?x=1"));
        assert_eq!(tag_of(r#"{"tag_name":"v3.0.2","name":"XeSS 3.0.2"}"#).as_deref(), Some("v3.0.2"));
        assert_eq!(tag_of(r#"{"tag_name":"release-3.4.22"}"#).as_deref(), Some("release-3.4.22"));
        assert_eq!(tag_of(r#"{"message":"Not Found"}"#), None);
        assert_eq!(tag_of("<html>"), None);
    }

    fn cf(path: &str, sha: &str, version: &str, source: Source, restore: RestoreVia) -> CompFile {
        CompFile {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            state: components::CompState::Verified,
            bytes: Some(1),
            sha256: Some(sha.into()),
            expected_sha256: Some(sha.into()),
            expected_bytes: None,
            version: Some(version.into()),
            expected_version: None,
            source: Some(source),
            origin: Origin::default(),
            owner: None,
            owner_id: None,
            restore,
        }
    }

    fn xess_cat() -> Catalog {
        parse_catalog(
            r#"{"packages":[{"id":"xess","title":"XeSS SDK","repo":"intel/xess","validated":"3.0.2","screen":["xess","xemfg"],"files":[
            {"name":"libxess.dll","label":"SR","version":"2.0.2.68","sha256":"AA"},
            {"name":"libxess_fg.dll","label":"FG","version":"1.3.1.78","sha256":"BB"},
            {"name":"libxell.dll","label":"XeLL","version":"1.3.2.10","sha256":"CC"}]},
            {"id":"dlss","title":"DLSS","repo":"NVIDIA/DLSS","validated":"310.9.16","screen":["dlss"],"files":[{"name":"nvngx_dlss.dll","label":"SR","version":"310.9.16.0","sha256":"DD"}]}]}"#,
        )
        .unwrap()
    }

    fn pkg(id: &str, files: Vec<CompFile>) -> CompPackage {
        CompPackage { id: id.into(), name: id.into(), folder: "bin".into(), state: components::CompState::Verified, version: None, files, releases: vec![] }
    }

    #[test]
    fn xess_shows_package_and_file_versions() {
        let p = pkg(
            "xess",
            vec![
                cf("bin/xess/libxell.dll", "cc", "1.3.2.10", Source::Kit, RestoreVia::NativeBuild),
                cf("bin/xess/libxess.dll", "AA", "2.0.2.68", Source::Kit, RestoreVia::NativeBuild),
                cf("bin/xess/libxess_fg.dll", "BB", "1.3.1.78", Source::Kit, RestoreVia::NativeBuild),
            ],
        );
        let r = releases_for(&p, &xess_cat(), &BTreeMap::new(), Some("7-intel-nativo"));
        assert_eq!(r.len(), 1, "only the packages whose screen list names xess");
        assert_eq!((r[0].title.as_str(), r[0].installed.as_deref(), r[0].status), ("XeSS SDK", Some("3.0.2"), UpStatus::Current));
        let parts: Vec<String> = r[0].parts.iter().map(|x| format!("{} {}", x.label, x.version)).collect();
        assert_eq!(parts, ["SR 2.0.2", "FG 1.3.1", "XeLL 1.3.2"]);
        assert_eq!(r[0].flow, None, "nothing to update");
        // GitHub newer than validated: a notice, no path
        let latest = BTreeMap::from([("xess".to_string(), "v3.1.0".to_string())]);
        let r = releases_for(&p, &xess_cat(), &latest, Some("7-intel-nativo"));
        assert_eq!((r[0].status, r[0].latest.as_deref(), r[0].flow.as_deref()), (UpStatus::Published, Some("v3.1.0"), None));
    }

    #[test]
    fn older_files_offer_the_kits_path() {
        let old = |restore| pkg("xess", vec![cf("bin/xess/libxess.dll", "00", "1.3.0.5", Source::Kit, restore)]);
        let r = releases_for(&old(RestoreVia::NativeBuild), &xess_cat(), &BTreeMap::new(), Some("7-intel-nativo"));
        assert_eq!((r[0].status, r[0].installed.as_deref(), r[0].flow.as_deref()), (UpStatus::Update, None, Some("native")));
        let r = releases_for(&old(RestoreVia::KitProfile), &xess_cat(), &BTreeMap::new(), Some("5-x"));
        assert_eq!(r[0].flow.as_deref(), Some("profile"));
        // no profile on record: the notice says to use the Kit tab
        let r = releases_for(&old(RestoreVia::KitProfile), &xess_cat(), &BTreeMap::new(), None);
        assert_eq!((r[0].status, r[0].flow.as_deref()), (UpStatus::Update, None));
        // official release files: the kit has no path
        let d = pkg("dlss", vec![cf("bin/dlss/nvngx_dlss.dll", "00", "310.1.0.0", Source::Official, RestoreVia::OfficialRelease)]);
        let r = releases_for(&d, &xess_cat(), &BTreeMap::new(), Some("5-x"));
        assert_eq!((r[0].status, r[0].flow.as_deref()), (UpStatus::Update, None));
        // a newer build than the catalog's is left alone
        let n = pkg("xess", vec![cf("bin/xess/libxess.dll", "00", "2.1.0.1", Source::Kit, RestoreVia::NativeBuild)]);
        assert_eq!(releases_for(&n, &xess_cat(), &BTreeMap::new(), Some("x"))[0].status, UpStatus::Unknown);
        // sdl3: only the kit's recorded copy
        let s = |src| vec![cf("bin/SDL3.dll", "00", "3.2.0.0", src, RestoreVia::KitProfile)];
        let sf = s(Source::Kit);
        assert_eq!(flow_of("sdl3", &sf.iter().collect::<Vec<_>>()), Some("sdl3"));
        let sf = s(Source::ThirdParty);
        assert_eq!(flow_of("sdl3", &sf.iter().collect::<Vec<_>>()), None);
    }

    struct G {
        running: bool,
        free: bool,
    }
    impl Gate for G {
        fn running(&self) -> bool {
            self.running
        }
        fn hold(&self) -> Option<Box<dyn std::any::Any>> {
            self.free.then(|| Box::new(()) as Box<dyn std::any::Any>)
        }
    }

    fn sha(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        larp::hex(&Sha256::digest(b)).to_uppercase()
    }

    #[test]
    fn update_backs_up_runs_the_kit_path_and_checks_hashes() {
        let root = std::env::temp_dir().join(format!("shieldsix-compcat-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin/xess")).unwrap();
        let f = root.join("bin/xess/libxess.dll");
        std::fs::write(&f, b"velha").unwrap();
        let items = vec![("bin/xess/libxess.dll".to_string(), sha(b"nova"))];
        // game open or kit busy: nothing touched, the flow never runs
        let ran = std::cell::Cell::new(false);
        let run = || {
            ran.set(true);
            std::fs::write(&f, b"nova").map(|_| "ok".to_string()).map_err(|e| e.to_string())
        };
        let r = update_in(&root, &items, &G { running: true, free: true }, "a1", Action::Native, &run);
        assert_eq!((r.refused.as_deref(), ran.get()), (Some("game_running"), false));
        let r = update_in(&root, &items, &G { running: false, free: false }, "a2", Action::Native, &run);
        assert_eq!((r.refused.as_deref(), ran.get()), (Some("busy"), false));
        // the path runs: the old file kept first, the new one checked by hash, undo recorded
        let r = update_in(&root, &items, &G { running: false, free: true }, "a3", Action::Native, &run);
        assert!(r.ok && ran.get());
        assert_eq!(r.items[0].code, "updated");
        assert_eq!(std::fs::read(root.join("Backups/components/a3/files/bin/xess/libxess.dll")).unwrap(), b"velha");
        assert_eq!(components::last_undo(&root).map(|u| u.files), Some(vec!["bin/xess/libxess.dll".to_string()]));
        // a path that leaves another file: reported, not ok
        let other = || std::fs::write(&f, b"outra").map(|_| String::new()).map_err(|e| e.to_string());
        let r = update_in(&root, &items, &G { running: false, free: true }, "a4", Action::Native, &other);
        assert_eq!((r.ok, r.items[0].code.as_str()), (false, "still_different"));
        let fails = || Err::<String, String>("falhou".into());
        let r = update_in(&root, &items, &G { running: false, free: true }, "a5", Action::Native, &fails);
        assert_eq!((r.ok, r.items[0].code.as_str(), r.items[0].detail.as_deref()), (false, "failed", Some("falhou")));
        assert_eq!(update_in(&root, &[], &G { running: false, free: true }, "a6", Action::Native, &run).refused.as_deref(), Some("nothing"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn packages_without_files_are_left_out() {
        let p = pkg("xemfg", vec![]);
        assert!(releases_for(&p, &xess_cat(), &BTreeMap::new(), None).is_empty());
    }

    #[test]
    fn shipped_catalog_parses() {
        // the kit's catalog beside this repository, when present (the build machine)
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Larp/DUKE-LARP-XESS/Installer/components-catalog.json");
        let Ok(t) = std::fs::read_to_string(&p) else { return };
        let c = parse_catalog(&t).expect("catalog JSON");
        for id in ["xess", "dlss", "streamline", "optiscaler", "sdl3", "mfg"] {
            let pk = c.packages.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("{id}"));
            assert!(pk.repo.as_deref().is_some_and(valid_repo), "{id}");
            assert!(pk.validated.is_some(), "{id}");
            assert!(pk.files.iter().all(|f| f.sha256.as_deref().is_some_and(|s| s.len() == 64)), "{id}");
        }
    }
}
