//! What ended a run that went badly: read when the game closes, kept as a small text report.
//!
//! LARP 1.3.0 appends every unhandled exception, panic and host GPU failure to
//! `<data>\<TITLEID as 8 hex>\crashes.log` (`apps/larp/src/run.rs`: `log_crashes_to(temp.with_file_name("crashes.log"))`,
//! the title's temp folder being `data\<TITLEID>\temp`). Each record is
//! `unix time <secs>, process <pid>` then the report, whose first line names it:
//! `larp: unhandled exception 0xc0000005 at larp.exe+0x23cf683 (write 0x0: ...)`,
//! `larp: panic on thread "x": ...`, or a host failure's own text (`crates/larp-loader/src/crash.rs`).
//! bin\launch.ps1 waits for larp.exe and exits with its exit code.
//!
//! A run ended badly when a crash record is newer than its start, or the exit code is not 0. Then a
//! report goes to `%LOCALAPPDATA%\ShieldSix\sessions\crash-reports\<yyyymmdd-hhmmss>.txt`: what ended
//! the run, where (module+offset), when, the profile, and the last lines of logs\play.log with the
//! owner's folder and user name taken out. A game that stays alive after its window is gone gets a
//! report too ("headless"). Clean exits leave nothing.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use serde::Serialize;

use crate::larp::Larp;

/// Lines of play.log kept in a report.
pub const LOG_LINES: usize = 60;
const CRASH_LOG: &str = "crashes.log";
const DIR: &str = "crash-reports";

/// One record of a crashes.log.
#[derive(Debug, Clone, PartialEq)]
pub struct CrashRecord {
    pub unix: i64,
    pub pid: u32,
    /// "exception", "panic" or "other".
    pub kind: &'static str,
    /// The first line of the report (`larp: unhandled exception ...`).
    pub head: String,
    /// The exception code, `0xc0000005` (exceptions only).
    pub code: Option<String>,
    /// Module and offset, `larp.exe+0x23cf683`, when the report names one.
    pub location: Option<String>,
    /// The whole record, header line excluded.
    pub text: String,
}

fn header(line: &str) -> Option<(i64, u32)> {
    let rest = line.trim().strip_prefix("unix time ")?;
    let (secs, pid) = rest.split_once(", process ")?;
    Some((secs.trim().parse().ok()?, pid.trim().parse().ok()?))
}

/// The `module+0xoffset` token of a report's first line (after " at ").
fn location_of(head: &str) -> Option<String> {
    let (_, after) = head.split_once(" at ")?;
    let tok: String = after.chars().take_while(|c| !c.is_whitespace() && *c != '(').collect();
    let (module, off) = tok.split_once('+')?;
    (!module.is_empty() && off.starts_with("0x") && off.len() > 2).then_some(tok)
}

fn code_of(head: &str) -> Option<String> {
    let (_, after) = head.split_once("exception ")?;
    let tok: String = after.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    (tok.starts_with("0x") && tok.len() > 2 && tok[2..].bytes().all(|b| b.is_ascii_hexdigit())).then(|| tok.to_ascii_lowercase())
}

/// Every record of a crashes.log, in file order.
pub fn parse(text: &str) -> Vec<CrashRecord> {
    let mut out = Vec::new();
    let mut cur: Option<(i64, u32, Vec<&str>)> = None;
    fn close(c: Option<(i64, u32, Vec<&str>)>, out: &mut Vec<CrashRecord>) {
        if let Some((unix, pid, lines)) = c {
            let body = lines.join("\n").trim_end().to_string();
            let head = lines.iter().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string()).unwrap_or_default();
            let kind = if head.starts_with("larp: panic") {
                "panic"
            } else if head.contains("exception") && head.starts_with("larp:") {
                "exception"
            } else {
                "other"
            };
            out.push(CrashRecord { unix, pid, kind, code: code_of(&head), location: location_of(&head), head, text: body });
        }
    }
    for l in text.lines() {
        if let Some((unix, pid)) = header(l) {
            close(cur.take(), &mut out);
            cur = Some((unix, pid, Vec::new()));
        } else if let Some((_, _, lines)) = cur.as_mut() {
            lines.push(l.trim_end_matches('\r'));
        }
    }
    close(cur, &mut out);
    out
}

