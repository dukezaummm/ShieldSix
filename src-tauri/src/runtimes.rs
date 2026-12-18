//! Runtimes: the Windows runtimes LARP 1.3.0, the kit and this launcher really need, and nothing
//! else (each entry below names who loads it and why).
//!
//! - Microsoft Visual C++ 2015-2022 Redistributable (x64): `larp.exe` and the DLLs of the package
//!   and the kit (FSR, Streamline, XeSS, XeLL, OptiScaler) import `MSVCP140.dll`,
//!   `VCRUNTIME140.dll` and `VCRUNTIME140_1.dll`. The FULL package also ships copies in `bin\`
//!   (Windows loads those first for `larp.exe`); without either, larp.exe does not start.
//! - Microsoft Edge WebView2 Runtime: this launcher's window (Tauri 2).
//!
//! Detection reads the registry and file versions only (no administrator). An install runs only
//! on the user's click: it downloads from the official Microsoft URL (redirects only to Microsoft
//! hosts) into `%LOCALAPPDATA%\ShieldSix\runtimes`, checks the size and that the Authenticode
//! signature is valid and from "Microsoft Corporation", runs the installer with its quiet flags as
//! administrator (UAC), deletes the file and reads the state again. Never while the game runs or a
//! kit action runs, and never inside the LARP folder.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

// ------------------------------------------------------------------ the list

/// One runtime the launcher knows: where it comes from and how to tell it is there.
pub struct Def {
    pub id: &'static str,
    /// Without it something does not start (LARP or the launcher).
    pub required: bool,
    /// "larp" or "launcher".
    pub needed_by: &'static str,
    /// Lowest version that serves; None: any version (it updates itself).
    pub min: Option<&'static str>,
    pub url: &'static str,
    pub file: &'static str,
    pub args: &'static [&'static str],
    /// Size sanity of the download, in bytes.
    pub min_bytes: u64,
    pub max_bytes: u64,
}

/// `larp.exe` 1.3.0 and the FSR DLLs were linked with MSVC 14.44: Microsoft asks for a
/// redistributable at least as new as the newest toolset used (and 14.40+ binaries crash in
/// `_Mtx_init_in_situ` on an older msvcp140.dll).
pub const VC_MIN: &str = "14.44";

pub const DEFS: &[Def] = &[
    Def {
        id: "vcredist",
        required: true,
        needed_by: "larp",
        min: Some(VC_MIN),
        url: "https://aka.ms/vs/17/release/vc_redist.x64.exe",
        file: "vc_redist.x64.exe",
        args: &["/install", "/quiet", "/norestart"],
        min_bytes: 8 * 1024 * 1024,
        max_bytes: 64 * 1024 * 1024,
    },
    Def {
        id: "webview2",
        required: true,
        needed_by: "launcher",
        min: None,
        // Microsoft's Evergreen Bootstrapper (the link on developer.microsoft.com/microsoft-edge/webview2).
        url: "https://go.microsoft.com/fwlink/p/?LinkId=2124703",
        file: "MicrosoftEdgeWebview2Setup.exe",
        args: &["/silent", "/install"],
        min_bytes: 300 * 1024,
        max_bytes: 16 * 1024 * 1024,
    },
];

pub const PUBLISHER: &str = "Microsoft Corporation";

pub fn def(id: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.id == id)
}

// ------------------------------------------------------------------ what the screen gets

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: &'static str,
    pub required: bool,
    pub needed_by: &'static str,
    /// "ok" (installed in Windows, new enough), "bundled" (Windows has none or an old one, but the
    /// copies in the LARP bin folder serve larp.exe), "old" (installed, older than `min`), "missing".
    pub status: &'static str,
    pub installed: Option<String>,
    pub min: Option<&'static str>,
    /// Version of the copies in the LARP bin folder (Visual C++ only), when all are there.
    pub bundled: Option<String>,
    pub source_url: &'static str,
    pub publisher: &'static str,
    pub file: &'static str,
    /// Whether "Instalar" makes sense (anything but "ok").
    pub can_install: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Runtimes {
    pub items: Vec<Item>,
    /// Required runtimes that are missing or old and not covered by the package ("bundled" serves).
    pub missing_required: u32,
    pub game_running: bool,
    pub busy: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    pub id: String,
    pub ok: bool,
    /// done, reboot, already, cancelled, in_progress, unsupported_os, failed, download_failed,
    /// bad_size, bad_signature, game_running, busy, unknown
    pub code: &'static str,
    pub detail: Option<String>,
    pub reboot: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstallReport {
    pub results: Vec<Outcome>,
    pub status: Runtimes,
}

// ------------------------------------------------------------------ pure parts (tested)

/// "v14.51.36247.00", "14.44.35211.0", "158.0.4370.61" as numbers; None when not a version.
pub fn parse_version(s: &str) -> Option<Vec<u32>> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    // a file version can carry text after it: "10.0.26100.1 (WinBuild...)"
    let s = s.split_whitespace().next()?;
    let parts: Option<Vec<u32>> = s.split('.').map(|p| p.parse::<u32>().ok()).collect();
    let parts = parts?;
    (!parts.is_empty() && parts.len() <= 4).then_some(parts)
}

/// a >= b, missing parts counting as 0 ("14.44" == "14.44.0.0").
pub fn version_at_least(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => cmp_parts(&x, &y) != std::cmp::Ordering::Less,
        _ => false,
    }
}

fn cmp_parts(x: &[u32], y: &[u32]) -> std::cmp::Ordering {
    for i in 0..x.len().max(y.len()) {
        let (a, b) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if a != b {
            return a.cmp(&b);
        }
    }
    std::cmp::Ordering::Equal
}

/// The lowest of some versions (None when any is None or unreadable).
pub fn lowest(versions: &[Option<String>]) -> Option<String> {
    let mut best: Option<(Vec<u32>, String)> = None;
    for v in versions {
        let s = v.as_deref()?;
        let p = parse_version(s)?;
        if best.as_ref().is_none_or(|(b, _)| cmp_parts(&p, b) == std::cmp::Ordering::Less) {
            best = Some((p, s.split_whitespace().next().unwrap_or(s).to_string()));
        }
    }
    best.map(|(_, s)| s)
}

/// The Visual C++ x64 version the registry states (VC\Runtimes\X64): Installed = 1 and
/// Major/Minor/Bld/Rbld, or the "Version" text ("v14.51.36247.00").
pub fn vc_from_registry(installed: Option<u32>, parts: [Option<u32>; 4], version: Option<&str>) -> Option<String> {
    if installed != Some(1) {
        return None;
    }
    if let [Some(a), Some(b), Some(c), d] = parts {
        return Some(format!("{a}.{b}.{c}.{}", d.unwrap_or(0)));
    }
    version.and_then(parse_version).map(|p| p.iter().map(u32::to_string).collect::<Vec<_>>().join("."))
}

/// What Windows really has: the three DLLs in System32 (what the loader opens). All three must be
/// there; then their lowest file version, or the registry's when a file version cannot be read.
pub fn vc_installed(files_present: bool, files_version: Option<String>, registry: Option<String>) -> Option<String> {
    if !files_present {
        return None;
    }
    files_version.or(registry)
}

/// A WebView2 "pv" value: a version other than 0.0.0.0 (what an uninstall leaves).
pub fn webview_pv(pv: Option<&str>) -> Option<String> {
    let p = parse_version(pv?)?;
    (p.iter().any(|&n| n != 0)).then(|| p.iter().map(u32::to_string).collect::<Vec<_>>().join("."))
}

/// The state of one runtime from what is installed, the package's own copies and the minimum.
pub fn classify(installed: Option<&str>, bundled: Option<&str>, min: Option<&str>) -> &'static str {
    let serves = |v: Option<&str>| v.is_some_and(|v| min.is_none_or(|m| version_at_least(v, m)));
    if serves(installed) {
        "ok"
    } else if serves(bundled) {
        "bundled"
    } else if installed.is_some() {
        "old"
    } else {
        "missing"
    }
}

/// Hosts a download (and its redirects) may use: aka.ms and Microsoft's own domain.
pub fn microsoft_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "aka.ms" || h == "microsoft.com" || h.ends_with(".microsoft.com")
}

/// One attribute of an X.500 subject ("CN=Microsoft Corporation, O=Microsoft Corporation, L=...").
/// Values in quotes may hold commas.
pub fn subject_attr(subject: &str, key: &str) -> Option<String> {
    let mut parts = Vec::new();
    let (mut cur, mut quoted) = (String::new(), false);
    for c in subject.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts.iter().find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim().to_string())
    })
}

#[derive(Debug, PartialEq)]
pub enum Signature {
    Ok,
    /// The signature is not valid (Status other than "Valid": NotSigned, HashMismatch...).
    Invalid(String),
    /// Valid, but not Microsoft's.
    WrongPublisher(String),
}

/// The decision on Get-AuthenticodeSignature's Status and the signer certificate's Subject:
/// only "Valid" with CN and O both "Microsoft Corporation" passes.
pub fn check_signature(status: &str, subject: &str) -> Signature {
    let status = status.trim();
    if status != "Valid" {
        return Signature::Invalid(if status.is_empty() { "sem assinatura".into() } else { status.to_string() });
    }
    let cn = subject_attr(subject, "CN");
    let o = subject_attr(subject, "O");
    if cn.as_deref() == Some(PUBLISHER) && o.as_deref() == Some(PUBLISHER) {
        Signature::Ok
    } else {
        Signature::WrongPublisher(subject.trim().to_string())
    }
}

/// The two lines the PowerShell check prints (Status, then Subject).
pub fn parse_signature_output(out: &str) -> (String, String) {
    let mut lines = out.lines().map(str::trim);
    let status = lines.next().unwrap_or("").to_string();
    let subject = lines.next().unwrap_or("").to_string();
    (status, subject)
}

/// Whether a download's size is believable for this runtime.
pub fn size_ok(d: &Def, bytes: u64) -> bool {
    (d.min_bytes..=d.max_bytes).contains(&bytes)
}

