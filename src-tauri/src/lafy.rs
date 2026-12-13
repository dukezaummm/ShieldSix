//! Lafy Music from its author's own repository (GitHub releases, public, no token).
//!
//! The author publishes `Lafy-Music.exe` (an installer that updates itself) and, maybe, a zip of
//! the mod's files. With a zip (and its SHA-256), the zip becomes the catalog's `lafy` entry and
//! installs through the usual catalog path (downloaded, checked, staged). Without one, the screen
//! offers the author's installer: downloaded from the release, checked against the SHA-256 the
//! release names (in its notes, else the asset digest GitHub keeps) and opened after the player
//! confirms. The repository's owner name is never sent to the screen: only versions and sizes.
//!
//! The release is read at most once in 10 minutes (unless forced), through the launcher's shared
//! GitHub rate gate, and kept in `%LOCALAPPDATA%\ShieldSix\mods\lafy-upstream.json`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::mods_remote::{self, Catalog, Entry, Package};
use crate::update;

/// The author's latest release (the API answer, JSON). The repository is addressed by its numeric
/// GitHub id (Lafy-Music, 1495228753; the old 1493476015 is gone since 0.4.3), so no account name is kept in the program; the id also
/// survives a rename of the account or the repository.
const RELEASES_LATEST: &str = "https://api.github.com/repositories/1495228753/releases/latest";
/// The catalog id of the mod.
pub const ID: &str = "lafy";
const THROTTLE_SECS: i64 = 10 * 60;
const MAX_JSON: u64 = 1 << 20;
/// An installer larger than this is refused.
const MAX_INSTALLER: u64 = 256 << 20;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub bytes: u64,
    /// From the release notes (the author's line), else GitHub's asset digest; None: neither.
    pub sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Upstream {
    /// The release tag without the leading "v" ("1.3.0").
    pub version: String,
    pub installer: Option<Asset>,
    /// A zip with the mod's files (never the source zip).
    pub zip: Option<Asset>,
    #[serde(default)]
    pub checked_at: String,
}

/// What the screen gets: no address, no owner name.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LafyView {
    pub version: String,
    /// The release has the mod's zip: the card installs it through the catalog.
    pub has_zip: bool,
    /// The release has the installer: the card can offer it.
    pub has_installer: bool,
    pub installer_bytes: u64,
    /// The installer's SHA-256 is known (it is checked after the download).
    pub installer_checked: bool,
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The SHA-256 the release notes give for `name`: a 64-hex token on a line that names the file.
pub fn body_sha(body: &str, name: &str) -> Option<String> {
    let want = name.to_ascii_lowercase();
    body.lines()
        .filter(|l| l.to_ascii_lowercase().contains(&want))
        .flat_map(|l| l.split(|c: char| !c.is_ascii_hexdigit()).map(str::to_string).collect::<Vec<_>>())
        .find(|t| is_hex64(t))
        .map(|t| t.to_ascii_lowercase())
}

fn asset_of(v: &Value, body: &str) -> Option<Asset> {
    let name = v.get("name")?.as_str()?.trim().to_string();
    let url = v.get("browser_download_url")?.as_str()?.trim().to_string();
    let bytes = v.get("size")?.as_u64()?;
    if name.is_empty() || !mods_remote::url_ok(&url) || bytes == 0 {
        return None;
    }
    let digest = v.get("digest").and_then(Value::as_str).and_then(|d| d.strip_prefix("sha256:")).filter(|h| is_hex64(h)).map(str::to_ascii_lowercase);
    Some(Asset { sha256: body_sha(body, &name).or(digest), name, url, bytes })
}

