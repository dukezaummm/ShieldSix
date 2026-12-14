//! Reports to the team: crash reports (automatic) and feedback (the TopBar button), posted to one
//! Fluxer webhook.
//!
//! The webhook address is never in the repository: the build scripts read
//! `%USERPROFILE%\.shieldsix-keys\fluxer-webhook.txt` and hand it to the compiler in the
//! `SHIELDSIX_FLUXER_WEBHOOK` environment variable (`option_env!` below). Without it the whole
//! feature is off, silently (no button, no crash posts).
//!
//! Fluxer's execute webhook (docs.fluxer.com, api-reference/webhooks/execute-webhook):
//! `POST /api/webhooks/<id>/<token>`, a Discord-like JSON body `{content, username, embeds,
//! allowed_mentions}`; files go as multipart (`payload_json` plus `files[n]`), answers 204 (200 with
//! `wait=true`), 60 requests a minute per webhook. The docs give no attachment size: uploads are kept
//! under [`MAX_UPLOAD`], and a post whose files are refused goes again without them, with a note.
//!
//! Everything sent goes through [`sanitize`]: the user folder, the Windows user name, the computer
//! name and any other `\Users\<name>` segment are taken out.

use std::time::Duration;

use serde::Serialize;

/// The webhook given to the compiler (see the module docs). Empty or missing: feature off.
const BUILT_WEBHOOK: Option<&str> = option_env!("SHIELDSIX_FLUXER_WEBHOOK");

/// Name shown as the poster of every message.
pub const USERNAME: &str = "ShieldSix";
/// All attachments of one post together (the docs give no limit; Discord's default is 10 MiB).
pub const MAX_UPLOAD: usize = 8 * 1024 * 1024;
/// Most files in one post (3 images + 1 zip of logs).
pub const MAX_FILES: usize = 4;

/// Embed limits as Discord has them (Fluxer's page does not detail them; the same numbers are safe).
const TITLE_MAX: usize = 256;
const DESC_MAX: usize = 4000;
const FIELD_NAME_MAX: usize = 256;
const FIELD_VALUE_MAX: usize = 1024;
const FIELDS_MAX: usize = 25;
const CONTENT_MAX: usize = 1900;

/// Embed colors (no emoji anywhere: color and words only).
pub const COLOR_CRASH: u32 = 0xE5_48_4D;
pub const COLOR_BUG: u32 = 0xE5_48_4D;
pub const COLOR_IDEA: u32 = 0xF5_B7_2E;
pub const COLOR_OTHER: u32 = 0x22_D3_EE;

/// Whether an address reads as a webhook we may post to: https on a host with a dot and the
/// `/webhooks/<id>/<token>` path. `local` also lets `http://127.0.0.1:<port>/...` through (tests
/// and the debug build's local mock only).
pub fn valid_webhook(url: &str, local: bool) -> bool {
    let url = url.trim();
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if local {
        match url.strip_prefix("http://127.0.0.1:") {
            Some(r) => return r.contains("/webhooks/"),
            None => return false,
        }
    } else {
        return false;
    };
    let (host, path) = match rest.split_once('/') {
        Some(x) => x,
        None => return false,
    };
    if !host.contains('.') || host.contains('@') || host.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((_, tail)) = path.split_once("webhooks/") else { return false };
    let mut parts = tail.split('/');
    let id = parts.next().unwrap_or("");
    let token = parts.next().unwrap_or("");
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()) && token.len() >= 8 && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The webhook in use. A debug build also reads `SHIELDSIX_FLUXER_WEBHOOK` at run time, so the
/// local mock server can stand in for Fluxer; a release build only has what the compiler got.
pub fn webhook() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("SHIELDSIX_FLUXER_WEBHOOK") {
        if valid_webhook(&u, true) {
            return Some(u.trim().to_string());
        }
    }
    BUILT_WEBHOOK.map(str::trim).filter(|u| valid_webhook(u, false)).map(str::to_string)
}

/// Reports can be sent at all (a webhook was built in).
pub fn available() -> bool {
    webhook().is_some()
}

// ------------------------------------------------------------------ no personal data

/// `\Users\<name>` and `/Users/<name>` segments of any drive become `\Users\<user>` (Public and
/// Default stay; already masked ones too).
fn mask_user_dirs(s: &str) -> String {
    let low = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let hit = ["\\users\\", "/users/", "\\\\users\\\\"].iter().filter_map(|m| low[i..].find(m).map(|at| (at, m.len()))).min();
        let Some((at, mlen)) = hit else { break };
        let start = i + at + mlen;
        out.push_str(&s[i..start]);
        let seg_len = s[start..].find(|c: char| matches!(c, '\\' | '/' | '"' | '\'' | '<' | '>' | '|' | '\n' | '\r' | '\t' | ' ' | ',' | ';' | ')')).unwrap_or(s.len() - start);
        let seg = &s[start..start + seg_len];
        let keep = seg.is_empty() || seg.starts_with('%') || seg.eq_ignore_ascii_case("public") || seg.eq_ignore_ascii_case("default") || seg.eq_ignore_ascii_case("all users");
        out.push_str(if keep { seg } else { "<user>" });
        i = start + seg_len;
    }
    out.push_str(&s[i..]);
    out
}

/// The text without the user folder, the user name, the computer name and other user folders.
pub fn sanitize_with(text: &str, home: Option<&str>, user: Option<&str>, pc: Option<&str>) -> String {
    // the home folder first, then the computer name (it often holds the user name, "FULANO-PC",
    // or is the same word), then the user name alone
    let mut s = crate::crash::scrub(text, home, None);
    if let Some(pc) = pc.map(str::trim).filter(|p| p.chars().count() >= 3) {
        s = crate::crash::replace_ci(&s, pc, "<pc>");
    }
    mask_user_dirs(&crate::crash::scrub(&s, None, user))
}

/// [`sanitize_with`] with this PC's own folder and names.
pub fn sanitize(text: &str) -> String {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    let pc = std::env::var("COMPUTERNAME").ok();
    sanitize_with(text, home.as_deref(), user.as_deref(), pc.as_deref())
}