/// The newest crash record LARP wrote at or after `since` (unix seconds), in any title's crashes.log.
pub fn latest_since(larp: &Larp, since: i64) -> Option<CrashRecord> {
    let data = crate::saves::data_root(larp);
    crate::saves::titles(&data)
        .into_iter()
        .filter_map(|t| std::fs::read_to_string(data.join(t).join(CRASH_LOG)).ok())
        .flat_map(|text| parse(&text))
        .filter(|r| r.unix >= since)
        .max_by_key(|r| r.unix)
}

// ------------------------------------------------------------------ no personal folders

pub(crate) fn replace_ci(s: &str, what: &str, with: &str) -> String {
    if what.is_empty() {
        return s.to_string();
    }
    let low = s.to_lowercase();
    let w = what.to_lowercase();
    // lowercasing may change lengths outside ASCII: then only exact matches are replaced
    if low.len() != s.len() {
        return s.replace(what, with);
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(at) = low[i..].find(&w) {
        out.push_str(&s[i..i + at]);
        out.push_str(with);
        i += at + w.len();
    }
    out.push_str(&s[i..]);
    out
}

/// The text without the owner's home folder (becomes `%USERPROFILE%`, both slash kinds) and without
/// the Windows user name anywhere else (becomes `<user>`). Names shorter than 3 letters are left (too
/// many false hits).
pub fn scrub(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut s = text.to_string();
    if let Some(h) = home.map(|h| h.trim().trim_end_matches(['\\', '/'])).filter(|h| h.len() > 3) {
        s = replace_ci(&s, h, "%USERPROFILE%");
        s = replace_ci(&s, &h.replace('\\', "/"), "%USERPROFILE%");
    }
    if let Some(u) = user.map(str::trim).filter(|u| u.chars().count() >= 3) {
        s = replace_ci(&s, u, "<user>");
    }
    s
}

// ------------------------------------------------------------------ report

/// What the screen shows after a bad end (the full text is in the report file).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CrashBrief {
    /// The report's file name without .txt (yyyymmdd-hhmmss).
    pub id: String,
    /// "crash" (crash record), "exit" (non-zero exit code only), "headless" (alive without a window).
    pub kind: String,
    /// Exception code from the crash record (`0xc0000005`) or the exit code as hex for NTSTATUS values.
    pub code: Option<String>,
    /// Module and offset (`larp.exe+0x23cf683`).
    pub location: Option<String>,
    pub exit_code: Option<i32>,
    /// Local time, yyyy-mm-ddThh:mm:ss.
    pub at: String,
    /// The crash record's first line, scrubbed (panic text, host failure).
    pub head: Option<String>,
    /// A known cause with a next step (`pagefile`, `d3d12_runtime`): [`hint_for`].
    pub hint: Option<&'static str>,
}

/// A known cause in the crash record or play.log, with a concrete next step on the screen
/// (VODKA 0.5.5 launcher process.rs hints, V18-04/V20-02):
/// - `pagefile`: Windows error 1455 or 1450 (paging file too small / no system resources). The
///   title's memory section is charged to the commit limit at once (LARP larp-hle xmem.rs:1020-1024),
///   so a small or fixed pagefile ends the run; the fix is a larger or system-managed pagefile.
/// - `d3d12_runtime`: 0x887E0003, Windows refusing Direct3D 12 for a D3D12\D3D12Core.dll of another
///   Agility SDK version than the exe asks for (LARP apps/larp/src/agility.rs:36-37).
pub fn hint_for(record: Option<&str>, log: Option<&str>) -> Option<&'static str> {
    let has = |needle: &str| [record, log].iter().flatten().any(|t| t.to_ascii_lowercase().contains(needle));
    if has("os error 1455") || has("os error 1450") || has("error_commitment_limit") {
        Some("pagefile")
    } else if has("887e0003") {
        Some("d3d12_runtime")
    } else {
        None
    }
}

/// The exit code as the screen reads it: NTSTATUS-like codes in hex (`0xc0000005`), others in decimal.
pub fn exit_text(code: i32) -> String {
    let u = code as u32;
    if u >= 0xC000_0000 || u == 0x8000_0003 {
        format!("{u:#010x}")
    } else {
        code.to_string()
    }
}

/// Whether the run ended badly, and how.
/// LARP 1.3.0 ends with 1 when the title's images do not detach in time while it is closing
/// (larp-loader threads.rs `end_process`): a normal close, not a crash, unless a crash record says so.
const NORMAL_LATE_EXIT: i32 = 1;