/// An installer's exit code (MSI/Burn codes; the WebView2 bootstrapper uses 0 or an HRESULT).
pub fn map_exit(code: u32) -> (bool, &'static str, bool) {
    match code {
        0 => (true, "done", false),
        3010 => (true, "reboot", true),
        1641 => (true, "reboot", true),
        1638 => (true, "already", false),
        1602 | 1223 => (false, "cancelled", false),
        1618 => (false, "in_progress", false),
        5100 => (false, "unsupported_os", false),
        _ => (false, "failed", false),
    }
}

/// The ids to install for "Instalar todos os que faltam": every item not "ok" and not covered by
/// the package, in list order.
pub fn missing_ids(items: &[Item]) -> Vec<&'static str> {
    items.iter().filter(|i| i.status == "missing" || i.status == "old").map(|i| i.id).collect()
}

fn outcome(id: &str, ok: bool, code: &'static str, detail: Option<String>, reboot: bool) -> Outcome {
    Outcome { id: id.to_string(), ok, code, detail, reboot }
}

// ------------------------------------------------------------------ reading this PC

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER as HKCU, HKEY_LOCAL_MACHINE as HKLM, REG_ROUTINE_FLAGS};

fn reg_raw(root: HKEY, key: &str, name: &str, flags: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::RegGetValueW;
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    let mut size = 0u32;
    // SAFETY: a size query (no buffer).
    if unsafe { RegGetValueW(root, &k, &n, flags, None, None, Some(&mut size)) }.0 != 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize + 4];
    let mut size = buf.len() as u32;
    // SAFETY: the buffer and its size in bytes are given.
    if unsafe { RegGetValueW(root, &k, &n, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) }.0 != 0 {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn reg_dword(root: HKEY, key: &str, name: &str, view: REG_ROUTINE_FLAGS) -> Option<u32> {
    let b = reg_raw(root, key, name, windows::Win32::System::Registry::RRF_RT_REG_DWORD | view)?;
    (b.len() >= 4).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn reg_sz(root: HKEY, key: &str, name: &str, view: REG_ROUTINE_FLAGS) -> Option<String> {
    let b = reg_raw(root, key, name, windows::Win32::System::Registry::RRF_RT_REG_SZ | view)?;
    let w: Vec<u16> = (0..b.len() / 2).map(|i| u16::from_le_bytes([b[2 * i], b[2 * i + 1]])).collect();
    let len = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    Some(String::from_utf16_lossy(&w[..len]))
}

const VC_KEY: &str = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64";
const VC_DLLS: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];
const WEBVIEW_CLIENT: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

fn views() -> [REG_ROUTINE_FLAGS; 2] {
    use windows::Win32::System::Registry::{RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY};
    [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY]
}

/// The highest version either registry view states (the 32-bit view can lag behind).
fn vc_registry() -> Option<String> {
    let found: Vec<Option<String>> = views()
        .iter()
        .map(|&v| {
            let parts = ["Major", "Minor", "Bld", "Rbld"].map(|n| reg_dword(HKLM, VC_KEY, n, v));
            vc_from_registry(reg_dword(HKLM, VC_KEY, "Installed", v), parts, reg_sz(HKLM, VC_KEY, "Version", v).as_deref())
        })
        .collect();
    highest(found.into_iter().flatten())
}

fn highest(vs: impl Iterator<Item = String>) -> Option<String> {
    vs.filter_map(|s| parse_version(&s).map(|p| (p, s))).max_by(|a, b| cmp_parts(&a.0, &b.0)).map(|(_, s)| s)
}

fn system32() -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("System32")
}

/// (all three present, their lowest file version) in a folder.
fn vc_dlls_in(dir: &Path) -> (bool, Option<String>) {
    let present = VC_DLLS.iter().all(|f| dir.join(f).is_file());
    if !present {
        return (false, None);
    }
    let vs: Vec<Option<String>> = VC_DLLS.iter().map(|f| crate::components::pe_version(&dir.join(f))).collect();
    (true, lowest(&vs))
}

fn webview_version() -> Option<String> {
    let mut found = Vec::new();
    for v in views() {
        let key = format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{WEBVIEW_CLIENT}");
        found.push(webview_pv(reg_sz(HKLM, &key, "pv", v).as_deref()));
    }
    found.push(webview_pv(reg_sz(HKCU, &format!(r"Software\Microsoft\EdgeUpdate\Clients\{WEBVIEW_CLIENT}"), "pv", REG_ROUTINE_FLAGS(0)).as_deref()));
    highest(found.into_iter().flatten())
}

fn item(d: &'static Def, installed: Option<String>, bundled: Option<String>) -> Item {
    let status = classify(installed.as_deref(), bundled.as_deref(), d.min);
    Item {
        id: d.id,
        required: d.required,
        needed_by: d.needed_by,
        status,
        installed,
        min: d.min,
        bundled,
        source_url: d.url,
        publisher: PUBLISHER,
        file: d.file,
        can_install: status != "ok",
    }
}

fn detect(d: &'static Def, larp_bin: Option<&Path>) -> Item {
    match d.id {
        "vcredist" => {
            let (present, files) = vc_dlls_in(&system32());
            let installed = vc_installed(present, files, vc_registry());
            let bundled = larp_bin.and_then(|b| vc_dlls_in(b).1);
            item(d, installed, bundled)
        }
        "webview2" => item(d, webview_version(), None),
        _ => item(d, None, None),
    }
}

pub fn count_missing_required(items: &[Item]) -> u32 {
    items.iter().filter(|i| i.required && (i.status == "missing" || i.status == "old")).count() as u32
}

fn larp_bin(pref: Option<&str>) -> Option<PathBuf> {
    crate::larp::resolve(pref).map(|l| l.bin())
}

/// Detection only: registry and file versions, no administrator, nothing written.
pub fn status(larp_pref: Option<&str>) -> Runtimes {
    let bin = larp_bin(larp_pref);
    let items: Vec<Item> = DEFS.iter().map(|d| detect(d, bin.as_deref())).collect();
    Runtimes {
        missing_required: count_missing_required(&items),
        items,
        game_running: crate::kit::game_running(),
        busy: crate::kit::busy() || crate::vault::busy() || held_elsewhere(&INSTALLING),
    }
}

/// True only while someone holds the lock (a poisoned one is free: `install` takes it over).
fn held_elsewhere(m: &Mutex<()>) -> bool {
    matches!(m.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// Opens the installer read-only, sharing only reading: while this handle lives nobody can write,
/// replace, rename or delete it (nor rename its folder), so the file whose signature is checked is
/// the file Windows runs. Reading (Get-AuthenticodeSignature, the loader) still works.
fn lock_for_exec(file: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(file)
}

// ------------------------------------------------------------------ installing (user click only)

static INSTALLING: Mutex<()> = Mutex::new(());

fn download_dir() -> PathBuf {
    crate::prefs::data_dir().join("runtimes")
}

/// Downloads `d.url` to `dest`, following redirects only to Microsoft hosts, refusing more than
/// `d.max_bytes`. Returns the size.
fn download(d: &Def, dest: &Path) -> Result<u64, String> {
    let client = crate::update::client_for(Some(Duration::from_secs(600)), microsoft_host)?;
    let resp = client.get(d.url).send().map_err(|e| crate::update::net_plain(&e))?;
    let final_host = resp.url().host_str().unwrap_or("").to_string();
    if !microsoft_host(&final_host) || resp.url().scheme() != "https" {
        return Err(format!("host nao permitido: {final_host}"));
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    if resp.content_length().is_some_and(|n| n > d.max_bytes) {
        return Err("arquivo maior que o esperado".into());
    }
    let part = dest.with_extension("part");
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut limited = resp.take(d.max_bytes + 1);
    let n = std::io::copy(&mut limited, &mut f).map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    drop(f);
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    Ok(n)
}

/// Get-AuthenticodeSignature on `file` (path passed in an environment variable, never in the
/// command text). Returns its Status and the signer's Subject.
fn read_signature(file: &Path) -> Result<(String, String), String> {
    use std::os::windows::process::CommandExt;
    let ps = system32().join(r"WindowsPowerShell\v1.0\powershell.exe");
    // Use the Windows PowerShell module bundled with this executable, even
    // when the launcher inherited another PowerShell version's module path.
    let script = r#"
        $ErrorActionPreference = "Stop"
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1')
        $signature = Get-AuthenticodeSignature -LiteralPath $env:SHIELDSIX_RT_FILE
        [Console]::Out.WriteLine([string]$signature.Status)
        [Console]::Out.WriteLine([string]$signature.SignerCertificate.Subject)
    "#;
    let out = std::process::Command::new(ps)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env_remove("PSModulePath")
        .env("SHIELDSIX_RT_FILE", file)
        .creation_flags(crate::larp::CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("PowerShell nao abriu: {e}"))?;
    if !out.status.success() {
        return Err("PowerShell nao conseguiu ler a assinatura".into());
    }
    let text = std::str::from_utf8(&out.stdout)
        .map_err(|_| "PowerShell retornou a assinatura em formato invalido".to_string())?;
    Ok(parse_signature_output(text))
}

fn install_one(d: &'static Def, held: bool) -> Outcome {
    if !held {
        return outcome(d.id, false, "busy", None, false);
    }
    if crate::kit::game_running() {
        return outcome(d.id, false, "game_running", None, false);
    }
    let dir = download_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return outcome(d.id, false, "download_failed", Some(e.to_string()), false);
    }
    let file = dir.join(d.file);
    let res = (|| {
        download(d, &file).map_err(|e| outcome(d.id, false, "download_failed", Some(e), false))?;
        // held until the installer exits: the checks below and the run see the same bytes
        let lock = lock_for_exec(&file).map_err(|e| outcome(d.id, false, "download_failed", Some(e.to_string()), false))?;
        let n = lock.metadata().map(|m| m.len()).unwrap_or(0);
        if !size_ok(d, n) {
            return Err(outcome(d.id, false, "bad_size", Some(format!("{n} bytes")), false));
        }
        let (st, subj) = read_signature(&file).map_err(|e| outcome(d.id, false, "bad_signature", Some(e), false))?;
        match check_signature(&st, &subj) {
            Signature::Ok => {}
            Signature::Invalid(s) | Signature::WrongPublisher(s) => return Err(outcome(d.id, false, "bad_signature", Some(s), false)),
        }
        // the game may have started during the download
        if crate::kit::game_running() {
            return Err(outcome(d.id, false, "game_running", None, false));
        }
        let ran = crate::sys::run_elevated(&file, d.args, &dir);
        drop(lock);
        Ok(match ran {
            crate::sys::Elevated::Exited(code) => {
                let (ok, c, reboot) = map_exit(code);
                outcome(d.id, ok, c, (!ok && c == "failed").then(|| format!("codigo {code}")), reboot)
            }
            crate::sys::Elevated::Cancelled => outcome(d.id, false, "cancelled", None, false),
            crate::sys::Elevated::Failed(e) => outcome(d.id, false, "failed", Some(e), false),
        })
    })();
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_file(file.with_extension("part"));
    res.unwrap_or_else(|o| o)
}

/// Installs the given runtimes (or, with an empty list, every one that is missing or old), one
/// after another, then reads the state again. Refused while the game runs or a kit action runs.
pub fn install(ids: &[String], larp_pref: Option<&str>) -> InstallReport {
    let before = status(larp_pref);
    let wanted: Vec<&'static Def> = if ids.is_empty() {
        missing_ids(&before.items).iter().filter_map(|id| def(id)).collect()
    } else {
        ids.iter().filter_map(|id| def(id)).collect()
    };
    let unknown: Vec<Outcome> = ids.iter().filter(|id| def(id).is_none()).map(|id| outcome(id, false, "unknown", None, false)).collect();
    if crate::kit::game_running() {
        let results = wanted.iter().map(|d| outcome(d.id, false, "game_running", None, false)).chain(unknown).collect();
        return InstallReport { results, status: before };
    }
    let mine = match INSTALLING.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    };
    // the kit's lock too: no kit action (nor the LARP update) starts while an installer runs
    let kit = if crate::vault::busy() { None } else { crate::kit::hold() };
    let held = mine.is_some() && kit.is_some();
    let mut results: Vec<Outcome> = wanted.iter().map(|d| install_one(d, held)).collect();
    results.extend(unknown);
    drop(kit);
    drop(mine);
    InstallReport { results, status: status(larp_pref) }
}