/// Reads a releases/latest answer: the version, the installer (`.exe`) and the mod's zip (a `.zip`
/// that is not the source code).
pub fn parse_release(text: &str) -> Result<Upstream, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("resposta do GitHub ilegível: {e}"))?;
    let tag = v.get("tag_name").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).ok_or("release sem versão")?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if mods_remote::version(&version).is_none() || update::safe_tag(&version).is_err() {
        return Err("versão do release inválida".into());
    }
    let body = v.get("body").and_then(Value::as_str).unwrap_or("");
    let assets: Vec<Asset> = v.get("assets").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| asset_of(x, body)).collect()).unwrap_or_default();
    let low = |a: &Asset| a.name.to_ascii_lowercase();
    let installer = assets.iter().find(|a| low(a).ends_with(".exe")).cloned();
    let zip = assets.iter().find(|a| {
        let n = low(a);
        n.ends_with(".zip") && !n.contains("source") && !n.contains("-src") && !n.contains("_src")
    }).cloned();
    Ok(Upstream { version, installer, zip, checked_at: String::new() })
}

/// The catalog entry for the author's zip; None without a zip or without its SHA-256.
pub fn catalog_entry(u: &Upstream) -> Option<Entry> {
    let z = u.zip.as_ref()?;
    let sha = z.sha256.clone()?;
    Some(Entry {
        id: ID.to_string(),
        version: u.version.clone(),
        title: "Lafy Music".to_string(),
        min_launcher: None,
        larp_compat: Value::String("any".into()),
        notes_pt: None,
        notes_en: None,
        package: Package { url: z.url.clone(), sha256: sha, bytes: z.bytes },
    })
}

/// The catalog with the author's zip in place of the `lafy` entry (when the release has one).
pub fn merge(cat: Option<Catalog>, up: Option<&Upstream>) -> Option<Catalog> {
    let Some(e) = up.and_then(catalog_entry) else { return cat };
    let mut c = cat.unwrap_or(Catalog { schema: 1, mods: Vec::new() });
    c.mods.retain(|m| m.id != ID);
    c.mods.push(e);
    Some(c)
}

pub fn view(u: &Upstream) -> LafyView {
    LafyView {
        version: u.version.clone(),
        has_zip: catalog_entry(u).is_some(),
        has_installer: u.installer.is_some(),
        installer_bytes: u.installer.as_ref().map(|a| a.bytes).unwrap_or(0),
        installer_checked: u.installer.as_ref().is_some_and(|a| a.sha256.is_some()),
    }
}

// ------------------------------------------------------------------ check and cache

fn cache_path() -> PathBuf {
    mods_remote::data_dir().join("lafy-upstream.json")
}

fn load_cache(p: &Path) -> Option<Upstream> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// When the release was last asked (Unix seconds).
static LAST: Mutex<Option<i64>> = Mutex::new(None);

fn fetch_release() -> Result<String, String> {
    if !update::api_allowed(update::API_MIN) {
        return Err("o GitHub pediu uma pausa nas consultas".into());
    }
    let r = update::client_for(Some(Duration::from_secs(20)), mods_remote::allowed_host)?
        .get(RELEASES_LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("sem resposta do GitHub: {}", update::net_plain(&e)))?;
    update::note_api_response(r.status().as_u16(), r.headers());
    if !r.status().is_success() {
        return Err(format!("o GitHub respondeu {}", r.status().as_u16()));
    }
    let mut buf = Vec::new();
    r.take(MAX_JSON + 1).read_to_end(&mut buf).map_err(|e| format!("resposta cortada: {e}"))?;
    if buf.len() as u64 > MAX_JSON {
        return Err("resposta grande demais".into());
    }
    String::from_utf8(buf).map_err(|_| "resposta não é texto".to_string())
}

/// The author's latest release: asked of the network when `net` (and, unless `force`, not in the
/// last 10 minutes), else the cached copy. Failures are quiet: the cached copy stays.
pub fn check(net: bool, force: bool) -> Option<Upstream> {
    check_with(&cache_path(), net, force, &fetch_release)
}

pub(crate) fn check_with(cache: &Path, net: bool, force: bool, get: &dyn Fn() -> Result<String, String>) -> Option<Upstream> {
    let now = chrono::Utc::now().timestamp();
    let due = force || LAST.lock().ok().and_then(|g| *g).is_none_or(|t| now - t >= THROTTLE_SECS);
    if net && due {
        if let Ok(mut g) = LAST.lock() {
            *g = Some(now);
        }
        if let Ok(mut u) = get().and_then(|t| parse_release(&t)) {
            u.checked_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            if let Ok(b) = serde_json::to_vec_pretty(&u) {
                let _ = crate::prefs::write_atomic(cache, &b);
            }
        }
    }
    load_cache(cache)
}