pub fn judge(record: Option<&CrashRecord>, exit_code: Option<i32>, headless: bool) -> Option<&'static str> {
    if headless {
        Some("headless")
    } else if record.is_some() {
        Some("crash")
    } else if exit_code.is_some_and(|c| c != 0 && c != NORMAL_LATE_EXIT) {
        Some("exit")
    } else {
        None
    }
}

pub struct ReportInput<'a> {
    pub kind: &'a str,
    pub started: DateTime<Local>,
    pub ended: DateTime<Local>,
    pub exit_code: Option<i32>,
    pub profile: Option<&'a str>,
    pub record: Option<&'a CrashRecord>,
    /// The last lines of play.log (already scrubbed or not; scrubbed again here).
    pub log_tail: Option<&'a str>,
    pub home: Option<&'a str>,
    pub user: Option<&'a str>,
}

/// The report's text (plain, for a person or an AI to read).
pub fn render(i: &ReportInput) -> String {
    use std::fmt::Write as _;
    let sc = |s: &str| scrub(s, i.home, i.user);
    let mut o = String::new();
    let _ = writeln!(o, "ShieldSix: relatorio do jogo que fechou com erro");
    let what = match (i.kind, i.record) {
        ("headless", _) => "o jogo continuou rodando sem janela".to_string(),
        (_, Some(r)) => sc(&r.head),
        (_, None) => match i.exit_code {
            Some(c) => format!("o jogo saiu com o codigo {}", exit_text(c)),
            None => "o jogo fechou sem codigo de saida".to_string(),
        },
    };
    let _ = writeln!(o, "motivo:      {what}");
    if let Some(c) = i.record.and_then(|r| r.code.as_deref()) {
        let _ = writeln!(o, "excecao:     {c}");
    }
    if let Some(l) = i.record.and_then(|r| r.location.as_deref()) {
        let _ = writeln!(o, "onde:        {}", sc(l));
    }
    let _ = writeln!(o, "codigo:      {}", i.exit_code.map(exit_text).unwrap_or_else(|| "-".into()));
    let _ = writeln!(o, "inicio:      {}", i.started.format("%Y-%m-%d %H:%M:%S"));
    let _ = writeln!(o, "fim:         {}", i.ended.format("%Y-%m-%d %H:%M:%S"));
    let _ = writeln!(o, "perfil:      {}", i.profile.unwrap_or("-"));
    if let Some(r) = i.record {
        let _ = writeln!(o, "\n--- crashes.log (processo {}, unix {})", r.pid, r.unix);
        let _ = writeln!(o, "{}", sc(&r.text));
    }
    let _ = writeln!(o, "\n--- logs\\play.log, ultimas {LOG_LINES} linhas");
    match i.log_tail.map(str::trim_end).filter(|t| !t.is_empty()) {
        Some(t) => {
            let _ = writeln!(o, "{}", sc(t));
        }
        None => {
            let _ = writeln!(o, "(sem play.log desta abertura)");
        }
    }
    o
}