// ------------------------------------------------------------------ runtime packages ("pkg")
//
// The DLLs the ShieldSix build of LARP loads from its own bin\ folder, which the payload never
// carries (they are Microsoft's, NVIDIA's, AMD's, Intel's and third parties'): downloaded on the
// user's consent from each publisher's own address, pinned by URL and SHA-256 (the archive and every
// file taken out of it), the Authenticode signer checked where the publisher signs, staged beside the
// target and renamed into place. A file already there with another hash is never overwritten (it is
// reported as "other": a newer DLL the user or the kit's Componentes page put there). Each file goes
// on record (`SHIELDSIX-RUNTIMES.json` in the root: version, origin, SHA-256, signer, compatibility).
// The table is VODKA v0.6.0's launcher/src-tauri/src/runtimes.rs PACKAGES (GPL-3.0-or-later), with
// the same pins; the signers were read from the same files (all identical by SHA-256).

/// The record of the runtime files in the root.
pub const RECORD: &str = "SHIELDSIX-RUNTIMES.json";
const MAX_PKG_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_PKG_MEMBER: u64 = 192 * 1024 * 1024;

pub struct PkgMember {
    /// Where it goes, relative to the root's bin\ ("dlss\\nvngx_dlss.dll").
    pub dest: &'static str,
    /// Its path inside the archive; for a `Files` source, empty (the file name of `dest` is fetched).
    pub in_archive: &'static str,
    pub sha256: &'static str,
    /// The organization (`O=`) of its Authenticode signer; None for files the publisher does not sign.
    pub signer: Option<&'static str>,
    pub version: &'static str,
}