/// At most `n` characters (an ellipsis when cut).
pub fn clamp(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

// ------------------------------------------------------------------ the message

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Embed {
    pub title: String,
    pub description: String,
    pub color: u32,
    /// (name, value, inline)
    pub fields: Vec<(String, String, bool)>,
    pub footer: Option<String>,
}

/// The JSON body: limits applied, mentions off (a feedback text with @everyone pings nobody).
pub fn payload(content: Option<&str>, embeds: &[Embed]) -> serde_json::Value {
    let embeds: Vec<serde_json::Value> = embeds
        .iter()
        .take(10)
        .map(|e| {
            let fields: Vec<serde_json::Value> = e
                .fields
                .iter()
                .filter(|(n, v, _)| !n.trim().is_empty() && !v.trim().is_empty())
                .take(FIELDS_MAX)
                .map(|(n, v, inline)| serde_json::json!({ "name": clamp(n, FIELD_NAME_MAX), "value": clamp(v, FIELD_VALUE_MAX), "inline": inline }))
                .collect();
            let mut o = serde_json::json!({ "title": clamp(&e.title, TITLE_MAX), "color": e.color, "fields": fields });
            if !e.description.trim().is_empty() {
                o["description"] = clamp(&e.description, DESC_MAX).into();
            }
            if let Some(f) = e.footer.as_deref().filter(|f| !f.trim().is_empty()) {
                o["footer"] = serde_json::json!({ "text": clamp(f, 200) });
            }
            o
        })
        .collect();
    let mut body = serde_json::json!({ "username": USERNAME, "embeds": embeds, "allowed_mentions": { "parse": [] } });
    if let Some(c) = content.filter(|c| !c.trim().is_empty()) {
        body["content"] = clamp(c, CONTENT_MAX).into();
    }
    body
}

/// One attached file.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// A file name that is safe in a multipart header: ASCII letters, digits, `.`, `-`, `_`.
fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).take(60).collect();
    if s.trim_matches(['.', '_']).is_empty() {
        "arquivo".into()
    } else {
        s
    }
}

/// The multipart body: `payload_json` then `files[0..]`.
pub fn multipart(boundary: &str, payload_json: &str, files: &[Attachment]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n").as_bytes());
    b.extend_from_slice(payload_json.as_bytes());
    b.extend_from_slice(b"\r\n");
    for (i, f) in files.iter().enumerate() {
        b.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"files[{i}]\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n", safe_name(&f.name), f.mime).as_bytes());
        b.extend_from_slice(&f.bytes);
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    b
}

/// Files that fit: at most [`MAX_FILES`], together under [`MAX_UPLOAD`] (in order; the rest left out).
pub fn fit_files(files: Vec<Attachment>) -> (Vec<Attachment>, usize) {
    let mut total = 0usize;
    let mut kept = Vec::new();
    let mut dropped = 0;
    for f in files {
        if kept.len() < MAX_FILES && total + f.bytes.len() <= MAX_UPLOAD {
            total += f.bytes.len();
            kept.push(f);
        } else {
            dropped += 1;
        }
    }
    (kept, dropped)
}

// ------------------------------------------------------------------ sending

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SendError {
    /// No connection (no internet, DNS, timeout): keep it for later.
    Offline(String),
    /// Too many posts: wait this many seconds.
    Limited(u64),
    /// The server refused it (4xx/5xx other than 429).
    Refused(u16),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SendError::Offline(e) => write!(f, "sem conexao: {e}"),
            SendError::Limited(s) => write!(f, "limite de envios, espere {s} s"),
            SendError::Refused(c) => write!(f, "o servidor recusou (HTTP {c})"),
        }
    }
}

fn client(url: &str) -> Result<reqwest::blocking::Client, SendError> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let local = url.starts_with("http://127.0.0.1:");
    reqwest::blocking::Client::builder()
        .user_agent("ShieldSix-launcher")
        .https_only(!local)
        .tls_backend_rustls()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| SendError::Offline(e.to_string()))
}

fn boundary() -> String {
    use sha2::Digest;
    let seed = format!("{}-{}-{:?}", std::process::id(), chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0), std::thread::current().id());
    let h = sha2::Sha256::digest(seed.as_bytes());
    format!("shieldsix{}", h.iter().take(12).map(|b| format!("{b:02x}")).collect::<String>())
}

/// One POST to `url`; no retry here. Never logs the address.
pub fn post_once(url: &str, body: &serde_json::Value, files: &[Attachment]) -> Result<(), SendError> {
    let c = client(url)?;
    let json = body.to_string();
    let req = if files.is_empty() {
        c.post(url).header("Content-Type", "application/json").body(json)
    } else {
        let b = boundary();
        c.post(url).header("Content-Type", format!("multipart/form-data; boundary={b}")).body(multipart(&b, &json, files))
    };
    let r = req.send().map_err(|e| SendError::Offline(if e.is_timeout() { "tempo esgotado".into() } else if e.is_connect() { "sem conexao".into() } else { "falha de rede".into() }))?;
    let status = r.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    if status == 429 {
        let after = r
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|s| s.ceil().max(1.0) as u64)
            .unwrap_or(60);
        return Err(SendError::Limited(after));
    }
    Err(SendError::Refused(status))
}

/// Posts with the files; when the files are refused (4xx other than 429), once more without them
/// and with `note` added to the text (what was left out).
pub fn post(url: &str, body: &serde_json::Value, files: &[Attachment], note: &str) -> Result<bool, SendError> {
    match post_once(url, body, files) {
        Ok(()) => Ok(true),
        Err(SendError::Refused(c)) if !files.is_empty() && (400..500).contains(&c) => {
            let mut b = body.clone();
            let prev = b.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let text = if prev.is_empty() { note.to_string() } else { format!("{prev}\n{note}") };
            b["content"] = clamp(&text, CONTENT_MAX).into();
            post_once(url, &b, &[]).map(|()| false)
        }
        Err(e) => Err(e),
    }
}

// ------------------------------------------------------------------ zip of text files

/// A zip of text files (deflate), already sanitized by the caller.
pub fn zip_texts(files: &[(&str, &str)]) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        z.start_file(safe_name(name), opts).ok()?;
        z.write_all(text.as_bytes()).ok()?;
    }
    z.finish().ok().map(|c| c.into_inner())
}

/// The last `max` bytes of a file as text (starting at a line), or None when it cannot be read.
pub fn tail_bytes(path: &std::path::Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(max);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Some(if from > 0 { text.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or(text) } else { text })
}

// ------------------------------------------------------------------ this PC, without names