pub fn reports_dir() -> PathBuf {
    crate::sessions::root().join(DIR)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

fn new_id(dir: &Path, now: DateTime<Local>) -> String {
    let base = now.format("%Y%m%d-%H%M%S").to_string();
    let mut id = base.clone();
    let mut n = 2;
    while dir.join(format!("{id}.txt")).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// The play.log lines of this run (none when the file is older than the start).
fn log_tail(larp: &Larp, started: DateTime<Utc>) -> Option<String> {
    let m = std::fs::metadata(larp.play_log()).and_then(|m| m.modified()).ok()?;
    if DateTime::<Utc>::from(m) < started - chrono::Duration::seconds(5) {
        return None;
    }
    crate::sessions::tail_log(larp, LOG_LINES).ok()
}

/// The last line of `log` that reads as an error (error, panic, failed, fatal), trimmed to 200 chars.
pub fn last_error_line(log: &str) -> Option<String> {
    const MARKS: &[&str] = &["error", "panic", "failed", "fatal", "erro", "falh"];
    log.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && MARKS.iter().any(|m| l.to_ascii_lowercase().contains(m)))
        .map(|l| l.chars().take(200).collect())
}

/// Why a run closed on opening, from this run's play.log and crash record: the last error line
/// (user folders scrubbed) and the known cause ([`hint_for`]).
pub fn early_reason(larp: &Larp, started: DateTime<Utc>) -> (Option<String>, Option<&'static str>) {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    let tail = log_tail(larp, started);
    let record = latest_since(larp, started.timestamp() - 2);
    let detail = record
        .as_ref()
        .map(|r| r.head.trim_start_matches("larp: ").chars().take(200).collect::<String>())
        .or_else(|| tail.as_deref().and_then(last_error_line))
        .map(|d| scrub(&d, home.as_deref(), user.as_deref()));
    (detail, hint_for(record.as_ref().map(|r| r.text.as_str()), tail.as_deref()))
}

/// Writes the report into `dir` when the run ended badly; the brief for the screen.
#[allow(clippy::too_many_arguments)]
pub fn write_in(dir: &Path, larp: &Larp, started: DateTime<Utc>, exit_code: Option<i32>, headless: bool, profile: Option<&str>, home: Option<&str>, user: Option<&str>) -> Option<CrashBrief> {
    // a record a few seconds before the start may be of this run's own process (clocks round down)
    let record = latest_since(larp, started.timestamp() - 2);
    let kind = judge(record.as_ref(), exit_code, headless)?;
    let now = Local::now();
    let tail = log_tail(larp, started);
    let text = render(&ReportInput {
        kind,
        started: started.with_timezone(&Local),
        ended: now,
        exit_code,
        profile,
        record: record.as_ref(),
        log_tail: tail.as_deref(),
        home,
        user,
    });
    std::fs::create_dir_all(dir).ok()?;
    let id = new_id(dir, now);
    std::fs::write(dir.join(format!("{id}.txt")), text).ok()?;
    let code = record.as_ref().and_then(|r| r.code.clone()).or_else(|| exit_code.filter(|c| *c != 0).map(exit_text).filter(|t| t.starts_with("0x")));
    Some(CrashBrief {
        id,
        kind: kind.to_string(),
        code,
        location: record.as_ref().and_then(|r| r.location.clone()),
        exit_code,
        at: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
        // panic text or a host failure, short, without the program's own prefix
        head: record.as_ref().filter(|r| r.kind != "exception").map(|r| scrub(r.head.trim_start_matches("larp: "), home, user).chars().take(140).collect()),
        hint: hint_for(record.as_ref().map(|r| r.text.as_str()), tail.as_deref()),
    })
}

/// After the game closed (or lost its window for good): the report, when the run ended badly.
pub fn after_run(larp: &Larp, started: DateTime<Utc>, exit_code: Option<i32>, headless: bool) -> Option<CrashBrief> {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    let profile = crate::kit::recorded_profile(larp);
    write_in(&reports_dir(), larp, started, exit_code, headless, profile.as_deref(), home.as_deref(), user.as_deref())
}

fn report_path(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("Relatório inválido.".into());
    }
    let p = reports_dir().join(format!("{id}.txt"));
    if !p.is_file() {
        return Err("Esse relatório não existe mais.".into());
    }
    Ok(p)
}

// ------------------------------------------------------------------ a game without a window