pub enum PkgSource {
    Archive { url: &'static str, pin: Option<&'static str> },
    Files { base: &'static str },
}

pub struct Pkg {
    pub id: &'static str,
    pub title: &'static str,
    pub publisher: &'static str,
    /// The ShieldSix build does not start, or a kit profile it offers fails, without it.
    pub required: bool,
    pub source: PkgSource,
    pub members: &'static [PkgMember],
    /// What loads it, for the record and the screen.
    pub compatibility: &'static str,
}

const fn mm(dest: &'static str, in_archive: &'static str, sha256: &'static str, signer: Option<&'static str>, version: &'static str) -> PkgMember {
    PkgMember { dest, in_archive, sha256, signer, version }
}

const MS: Option<&str> = Some("Microsoft Corporation");
const NV: Option<&str> = Some("NVIDIA Corporation");
const AMD: Option<&str> = Some("Advanced Micro Devices");
const INTEL: Option<&str> = Some("Intel Corporation");
/// SDL 3.4.22 x64: the release asset SDL3-3.4.22-win32-x64.zip and the SDL3.dll inside it, the
/// same file the kit ships in Runtimes\SDL3 (its manifest's assetSha256 and files[].sha256).
pub const SDL3_ZIP_SHA256: &str = "274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417";
pub const SDL3_DLL_SHA256: &str = "6cffcf8abea2d0368ac7685e1e9bdf02a4f8d02bc33f623801f5898de70c9aa1";

pub const PKGS: &[Pkg] = &[
    Pkg {
        id: "agility",
        title: "Direct3D 12 Agility SDK 1.620.2",
        publisher: "Microsoft",
        required: true,
        // exactly 1.620.2: the build exports D3D12SDKVersion = 620
        source: PkgSource::Archive { url: "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg", pin: None },
        members: &[
            mm("D3D12\\D3D12Core.dll", "build/native/bin/x64/D3D12Core.dll", "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0", MS, "1.620.2.0"),
            mm("D3D12\\LICENSE.txt", "LICENSE.txt", "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af", None, "1.620.2"),
        ],
        compatibility: "shield.exe (D3D12SDKVersion 620) loads bin\\D3D12\\D3D12Core.dll; only 1.620.2 serves",
    },
    Pkg {
        id: "dlss",
        title: "NVIDIA DLSS 310.9.16",
        publisher: "NVIDIA",
        required: true,
        source: PkgSource::Files { base: "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel" },
        members: &[
            mm("dlss\\nvngx_dlss.dll", "", "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e", NV, "310.9.16.0"),
            mm("dlss\\nvngx_dlssd.dll", "", "b49435ae346f227feafe7bbe937d88277ea0ee7323975ec06488f377fdb46cee", NV, "310.9.16.0"),
            // DLSS frame generation through NGX (no Streamline): the build looks for its model in bin\dlss
            // (same file and hash as the Streamline SDK's copy)
            mm("dlss\\nvngx_dlssg.dll", "", "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7", NV, "310.9.16.0"),
        ],
        compatibility: "shield.exe loads them from bin\\dlss (LARP_DLSS_PATH); DLSS runs on GeForce RTX only, DLSS frame generation of its own on RTX 40/50",
    },
    Pkg {
        id: "dlss-int8",
        title: "DLSS INT8 Accelerator 0.4.3-bugfix2",
        publisher: "sdli1995",
        required: false,
        source: PkgSource::Archive {
            url: "https://github.com/sdli1995/dlssg_for_sm86/releases/download/0.4.3-bugfix2/dlssg-release-0.4.3-bugfix2-x64.zip",
            pin: Some("032735c063d372d52961ca4583d449fa2f800be74d5d6373da3ee9b574bc0860"),
        },
        members: &[
            mm("dlss-int8\\dlssg_sm86.dll", "version.dll", "898190fe1521027cd6b3a2a881a2558a993be7dbf9c94ec90c6128e36f634a56", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\backend\\sm86_backend.dll", "dlssg_sm86/backend/sm86_backend.dll", "2e73ff16db16cf75bd9aecfdbe918520c112db4595572602bab0be311e472fdb", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\kernels\\fg_kernels.dll", "dlssg_sm86/kernels/fg_kernels.dll", "1b98a185873edefbfac0fbc2874b1da85289b84c963d340f87c7cc5e7eaff7b3", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\runtime\\nvngx_dlssg.dll", "dlssg_sm86/runtime/nvngx_dlssg.dll", "cadee1aa6db3907babdc3285da2aebc4553d92b89c38ba3eae8abd8bba1bea72", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\sr\\nvngx_dlss.dll", "dlssg_sm86/sr/nvngx_dlss.dll", "858ccff96360c3098db9264cd6f13d04a027e09b6ce7ad5bbc297570e824b4f2", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\sr\\sr_kernels.dll", "dlssg_sm86/sr/sr_kernels.dll", "da77fb2ee39137145545511b68a179c85942b32615ddc615dcc4807a9c48801c", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\rr\\nvngx_dlssd.dll", "dlssg_sm86/rr/nvngx_dlssd.dll", "8be37e0da7a04852a84e45315f7d231ca59a3c3c71f6b4ea9680e883966b3cbf", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\dlssg_sm86\\rr\\rr_kernels.dll", "dlssg_sm86/rr/rr_kernels.dll", "66450c1e516c8341323adb95eb4b872b8165ee6bec0edc0c7919368c94d4cc7a", None, "0.4.3-bugfix2"),
            mm("dlss-int8\\THIRD_PARTY_NOTICES.txt", "THIRD_PARTY_NOTICES.txt", "4963071aad4988b4b2323a35eb36ae0fbb23faba3d50be03cf0d85313f5206b9", None, "0.4.3-bugfix2"),
        ],
        compatibility: "Optional DLSS acceleration for GeForce RTX 20 and 30. The package is loaded only when the player enables INT8.",
    },
    Pkg {
        id: "fsr",
        title: "AMD FidelityFX 2.4.0",
        publisher: "AMD",
        required: true,
        source: PkgSource::Files { base: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin" },
        members: &[
            mm("fsr\\amd_fidelityfx_loader_dx12.dll", "", "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb", AMD, "2.3.0.4555"),
            mm("fsr\\amd_fidelityfx_upscaler_dx12.dll", "", "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace", AMD, "4.1.2.4555"),
            mm("fsr\\amd_fidelityfx_framegeneration_dx12.dll", "", "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6", AMD, "4.0.2.4555"),
        ],
        compatibility: "shield.exe loads them from bin\\fsr (LARP_FSR_PATH); FSR runs on any Direct3D 12 card",
    },
    Pkg {
        id: "xess",
        title: "Intel XeSS 3.0.2 (XeSS-SR, XeSS-FG, XeLL)",
        publisher: "Intel",
        required: true,
        source: PkgSource::Archive { url: "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip", pin: Some("88b8a373f30e33f3558a77a93e634f11b8132fc3047ea1a8edeead32b8471990") },
        members: &[
            mm("xess\\libxess.dll", "bin/libxess.dll", "251659dd84a3e84de67c886a4186e01f3eca49b00641906fe38bb6b807e5d5b7", INTEL, "2.0.2.68"),
            mm("xess\\libxess_fg.dll", "bin/libxess_fg.dll", "ec5e0c65e075570c6ede72618bb666d0be0c2e10b2ea9762c0fe8cb8e375ab27", INTEL, "1.3.1.78"),
            mm("xess\\libxell.dll", "bin/libxell.dll", "d2030dcd694fda8f2ec7e044b13e6db8f0b56d4ba9113a5efad334e3f3ded8c7", INTEL, "1.3.2.10"),
            mm("xess\\LICENSE.txt", "LICENSE.txt", "784be42c39a4a4d03cf85d88e15e59d75828fca773ce45b8dbfffbd7eaf208df", None, "3.0.2"),
        ],
        compatibility: "the ShieldSix build loads them from bin\\xess (XeSS-SR, XeSS-FG 2x on cards not made by Intel, XeLL); the kit's profiles 5-9 use the same files",
    },
    Pkg {
        id: "streamline",
        title: "NVIDIA Streamline 2.14.16",
        publisher: "NVIDIA",
        required: false,
        source: PkgSource::Archive { url: "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip", pin: Some("32041e51db0cab709a271b72a352281b690c2abbd669a827809401a5dd23956b") },
        members: &[
            mm("streamline\\sl.interposer.dll", "bin/x64/sl.interposer.dll", "b1d7395aebd7b9722841d64dcf7433680020b6a8e421f851c16d5ba0c2182edf", NV, "2.14.16"),
            mm("streamline\\sl.common.dll", "bin/x64/sl.common.dll", "38eea3b4209afc455636ea372b5933d65fcc13becec6c84d101dcfc4d8648f75", NV, "2.14.16"),
            mm("streamline\\sl.dlss_g.dll", "bin/x64/sl.dlss_g.dll", "3ed9538df724993bea8a050195a6a78b9c8c8a566d5b05ade477aab3c390e90f", NV, "2.14.16"),
            mm("streamline\\sl.reflex.dll", "bin/x64/sl.reflex.dll", "443577e869352436ff7ec8f4d9c90418d3e95368436ce219261e0f4f07a38122", NV, "2.14.16"),
            mm("streamline\\sl.pcl.dll", "bin/x64/sl.pcl.dll", "5698c38e722318681f215c9fe68e45b9bedd51378acc699d8eee26e961e57770", NV, "2.14.16"),
            mm("streamline\\nvngx_dlssg.dll", "bin/x64/nvngx_dlssg.dll", "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7", NV, "310.9.16.0"),
        ],
        compatibility: "DLSS frame generation and Reflex (profiles 2 and 3): GeForce RTX 40/50, or RTX 20/30 with MFG-Unlocker",
    },
    Pkg {
        id: "mfg",
        title: "Universal MFG-Unlocker 1.7.3",
        publisher: "dashdogy/MFG-Unlocker (third party)",
        required: false,
        source: PkgSource::Archive { url: "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.7.3/MFGUnlocker-v1.7.3.zip", pin: Some("004a22747fd00aa0ea906b5d9a6f2f7ef35578631b7f3849da73cba811cd1222") },
        members: &[mm("mfg\\MFGUnlocker.dll", "MFGUnlocker.dll", "ae31d1d40ad47c017e7a61c94b40ee828475ebc544bf4a84711c70b7fa46db7c", None, "1.7.3.5")],
        compatibility: "loaded only when a profile turns it on (DLSS frame generation on GeForce RTX 20/30); not signed by its author",
    },
    Pkg {
        id: "sdl",
        title: "SDL3 3.4.22",
        publisher: "libsdl-org",
        required: false,
        // the same release, zip and SDL3.dll as the kit's Runtimes\SDL3 (padsdl): one version, one hash
        source: PkgSource::Archive { url: "https://github.com/libsdl-org/SDL/releases/download/release-3.4.22/SDL3-3.4.22-win32-x64.zip", pin: Some(SDL3_ZIP_SHA256) },
        members: &[
            mm("SDL3.dll", "SDL3.dll", SDL3_DLL_SHA256, None, "3.4.22.0"),
            mm("SDL3-LICENSE.txt", "LICENSE.txt", "1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd", None, "3.4.22"),
        ],
        compatibility: "PlayStation controllers; the same SDL3.dll the kit puts in (padsdl), so either side sees the other's copy as its own; another SDL3.dll already there is never replaced",
    },
];

pub fn pkg(id: &str) -> Option<&'static Pkg> {
    PKGS.iter().find(|p| p.id == id)
}

/// Hosts the package downloads (and their redirects) may use: GitHub, its API and file hosts, NuGet.
pub fn pkg_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "github.com" || h == "api.github.com" || h.ends_with(".githubusercontent.com") || h == "api.nuget.org" || h.ends_with(".nuget.org")
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PkgItem {
    pub id: &'static str,
    pub title: &'static str,
    pub publisher: &'static str,
    pub required: bool,
    /// ok (every file is the pinned one), other (every file there, some with another hash: kept),
    /// missing (a file is not there), no_root (no ShieldSix root yet).
    pub status: &'static str,
    pub missing: Vec<&'static str>,
    pub other: Vec<&'static str>,
    pub source_url: &'static str,
    pub compatibility: &'static str,
}

fn source_url(p: &Pkg) -> &'static str {
    match p.source {
        PkgSource::Archive { url, .. } => url,
        PkgSource::Files { base } => base,
    }
}

/// The state of one package in a bin folder, by the hash of each file (`sha` reads one).
pub fn pkg_state(p: &'static Pkg, bin: Option<&Path>, sha: &dyn Fn(&Path) -> Option<String>) -> PkgItem {
    let mut item = PkgItem { id: p.id, title: p.title, publisher: p.publisher, required: p.required, status: "no_root", missing: Vec::new(), other: Vec::new(), source_url: source_url(p), compatibility: p.compatibility };
    let Some(bin) = bin else { return item };
    for m in p.members {
        let f = bin.join(m.dest);
        if !f.is_file() {
            item.missing.push(m.dest);
        } else if !sha(&f).is_some_and(|s| s.eq_ignore_ascii_case(m.sha256)) {
            item.other.push(m.dest);
        }
    }
    item.status = if !item.missing.is_empty() {
        "missing"
    } else if !item.other.is_empty() {
        "other"
    } else {
        "ok"
    };
    item
}

pub fn pkg_status(bin: Option<&Path>) -> Vec<PkgItem> {
    PKGS.iter().map(|p| pkg_state(p, bin, &|f| crate::build_id::sha_cached(f).ok())).collect()
}

/// A file of the record (`SHIELDSIX-RUNTIMES.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecordFile {
    pub path: String,
    pub package: String,
    pub version: String,
    pub origin: String,
    pub sha256: String,
    pub signer: Option<String>,
    pub compatibility: String,
    pub installed_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Record {
    pub files: Vec<RecordFile>,
}

pub fn read_record(root: &Path) -> Record {
    std::fs::read_to_string(root.join(RECORD)).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

fn sha_hex(mut r: impl Read, limit: u64) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        n += k as u64;
        if n > limit {
            return Err("arquivo maior que o limite".into());
        }
        h.update(&buf[..k]);
    }
    Ok(crate::larp::hex(&h.finalize()))
}

/// Network and signature access, given so the tests use fixtures (never the network).
pub struct PkgIo<'a> {
    /// Downloads `url` into the file given; returns its size.
    pub fetch: &'a dyn Fn(&str, &Path) -> Result<u64, String>,
    /// Status and Subject of each file's Authenticode signature, in order.
    pub signatures: &'a dyn Fn(&[PathBuf]) -> Result<Vec<(String, String)>, String>,
}

/// Whether a signature is the publisher's: Status Valid and the signer's O= the one pinned.
pub fn signer_ok(status: &str, subject: &str, want: &str) -> bool {
    status.trim() == "Valid" && subject_attr(subject, "O").is_some_and(|o| o == want)
}