/// A random id of this installation (no name, no hardware serial): tells two reports of the same
/// PC apart from two PCs. Kept in %LOCALAPPDATA%\ShieldSix\report-id.txt.
pub fn install_id() -> String {
    let p = crate::prefs::data_dir().join("report-id.txt");
    if let Some(id) = std::fs::read_to_string(&p).ok().map(|s| s.trim().to_string()).filter(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
        return id;
    }
    use sha2::Digest;
    let probe = 0u8;
    let seed = format!("{}-{}-{:p}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0), std::process::id(), &probe);
    let id: String = sha2::Sha256::digest(seed.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let _ = crate::prefs::write_atomic(&p, id.as_bytes());
    id
}

/// "Windows 11 Pro 24H2 (26100.4061)" from the registry.
#[cfg(windows)]
pub fn windows_version() -> String {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name: &str| {
        crate::pcsetup::reg_raw(HKEY_LOCAL_MACHINE, KEY, name, RRF_RT_REG_SZ).map(|b| {
            let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
            String::from_utf16_lossy(&w).trim().to_string()
        })
    };
    let build = text("CurrentBuild").unwrap_or_default();
    let ubr = crate::pcsetup::reg_raw(HKEY_LOCAL_MACHINE, KEY, "UBR", RRF_RT_REG_DWORD).filter(|b| b.len() >= 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut name = text("ProductName").unwrap_or_else(|| "Windows".into());
    // Windows 11 still says "Windows 10" in ProductName
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        name = name.replacen("Windows 10", "Windows 11", 1);
    }
    let disp = text("DisplayVersion").unwrap_or_default();
    let num = match ubr {
        Some(u) if !build.is_empty() => format!(" ({build}.{u})"),
        _ if !build.is_empty() => format!(" ({build})"),
        _ => String::new(),
    };
    format!("{name}{}{num}", if disp.is_empty() { String::new() } else { format!(" {disp}") })
}

#[cfg(not(windows))]
pub fn windows_version() -> String {
    "-".into()
}

/// The main game options as settings.ini has them (upscaler, frame generation, resolution...).
pub fn main_options(larp: &crate::larp::Larp) -> String {
    const KEYS: &[&str] = &["resolution", "frame_rate", "upscaler", "upscaler_mode", "frame_generation", "frame_generator", "reflex", "hdr"];
    let ini = std::fs::read_to_string(larp.root.join("data").join(crate::options::TITLE_ID).join("settings.ini")).unwrap_or_default();
    let set: Vec<String> = KEYS.iter().filter_map(|k| crate::options::ini_get(&ini, k).map(|v| format!("{k}={v}"))).collect();
    if set.is_empty() {
        "-".into()
    } else {
        set.join(", ")
    }
}

/// Versions and this PC as embed fields (sanitized: no folder or name in any of them).
pub fn machine_fields(version: &str, larp: Option<&crate::larp::Larp>) -> Vec<(String, String, bool)> {
    let hw = crate::sys::hardware();
    let setup = crate::mysetup::judge(&crate::mysetup::gather(&[]));
    let mut f = vec![
        ("Launcher".to_string(), version.to_string(), true),
        ("Build".to_string(), larp.map(|l| crate::build_id::identify(l).label).unwrap_or_else(|| "-".into()), true),
        ("Windows".to_string(), windows_version(), true),
        ("Placa".to_string(), if hw.gpu.is_empty() { "-".into() } else { hw.gpu.clone() }, true),
        ("Driver".to_string(), setup.driver.unwrap_or_else(|| "-".into()), true),
        ("VRAM".to_string(), hw.vram_mb.map(|m| format!("{:.1} GB", m as f64 / 1024.0)).unwrap_or_else(|| "-".into()), true),
        ("Processador".to_string(), format!("{} ({} threads)", hw.cpu, hw.threads), true),
        ("RAM".to_string(), format!("{:.0} GB", hw.ram_gb), true),
    ];
    if let Some(l) = larp {
        f.push(("Perfil".into(), crate::kit::recorded_profile(l).unwrap_or_else(|| "-".into()), true));
        f.push(("Opções".into(), main_options(l), false));
    }
    f.push(("Instalação".into(), install_id(), true));
    f.into_iter().map(|(n, v, i)| (n, sanitize(&v), i)).collect()
}

// ------------------------------------------------------------------ crash reports

/// %LOCALAPPDATA%\ShieldSix\reports: the queue (`<id>.json` + `<id>.zip`) and state.json.
pub fn queue_dir() -> std::path::PathBuf {
    crate::prefs::data_dir().join("reports")
}

/// Most crash reports kept waiting (the oldest go first when more come).
pub const QUEUE_MAX: usize = 20;
/// A waiting report older than this is dropped.
pub const QUEUE_DAYS: i64 = 14;
/// At least this long between two crash posts.
pub const CRASH_GAP_SECS: i64 = 60;
/// At most this many crash posts a day (a game crashing in a loop does not flood the channel).
pub const CRASH_PER_DAY: usize = 10;

/// When crash posts went out, and when the server said to wait until.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Gate {
    #[serde(default)]
    pub sent: Vec<i64>,
    #[serde(default)]
    pub wait_until: i64,
}

impl Gate {
    /// Whether a crash post may go now (unix seconds).
    pub fn open(&self, now: i64) -> bool {
        let day: usize = self.sent.iter().filter(|&&t| now - t < 86_400).count();
        now >= self.wait_until && day < CRASH_PER_DAY && self.sent.iter().all(|&t| now - t >= CRASH_GAP_SECS)
    }
    pub fn record(&mut self, now: i64) {
        self.sent.retain(|&t| now - t < 86_400);
        self.sent.push(now);
    }
}

fn load_gate(dir: &std::path::Path) -> Gate {
    std::fs::read_to_string(dir.join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_gate(dir: &std::path::Path, g: &Gate) {
    if let Ok(t) = serde_json::to_string(g) {
        let _ = crate::prefs::write_atomic(&dir.join("state.json"), t.as_bytes());
    }
}

/// One crash report waiting to go.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Queued {
    pub id: String,
    pub created: i64,
    pub payload: serde_json::Value,
    /// Said in place of the zip when the server refuses it.
    pub note: String,
}

fn valid_qid(id: &str) -> bool {
    !id.is_empty() && id.len() <= 48 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Puts a report in the queue (the same id twice: kept once), trims the queue to [`QUEUE_MAX`].
pub fn enqueue(dir: &std::path::Path, q: &Queued, zip: Option<&[u8]>) -> Result<(), String> {
    if !valid_qid(&q.id) {
        return Err("id invalido".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = dir.join(format!("{}.json", q.id));
    if json.exists() {
        return Ok(());
    }
    if let Some(z) = zip {
        crate::prefs::write_atomic(&dir.join(format!("{}.zip", q.id)), z)?;
    }
    crate::prefs::write_atomic(&json, serde_json::to_string(q).map_err(|e| e.to_string())?.as_bytes())?;
    let items = queued(dir);
    if items.len() > QUEUE_MAX {
        for old in &items[..items.len() - QUEUE_MAX] {
            drop_item(dir, &old.id);
        }
    }
    Ok(())
}

fn drop_item(dir: &std::path::Path, id: &str) {
    let _ = std::fs::remove_file(dir.join(format!("{id}.json")));
    let _ = std::fs::remove_file(dir.join(format!("{id}.zip")));
}

/// The waiting reports, oldest first.
pub fn queued(dir: &std::path::Path) -> Vec<Queued> {
    let mut v: Vec<Queued> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json") && e.file_name() != "state.json")
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|t| serde_json::from_str::<Queued>(&t).ok())
                .filter(|q| valid_qid(&q.id))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
    v
}

/// What a flush did.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Flushed {
    pub sent: Vec<String>,
    pub left: usize,
}

static FLUSHING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sends what is waiting, oldest first, while the gate is open; stops at the first offline or limit
/// (the rest waits for the next start or crash). A report the server refuses is dropped.
pub fn flush_to(dir: &std::path::Path, url: &str, now: impl Fn() -> i64) -> Flushed {
    let Ok(_g) = FLUSHING.try_lock() else { return Flushed { left: queued(dir).len(), ..Flushed::default() } };
    let mut gate = load_gate(dir);
    let mut out = Flushed::default();
    for q in queued(dir) {
        let t = now();
        if t - q.created > QUEUE_DAYS * 86_400 {
            drop_item(dir, &q.id);
            continue;
        }
        if !gate.open(t) {
            break;
        }
        let zip = std::fs::read(dir.join(format!("{}.zip", q.id))).ok();
        let files: Vec<Attachment> = zip.map(|b| vec![Attachment { name: format!("crash-{}.zip", q.id), mime: "application/zip", bytes: b }]).unwrap_or_default();
        let (files, _) = fit_files(files);
        match post(url, &q.payload, &files, &q.note) {
            Ok(_) => {
                gate.record(t);
                drop_item(dir, &q.id);
                out.sent.push(q.id.clone());
            }
            Err(SendError::Refused(_)) => drop_item(dir, &q.id),
            Err(SendError::Limited(s)) => {
                gate.wait_until = t + s as i64;
                break;
            }
            Err(SendError::Offline(_)) => break,
        }
    }
    save_gate(dir, &gate);
    out.left = queued(dir).len();
    out
}

/// [`flush_to`] with the real queue and webhook, when reports are on.
pub fn flush() -> Flushed {
    match webhook() {
        Some(url) if crate::prefs::load().crash_reports => flush_to(&queue_dir(), &url, || chrono::Utc::now().timestamp()),
        _ => Flushed::default(),
    }
}

/// The crash's reason in words, for the embed title.
fn crash_reason(b: &crate::crash::CrashBrief) -> String {
    if b.kind == "headless" {
        return "o jogo ficou aberto sem janela".into();
    }
    if let Some(h) = b.head.as_deref().filter(|h| !h.trim().is_empty()) {
        return h.to_string();
    }
    if let Some(o) = b.outside.iter().find(|o| o.at_fault) {
        return format!("dentro de {} ({}), nao no ShieldSix", o.module, crate::crash::outsider_text(o.id).0);
    }
    match (&b.code, b.exit_code) {
        (Some(c), _) => format!("excecao {c}"),
        (None, Some(c)) => format!("saiu com o codigo {}", crate::crash::exit_text(c)),
        _ => "motivo nao registrado".into(),
    }
}

/// The crash post: embed + zip of the report and the ends of play.log and crashes.log.
pub fn crash_message(b: &crate::crash::CrashBrief, machine: Vec<(String, String, bool)>, report: Option<&str>, play_log: Option<&str>, crashes_log: Option<&str>, test: bool) -> (Queued, Option<Vec<u8>>) {
    let mut fields = vec![
        ("Tipo".to_string(), match b.kind.as_str() { "headless" => "sem janela", "exit" => "codigo de saida", _ => "crash" }.to_string(), true),
        ("Exceção".to_string(), b.code.clone().unwrap_or_default(), true),
        ("Onde".to_string(), b.location.clone().unwrap_or_default(), true),
        ("Código de saída".to_string(), b.exit_code.map(crate::crash::exit_text).unwrap_or_default(), true),
        ("Causa conhecida".to_string(), b.hint.unwrap_or_default().to_string(), true),
    ];
    if !b.outside.is_empty() {
        let names: Vec<String> = b.outside.iter().map(|o| format!("{} ({})", o.module, crate::crash::outsider_text(o.id).0)).collect();
        fields.push(("Programas de fora".to_string(), names.join(", "), false));
    }
    fields.extend(machine);
    let embed = Embed {
        title: sanitize(&format!("{}Crash: {}", if test { "[TESTE] " } else { "" }, crash_reason(b))),
        // who was inside the game at the crash and the next step, in plain words
        description: crate::crash::outside_summary(&b.outside).map(|t| sanitize(&t)).unwrap_or_default(),
        color: COLOR_CRASH,
        fields: fields.into_iter().map(|(n, v, i)| (n, sanitize(&v), i)).collect(),
        footer: Some(format!("relatorio {} · {}", b.id, b.at)),
    };
    let content = test.then_some("[TESTE] envio de teste do relatorio de crash, pode ignorar.");
    let mut files: Vec<(&str, String)> = Vec::new();
    if let Some(r) = report {
        files.push(("relatorio.txt", sanitize(r)));
    }
    if let Some(p) = play_log {
        files.push(("play.log", sanitize(p)));
    }
    if let Some(c) = crashes_log {
        files.push(("crashes.log", sanitize(c)));
    }
    let zip = if files.is_empty() { None } else { zip_texts(&files.iter().map(|(n, t)| (*n, t.as_str())).collect::<Vec<_>>()) };
    let q = Queued {
        id: format!("{}{}", if test { "teste-" } else { "" }, b.id),
        created: chrono::Utc::now().timestamp(),
        payload: payload(content, &[embed]),
        note: "(o .zip com os logs nao foi aceito pelo servidor: vai so o resumo)".into(),
    };
    (q, zip)
}

/// What happened to a crash report, for the card on Inicio.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CrashReportState {
    pub id: String,
    /// sent, queued
    pub state: &'static str,
}

/// Bytes of play.log and crashes.log that go in the zip.
const PLAY_LOG_TAIL: u64 = 512 * 1024;
const CRASHES_TAIL: u64 = 128 * 1024;

/// After a crash report was written: posted on its own (no click), when reports are on. The queue
/// keeps it when there is no internet or the gate is closed.
pub fn on_crash(app: &tauri::AppHandle, larp: &crate::larp::Larp, b: &crate::crash::CrashBrief) {
    use tauri::Emitter;
    if !available() || !crate::prefs::load().crash_reports {
        return;
    }
    let version = app.package_info().version.to_string();
    let report = std::fs::read_to_string(crate::crash::reports_dir().join(format!("{}.txt", b.id))).ok();
    let play = tail_bytes(&larp.play_log(), PLAY_LOG_TAIL);
    let data = crate::saves::data_root(larp);
    let crashes = crate::saves::titles(&data).into_iter().filter_map(|t| tail_bytes(&data.join(t).join("crashes.log"), CRASHES_TAIL)).max_by_key(|s| s.len());
    let (q, zip) = crash_message(b, machine_fields(&version, Some(larp)), report.as_deref(), play.as_deref(), crashes.as_deref(), false);
    let id = q.id.clone();
    if enqueue(&queue_dir(), &q, zip.as_deref()).is_err() {
        return;
    }
    let done = flush();
    let state = if done.sent.contains(&id) { "sent" } else { "queued" };
    let _ = app.emit("crash-report", CrashReportState { id: b.id.clone(), state });
}

/// [`on_crash`] on its own thread (the game's watcher never waits for the network).
pub fn spawn_on_crash(app: tauri::AppHandle, larp: crate::larp::Larp, b: crate::crash::CrashBrief) {
    std::thread::spawn(move || on_crash(&app, &larp, &b));
}

/// At launcher start: what waited (no internet at the time) goes now, in the background.
pub fn flush_in_background() {
    std::thread::spawn(|| {
        // let the window and the first screen come up first
        std::thread::sleep(Duration::from_secs(20));
        let _ = flush();
    });
}

/// For the About and first-run screens.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ReportInfo {
    /// A webhook was built in: the feedback button and the crash reports exist.
    pub available: bool,
    pub crash_reports: bool,
    /// Crash reports waiting (no internet, or the gate).
    pub queued: usize,
}

#[tauri::command]
pub async fn report_info() -> Result<ReportInfo, String> {
    tauri::async_runtime::spawn_blocking(|| ReportInfo { available: available(), crash_reports: crate::prefs::load().crash_reports, queued: queued(&queue_dir()).len() })
        .await
        .map_err(|e| format!("tarefa interrompida: {e}"))
}

// ------------------------------------------------------------------ feedback (TopBar button)

/// One feedback post every this many seconds.
pub const FEEDBACK_GAP_SECS: u64 = 30;
/// Images of one feedback.
pub const IMAGES_MAX: usize = 3;
/// One image, after the screen shrinks the big ones.
pub const IMAGE_BYTES_MAX: usize = 3 * 1024 * 1024;
/// Characters of the message and of the contact.
pub const MESSAGE_MAX: usize = 3500;
pub const CONTACT_MAX: usize = 120;

/// Standard base64 (with or without padding; a `data:...;base64,` prefix is skipped).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.split_once("base64,").map(|(_, r)| r).unwrap_or(s);
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// "image/png" or "image/jpeg" by the file's first bytes; anything else is refused.
pub fn image_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct FeedbackImage {
    /// base64 (a data URL works too)
    pub data: String,
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct FeedbackIn {
    /// bug, idea, other
    pub kind: String,
    pub message: String,
    #[serde(default)]
    pub contact: Option<String>,
    #[serde(default)]
    pub include_logs: bool,
    #[serde(default)]
    pub images: Vec<FeedbackImage>,
    /// Marked as a test in the post ([TESTE]).
    #[serde(default)]
    pub test: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FeedbackSent {
    /// The images and logs went too (false: the server refused them and only the text went).
    pub files: bool,
}

/// The feedback post: embed by kind (color and words, no emoji) and its files. Errors are codes the
/// screen turns into words: `feedback:empty`, `feedback:image`.
pub fn feedback_message(i: &FeedbackIn, machine: Vec<(String, String, bool)>, logs_zip: Option<Vec<u8>>) -> Result<(serde_json::Value, Vec<Attachment>), String> {
    let msg = i.message.trim();
    if msg.chars().count() < 3 {
        return Err("feedback:empty".into());
    }
    let (label, color) = match i.kind.as_str() {
        "bug" => ("Bug", COLOR_BUG),
        "idea" => ("Sugestão", COLOR_IDEA),
        _ => ("Outro", COLOR_OTHER),
    };
    let first = msg.lines().next().unwrap_or("").trim();
    let mut fields: Vec<(String, String, bool)> = Vec::new();
    if let Some(c) = i.contact.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        // what the person typed to be found by: not cleaned (their own handle)
        fields.push(("Contato".into(), clamp(c, CONTACT_MAX), true));
    }
    fields.extend(machine);
    let embed = Embed {
        title: sanitize(&format!("{}{label}: {}", if i.test { "[TESTE] " } else { "" }, clamp(first, 80))),
        description: sanitize(&clamp(msg, MESSAGE_MAX)),
        color,
        fields,
        footer: Some(format!("feedback · instalacao {}", install_id())),
    };
    let mut files = Vec::new();
    for (n, img) in i.images.iter().take(IMAGES_MAX).enumerate() {
        let bytes = base64_decode(&img.data).ok_or("feedback:image")?;
        let mime = image_mime(&bytes).ok_or("feedback:image")?;
        if bytes.len() > IMAGE_BYTES_MAX {
            return Err("feedback:image".into());
        }
        files.push(Attachment { name: format!("imagem{}.{}", n + 1, if mime == "image/png" { "png" } else { "jpg" }), mime, bytes });
    }
    if let Some(z) = logs_zip {
        files.push(Attachment { name: "logs.zip".into(), mime: "application/zip", bytes: z });
    }
    let (files, _) = fit_files(files);
    let content = i.test.then_some("[TESTE] envio de teste do botao de feedback, pode ignorar.");
    Ok((payload(content, &[embed]), files))
}

/// The zip "Incluir logs" adds: the end of play.log and the newest crash report, sanitized.
fn feedback_logs(larp: Option<&crate::larp::Larp>) -> Option<Vec<u8>> {
    let play = larp.and_then(|l| tail_bytes(&l.play_log(), 256 * 1024)).map(|t| sanitize(&t));
    let report = std::fs::read_dir(crate::crash::reports_dir())
        .ok()
        .and_then(|r| r.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "txt")).max_by_key(|e| e.file_name()))
        .and_then(|e| std::fs::read_to_string(e.path()).ok())
        .map(|t| sanitize(&t));
    let mut files: Vec<(&str, &str)> = Vec::new();
    if let Some(p) = play.as_deref() {
        files.push(("play.log", p));
    }
    if let Some(r) = report.as_deref() {
        files.push(("ultimo-crash.txt", r));
    }
    if files.is_empty() {
        None
    } else {
        zip_texts(&files)
    }
}

