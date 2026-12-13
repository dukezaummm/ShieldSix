//! What LARP is installed (local only: BUILD.txt, the exe's hash, the kit's native build and its
//! version swap) and the native builds of the kit with their notes, for the Atualizações page.
//! The launcher no longer downloads, installs or rolls back official LarpCity versions (the owner's
//! decision): another official version goes in by the kit, Kit > Versão do LARP.
//!
//! Also the network and file helpers the other GitHub callers share (mods, components, runtimes):
//! the https client, the request gate of GitHub's API, the semantic version order and the zip
//! extraction with its path checks.

use std::cmp::Ordering;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::larp::{self, Larp};

const USER_AGENT: &str = "ShieldSix-launcher";
/// The unpacked zip may not pass this (a zip bomb is refused).
const MAX_UNPACKED: u64 = 2 << 30;
/// The notes of a native build shown at most (NOTAS.txt of the kit's Fonte\<stage>\).
const NOTES_MAX: u64 = 512 * 1024;

// ------------------------------------------------------------------ contract types

/// The LARP in the folder, read locally (no request).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub installed: Option<String>,
    pub native_stage: Option<String>,
    pub checked_at: String,
    pub error: Option<String>,
    /// The build in bin\larp.exe by its hash.
    #[serde(default)]
    pub build: Option<crate::build_id::BuildIdentity>,
    /// A version swap of the kit on record (its tag): Kit > Versão do LARP undoes it.
    #[serde(default)]
    pub versao: Option<String>,
    /// The native builds of the kit's Fonte\ (newest stage first), the installed one marked.
    #[serde(default)]
    pub natives: Vec<NativeNote>,
}

/// One native build of the kit (Fonte\<folder>\BUILD-NATIVA.json), for its status and notes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct NativeNote {
    pub folder: String,
    pub stage: String,
    pub title: String,
    pub based_on: Option<String>,
    pub base_version: Option<String>,
    pub for_build: String,
    /// The tests the build passed, as its manifest says ("1754/0/57" or its own text).
    pub tests: Option<String>,
    /// This build is in bin\larp.exe (by its hash).
    pub installed: bool,
    /// Its NOTAS.txt is there (read by [`native_notes`]).
    pub has_notes: bool,
}

/// The LARP in the folder: BUILD.txt's version, the native stage on record, the exe's identity,
/// a kit version swap and the kit's native builds. Local only.
pub fn check(larp: Option<&Larp>) -> UpdateInfo {
    let (installed, native) = larp.map(larp::installed).unwrap_or((None, None));
    let build = larp.map(crate::build_id::identify);
    let sha = build.as_ref().and_then(|b| b.sha256.clone());
    UpdateInfo {
        installed,
        native_stage: native.map(|n| n.stage),
        checked_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        error: None,
        build,
        versao: larp.and_then(crate::kit::versao_record),
        natives: larp.map(|l| natives_in(&l.kit(), sha.as_deref())).unwrap_or_default(),
    }
}

/// The native builds of `kit`\Fonte\ (each folder with a BUILD-NATIVA.json naming a stage), the one
/// whose `sha256` (or `acceptedSha256`) is `exe_sha` marked installed. Installed first, then by
/// folder name, newest first.
pub fn natives_in(kit: &Path, exe_sha: Option<&str>) -> Vec<NativeNote> {
    let Ok(rd) = std::fs::read_dir(kit.join("Fonte")) else { return Vec::new() };
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let mut out: Vec<NativeNote> = rd
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let folder = dir.file_name()?.to_str()?.to_string();
            let raw = std::fs::read_to_string(dir.join("BUILD-NATIVA.json")).ok()?;
            let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
            let stage = text(&v, "stage")?;
            let shas: Vec<String> = std::iter::once(text(&v, "sha256"))
                .flatten()
                .chain(v.get("acceptedSha256").and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)))
                .collect();
            let tests = match v.get("tests") {
                // "1754 passed, 0 failed, 57 ignored (cargo test ...)": the counts
                Some(serde_json::Value::String(s)) => Some(s.split(" (").next().unwrap_or(s).trim().to_string()),
                Some(serde_json::Value::Object(o)) => {
                    let n = |k: &str| o.get(k).and_then(serde_json::Value::as_u64);
                    match (n("passed"), n("failed"), n("ignored")) {
                        (Some(p), Some(f), Some(i)) => Some(format!("{p}/{f}/{i}")),
                        _ => None,
                    }
                }
                _ => None,
            };
            let title: String = text(&v, "title").unwrap_or_default().chars().take(600).collect();
            Some(NativeNote {
                installed: exe_sha.is_some_and(|x| shas.iter().any(|s| s.eq_ignore_ascii_case(x))),
                has_notes: dir.join("NOTAS.txt").is_file(),
                based_on: text(&v, "basedOn"),
                base_version: text(&v, "baseVersion"),
                for_build: text(&v, "forBuild").unwrap_or_default(),
                tests,
                title,
                stage,
                folder,
            })
        })
        .collect();
    out.sort_by(|a, b| b.installed.cmp(&a.installed).then_with(|| b.folder.cmp(&a.folder)));
    out
}