// ------------------------------------------------------------------ the installer

/// The file has `bytes` and, when known, that SHA-256.
fn installer_ok(p: &Path, a: &Asset) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.len() == a.bytes)
        && a.sha256.as_deref().is_none_or(|s| crate::larp::sha256_file(p).is_ok_and(|h| h.eq_ignore_ascii_case(s)))
}

/// Downloads the installer into the launcher's downloads folder (kept when it already checks out),
/// checks its size and SHA-256. A file that does not match is deleted.
pub fn download_installer(u: &Upstream) -> Result<PathBuf, String> {
    let a = u.installer.as_ref().ok_or("O release do Lafy não tem o instalador.")?;
    if !mods_remote::url_ok(&a.url) {
        return Err("endereço do instalador fora do GitHub: recusado".into());
    }
    if a.bytes > MAX_INSTALLER {
        return Err("instalador grande demais: recusado".into());
    }
    let tag = update::safe_tag(&u.version).map_err(|_| "versão do release inválida".to_string())?;
    let path = mods_remote::downloads_dir().join(format!("Lafy-Music-{tag}.exe"));
    if installer_ok(&path, a) {
        return Ok(path);
    }
    let part = path.with_extension("part");
    let mut resp = update::client_for(Some(Duration::from_secs(20 * 60)), mods_remote::allowed_host)?
        .get(&a.url)
        .send()
        .map_err(|e| format!("download do instalador falhou: {}", update::net_plain(&e)))?;
    if !resp.status().is_success() {
        return Err(format!("o GitHub respondeu {} ao download do instalador", resp.status().as_u16()));
    }
    let mut f = std::fs::File::create(&part).map_err(|e| format!("não consegui gravar o download: {e}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(|e| format!("download do instalador interrompido: {e}"))?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > a.bytes {
            drop(f);
            let _ = std::fs::remove_file(&part);
            return Err("o instalador é maior que o release diz: recusado".into());
        }
        f.write_all(&buf[..n]).map_err(|e| format!("disco: {e}"))?;
        h.update(&buf[..n]);
    }
    drop(f);
    let sha = crate::larp::hex(&h.finalize());
    if got != a.bytes || a.sha256.as_deref().is_some_and(|s| !sha.eq_ignore_ascii_case(s)) {
        let _ = std::fs::remove_file(&part);
        return Err("o instalador baixado não confere com o release (tamanho ou SHA-256): apagado".into());
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| format!("não consegui guardar o instalador: {e}"))?;
    Ok(path)
}

// ------------------------------------------------------------------ commands

/// The author's latest release for the Lafy card (cached; `force` asks GitHub now).
#[tauri::command]
pub async fn lafy_upstream(force: bool) -> Result<Option<LafyView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let net = force || crate::prefs::load().check_updates;
        Ok(check(net, force).as_ref().map(view))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// After the player confirms: downloads the author's installer, checks it and opens it.