static LAST_FEEDBACK: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Seconds still to wait before the next feedback (0: may go).
fn feedback_wait(last: Option<std::time::Instant>, now: std::time::Instant) -> u64 {
    match last {
        Some(t) if now.duration_since(t).as_secs() < FEEDBACK_GAP_SECS => FEEDBACK_GAP_SECS - now.duration_since(t).as_secs(),
        _ => 0,
    }
}

/// Sends a feedback. Errors are codes: `feedback:off` (no webhook), `feedback:rate:<s>`,
/// `feedback:offline`, `feedback:refused`, `feedback:empty`, `feedback:image`.
pub fn feedback_send_with(url: &str, version: &str, i: &FeedbackIn) -> Result<FeedbackSent, String> {
    {
        let last = LAST_FEEDBACK.lock().unwrap_or_else(|e| e.into_inner());
        let w = feedback_wait(*last, std::time::Instant::now());
        if w > 0 {
            return Err(format!("feedback:rate:{w}"));
        }
    }
    let larp = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref());
    let machine = if i.include_logs { machine_fields(version, larp.as_ref()) } else { vec![("Launcher".to_string(), version.to_string(), true)] };
    let zip = if i.include_logs { feedback_logs(larp.as_ref()) } else { None };
    let (body, files) = feedback_message(i, machine, zip)?;
    match post(url, &body, &files, "(as imagens e os logs nao foram aceitos pelo servidor: vai so o texto)") {
        Ok(with_files) => {
            *LAST_FEEDBACK.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
            Ok(FeedbackSent { files: with_files || files.is_empty() })
        }
        Err(SendError::Offline(_)) => Err("feedback:offline".into()),
        Err(SendError::Limited(s)) => Err(format!("feedback:rate:{s}")),
        Err(SendError::Refused(_)) => Err("feedback:refused".into()),
    }
}