fn stamp_now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Installs the missing files of one package into `root\bin` (see the section's notes). Pure but for
/// `io`. Returns the files put in.
pub fn install_pkg(root: &Path, p: &'static Pkg, io: &PkgIo) -> Result<Vec<RecordFile>, (&'static str, String)> {
    let bin = root.join("bin");
    let state = pkg_state(p, Some(&bin), &|f| std::fs::File::open(f).ok().and_then(|f| sha_hex(f, MAX_PKG_MEMBER).ok()));
    let wanted: Vec<&PkgMember> = p.members.iter().filter(|m| state.missing.contains(&m.dest)).collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let work = root.join(".runtimes-staging").join(p.id);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| ("download_failed", e.to_string()))?;
    let res = (|| {
        let mut staged: Vec<(&PkgMember, PathBuf)> = Vec::new();
        let stage_from = |m: &PkgMember, r: &mut dyn Read| -> Result<PathBuf, (&'static str, String)> {
            let name = Path::new(m.dest).file_name().map(|n| n.to_os_string()).unwrap_or_default();
            let dir = work.join(staged_dir_name(m.dest));
            std::fs::create_dir_all(&dir).map_err(|e| ("download_failed", e.to_string()))?;
            let out = dir.join(name);
            let mut f = std::fs::File::create(&out).map_err(|e| ("download_failed", e.to_string()))?;
            let n = std::io::copy(&mut r.take(MAX_PKG_MEMBER + 1), &mut f).map_err(|e| ("download_failed", e.to_string()))?;
            drop(f);
            if n > MAX_PKG_MEMBER {
                return Err(("bad_size", format!("{}: grande demais", m.dest)));
            }
            let got = sha_hex(std::fs::File::open(&out).map_err(|e| ("download_failed", e.to_string()))?, MAX_PKG_MEMBER).map_err(|e| ("download_failed", e))?;
            if !got.eq_ignore_ascii_case(m.sha256) {
                return Err(("bad_hash", format!("{}: SHA-256 {got}, esperado {}", m.dest, m.sha256.to_ascii_lowercase())));
            }
            Ok(out)
        };
        match p.source {
            PkgSource::Archive { url, pin } => {
                let archive = work.join("download.part");
                let n = (io.fetch)(url, &archive).map_err(|e| ("download_failed", e))?;
                if n > MAX_PKG_DOWNLOAD {
                    return Err(("bad_size", format!("{n} bytes")));
                }
                if let Some(pin) = pin {
                    let got = sha_hex(std::fs::File::open(&archive).map_err(|e| ("download_failed", e.to_string()))?, MAX_PKG_DOWNLOAD).map_err(|e| ("download_failed", e))?;
                    if !got.eq_ignore_ascii_case(pin) {
                        return Err(("bad_hash", format!("arquivo baixado com SHA-256 {got}, esperado {pin}")));
                    }
                }
                let f = std::fs::File::open(&archive).map_err(|e| ("download_failed", e.to_string()))?;
                let mut z = zip::ZipArchive::new(f).map_err(|e| ("download_failed", format!("arquivo invalido: {e}")))?;
                for m in &wanted {
                    let mut e = z.by_name(m.in_archive).map_err(|_| ("download_failed", format!("{} nao esta no arquivo", m.in_archive)))?;
                    let out = stage_from(m, &mut e)?;
                    staged.push((m, out));
                }
            }
            PkgSource::Files { base } => {
                for m in &wanted {
                    let name = Path::new(m.dest).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let tmp = work.join(format!("{name}.download"));
                    (io.fetch)(&format!("{base}/{name}"), &tmp).map_err(|e| ("download_failed", e))?;
                    let out = stage_from(m, &mut std::fs::File::open(&tmp).map_err(|e| ("download_failed", e.to_string()))?)?;
                    let _ = std::fs::remove_file(&tmp);
                    staged.push((m, out));
                }
            }
        }
        // the signer of every file the publisher signs
        let signed: Vec<(&PkgMember, PathBuf)> = staged.iter().filter(|(m, _)| m.signer.is_some()).map(|(m, p)| (*m, p.clone())).collect();
        let mut signers: std::collections::HashMap<&'static str, String> = Default::default();
        if !signed.is_empty() {
            let paths: Vec<PathBuf> = signed.iter().map(|(_, p)| p.clone()).collect();
            let sigs = (io.signatures)(&paths).map_err(|e| ("bad_signature", e))?;
            for ((m, _), (st, subj)) in signed.iter().zip(sigs.iter().chain(std::iter::repeat(&(String::new(), String::new())))) {
                let want = m.signer.unwrap_or("");
                if !signer_ok(st, subj, want) {
                    return Err(("bad_signature", format!("{}: assinatura {} ({}), esperado {want}", m.dest, if st.is_empty() { "ausente" } else { st }, subject_attr(subj, "O").unwrap_or_default())));
                }
                signers.insert(m.dest, want.to_string());
            }
        }
        // into place: never over a file that appeared meanwhile
        let mut put: Vec<PathBuf> = Vec::new();
        let mut done = Vec::new();
        for (m, from) in &staged {
            let dest = bin.join(m.dest);
            if dest.exists() {
                continue;
            }
            if let Some(d) = dest.parent() {
                std::fs::create_dir_all(d).map_err(|e| ("failed", e.to_string()))?;
            }
            if let Err(e) = std::fs::rename(from, &dest) {
                for p in &put {
                    let _ = std::fs::remove_file(p);
                }
                return Err(("failed", format!("{}: {e}", m.dest)));
            }
            put.push(dest);
            done.push(RecordFile {
                path: format!("bin\\{}", m.dest),
                package: p.id.to_string(),
                version: m.version.to_string(),
                origin: match p.source {
                    PkgSource::Archive { url, .. } => format!("{url} ({})", m.in_archive),
                    PkgSource::Files { base } => format!("{base}/{}", Path::new(m.dest).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                },
                sha256: m.sha256.to_ascii_uppercase(),
                signer: signers.get(m.dest).cloned(),
                compatibility: p.compatibility.to_string(),
                installed_at: stamp_now(),
            });
        }
        Ok(done)
    })();
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir(root.join(".runtimes-staging"));
    res
}

/// Two members of one package may share a file name in different folders (nvngx_dlssg.dll): each
/// stages in a folder named after its destination folder.
fn staged_dir_name(dest: &str) -> String {
    Path::new(dest).parent().map(|p| p.to_string_lossy().replace(['\\', '/'], "_")).filter(|s| !s.is_empty()).unwrap_or_else(|| "_".into())
}

/// Adds files to the root's record (one entry per path, the newest wins).
pub fn record_files(root: &Path, files: &[RecordFile]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut r = read_record(root);
    r.files.retain(|f| !files.iter().any(|n| n.path.eq_ignore_ascii_case(&f.path)));
    r.files.extend(files.iter().cloned());
    r.files.sort_by(|a, b| a.path.cmp(&b.path));
    let text = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&root.join(RECORD), text.as_bytes())
}