#[tauri::command]
pub async fn lafy_installer_open(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if crate::game::running() {
            return Err("Feche o jogo antes de abrir o instalador do Lafy.".to_string());
        }
        let u = check(false, false).filter(|u| u.installer.is_some()).or_else(|| check(true, true)).ok_or("Não consegui ler o release do Lafy no GitHub agora.")?;
        let path = download_installer(&u)?;
        app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| format!("não consegui abrir o instalador: {e}"))?;
        Ok(format!("Instalador do Lafy Music {} aberto.", u.version))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "tag_name": "v1.3.0",
        "body": "Lafy Music 1.3.0\n\nSHA-256 do `Lafy-Music.exe`: `356FEA5C0A7DA68291673B00D7D5F9007D6ED53755E7099B0B415D7E605A30A3`\n",
        "assets": [
            {"name": "Lafy-Music-source.zip", "size": 34340627, "browser_download_url": "https://github.com/o/Lafy-Music/releases/download/v1.3.0/Lafy-Music-source.zip", "digest": "sha256:d236e1bde83a4fa34644e73d22287e3cd8d62f6ccacb19c57213e9978a74045b"},
            {"name": "Lafy-Music.exe", "size": 17293312, "browser_download_url": "https://github.com/o/Lafy-Music/releases/download/v1.3.0/Lafy-Music.exe", "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111"}
        ]
    }"#;

    #[test]
    fn release_without_mod_zip_offers_the_installer() {
        let u = parse_release(RELEASE).unwrap();
        assert_eq!(u.version, "1.3.0");
        let i = u.installer.as_ref().unwrap();
        // the author's line in the notes wins over the asset digest
        assert_eq!(i.sha256.as_deref(), Some("356fea5c0a7da68291673b00d7d5f9007d6ed53755e7099b0b415d7e605a30a3"));
        assert_eq!(i.bytes, 17293312);
        // the source zip is never the mod's zip
        assert!(u.zip.is_none());
        assert!(catalog_entry(&u).is_none());
        let v = view(&u);
        assert!(!v.has_zip && v.has_installer && v.installer_checked && v.installer_bytes == 17293312);
        // no address and no owner name on screen
        let shown = serde_json::to_string(&v).unwrap();
        assert!(!shown.contains("github") && !shown.contains("/o/"));
        // the catalog stays as it was
        let cat = Catalog { schema: 1, mods: Vec::new() };
        assert_eq!(merge(Some(cat.clone()), Some(&u)), Some(cat));
    }

    #[test]
    fn release_with_mod_zip_becomes_the_catalog_entry() {
        let text = RELEASE.replace(
            r#""assets": ["#,
            r#""assets": [{"name": "Lafy-mod.zip", "size": 1000, "browser_download_url": "https://github.com/o/Lafy-Music/releases/download/v1.3.0/Lafy-mod.zip", "digest": "sha256:2222222222222222222222222222222222222222222222222222222222222222"},"#,
        );
        let u = parse_release(&text).unwrap();
        let e = catalog_entry(&u).unwrap();
        assert_eq!((e.id.as_str(), e.version.as_str(), e.package.bytes), ("lafy", "1.3.0", 1000));
        assert_eq!(e.package.sha256, "2".repeat(64), "no line in the notes: GitHub's digest");
        let old = Entry { version: "1.6.2-lafy1".into(), ..e.clone() };
        let other = Entry { id: "menu".into(), ..e.clone() };
        let c = merge(Some(Catalog { schema: 1, mods: vec![old, other] }), Some(&u)).unwrap();
        assert_eq!(c.mods.len(), 2);
        assert_eq!(c.entry("lafy").unwrap().version, "1.3.0");
        assert!(view(&u).has_zip);
        // a zip with no SHA-256 anywhere is not installed
        let mut nz = u.clone();
        nz.zip.as_mut().unwrap().sha256 = None;
        assert!(catalog_entry(&nz).is_none());
    }

    #[test]
    fn bad_releases_and_hosts_are_refused() {
        assert!(parse_release("{").is_err());
        assert!(parse_release(r#"{"tag_name": ""}"#).is_err());
        assert!(parse_release(r#"{"tag_name": "../x"}"#).is_err());
        let off = RELEASE.replace("https://github.com/o/Lafy-Music/releases/download/v1.3.0/Lafy-Music.exe", "https://evil.example/x.exe");
        assert!(parse_release(&off).unwrap().installer.is_none(), "an installer outside GitHub is dropped");
        assert_eq!(body_sha("nada aqui", "Lafy-Music.exe"), None);
    }

    #[test]
    fn cache_is_used_quietly_when_the_network_fails() {
        let d = std::env::temp_dir().join(format!("ss6-lafy-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let cache = d.join("lafy-upstream.json");
        let _ = std::fs::remove_file(&cache);
        let u = check_with(&cache, true, true, &|| Ok(RELEASE.to_string())).unwrap();
        assert_eq!(u.version, "1.3.0");
        assert!(!u.checked_at.is_empty());
        let u = check_with(&cache, true, true, &|| Err("sem resposta do GitHub".into())).unwrap();
        assert_eq!(u.version, "1.3.0", "the last good copy");
        assert!(check_with(&cache, false, false, &|| panic!("no network")).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }
}