#[tauri::command]
pub async fn feedback_send(app: tauri::AppHandle, input: FeedbackIn) -> Result<FeedbackSent, String> {
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let url = webhook().ok_or("feedback:off")?;
        feedback_send_with(&url, &version, &input)
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn webhook_addresses() {
        assert!(valid_webhook("https://api.fluxer.com/api/webhooks/1234567890/AbCdEf_-12345678", false));
        assert!(valid_webhook(" https://fluxer.com/api/v1/webhooks/99/abcdefghij \n", false));
        assert!(!valid_webhook("http://fluxer.com/api/webhooks/1/abcdefghij", false), "https only");
        assert!(!valid_webhook("https://localhost/api/webhooks/1/abcdefghij", false), "a host with a dot");
        assert!(!valid_webhook("https://fluxer.com/api/webhooks/1/short", false));
        assert!(!valid_webhook("https://fluxer.com/api/other/1/abcdefghij", false));
        assert!(!valid_webhook("https://a@b.com/api/webhooks/1/abcdefghij", false));
        assert!(!valid_webhook("", false));
        assert!(!valid_webhook("http://127.0.0.1:8080/api/webhooks/1/abcdefghij", false), "local only when asked");
        assert!(valid_webhook("http://127.0.0.1:8080/api/webhooks/1/abcdefghij", true));
        assert!(!valid_webhook("http://10.0.0.1:8080/api/webhooks/1/abcdefghij", true));
    }

    #[test]
    fn sanitizes_names_and_folders() {
        let t = r"C:\Users\Fulano\OneDrive\Desktop\Jogo\bin\larp.exe, D:\Users\Outro\x, c:/users/beltrano/y, C:\Users\Public\z, PC FULANO-PC, %USERPROFILE%\ok";
        let s = sanitize_with(t, Some(r"C:\Users\Fulano"), Some("Fulano"), Some("FULANO-PC"));
        assert!(!s.to_lowercase().contains("fulano"), "{s}");
        assert!(!s.contains("Outro") && !s.contains("beltrano"), "{s}");
        assert!(s.contains(r"%USERPROFILE%\OneDrive\Desktop\Jogo\bin\larp.exe"), "{s}");
        assert!(s.contains(r"D:\Users\<user>\x") && s.contains("c:/users/<user>/y") && s.contains(r"C:\Users\Public\z"), "{s}");
        assert!(s.contains("PC <pc>"), "{s}");
        // nothing to hide: the same text
        assert_eq!(sanitize_with("tudo certo", None, None, None), "tudo certo");
        assert_eq!(mask_user_dirs(r"C:\Users\"), r"C:\Users\");
        // the same word as user and computer name: the home folder still reads as %USERPROFILE%
        let same = sanitize_with(r"C:\Users\Ana\x e ANA", Some(r"C:\Users\Ana"), Some("Ana"), Some("ANA"));
        assert_eq!(same, r"%USERPROFILE%\x e <pc>");
    }

    #[test]
    fn payload_limits_and_no_mentions() {
        let e = Embed { title: "x".repeat(400), description: "d".repeat(5000), color: COLOR_BUG, fields: vec![("A".into(), "v".repeat(2000), true), ("vazio".into(), " ".into(), false)], footer: Some("rodape".into()) };
        let p = payload(Some("@everyone oi"), &[e]);
        assert_eq!(p["username"], USERNAME);
        assert_eq!(p["allowed_mentions"]["parse"].as_array().unwrap().len(), 0);
        let em = &p["embeds"][0];
        assert_eq!(em["title"].as_str().unwrap().chars().count(), TITLE_MAX);
        assert_eq!(em["description"].as_str().unwrap().chars().count(), DESC_MAX);
        assert_eq!(em["fields"].as_array().unwrap().len(), 1, "empty values left out");
        assert_eq!(em["fields"][0]["value"].as_str().unwrap().chars().count(), FIELD_VALUE_MAX);
        assert_eq!(em["footer"]["text"], "rodape");
        assert_eq!(em["color"], COLOR_BUG);
        assert!(payload(None, &[]).get("content").is_none());
    }

    #[test]
    fn multipart_body_and_fit() {
        let f = vec![Attachment { name: "a b/c.png".into(), mime: "image/png", bytes: vec![1, 2, 3] }];
        let b = multipart("XYZ", "{\"a\":1}", &f);
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("--XYZ\r\nContent-Disposition: form-data; name=\"payload_json\""));
        assert!(s.contains("name=\"files[0]\"; filename=\"a_b_c.png\"\r\nContent-Type: image/png"));
        assert!(s.ends_with("--XYZ--\r\n"));
        let big = |n: usize| Attachment { name: "x".into(), mime: "image/png", bytes: vec![0; n] };
        let (kept, dropped) = fit_files(vec![big(5 << 20), big(4 << 20), big(1 << 20), big(1), big(1), big(1)]);
        assert_eq!(kept.len(), 4);
        assert_eq!(dropped, 2);
        assert!(kept.iter().map(|k| k.bytes.len()).sum::<usize>() <= MAX_UPLOAD);
    }

    #[test]
    fn zips_texts() {
        let z = zip_texts(&[("play.log", "linha 1\nlinha 2"), ("../mau nome.txt", "x")]).unwrap();
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        assert_eq!(a.len(), 2);
        let mut s = String::new();
        a.by_name("play.log").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "linha 1\nlinha 2");
        assert!(a.by_name(".._mau_nome.txt").is_ok());
    }

    /// A tiny HTTP server on 127.0.0.1 that answers `answers` in order and hands back each request.
    pub(crate) fn mock_server(answers: Vec<&'static str>) -> (String, std::sync::mpsc::Receiver<Vec<u8>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for ans in answers {
                let Ok((mut s, _)) = l.accept() else { return };
                s.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 65536];
                // headers, then the body by Content-Length
                loop {
                    let n = s.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                        let len = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let _ = tx.send(buf);
                let _ = s.write_all(ans.as_bytes());
            }
        });
        (format!("http://127.0.0.1:{port}/api/webhooks/123/token_abcdefgh"), rx)
    }

    pub(crate) const OK: &str = "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    const BAD: &str = "HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    const LIMIT: &str = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    #[test]
    fn posts_to_a_local_server() {
        let (url, rx) = mock_server(vec![OK]);
        let body = payload(Some("[TESTE] oi"), &[Embed { title: "t".into(), color: COLOR_OTHER, ..Embed::default() }]);
        post_once(&url, &body, &[]).unwrap();
        let req = String::from_utf8(rx.recv().unwrap()).unwrap();
        assert!(req.starts_with("POST /api/webhooks/123/token_abcdefgh HTTP/1.1"));
        assert!(req.to_ascii_lowercase().contains("content-type: application/json"));
        assert!(req.contains("\"username\":\"ShieldSix\"") && req.contains("[TESTE] oi"));
    }

    #[test]
    fn refused_files_go_again_without_them() {
        let (url, rx) = mock_server(vec![BAD, OK]);
        let files = vec![Attachment { name: "logs.zip".into(), mime: "application/zip", bytes: b"PK zip".to_vec() }];
        let with = post(&url, &payload(Some("crash"), &[]), &files, "(logs fora: grandes demais)").unwrap();
        assert!(!with, "sent without the files");
        let first = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
        assert!(first.contains("multipart/form-data; boundary=") && first.contains("name=\"files[0]\"; filename=\"logs.zip\""));
        let second = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
        assert!(!second.contains("files[0]") && second.contains("logs fora"));
    }

    struct Tmp(std::path::PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("shieldsix-report-{tag}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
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

    fn brief(id: &str) -> crate::crash::CrashBrief {
        crate::crash::CrashBrief {
            id: id.into(),
            kind: "crash".into(),
            code: Some("0xc0000005".into()),
            location: Some("larp.exe+0x1234".into()),
            exit_code: Some(-1_073_741_819),
            at: "2026-12-13T10:00:00".into(),
            head: None,
            hint: Some("pagefile"),
            outside: Vec::new(),
            commit_full: None,
            no_mods: false,
        }
    }

    #[test]
    fn gate_spaces_and_caps_crash_posts() {
        let mut g = Gate::default();
        assert!(g.open(1000));
        g.record(1000);
        assert!(!g.open(1000 + CRASH_GAP_SECS - 1), "too soon");
        assert!(g.open(1000 + CRASH_GAP_SECS));
        for i in 1..CRASH_PER_DAY as i64 {
            g.record(1000 + i * 100);
        }
        assert!(!g.open(1000 + 10_000), "a day's posts used");
        assert!(g.open(1000 + 86_400 + 5_000), "next day");
        let w = Gate { wait_until: 500, ..Gate::default() };
        assert!(!w.open(499) && w.open(500));
    }

    #[test]
    fn crash_message_is_sanitized_and_zipped() {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let log = format!("[INFO] carregou {home}\\Desktop\\x.dll\n[ERROR] falhou");
        let (q, zip) = crash_message(&brief("20261213-100000"), vec![("Placa".into(), "RTX 3060".into(), true)], Some("relatorio"), Some(&log), Some("unix time 1, process 2\nlarp: panic"), true);
        assert_eq!(q.id, "teste-20261213-100000");
        let p = q.payload.to_string();
        assert!(p.contains("[TESTE] Crash: excecao 0xc0000005"), "{p}");
        assert!(p.contains("larp.exe+0x1234") && p.contains("RTX 3060") && p.contains("pagefile"));
        assert_eq!(q.payload["embeds"][0]["color"], COLOR_CRASH);
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip.unwrap())).unwrap();
        assert_eq!(a.len(), 3);
        let mut s = String::new();
        a.by_name("play.log").unwrap().read_to_string(&mut s).unwrap();
        if home.len() > 3 {
            assert!(!s.contains(&home) && s.contains("%USERPROFILE%"), "{s}");
        }
    }

    #[test]
    fn crash_message_names_the_outside_program() {
        let rec = include_str!("../tests/fixtures/crash-outside.crashes.log");
        let log = include_str!("../tests/fixtures/crash-outside.play.log");
        let mut b = brief("20261214-174856");
        b.location = None;
        b.hint = Some("outside_program");
        b.outside = crate::crash::outsiders(Some(rec), Some(log), &[]);
        let (q, _) = crash_message(&b, Vec::new(), None, None, None, false);
        let p = q.payload.to_string();
        assert!(p.contains("Crash: dentro de vise_core.dll (mod de fora), nao no ShieldSix"), "{p}");
        let d = q.payload["embeds"][0]["description"].as_str().unwrap();
        assert!(d.starts_with("O erro aconteceu dentro de vise_core.dll (mod de fora), nao no ShieldSix."), "{d}");
        assert!(d.contains("graphics-hook64.dll (OBS (captura de jogo)") && d.contains("Captura de janela"), "{d}");
        assert!(p.contains("Programas de fora") && p.contains("outside_program"), "{p}");
        // nothing outside: no description, no field
        let (q2, _) = crash_message(&brief("x"), Vec::new(), None, None, None, false);
        assert_eq!(q2.payload["embeds"][0]["description"].as_str().unwrap_or(""), "");
        assert!(!q2.payload.to_string().contains("Programas de fora"));
    }

    #[test]
    fn queue_keeps_offline_sends_later_and_drops_refused() {
        let t = Tmp::new("queue");
        let dir = t.0.join("reports");
        let mk = |id: &str, created: i64| Queued { id: id.into(), created, payload: payload(Some(id), &[]), note: "sem zip".into() };
        enqueue(&dir, &mk("a", 100), Some(b"PKzip")).unwrap();
        enqueue(&dir, &mk("a", 100), None).unwrap();
        enqueue(&dir, &mk("b", 200), None).unwrap();
        assert_eq!(queued(&dir).iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["a", "b"], "same id once, oldest first");
        assert!(enqueue(&dir, &mk("../x", 1), None).is_err());
        // offline: nothing sent, both kept
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://127.0.0.1:{}/api/webhooks/1/abcdefghij", l.local_addr().unwrap().port());
        drop(l);
        let now = 1_000_000;
        let f = flush_to(&dir, &dead, || now);
        assert_eq!((f.sent.len(), f.left), (0, 2));
        // online: the first goes (with its zip), the gate holds the second for a minute
        let (url, rx) = mock_server(vec![OK]);
        let f = flush_to(&dir, &url, || now);
        assert_eq!(f.sent, ["a"]);
        assert_eq!(f.left, 1);
        let req = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
        assert!(req.contains("filename=\"crash-a.zip\""));
        assert!(!dir.join("a.zip").exists());
        // a minute later the second goes; the server refuses it: dropped, not retried forever
        let (url, _rx) = mock_server(vec!["HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"]);
        let f = flush_to(&dir, &url, || now + CRASH_GAP_SECS);
        assert_eq!((f.sent.len(), f.left), (0, 0));
        // too old: dropped without a post
        enqueue(&dir, &mk("velho", 10), None).unwrap();
        assert_eq!(flush_to(&dir, &dead, || 10 + QUEUE_DAYS * 86_400 + 1).left, 0);
        // the queue never grows past its cap
        for i in 0..(QUEUE_MAX + 5) {
            enqueue(&dir, &mk(&format!("q{i:02}"), 1000 + i as i64), None).unwrap();
        }
        let q = queued(&dir);
        assert_eq!(q.len(), QUEUE_MAX);
        assert_eq!(q[0].id, "q05", "the oldest went");
    }

    /// One real post of a test crash to the Fluxer webhook (marked [TESTE]). Run by hand only:
    /// `cargo test --lib real_test_crash -- --ignored` with SHIELDSIX_FLUXER_WEBHOOK set.
    #[test]
    #[ignore]
    fn real_test_crash() {
        let url = webhook().expect("SHIELDSIX_FLUXER_WEBHOOK");
        let machine = machine_fields("0.4.2-teste", None);
        let (q, zip) = crash_message(&brief("20261213-000000"), machine, Some("relatorio de teste"), Some("[INFO] linha de teste do play.log"), None, true);
        let files: Vec<Attachment> = zip.map(|b| vec![Attachment { name: "crash-teste.zip".into(), mime: "application/zip", bytes: b }]).unwrap_or_default();
        assert!(post(&url, &q.payload, &files, &q.note).is_ok());
    }

    const PNG1: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];

    fn b64(b: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() {
                    s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }

    #[test]
    fn base64_and_image_kinds() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"abcd", PNG1, &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]] {
            assert_eq!(base64_decode(&b64(data)).unwrap(), data);
        }
        assert_eq!(base64_decode(&format!("data:image/png;base64,{}", b64(PNG1))).unwrap(), PNG1);
        assert!(base64_decode("@@").is_none());
        assert_eq!(image_mime(PNG1), Some("image/png"));
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0xDB]), Some("image/jpeg"));
        assert_eq!(image_mime(b"GIF89a"), None);
    }

    fn fb(kind: &str, msg: &str) -> FeedbackIn {
        FeedbackIn { kind: kind.into(), message: msg.into(), contact: Some(" fulano#1234 ".into()), include_logs: false, images: vec![], test: true }
    }

    #[test]
    fn feedback_embed_by_kind() {
        let (p, files) = feedback_message(&fb("bug", "O jogo trava no menu\nquando abro o mapa"), vec![("Launcher".into(), "0.4.2".into(), true)], None).unwrap();
        let e = &p["embeds"][0];
        assert_eq!(e["color"], COLOR_BUG);
        assert_eq!(e["title"], "[TESTE] Bug: O jogo trava no menu");
        assert!(e["description"].as_str().unwrap().contains("quando abro o mapa"));
        assert_eq!(e["fields"][0]["name"], "Contato");
        assert_eq!(e["fields"][0]["value"], "fulano#1234");
        assert!(p["content"].as_str().unwrap().starts_with("[TESTE]"));
        assert!(files.is_empty());
        assert_eq!(feedback_message(&fb("idea", "Modo escuro"), vec![], None).unwrap().0["embeds"][0]["color"], COLOR_IDEA);
        assert_eq!(feedback_message(&fb("xyz", "Outra coisa"), vec![], None).unwrap().0["embeds"][0]["title"], "[TESTE] Outro: Outra coisa");
        assert_eq!(feedback_message(&fb("bug", "  "), vec![], None).unwrap_err(), "feedback:empty");
        // no emoji anywhere in what we write ourselves
        let s = p.to_string();
        assert!(!s.chars().any(|c| ('\u{1F300}'..='\u{1FAFF}').contains(&c) || ('\u{2600}'..='\u{27BF}').contains(&c)));
    }

    #[test]
    fn feedback_images_checked_and_capped() {
        let mut i = fb("bug", "com imagens");
        i.images = (0..5).map(|_| FeedbackImage { data: b64(PNG1) }).collect();
        let (_, files) = feedback_message(&i, vec![], Some(b"PKzip".to_vec())).unwrap();
        assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["imagem1.png", "imagem2.png", "imagem3.png", "logs.zip"]);
        i.images = vec![FeedbackImage { data: b64(b"GIF89a....") }];
        assert_eq!(feedback_message(&i, vec![], None).unwrap_err(), "feedback:image");
    }

    #[test]
    fn feedback_waits_thirty_seconds() {
        let t0 = std::time::Instant::now();
        assert_eq!(feedback_wait(None, t0), 0);
        assert_eq!(feedback_wait(Some(t0), t0 + Duration::from_secs(10)), 20);
        assert_eq!(feedback_wait(Some(t0), t0 + Duration::from_secs(30)), 0);
    }

    #[test]
    fn feedback_goes_to_a_local_server() {
        let (url, rx) = mock_server(vec![OK]);
        let mut i = fb("idea", "Mais perfis");
        i.images = vec![FeedbackImage { data: b64(PNG1) }];
        let r = feedback_send_with(&url, "0.4.2-teste", &i).unwrap();
        assert!(r.files);
        let req = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
        assert!(req.contains("name=\"files[0]\"; filename=\"imagem1.png\"") && req.contains("Sugest"));
        // right after: the 30 s wait
        assert!(feedback_send_with(&url, "0.4.2-teste", &i).unwrap_err().starts_with("feedback:rate:"));
        *LAST_FEEDBACK.lock().unwrap() = None;
    }

    /// One real feedback post (marked [TESTE]). By hand only:
    /// `cargo test --lib real_test_feedback -- --ignored` with SHIELDSIX_FLUXER_WEBHOOK set.
    #[test]
    #[ignore]
    fn real_test_feedback() {
        let url = webhook().expect("SHIELDSIX_FLUXER_WEBHOOK");
        let mut i = fb("bug", "Envio de teste do botao de feedback.\nPode ignorar.");
        i.contact = None;
        i.include_logs = true;
        assert!(feedback_send_with(&url, "0.4.2-teste", &i).is_ok());
    }

    #[test]
    fn limits_and_offline_told_apart() {
        let (url, _rx) = mock_server(vec![LIMIT]);
        assert_eq!(post_once(&url, &payload(Some("x"), &[]), &[]), Err(SendError::Limited(3)));
        // nobody listening: offline
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let dead = format!("http://127.0.0.1:{port}/api/webhooks/1/abcdefghij");
        assert!(matches!(post_once(&dead, &payload(Some("x"), &[]), &[]), Err(SendError::Offline(_))));
    }
}