/// Whether `pid` owns a visible top-level window.
#[cfg(windows)]
pub fn has_window(pid: u32) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
    struct Find {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: l is the &mut Find passed below, alive for the whole EnumWindows call.
        let f = unsafe { &mut *(l.0 as *mut Find) };
        let mut owner = 0u32;
        // SAFETY: plain queries on a window handle the system gave.
        unsafe { GetWindowThreadProcessId(h, Some(&mut owner)) };
        if owner == f.pid && unsafe { IsWindowVisible(h) }.as_bool() {
            f.found = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut f = Find { pid, found: false };
    // SAFETY: the callback only reads windows and writes into `f`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize)) };
    f.found
}

#[cfg(not(windows))]
pub fn has_window(_pid: u32) -> bool {
    true
}

/// Seconds without a window (after having had one) before a live game counts as headless.
pub const HEADLESS_AFTER: std::time::Duration = std::time::Duration::from_secs(45);

/// Watches one game process's window: `poll` says once when it has been windowless too long.
pub struct WindowWatch {
    seen: bool,
    lost: Option<std::time::Instant>,
    told: bool,
}

impl Default for WindowWatch {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowWatch {
    pub fn new() -> Self {
        WindowWatch { seen: false, lost: None, told: false }
    }

    /// `visible`: the process has a window now. True once, the first time the window has been gone
    /// for `after` (a game still loading, which never had a window, does not count).
    pub fn poll(&mut self, visible: bool, now: std::time::Instant, after: std::time::Duration) -> bool {
        if visible {
            self.seen = true;
            self.lost = None;
            return false;
        }
        if !self.seen || self.told {
            return false;
        }
        let since = *self.lost.get_or_insert(now);
        if now.duration_since(since) >= after {
            self.told = true;
            return true;
        }
        false
    }
}

// ------------------------------------------------------------------ commands

/// The report's text (for Copiar).
#[tauri::command]
pub async fn crash_report_text(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = report_path(id.trim())?;
        std::fs::read_to_string(&p).map_err(|e| format!("não consegui ler o relatório: {e}"))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// Opens the report in the system's text viewer.
#[tauri::command]
pub async fn crash_report_open(app: tauri::AppHandle, id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = tauri::async_runtime::spawn_blocking(move || report_path(id.trim())).await.map_err(|e| format!("tarefa interrompida: {e}"))??;
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "unix time 1765400000, process 4120\n\
larp: unhandled exception 0xc0000005 at larp.exe+0x23cf683 (write 0x0: nothing there)\n  rax 0x0 rbx 0x1\n  #0  larp.exe+0x23cf683\n  title said: C:\\Users\\Fulano\\AppData\\x.dll failed\n\
unix time 1765400900, process 5000\n\
larp: panic on thread \"render\": device removed\n\
unix time 1765401000, process 5100\n\
D3D12 device lost (0x887a0005)\n  title said: bye\n";

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Tmp {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("shieldsix-crash-{tag}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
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

    #[test]
    fn parses_records() {
        let r = parse(LOG);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].unix, r[0].pid, r[0].kind), (1_765_400_000, 4120, "exception"));
        assert_eq!(r[0].code.as_deref(), Some("0xc0000005"));
        assert_eq!(r[0].location.as_deref(), Some("larp.exe+0x23cf683"));
        assert!(r[0].head.starts_with("larp: unhandled exception"));
        assert!(r[0].text.contains("#0  larp.exe+0x23cf683"));
        assert_eq!((r[1].kind, r[1].code.as_deref(), r[1].location.as_deref()), ("panic", None, None));
        assert_eq!((r[2].kind, r[2].head.as_str()), ("other", "D3D12 device lost (0x887a0005)"));
        assert!(parse("").is_empty() && parse("lixo\nsem cabecalho\n").is_empty());
        // a CRLF file reads the same
        assert_eq!(parse(&LOG.replace('\n', "\r\n"))[0].location.as_deref(), Some("larp.exe+0x23cf683"));
    }

    #[test]
    fn location_needs_module_and_offset() {
        assert_eq!(location_of("larp: unhandled exception 0x80000003 at 0x7ff612340000"), None);
        assert_eq!(location_of("larp: unhandled exception 0xe06d7363 at KERNELBASE.dll+0x5f39c (C++ x thrown)").as_deref(), Some("KERNELBASE.dll+0x5f39c"));
        assert_eq!(code_of("larp: unhandled exception 0xE06D7363 at x+0x1").as_deref(), Some("0xe06d7363"));
    }

    #[test]
    fn scrubs_home_and_user() {
        let s = scrub(r"C:\Users\Fulano\Desktop\Larp\bin\larp.exe and c:/users/fulano/x, user FULANO", Some(r"C:\Users\Fulano"), Some("Fulano"));
        assert_eq!(s, r"%USERPROFILE%\Desktop\Larp\bin\larp.exe and %USERPROFILE%/x, user <user>");
        // a short name is left alone; no home: only the name
        assert_eq!(scrub("ab ab", Some(r"C:\"), Some("ab")), "ab ab");
        assert_eq!(scrub(r"D:\Jogos\fulano\Larp", None, Some("fulano")), r"D:\Jogos\<user>\Larp");
    }

    #[test]
    fn judges_the_end() {
        let r = parse(LOG).remove(0);
        assert_eq!(judge(None, Some(0), false), None);
        assert_eq!(judge(None, None, false), None);
        assert_eq!(judge(None, Some(1), false), None);
        assert_eq!(judge(None, Some(3), false), Some("exit"));
        assert_eq!(judge(Some(&r), Some(0), false), Some("crash"));
        assert_eq!(judge(None, Some(0), true), Some("headless"));
        assert_eq!(exit_text(-1_073_741_819), "0xc0000005");
        assert_eq!(exit_text(1), "1");
    }

    fn fake(root: &Path, crash: Option<&str>, log: &str) -> Larp {
        let l = Larp::new(root);
        std::fs::create_dir_all(root.join("data").join("7952987A")).unwrap();
        if let Some(c) = crash {
            std::fs::write(root.join("data").join("7952987A").join(CRASH_LOG), c).unwrap();
        }
        std::fs::create_dir_all(l.logs()).unwrap();
        std::fs::write(l.play_log(), log).unwrap();
        l
    }

    #[test]
    fn report_written_only_for_bad_ends() {
        let t = Tmp::new("report");
        let started = Utc::now() - chrono::Duration::seconds(30);
        let log: String = (1..=80).map(|i| format!("linha {i} C:\\Users\\Fulano\\Desktop\\Larp\n")).collect();
        let rec = format!("unix time {}, process 7\nlarp: unhandled exception 0xc0000005 at larp.exe+0x1234 (read 0x8)\n", started.timestamp() + 10);
        let l = fake(&t.0.join("larp"), Some(&rec), &log);
        let dir = t.0.join("reports");
        // clean exit, no record: nothing
        let old = format!("unix time {}, process 7\nlarp: panic on thread x: old\n", started.timestamp() - 3600);
        let clean = fake(&t.0.join("clean"), Some(&old), &log);
        assert_eq!(write_in(&dir, &clean, started, Some(0), false, None, None, None), None);
        assert!(!dir.exists());
        let b = write_in(&dir, &l, started, Some(-1_073_741_819), false, Some("7-intel-nativo"), Some(r"C:\Users\Fulano"), Some("Fulano")).unwrap();
        assert_eq!((b.kind.as_str(), b.code.as_deref(), b.location.as_deref()), ("crash", Some("0xc0000005"), Some("larp.exe+0x1234")));
        let text = std::fs::read_to_string(dir.join(format!("{}.txt", b.id))).unwrap();
        assert!(text.contains("onde:        larp.exe+0x1234") && text.contains("perfil:      7-intel-nativo"));
        assert!(text.contains("linha 80") && text.contains("linha 21") && !text.contains("linha 20 "), "the last 60 lines");
        assert!(!text.contains("Fulano") && text.contains(r"%USERPROFILE%\Desktop\Larp"));
        // a non-zero exit without a record
        let b2 = write_in(&dir, &clean, started, Some(3), false, None, None, None).unwrap();
        assert_eq!((b2.kind.as_str(), b2.code, b2.exit_code), ("exit", None, Some(3)));
        assert_ne!(b.id, b2.id);
    }

    #[test]
    fn window_watch_waits_for_a_lost_window() {
        let t0 = std::time::Instant::now();
        let s = std::time::Duration::from_secs;
        let mut w = WindowWatch::new();
        // still loading, never had a window: not headless
        assert!(!w.poll(false, t0 + s(100), s(45)));
        assert!(!w.poll(true, t0 + s(101), s(45)));
        assert!(!w.poll(false, t0 + s(102), s(45)));
        assert!(!w.poll(false, t0 + s(140), s(45)));
        assert!(w.poll(false, t0 + s(147), s(45)));
        // said once
        assert!(!w.poll(false, t0 + s(300), s(45)));
    }

    #[test]
    fn known_causes_get_a_hint() {
        assert_eq!(hint_for(Some("panicked: section: The paging file is too small for this operation to complete. (os error 1455)"), None), Some("pagefile"));
        assert_eq!(hint_for(None, Some("[ERROR] xmem: map failed (OS ERROR 1450)")), Some("pagefile"));
        assert_eq!(hint_for(None, Some("D3D12CreateDevice failed: 0x887E0003")), Some("d3d12_runtime"));
        assert_eq!(hint_for(Some("D3D12 device lost (0x887a0005)"), Some("[INFO] ok")), None, "device lost: no hint of these");
        assert_eq!(hint_for(Some("access violation"), None), None);
        assert_eq!(hint_for(None, None), None);
    }

    #[test]
    fn bad_ids_refused() {
        for id in ["", "..", "a/b", "..\\x", "2026x"] {
            assert!(report_path(id).is_err(), "{id}");
        }
    }
}