/// The kit (`<root>\DUKE-LARP-XESS`) stages Intel's DLLs in XeSS\ and XeLL\ by XeSS\MANIFEST.json; the
/// ShieldSix kit package does not carry them (no Intel binary is redistributed), so the ones just
/// downloaded and checked go there, only where missing and only the files that manifest names.
pub fn seed_kit_xess(root: &Path) -> u32 {
    let kit = root.join("DUKE-LARP-XESS");
    let Ok(manifest) = std::fs::read_to_string(kit.join("XeSS").join("MANIFEST.json")) else { return 0 };
    let up = manifest.to_ascii_uppercase();
    let mut n = 0;
    for (name, rel) in [("libxess.dll", "XeSS\\libxess.dll"), ("libxess_fg.dll", "XeSS\\libxess_fg.dll"), ("libxell.dll", "XeLL\\libxell.dll")] {
        let src = root.join("bin").join("xess").join(name);
        let dst = kit.join(rel);
        if dst.exists() || !src.is_file() {
            continue;
        }
        let Some(sha) = std::fs::File::open(&src).ok().and_then(|f| sha_hex(f, MAX_PKG_MEMBER).ok()) else { continue };
        if !up.contains(&sha.to_ascii_uppercase()) {
            continue;
        }
        let tmp = dst.with_extension("dll.part");
        if std::fs::create_dir_all(dst.parent().unwrap_or(&kit)).is_ok() && std::fs::copy(&src, &tmp).is_ok() && std::fs::rename(&tmp, &dst).is_ok() {
            n += 1;
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    n
}

/// Downloads `url` to `dest`; a raw GitHub file that does not come (raw.githubusercontent.com blocked by
/// the provider or its DNS) is asked again through the contents API. The caller checks the SHA-256 and the
/// signature of what came, either way.
fn real_fetch(url: &str, dest: &Path) -> Result<u64, String> {
    match fetch_once(url, dest, false) {
        Ok(n) => Ok(n),
        Err(first) => match crate::update::github_api_raw(url) {
            Some(api) if crate::update::api_allowed(crate::update::API_MIN) => {
                progress_bytes(0, None);
                fetch_once(&api, dest, true).map_err(|second| format!("{first} (outro caminho pelo GitHub: {second})"))
            }
            _ => Err(first),
        },
    }
}

fn fetch_once(url: &str, dest: &Path, api: bool) -> Result<u64, String> {
    let client = crate::update::client_for(Some(Duration::from_secs(900)), pkg_host)?;
    let mut req = client.get(url);
    if api {
        req = req.header("Accept", "application/vnd.github.raw");
    }
    let resp = req.send().map_err(|e| crate::update::net_plain(&e))?;
    if api {
        crate::update::note_api_response(resp.status().as_u16(), resp.headers());
    }
    let host = resp.url().host_str().unwrap_or("").to_string();
    if !pkg_host(&host) || resp.url().scheme() != "https" {
        return Err(format!("host nao permitido: {host}"));
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    if resp.content_length().is_some_and(|n| n > MAX_PKG_DOWNLOAD) {
        return Err("arquivo maior que o esperado".into());
    }
    let f = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut w = Counted { inner: f, total: resp.content_length() };
    progress_bytes(0, w.total);
    let n = std::io::copy(&mut resp.take(MAX_PKG_DOWNLOAD + 1), &mut w).map_err(|e| e.to_string())?;
    w.inner.flush().map_err(|e| e.to_string())?;
    Ok(n)
}

/// A file being downloaded that tells [`PKG_PROGRESS`] how far it got.
struct Counted {
    inner: std::fs::File,
    total: Option<u64>,
}

impl Write for Counted {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        if let Ok(mut g) = PKG_PROGRESS.lock() {
            if let Some(p) = g.as_mut() {
                p.done += n as u64;
                p.total = self.total;
            }
        }
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// The package being downloaded now (first-run screen polls it for its bar).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct PkgProgress {
    pub id: String,
    pub done: u64,
    pub total: Option<u64>,
}

static PKG_PROGRESS: std::sync::Mutex<Option<PkgProgress>> = std::sync::Mutex::new(None);

fn progress_bytes(done: u64, total: Option<u64>) {
    if let Ok(mut g) = PKG_PROGRESS.lock() {
        if let Some(p) = g.as_mut() {
            p.done = done;
            p.total = total;
        }
    }
}

/// What is being downloaded now (None when nothing is).
pub fn pkg_progress() -> Option<PkgProgress> {
    PKG_PROGRESS.lock().ok().and_then(|g| g.clone())
}

/// Get-AuthenticodeSignature on several files at once (paths in an environment variable, never in
/// the command text): one "Status<TAB>Subject" line each, in order.
fn real_signatures(files: &[PathBuf]) -> Result<Vec<(String, String)>, String> {
    use std::os::windows::process::CommandExt;
    let ps = system32().join(r"WindowsPowerShell\v1.0\powershell.exe");
    let list = files.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("|");
    let script = "foreach ($f in ($env:SHIELDSIX_RT_FILES -split '\\|')) { $s = Get-AuthenticodeSignature -LiteralPath $f; \
        [Console]::Out.WriteLine(([string]$s.Status) + \"`t\" + ([string]$s.SignerCertificate.Subject)) }";
    let out = std::process::Command::new(ps)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("SHIELDSIX_RT_FILES", list)
        .creation_flags(crate::larp::CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("PowerShell nao abriu: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Vec<(String, String)> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let (a, b) = l.split_once('\t').unwrap_or((l, ""));
        (a.trim().to_string(), b.trim().to_string())
    }).collect();
    if v.len() != files.len() {
        return Err(format!("a conferencia de assinatura leu {} de {} arquivos", v.len(), files.len()));
    }
    Ok(v)
}

/// Installs packages into the ShieldSix root (user click only, after consent), one after another;
/// the record is updated and the kit's XeSS staging seeded. `ids` empty: every required one missing.
fn install_pkgs(root: &Path, ids: &[&'static Pkg], held: bool) -> Vec<Outcome> {
    let io = PkgIo { fetch: &real_fetch, signatures: &real_signatures };
    ids.iter()
        .map(|p| {
            if !held {
                return outcome(p.id, false, "busy", None, false);
            }
            if crate::kit::game_running() {
                return outcome(p.id, false, "game_running", None, false);
            }
            if let Ok(mut g) = PKG_PROGRESS.lock() {
                *g = Some(PkgProgress { id: p.id.to_string(), done: 0, total: None });
            }
            let r = install_pkg(root, p, &io);
            if let Ok(mut g) = PKG_PROGRESS.lock() {
                *g = None;
            }
            match r {
                Ok(files) if files.is_empty() => {
                    if p.id == "xess" {
                        // a seed that did not happen before (only where missing, only the manifest's files)
                        seed_kit_xess(root);
                    }
                    outcome(p.id, true, "already", None, false)
                }
                Ok(files) => {
                    let rec = record_files(root, &files);
                    if p.id == "xess" {
                        seed_kit_xess(root);
                    }
                    outcome(p.id, true, "done", rec.err(), false)
                }
                Err((code, detail)) => outcome(p.id, false, code, Some(detail), false),
            }
        })
        .collect()
}

/// The packages asked for (empty: every required one with a file missing), one install at a time.
pub fn pkg_install(root: &Path, ids: &[String]) -> Vec<Outcome> {
    let bin = root.join("bin");
    let wanted: Vec<&'static Pkg> = if ids.is_empty() {
        pkg_status(Some(&bin)).iter().filter(|i| i.required && i.status == "missing").filter_map(|i| pkg(i.id)).collect()
    } else {
        ids.iter().filter_map(|id| pkg(id)).collect()
    };
    let mut out: Vec<Outcome> = ids.iter().filter(|id| pkg(id).is_none()).map(|id| outcome(id, false, "unknown", None, false)).collect();
    let held = INSTALLING.try_lock();
    let ok = held.is_ok() || matches!(held, Err(std::sync::TryLockError::Poisoned(_)));
    out.extend(install_pkgs(root, &wanted, ok));
    if reregister_kit(&out, intel_pair_missing(root)) {
        // the Intel pair reaches bin\mfg\RTXMFG-XeSS only through duke install: again, now that it came
        let _ = crate::kit::register(&crate::larp::Larp { root: root.to_path_buf() }, true, true);
    }
    out
}

/// The MFG Unlocker is in and the kit has Intel's pair staged, but the pair is not beside the
/// unlocker (bin\mfg\RTXMFG-XeSS\): a duke install would copy it.
pub fn intel_pair_missing(root: &Path) -> bool {
    let kit = root.join("DUKE-LARP-XESS");
    let pair = root.join("bin").join("mfg").join("RTXMFG-XeSS");
    root.join("bin").join("mfg").join("MFGUnlocker.dll").is_file()
        && kit.join("XeSS").join("libxess_fg.dll").is_file()
        && kit.join("XeLL").join("libxell.dll").is_file()
        && !(pair.join("libxess_fg.dll").is_file() && pair.join("libxell.dll").is_file())
}

/// A package the kit's install copies from (Intel XeSS, the MFG Unlocker) went in now, or is there
/// (`already`) while the Intel pair is still missing beside the unlocker. Pure.
pub fn reregister_kit(out: &[Outcome], pair_missing: bool) -> bool {
    out.iter().any(|o| o.ok && (o.code == "done" || (pair_missing && o.code == "already")) && (o.id == "xess" || o.id == "mfg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kit_registers_again_only_after_xess_or_mfg_went_in() {
        let o = |id: &str, ok: bool, code: &'static str| outcome(id, ok, code, None, false);
        assert!(reregister_kit(&[o("dlss", true, "done"), o("xess", true, "done")], false));
        assert!(reregister_kit(&[o("mfg", true, "done")], false));
        // already there, failed, or another package: nothing new for the kit to copy
        assert!(!reregister_kit(&[o("xess", true, "already"), o("mfg", false, "download_failed")], false));
        assert!(!reregister_kit(&[o("dlss", true, "done"), o("fsr", true, "done")], false));
        assert!(!reregister_kit(&[], false));
        // already there but the Intel pair never reached the unlocker: install again
        assert!(reregister_kit(&[o("xess", true, "already")], true));
        assert!(reregister_kit(&[o("mfg", true, "already")], true));
        assert!(!reregister_kit(&[o("dlss", true, "already"), o("xess", false, "busy")], true));
    }

    #[test]
    fn the_intel_pair_is_missing_only_with_the_unlocker_and_the_kit_staged() {
        let d = std::env::temp_dir().join(format!("shieldsix-pair-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |rel: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        assert!(!intel_pair_missing(&d));
        put("bin/mfg/MFGUnlocker.dll");
        // nothing staged in the kit: an install would copy nothing
        assert!(!intel_pair_missing(&d));
        put("DUKE-LARP-XESS/XeSS/libxess_fg.dll");
        put("DUKE-LARP-XESS/XeLL/libxell.dll");
        assert!(intel_pair_missing(&d));
        put("bin/mfg/RTXMFG-XeSS/libxess_fg.dll");
        assert!(intel_pair_missing(&d));
        put("bin/mfg/RTXMFG-XeSS/libxell.dll");
        assert!(!intel_pair_missing(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_unlocker_xemfg_needs_the_mfg_package_not_only_xess() {
        // RTX 40/50 without the external MFG Unlocker: profiles 5 and 6 miss xemfg_unlocker and
        // xess_runtime. Intel XeSS already in bin\xess and staged in the kit.
        let d = std::env::temp_dir().join(format!("shieldsix-xemfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |rel: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        put("bin/xess/libxess_fg.dll");
        put("bin/xess/libxell.dll");
        put("DUKE-LARP-XESS/XeSS/libxess_fg.dll");
        put("DUKE-LARP-XESS/XeLL/libxell.dll");
        let o = |id: &str, code: &'static str| outcome(id, true, code, None, false);
        // the bug: Baixar asked only for xess, which was already there (ok, "already"); without the
        // unlocker the kit never copies the pair to bin\mfg\RTXMFG-XeSS, and nothing changes
        assert!(!intel_pair_missing(&d));
        assert!(!reregister_kit(&[o("xess", "already")], intel_pair_missing(&d)));
        // the fix: Baixar asks for mfg too; once MFGUnlocker.dll went in, the kit registers again
        // (duke install copies the pair beside the unlocker) and xemfg_unlocker + xess_runtime hold
        put("bin/mfg/MFGUnlocker.dll");
        assert!(pkg("mfg").is_some_and(|p| p.members.iter().any(|m| m.dest == "mfg\\MFGUnlocker.dll")));
        assert!(intel_pair_missing(&d));
        assert!(reregister_kit(&[o("mfg", "done"), o("xess", "already")], intel_pair_missing(&d)));
        // mfg already there from an earlier click, pair still missing: registers again as well
        assert!(reregister_kit(&[o("mfg", "already"), o("xess", "already")], intel_pair_missing(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v14.51.36247.00"), Some(vec![14, 51, 36247, 0]));
        assert_eq!(parse_version("10.0.26100.1 (WinBuild.160101.0800)"), Some(vec![10, 0, 26100, 1]));
        assert_eq!(parse_version("158.0.4370.61"), Some(vec![158, 0, 4370, 61]));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2.3.4.5"), None);
        assert!(version_at_least("14.44.35211.0", "14.44"));
        assert!(version_at_least("14.51.36247.0", VC_MIN));
        assert!(version_at_least("14.44", "14.44.0.0"));
        assert!(!version_at_least("14.42.34433.0", VC_MIN));
        assert!(!version_at_least("14.9.0.0", "14.44"));
        assert!(!version_at_least("x", "14.44"));
        assert!(version_at_least("100.0", "99.9.9.9"));
    }

    #[test]
    fn lowest_and_highest() {
        let l = lowest(&[Some("14.51.36247.0".into()), Some("14.50.35719.0".into()), Some("14.51.1.0".into())]);
        assert_eq!(l.as_deref(), Some("14.50.35719.0"));
        assert_eq!(lowest(&[Some("14.50.0.0".into()), None]), None);
        assert_eq!(lowest(&[]), None);
        assert_eq!(highest(["14.44.35211.0".to_string(), "14.51.36247.0".to_string()].into_iter()).as_deref(), Some("14.51.36247.0"));
    }

    #[test]
    fn vc_registry_values() {
        // the real values of this PC's 64-bit view
        assert_eq!(vc_from_registry(Some(1), [Some(14), Some(51), Some(36247), Some(0)], Some("v14.51.36247.00")).as_deref(), Some("14.51.36247.0"));
        assert_eq!(vc_from_registry(Some(1), [None, None, None, None], Some("v14.44.35211.00")).as_deref(), Some("14.44.35211.0"));
        assert_eq!(vc_from_registry(Some(0), [Some(14), Some(51), Some(1), Some(0)], None), None);
        assert_eq!(vc_from_registry(None, [Some(14), Some(51), Some(1), Some(0)], None), None);
        // files are what the loader opens: no files, no runtime, whatever the registry says
        assert_eq!(vc_installed(false, None, Some("14.51.0.0".into())), None);
        assert_eq!(vc_installed(true, Some("14.50.1.0".into()), Some("14.51.0.0".into())).as_deref(), Some("14.50.1.0"));
        assert_eq!(vc_installed(true, None, Some("14.51.0.0".into())).as_deref(), Some("14.51.0.0"));
    }

    #[test]
    fn webview_pv_values() {
        assert_eq!(webview_pv(Some("158.0.4370.61")).as_deref(), Some("158.0.4370.61"));
        assert_eq!(webview_pv(Some("0.0.0.0")), None);
        assert_eq!(webview_pv(Some("")), None);
        assert_eq!(webview_pv(None), None);
    }

    #[test]
    fn classify_states() {
        assert_eq!(classify(Some("14.51.36247.0"), None, Some(VC_MIN)), "ok");
        assert_eq!(classify(Some("14.38.0.0"), Some("14.50.35719.0"), Some(VC_MIN)), "bundled");
        assert_eq!(classify(None, Some("14.50.35719.0"), Some(VC_MIN)), "bundled");
        assert_eq!(classify(Some("14.38.0.0"), Some("14.30.0.0"), Some(VC_MIN)), "old");
        assert_eq!(classify(None, Some("14.30.0.0"), Some(VC_MIN)), "missing");
        assert_eq!(classify(None, None, Some(VC_MIN)), "missing");
        assert_eq!(classify(Some("1.0.0.0"), None, None), "ok");
        assert_eq!(classify(None, None, None), "missing");
    }

    fn it(id: &'static str, required: bool, status: &'static str) -> Item {
        Item { id, required, needed_by: "larp", status, installed: None, min: None, bundled: None, source_url: "", publisher: PUBLISHER, file: "", can_install: status != "ok" }
    }

    #[test]
    fn counts_and_missing_list() {
        let items = vec![it("vcredist", true, "bundled"), it("webview2", true, "ok")];
        assert_eq!(count_missing_required(&items), 0);
        assert!(missing_ids(&items).is_empty());
        let items = vec![it("vcredist", true, "old"), it("webview2", true, "missing"), it("x", false, "missing")];
        assert_eq!(count_missing_required(&items), 2);
        assert_eq!(missing_ids(&items), vec!["vcredist", "webview2", "x"]);
    }

    #[test]
    fn only_microsoft_hosts() {
        for h in ["aka.ms", "AKA.MS", "download.visualstudio.microsoft.com", "go.microsoft.com", "msedge.sf.dl.delivery.mp.microsoft.com", "microsoft.com"] {
            assert!(microsoft_host(h), "{h}");
        }
        for h in ["evilmicrosoft.com", "microsoft.com.evil.net", "aka.ms.evil.net", "github.com", "", "microsoft.co"] {
            assert!(!microsoft_host(h), "{h}");
        }
        for d in DEFS {
            let host = d.url.trim_start_matches("https://").split(['/', '?']).next().unwrap();
            assert!(d.url.starts_with("https://") && microsoft_host(host), "{}", d.url);
        }
    }

    #[test]
    fn signature_decision() {
        let ms = "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US";
        assert_eq!(check_signature("Valid", ms), Signature::Ok);
        assert_eq!(check_signature(" Valid\r", ms), Signature::Ok);
        assert!(matches!(check_signature("HashMismatch", ms), Signature::Invalid(_)));
        assert!(matches!(check_signature("NotSigned", ""), Signature::Invalid(_)));
        assert!(matches!(check_signature("", ""), Signature::Invalid(_)));
        assert!(matches!(check_signature("Valid", "CN=Evil Corp, O=Evil Corp, C=US"), Signature::WrongPublisher(_)));
        // a CN that only contains the name does not pass, nor O alone
        assert!(matches!(check_signature("Valid", "CN=\"Microsoft Corporation, fake\", O=Microsoft Corporation"), Signature::WrongPublisher(_)));
        assert!(matches!(check_signature("Valid", "CN=Someone, O=Microsoft Corporation"), Signature::WrongPublisher(_)));
        assert_eq!(subject_attr("CN=\"A, B\", O=C", "CN").as_deref(), Some("A, B"));
        assert_eq!(subject_attr("cn=x", "CN").as_deref(), Some("x"));
        assert_eq!(subject_attr("O=x", "CN"), None);
        assert_eq!(parse_signature_output("Valid\r\nCN=Microsoft Corporation, O=Microsoft Corporation\r\n"), ("Valid".to_string(), "CN=Microsoft Corporation, O=Microsoft Corporation".to_string()));
        assert_eq!(parse_signature_output(""), (String::new(), String::new()));
    }

    #[test]
    fn exit_codes() {
        assert_eq!(map_exit(0), (true, "done", false));
        assert_eq!(map_exit(3010), (true, "reboot", true));
        assert_eq!(map_exit(1641), (true, "reboot", true));
        assert_eq!(map_exit(1638), (true, "already", false));
        assert_eq!(map_exit(1602), (false, "cancelled", false));
        assert_eq!(map_exit(1223), (false, "cancelled", false));
        assert_eq!(map_exit(1618), (false, "in_progress", false));
        assert_eq!(map_exit(5100), (false, "unsupported_os", false));
        assert_eq!(map_exit(0x8007_0005), (false, "failed", false));
        assert_eq!(map_exit(1), (false, "failed", false));
    }

    #[test]
    fn sizes_and_defs() {
        let vc = def("vcredist").unwrap();
        assert!(size_ok(vc, 25 * 1024 * 1024));
        assert!(!size_ok(vc, 1024));
        assert!(!size_ok(vc, 200 * 1024 * 1024));
        let wv = def("webview2").unwrap();
        assert!(size_ok(wv, 1_700_000));
        assert!(!size_ok(wv, 100));
        assert_eq!(vc.args, &["/install", "/quiet", "/norestart"]);
        assert!(def("directx").is_none());
        // only what LARP, the kit or the launcher needs
        assert_eq!(DEFS.iter().map(|d| d.id).collect::<Vec<_>>(), vec!["vcredist", "webview2"]);
    }

    /// The file checked is the file run: while the lock is held nobody can write, replace, rename
    /// or delete it, nor rename its folder; reading it (signature check, the loader) still works.
    #[test]
    fn locked_installer_cannot_be_swapped() {
        let dir = std::env::temp_dir().join(format!("ss-rt-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("setup.exe");
        std::fs::write(&f, b"MZ signed").unwrap();
        let lock = lock_for_exec(&f).unwrap();
        assert!(std::fs::OpenOptions::new().write(true).open(&f).is_err(), "write");
        assert!(std::fs::remove_file(&f).is_err(), "delete");
        assert!(std::fs::rename(&f, dir.join("other.exe")).is_err(), "rename");
        let moved = dir.with_extension("moved");
        assert!(std::fs::rename(&dir, &moved).is_err(), "folder rename");
        assert_eq!(std::fs::read(&f).unwrap(), b"MZ signed");
        drop(lock);
        // a locked program still starts, and its signature can still be read
        let exe = dir.join("whoami.exe");
        std::fs::copy(system32().join("whoami.exe"), &exe).unwrap();
        let lock = lock_for_exec(&exe).unwrap();
        let st = std::process::Command::new(&exe).output().unwrap();
        assert!(st.status.success());
        let (status, _) = read_signature(&exe).unwrap();
        assert_eq!(status, "Valid");
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&moved);
    }

    /// A lock left poisoned by a panic is not "busy" forever (install takes it over).
    #[test]
    fn poisoned_install_lock_is_not_busy() {
        let m: &'static Mutex<()> = Box::leak(Box::new(Mutex::new(())));
        assert!(!held_elsewhere(m));
        let _ = std::thread::spawn(move || {
            let _g = m.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert!(m.is_poisoned());
        assert!(!held_elsewhere(m));
        let g = m.lock();
        assert!(held_elsewhere(m));
        drop(g);
    }

    /// Detection on this PC: reads only, never installs. Whatever it finds, the shape holds.
    #[test]
    fn detection_reads_only() {
        let s = status(None);
        // cargo test --lib runtimes -- --nocapture shows what this PC has
        eprintln!("runtimes on this PC: {:#?}", s.items);
        assert_eq!(s.items.len(), DEFS.len());
        for i in &s.items {
            assert!(["ok", "bundled", "old", "missing"].contains(&i.status));
            assert_eq!(i.can_install, i.status != "ok");
            if let Some(v) = &i.installed {
                assert!(parse_version(v).is_some(), "{v}");
            }
        }
    }

    // ---- runtime packages: fixtures only, never the network

    const CORE: &[u8] = b"core dll bytes";
    const CORE_SHA: &str = "e7cff8503ee67080d0a3eb1105def95c82ac86de1127df3593c6ef9cb0eaf83c";
    const LIC: &[u8] = b"license text";
    const LIC_SHA: &str = "086ef1421303f033b3b925a9c783576ff65dc9d44a1aeadbd5fac5e61953ca26";
    const DLSS: &[u8] = b"dlss bytes";
    const DLSS_SHA: &str = "c8175d2bc08acfac0857bd7338cff5e4c4e6a7b2b02fda8a6b9c0b29fde3bac6";

    static FAKE_ARCHIVE: Pkg = Pkg {
        id: "fake",
        title: "Fake",
        publisher: "Test",
        required: true,
        source: PkgSource::Archive { url: "https://github.com/x/y/fake.zip", pin: None },
        members: &[
            PkgMember { dest: "D3D12\\D3D12Core.dll", in_archive: "build/native/bin/x64/D3D12Core.dll", sha256: CORE_SHA, signer: Some("Microsoft Corporation"), version: "1" },
            PkgMember { dest: "D3D12\\LICENSE.txt", in_archive: "LICENSE.txt", sha256: LIC_SHA, signer: None, version: "1" },
        ],
        compatibility: "test",
    };
    static FAKE_FILES: Pkg = Pkg {
        id: "fakefiles",
        title: "Fake files",
        publisher: "Test",
        required: true,
        source: PkgSource::Files { base: "https://github.com/x/raw" },
        members: &[PkgMember { dest: "dlss\\nvngx_dlss.dll", in_archive: "", sha256: DLSS_SHA, signer: Some("NVIDIA Corporation"), version: "1" }],
        compatibility: "test",
    };

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ss-pkg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    fn signed_by(org: &'static str) -> impl Fn(&[PathBuf]) -> Result<Vec<(String, String)>, String> {
        move |f: &[PathBuf]| Ok(f.iter().map(|_| ("Valid".to_string(), format!("CN={org}, O={org}, C=US"))).collect())
    }

    #[test]
    fn pkg_installs_checked_files_and_records_them() {
        use sha2::Digest as _;
        let root = tmp("ok");
        let fixture = root.join("fixture.zip");
        zip_of(&fixture, &[("build/native/bin/x64/D3D12Core.dll", CORE), ("LICENSE.txt", LIC), ("other.txt", b"x")]);
        let fetch = |url: &str, dest: &Path| -> Result<u64, String> {
            assert!(pkg_host(&url[8..url[8..].find('/').unwrap() + 8]));
            std::fs::copy(&fixture, dest).map_err(|e| e.to_string())
        };
        let sig = signed_by("Microsoft Corporation");
        let io = PkgIo { fetch: &fetch, signatures: &sig };
        let files = install_pkg(&root, &FAKE_ARCHIVE, &io).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(std::fs::read(root.join("bin\\D3D12\\D3D12Core.dll")).unwrap(), CORE);
        assert_eq!(files[0].signer.as_deref(), Some("Microsoft Corporation"));
        assert!(files[0].origin.contains("fake.zip") && files[0].sha256 == CORE_SHA.to_uppercase());
        record_files(&root, &files).unwrap();
        assert_eq!(read_record(&root).files.len(), 2);
        assert!(!root.join(".runtimes-staging").exists());
        // all there: nothing fetched again
        let never = |_: &str, _: &Path| -> Result<u64, String> { panic!("no download when all is there") };
        assert!(install_pkg(&root, &FAKE_ARCHIVE, &PkgIo { fetch: &never, signatures: &sig }).unwrap().is_empty());
        assert_eq!(pkg_state(&FAKE_ARCHIVE, Some(&root.join("bin")), &|f| std::fs::read(f).ok().map(|b| crate::larp::hex(&sha2::Sha256::digest(&b)))).status, "ok");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pkg_refuses_a_bad_hash_a_bad_signer_and_keeps_other_files() {
        use sha2::Digest as _;
        let root = tmp("bad");
        // tampered member: refused, nothing put in place
        let fixture = root.join("fixture.zip");
        zip_of(&fixture, &[("build/native/bin/x64/D3D12Core.dll", b"evil"), ("LICENSE.txt", LIC)]);
        let fetch = |_: &str, dest: &Path| std::fs::copy(&fixture, dest).map_err(|e| e.to_string());
        let sig = signed_by("Microsoft Corporation");
        let e = install_pkg(&root, &FAKE_ARCHIVE, &PkgIo { fetch: &fetch, signatures: &sig }).unwrap_err();
        assert_eq!(e.0, "bad_hash");
        assert!(!root.join("bin\\D3D12").exists());
        // right bytes, wrong signer: refused
        zip_of(&fixture, &[("build/native/bin/x64/D3D12Core.dll", CORE), ("LICENSE.txt", LIC)]);
        let wrong = signed_by("Someone Else");
        assert_eq!(install_pkg(&root, &FAKE_ARCHIVE, &PkgIo { fetch: &fetch, signatures: &wrong }).unwrap_err().0, "bad_signature");
        let unsigned = |f: &[PathBuf]| -> Result<Vec<(String, String)>, String> { Ok(f.iter().map(|_| ("NotSigned".to_string(), String::new())).collect()) };
        assert_eq!(install_pkg(&root, &FAKE_ARCHIVE, &PkgIo { fetch: &fetch, signatures: &unsigned }).unwrap_err().0, "bad_signature");
        assert!(!root.join("bin\\D3D12\\D3D12Core.dll").exists());
        // a DLL already there with another hash (newer, the user's): never overwritten, status "other"
        std::fs::create_dir_all(root.join("bin\\D3D12")).unwrap();
        std::fs::write(root.join("bin\\D3D12\\D3D12Core.dll"), b"newer agility").unwrap();
        let files = install_pkg(&root, &FAKE_ARCHIVE, &PkgIo { fetch: &fetch, signatures: &sig }).unwrap();
        assert_eq!(files.len(), 1, "only the missing LICENSE");
        assert_eq!(std::fs::read(root.join("bin\\D3D12\\D3D12Core.dll")).unwrap(), b"newer agility");
        let st = pkg_state(&FAKE_ARCHIVE, Some(&root.join("bin")), &|f| std::fs::read(f).ok().map(|b| crate::larp::hex(&sha2::Sha256::digest(&b))));
        assert_eq!(st.status, "other");
        assert_eq!(pkg_state(&FAKE_ARCHIVE, None, &|_| None).status, "no_root");
        // a failed download leaves nothing
        let fail = |_: &str, _: &Path| -> Result<u64, String> { Err("offline".into()) };
        assert_eq!(install_pkg(&root, &FAKE_FILES, &PkgIo { fetch: &fail, signatures: &sig }).unwrap_err().0, "download_failed");
        assert!(!root.join("bin\\dlss").exists() && !root.join(".runtimes-staging").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pkg_files_source_fetches_each_file_by_name() {
        let root = tmp("files");
        let fetch = |url: &str, dest: &Path| -> Result<u64, String> {
            assert_eq!(url, "https://github.com/x/raw/nvngx_dlss.dll");
            std::fs::write(dest, DLSS).map(|_| DLSS.len() as u64).map_err(|e| e.to_string())
        };
        let sig = signed_by("NVIDIA Corporation");
        let files = install_pkg(&root, &FAKE_FILES, &PkgIo { fetch: &fetch, signatures: &sig }).unwrap();
        assert_eq!(files[0].path, "bin\\dlss\\nvngx_dlss.dll");
        assert_eq!(std::fs::read(root.join("bin\\dlss\\nvngx_dlss.dll")).unwrap(), DLSS);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pkg_table_is_pinned_and_hosts_are_publishers() {
        for p in PKGS {
            for m in p.members {
                assert_eq!(m.sha256.len(), 64, "{}", m.dest);
                assert!(!m.dest.starts_with('\\') && !m.dest.contains(".."));
            }
            let url = source_url(p);
            assert!(url.starts_with("https://"));
            let host = &url[8..8 + url[8..].find('/').unwrap()];
            assert!(pkg_host(host), "{host}");
        }
        assert!(["agility", "dlss", "fsr", "xess"].iter().all(|id| pkg(id).is_some_and(|p| p.required)));
        assert!(!pkg_host("evil.com") && !pkg_host("github.com.evil.com") && pkg_host("objects.githubusercontent.com"));
        assert!(signer_ok("Valid", "CN=NVIDIA Corporation, OU=x, O=NVIDIA Corporation, C=US", "NVIDIA Corporation"));
        assert!(!signer_ok("HashMismatch", "CN=NVIDIA Corporation, O=NVIDIA Corporation", "NVIDIA Corporation"));
    }

    #[test]
    fn dlss_int8_is_opt_in_and_keeps_its_proxy_private() {
        let package = pkg("dlss-int8").unwrap();
        assert!(!package.required);
        assert!(matches!(package.source, PkgSource::Archive { pin: Some(_), .. }));
        assert!(package.members.iter().all(|member| member.dest.starts_with("dlss-int8\\")));
        assert!(package.members.iter().any(|member| {
            member.in_archive == "version.dll" && member.dest == "dlss-int8\\dlssg_sm86.dll"
        }));
    }

    #[test]
    fn the_optional_sdl3_is_the_kits_sdl3() {
        // the kit's Runtimes\SDL3 (padsdl) puts this SDL3.dll in bin\: with another version here each
        // side would see the other's file as foreign and never install over it
        let p = pkg("sdl").unwrap();
        assert!(matches!(p.source, PkgSource::Archive { url, pin: Some(pin) } if url.contains("release-3.4.22/SDL3-3.4.22-win32-x64.zip") && pin == SDL3_ZIP_SHA256));
        let dll = p.members.iter().find(|m| m.dest == "SDL3.dll").unwrap();
        assert_eq!((dll.sha256, dll.version), (SDL3_DLL_SHA256, "3.4.22.0"));
        assert!(p.title.contains("3.4.22") && !p.required);
        for h in [SDL3_ZIP_SHA256, SDL3_DLL_SHA256] {
            assert!(h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        }
    }
}