/// The NOTAS.txt of the native build in `kit`\Fonte\`folder` (a folder [`natives_in`] lists), at most
/// 512 KB, read as UTF-8 (a stray byte becomes a replacement mark).
pub fn native_notes_in(kit: &Path, folder: &str) -> Result<String, String> {
    if !natives_in(kit, None).iter().any(|n| n.folder == folder) {
        return Err(format!("{folder} não é uma build nativa do kit (Fonte\\)."));
    }
    let p = kit.join("Fonte").join(folder).join("NOTAS.txt");
    let f = std::fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut b = Vec::new();
    f.take(NOTES_MAX).read_to_end(&mut b).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}

/// [`native_notes_in`] for this LARP's kit.
pub fn native_notes(larp: &Larp, folder: &str) -> Result<String, String> {
    native_notes_in(&larp.kit(), folder)
}

// ------------------------------------------------------------------ versions


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<String>,
}

impl Version {
    /// "v1.3.1-rc.3-test1" (a leading v is optional; build metadata after + ignored).
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(str::to_string).collect()),
            None => (s, Vec::new()),
        };
        let mut n = core.split('.').map(|x| x.parse::<u64>());
        let v = Version { major: n.next()?.ok()?, minor: n.next()?.ok()?, patch: n.next()?.ok()?, pre };
        n.next().is_none().then_some(v)
    }
}

impl Ord for Version {
    /// Semantic versioning order: a pre-release sorts before its release;
    /// numeric identifiers before alphanumeric ones.
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(o.major, o.minor, o.patch)).then_with(|| match (self.pre.is_empty(), o.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&o.pre) {
                    let c = match (a.parse::<u64>(), b.parse::<u64>()) {
                        (Ok(x), Ok(y)) => x.cmp(&y),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => a.cmp(b),
                    };
                    if c != Ordering::Equal {
                        return c;
                    }
                }
                self.pre.len().cmp(&o.pre.len())
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}


// ------------------------------------------------------------------ names

/// The GPU variant a name speaks of ("nvidia", "amd" or "intel"; Arc counts as Intel).
pub fn variant_of(s: &str) -> Option<&'static str> {
    s.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).find_map(|t| match t {
        "nvidia" => Some("nvidia"),
        "amd" => Some("amd"),
        "intel" | "arc" => Some("intel"),
        _ => None,
    })
}

/// Why `zip_name` must not go over the LARP whose BUILD.txt first line is `build`:
/// its variant (a zip without one is NVIDIA) differs from the installed one.
/// None when they agree or the installed variant cannot be told.

// ------------------------------------------------------------------ files

pub fn updates_dir() -> PathBuf {
    let d = crate::prefs::data_dir().join("updates");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub(crate) fn safe_tag(tag: &str) -> Result<&str, String> {
    if !tag.is_empty() && tag.len() <= 80 && !tag.starts_with('.') && tag.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        Ok(tag)
    } else {
        Err(format!("versao invalida: {tag}"))
    }
}


// ------------------------------------------------------------------ network

/// An https-only client whose redirects may go only to hosts `allow` accepts
/// (GitHub's for the mods and components, the runtimes' own).
pub(crate) fn client_for(timeout: Option<Duration>, allow: fn(&str) -> bool) -> Result<reqwest::blocking::Client, String> {
    // ring, not aws-lc-rs: no C/CMake toolchain in the build. Deprecated only
    // for lacking post-quantum key exchange, which GitHub does not require.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let policy = reqwest::redirect::Policy::custom(move |a| {
        let host = a.url().host_str().unwrap_or("").to_string();
        let ok = a.url().scheme() == "https" && allow(&host);
        if a.previous().len() > 5 {
            a.error("redirecionamentos demais")
        } else if ok {
            a.follow()
        } else {
            a.error(format!("host nao permitido: {host}"))
        }
    });
    let mut b = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .tls_backend_rustls()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(15));
    if let Some(t) = timeout {
        b = b.timeout(t);
    }
    b.build().map_err(|e| format!("nao consegui preparar a conexao: {e}"))
}

/// An error with its causes, the way reqwest nests them.
pub(crate) fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(c) = src {
        s.push_str(": ");
        s.push_str(&c.to_string());
        src = c.source();
    }
    s
}

// ------------------------------------------------------------------ GitHub's limits
//
// Without a token the API allows 60 requests an hour per address, shared by the whole
// launcher. So: a gate on disk (updates\ratelimit.json) that every API caller asks first.

/// Below this many requests left, the API is not called until the window resets.
pub const API_MIN: u32 = 5;

/// What GitHub last said about the request window.
#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub remaining: Option<u32>,
    /// Unix seconds when the window resets.
    pub reset: i64,
    /// A 403/429 for the limit came: closed until `reset`.
    pub blocked: bool,
}

static GATE: Mutex<()> = Mutex::new(());

fn gate_file() -> PathBuf {
    updates_dir().join("ratelimit.json")
}

fn load_gate(p: &Path) -> Gate {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The API may be called with `min` requests wanted left.
pub fn gate_allows(g: &Gate, now: i64, min: u32) -> bool {
    // GitHub's window is one hour: a reset further out than that came from a clock that was off
    // (or was changed since), and must not keep the API closed for days.
    if now >= g.reset || g.reset - now > GATE_MAX_PAUSE {
        return true;
    }
    !g.blocked && g.remaining.is_none_or(|r| r >= min)
}

/// The gate after a response with these headers.
pub fn gate_after(g: Gate, status: u16, remaining: Option<&str>, reset: Option<&str>, retry_after: Option<&str>, now: i64) -> Gate {
    let mut n = g;
    if let Some(r) = remaining.and_then(|r| r.trim().parse().ok()) {
        n.remaining = Some(r);
    }
    if let Some(t) = reset.and_then(|r| r.trim().parse().ok()) {
        n.reset = t;
    }
    if rate_limited(status, remaining, reset, retry_after, now).is_some() {
        n.blocked = true;
        if n.reset <= now {
            n.reset = now + retry_after.and_then(|r| r.trim().parse::<i64>().ok()).unwrap_or(60);
        }
    } else if (200..400).contains(&status) {
        n.blocked = false;
    }
    n
}

/// The longest the gate stays closed (GitHub's rate window is one hour).
pub const GATE_MAX_PAUSE: i64 = 3600;

/// x-ratelimit-reset is GitHub's absolute clock: moved onto this PC's clock by the response's own
/// Date header (a PC clock hours off would otherwise pause the API far too long, or not at all).
/// Without a readable Date the value is kept as is.
pub fn local_reset(reset: Option<&str>, date: Option<&str>, now: i64) -> Option<String> {
    let r: i64 = reset?.trim().parse().ok()?;
    let server = date.and_then(|d| chrono::DateTime::parse_from_rfc2822(d.trim()).ok()).map(|d| d.timestamp());
    Some(match server {
        Some(s) => (now + (r - s).clamp(0, GATE_MAX_PAUSE)).to_string(),
        None => r.to_string(),
    })
}

/// Whether the shared gate lets an API call through now.
pub fn api_allowed(min: u32) -> bool {
    let _g = GATE.lock();
    gate_allows(&load_gate(&gate_file()), chrono::Utc::now().timestamp(), min)
}

/// Records what an api.github.com response said about the window (every API caller).
pub fn note_api_response(status: u16, headers: &reqwest::header::HeaderMap) {
    let h = |n: &str| headers.get(n).and_then(|v| v.to_str().ok());
    let _g = GATE.lock();
    let p = gate_file();
    let before = load_gate(&p);
    let now = chrono::Utc::now().timestamp();
    let reset = local_reset(h("x-ratelimit-reset"), h("date"), now);
    let after = gate_after(before, status, h("x-ratelimit-remaining"), reset.as_deref(), h("retry-after"), now);
    if after != before {
        if let Ok(b) = serde_json::to_vec(&after) {
            let _ = crate::prefs::write_atomic(&p, &b);
        }
    }
}


/// A 403/429 that is GitHub's request limit: the message with when to try again
/// (`x-ratelimit-reset` in Unix seconds, or `retry-after` in seconds from `now`).
pub fn rate_limited(status: u16, remaining: Option<&str>, reset: Option<&str>, retry_after: Option<&str>, now: i64) -> Option<String> {
    let limited = status == 429 || (status == 403 && (remaining == Some("0") || retry_after.is_some()));
    if !limited {
        return None;
    }
    let at = reset
        .and_then(|r| r.trim().parse::<i64>().ok())
        .or_else(|| retry_after.and_then(|r| r.trim().parse::<i64>().ok()).map(|s| now + s));
    let when = at
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| format!("; tente de novo às {}", t.with_timezone(&chrono::Local).format("%H:%M")))
        .unwrap_or_default();
    Some(format!("limite de consultas ao GitHub atingido ({status}){when}"))
}


// ------------------------------------------------------------------ zip

/// A zip entry's path, refused when absolute, with a drive, or climbing out.
pub fn safe_entry(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.starts_with(['/', '\\']) || name.contains(':') {
        return None;
    }
    let p = Path::new(name);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Unpacks the whole zip into `dest`, or nothing when one entry is unsafe.
pub fn extract(zip_file: &Path, dest: &Path) -> Result<u32, String> {
    let f = std::fs::File::open(zip_file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip invalido: {e}"))?;
    let mut total = 0u64;
    let mut plan = Vec::new();
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(|e| format!("zip invalido: {e}"))?;
        let rel = safe_entry(e.name()).ok_or_else(|| format!("entrada insegura no zip: {}", e.name()))?;
        if e.is_symlink() {
            return Err(format!("entrada insegura no zip (atalho): {}", e.name()));
        }
        total = total.saturating_add(e.size());
        plan.push((i, rel, e.is_dir()));
    }
    if total > MAX_UNPACKED {
        return Err("o zip abre em mais de 2 GB: recusado".into());
    }
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut files = 0;
    for (i, rel, is_dir) in plan {
        let out = dest.join(&rel);
        if is_dir {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let size = e.size();
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let n = std::io::copy(&mut (&mut e).take(size + 1), &mut w).map_err(|e| format!("zip corrompido: {e}"))?;
        if n != size {
            return Err(format!("zip corrompido em {}", rel.display()));
        }
        files += 1;
    }
    Ok(files)
}

// ------------------------------------------------------------------ GitHub raw files, plainly

/// The contents API address of a raw GitHub file (`github.com/<o>/<r>/raw/<ref>/<path>` or
/// `raw.githubusercontent.com/<o>/<r>/<ref>/<path>`), fetched with `Accept: application/vnd.github.raw`
/// when raw.githubusercontent.com does not answer (blocked by some providers and DNS). The same bytes:
/// every caller checks size, SHA-256 and signature after either. None for any other address.
pub(crate) fn github_api_raw(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    if u.scheme() != "https" || u.query().is_some() || u.port().is_some() || !u.username().is_empty() {
        return None;
    }
    let seg: Vec<&str> = u.path_segments()?.collect();
    let (owner, repo, rf, path) = match u.host_str()? {
        "github.com" if seg.len() >= 5 && seg[2] == "raw" => (seg[0], seg[1], seg[3], &seg[4..]),
        "raw.githubusercontent.com" if seg.len() >= 4 => (seg[0], seg[1], seg[2], &seg[3..]),
        _ => return None,
    };
    let ok = |s: &str| !s.is_empty() && s != "." && s != "..";
    if !ok(owner) || !ok(repo) || !ok(rf) || path.is_empty() || !path.iter().all(|s| ok(s)) {
        return None;
    }
    Some(format!("https://api.github.com/repos/{owner}/{repo}/contents/{}?ref={rf}", path.join("/")))
}

/// The tip shown with every network failure of a download.
pub(crate) const NET_TIP: &str = "Dica: confira a internet; se ela funciona no navegador, troque o DNS do Windows (1.1.1.1 ou 8.8.8.8) ou tente outra rede (o roteador do celular, por exemplo).";

/// A request that got no answer, in plain words, with [`NET_TIP`] and the technical detail last.
pub(crate) fn net_plain(e: &reqwest::Error) -> String {
    let raw = chain(e);
    let low = raw.to_ascii_lowercase();
    let what = if low.contains("dns") || low.contains("resolve") || low.contains("no such host") || low.contains("host desconhecido") || low.contains("11001") {
        "o endereço do servidor não foi encontrado (falha de DNS)"
    } else if e.is_timeout() {
        "o servidor demorou demais para responder"
    } else if low.contains("certificate") || low.contains("tls") || low.contains("handshake") {
        "a conexão segura foi recusada (um antivírus, proxy ou filtro da rede pode estar no meio)"
    } else if e.is_connect() {
        "não deu para conectar ao servidor (rede ou firewall bloqueando)"
    } else {
        "a conexão caiu no meio"
    };
    format!("{what}. {NET_TIP} Detalhe: {raw}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn raw_github_files_have_an_api_address() {
        assert_eq!(
            github_api_raw("https://github.com/NVIDIA/DLSS/raw/9981c63/lib/Windows_x86_64/rel/nvngx_dlss.dll").as_deref(),
            Some("https://api.github.com/repos/NVIDIA/DLSS/contents/lib/Windows_x86_64/rel/nvngx_dlss.dll?ref=9981c63")
        );
        assert_eq!(
            github_api_raw("https://raw.githubusercontent.com/o/r/main/catalog.json").as_deref(),
            Some("https://api.github.com/repos/o/r/contents/catalog.json?ref=main")
        );
        for no in [
            "https://github.com/o/r/releases/download/v1/x.zip",
            "https://github.com/o/r/raw/main",
            "http://raw.githubusercontent.com/o/r/main/x",
            "https://raw.githubusercontent.com/o/r/main/../x",
            "https://raw.githubusercontent.com/o/r/main/x?token=1",
            "https://evil.com/o/r/raw/main/x",
            "https://api.nuget.org/v3/x.nupkg",
        ] {
            assert_eq!(github_api_raw(no), None, "{no}");
        }
    }

    use super::*;
    use std::io::Write;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    const NOW: i64 = 1_800_000_000;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-upd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: &Path, b: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    #[test]
    fn semver_order() {
        assert!(v("v1.3.1-rc.2") > v("v1.3.0"));
        assert!(v("v1.3.1-rc.2") < v("v1.3.1"));
        assert!(v("v1.3.1-rc.3-test1") > v("v1.3.1-rc.2"));
        assert!(v("v1.3.1-rc.10") > v("v1.3.1-rc.9"));
        assert!(v("v1.10.0") > v("v1.9.9"));
        assert!(v("1.2.4") == v("v1.2.4"));
        assert!(Version::parse("v1.3").is_none());
        assert!(Version::parse("vNext").is_none());
    }

    #[test]
    fn variants_by_name() {
        assert_eq!(variant_of("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), Some("nvidia"));
        assert_eq!(variant_of("larp-v1.3.1-amd-rc.2"), Some("amd"));
        assert_eq!(variant_of("v1.3.1-arc-rc.2"), Some("intel"));
        assert_eq!(variant_of("larp-v1.3.0-windows-UPDATE.zip"), None);
    }

    #[test]
    fn zip_entries_checked() {
        assert_eq!(safe_entry("Larp/bin/larp.exe"), Some(PathBuf::from("Larp").join("bin").join("larp.exe")));
        assert_eq!(safe_entry("./bin/x"), Some(PathBuf::from("bin").join("x")));
        for bad in ["../x", "Larp/../../x", "/etc/x", "\\x", "C:/Windows/x", "C:x", ""] {
            assert_eq!(safe_entry(bad), None, "{bad}");
        }
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, b) in entries {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn extract_unpacks_or_refuses_whole() {
        let d = tmp("extract");
        let good = d.join("good.zip");
        make_zip(&good, &[("Larp/bin/larp.exe", b"exe"), ("Larp/BUILD.txt", b"line")]);
        let out = d.join("out");
        assert_eq!(extract(&good, &out).unwrap(), 2);
        assert_eq!(std::fs::read(out.join("Larp").join("bin").join("larp.exe")).unwrap(), b"exe");
        let bad = d.join("bad.zip");
        make_zip(&bad, &[("ok.txt", b"1"), ("../fora.txt", b"2")]);
        let out2 = d.join("out2");
        assert!(extract(&bad, &out2).unwrap_err().contains("insegura"));
        assert!(!out2.exists() && !d.join("fora.txt").exists(), "nothing unpacked");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_follows_the_headers() {
        let g = Gate::default();
        assert!(gate_allows(&g, NOW, API_MIN));
        let g = gate_after(g, 200, Some("3"), Some(&(NOW + 600).to_string()), None, NOW);
        assert!(!gate_allows(&g, NOW, API_MIN));
        assert!(gate_allows(&g, NOW + 600, API_MIN), "open again at the reset");
        let g = gate_after(Gate::default(), 200, Some("15"), Some(&(NOW + 600).to_string()), None, NOW);
        assert!(gate_allows(&g, NOW, API_MIN) && !gate_allows(&g, NOW, 21));
        let g = gate_after(g, 403, Some("0"), Some(&(NOW + 600).to_string()), None, NOW);
        assert!(g.blocked && !gate_allows(&g, NOW + 599, API_MIN));
        // 429 without a reset: Retry-After from now.
        let g = gate_after(Gate::default(), 429, None, None, Some("120"), NOW);
        assert!(!gate_allows(&g, NOW + 119, API_MIN) && gate_allows(&g, NOW + 120, API_MIN));
        // A 304 (free) keeps the window and unblocks.
        let g = gate_after(Gate { remaining: Some(40), reset: NOW + 600, blocked: true }, 304, Some("40"), Some(&(NOW + 600).to_string()), None, NOW);
        assert!(gate_allows(&g, NOW, 21));
    }

    #[test]
    fn gate_survives_clock_skew() {
        // PC clock 3 h behind GitHub: the server reset is 3 h + 10 min ahead of the local now
        let server_now = NOW + 3 * 3600;
        let date = chrono::DateTime::from_timestamp(server_now, 0).unwrap().to_rfc2822();
        let reset = (server_now + 600).to_string();
        let local = local_reset(Some(&reset), Some(&date), NOW).unwrap();
        assert_eq!(local, (NOW + 600).to_string(), "10 min on this PC's clock");
        let g = gate_after(Gate::default(), 403, Some("0"), Some(&local), None, NOW);
        assert!(!gate_allows(&g, NOW + 599, API_MIN) && gate_allows(&g, NOW + 600, API_MIN));
        // PC clock ahead of GitHub: a reset already "past" by the server is not negative
        let ahead = chrono::DateTime::from_timestamp(NOW - 7200, 0).unwrap().to_rfc2822();
        assert_eq!(local_reset(Some(&(NOW - 7200 + 300).to_string()), Some(&ahead), NOW).unwrap(), (NOW + 300).to_string());
        // no Date header: kept as is; unreadable reset: none
        assert_eq!(local_reset(Some("123"), None, NOW).as_deref(), Some("123"));
        assert_eq!(local_reset(Some("x"), Some(&date), NOW), None);
        // a gate saved with a reset days ahead (old skewed record) does not keep the API closed
        let stuck = Gate { remaining: Some(0), reset: NOW + 3 * 86400, blocked: true };
        assert!(gate_allows(&stuck, NOW, API_MIN));
    }

    #[test]
    fn rate_limit_says_when_to_try_again() {
        let reset = 1_796_863_737_i64;
        let hhmm = chrono::DateTime::from_timestamp(reset, 0).unwrap().with_timezone(&chrono::Local).format("%H:%M").to_string();
        let m = rate_limited(403, Some("0"), Some("1796863737"), None, 0).unwrap();
        assert!(m.ends_with(&format!("tente de novo às {hhmm}")), "{m}");
        let m = rate_limited(429, None, None, Some("120"), reset - 120).unwrap();
        assert!(m.ends_with(&format!("tente de novo às {hhmm}")), "{m}");
        assert!(rate_limited(429, None, None, None, 0).unwrap().contains("429"));
        // A plain 403 (not the limit) and success are not the limit.
        assert_eq!(rate_limited(403, Some("12"), Some("1796863737"), None, 0), None);
        assert_eq!(rate_limited(200, Some("0"), None, None, 0), None);
    }

    const EXE_Z: &str = "E03D0E38D68008FC9933C98F9528F770812ECAA498BCD1234A86A0D7CFC7E9FE";

    fn kit_with_natives(name: &str) -> PathBuf {
        let kit = tmp(name);
        put(&kit.join("Fonte").join("etapa-Z-v1.3.1").join("BUILD-NATIVA.json"), format!(
            "\u{feff}{{\"stage\":\"Z\",\"title\":\"LarpCity v1.3.1 + etapa Z\",\"forBuild\":\"LarpCity v1.3.1 - Windows NVIDIA\",\"sha256\":\"{EXE_Z}\",\"basedOn\":\"I\",\"baseVersion\":\"v1.3.1\",\"tests\":\"1754 passed, 0 failed, 57 ignored (cargo test -p larp)\"}}"
        ).as_bytes());
        put(&kit.join("Fonte").join("etapa-Z-v1.3.1").join("NOTAS.txt"), "\u{feff}ETAPA Z\nnotas".as_bytes());
        put(&kit.join("Fonte").join("etapa-I-v1.3.1-rc.4").join("BUILD-NATIVA.json"), br#"{"stage":"I","forBuild":"LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate)","sha256":"AA","tests":{"passed":1633,"failed":0,"ignored":56}}"#);
        // not a build: no stage, unreadable, no manifest
        put(&kit.join("Fonte").join("sem-etapa").join("BUILD-NATIVA.json"), br#"{"title":"x"}"#);
        put(&kit.join("Fonte").join("lixo").join("BUILD-NATIVA.json"), b"lixo");
        std::fs::create_dir_all(kit.join("Fonte").join("vazia")).unwrap();
        kit
    }

    #[test]
    fn native_builds_of_the_kit_with_the_installed_one_first() {
        let kit = kit_with_natives("natives");
        let n = natives_in(&kit, None);
        assert_eq!(n.iter().map(|x| x.folder.as_str()).collect::<Vec<_>>(), ["etapa-Z-v1.3.1", "etapa-I-v1.3.1-rc.4"]);
        assert!(n.iter().all(|x| !x.installed));
        let z = &n[0];
        assert_eq!((z.stage.as_str(), z.based_on.as_deref(), z.base_version.as_deref()), ("Z", Some("I"), Some("v1.3.1")));
        assert_eq!(z.tests.as_deref(), Some("1754 passed, 0 failed, 57 ignored"));
        assert!(z.has_notes && !n[1].has_notes);
        assert_eq!(n[1].tests.as_deref(), Some("1633/0/56"));
        // the exe of stage I in bin\: it is marked and comes first
        let n = natives_in(&kit, Some("aa"));
        assert_eq!((n[0].stage.as_str(), n[0].installed), ("I", true));
        assert!(natives_in(&kit.join("nada"), None).is_empty());
        let _ = std::fs::remove_dir_all(&kit);
    }

    #[test]
    fn native_notes_only_of_a_listed_build() {
        let kit = kit_with_natives("notes");
        assert_eq!(native_notes_in(&kit, "etapa-Z-v1.3.1").unwrap(), "ETAPA Z\nnotas");
        assert!(native_notes_in(&kit, "etapa-I-v1.3.1-rc.4").is_err(), "no NOTAS.txt");
        for bad in ["sem-etapa", "..", "..\\..\\Windows", "etapa-Z-v1.3.1\\..\\..", ""] {
            assert!(native_notes_in(&kit, bad).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&kit);
    }

    #[test]
    fn the_check_is_local_and_says_the_version_swap() {
        let root = tmp("check");
        put(&root.join("BUILD.txt"), b"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)\n");
        put(&root.join("bin").join("larp.exe"), b"exe");
        let l = Larp::new(root.clone());
        let i = check(Some(&l));
        assert_eq!(i.installed.as_deref(), Some("v1.3.0"));
        assert!(i.error.is_none() && i.versao.is_none() && i.natives.is_empty() && i.native_stage.is_none());
        let none = check(None);
        assert!(none.installed.is_none() && none.build.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
