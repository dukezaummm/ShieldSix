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

/// `unix time <secs>, process <pid>`; anything after the process number's digits is left
/// (a LARP build that ended this line with `; outside programs in the process: ...`).
fn header(line: &str) -> Option<(i64, u32)> {
    let rest = line.trim().strip_prefix("unix time ")?;
    let (secs, pid) = rest.split_once(", process ")?;
    let pid = pid.trim_start();
    let digits = pid.bytes().take_while(u8::is_ascii_digit).count();
    Some((secs.trim().parse().ok()?, pid[..digits].parse().ok()?))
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
    /// "crash" (crash record), "exit" (non-zero exit code only), "headless" (alive without a window),
    /// "unfinished" (the launcher never saw the last game close: [`unfinished_at_start`]).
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
    /// A known cause with a next step (`pagefile`, `d3d12_runtime`, `outside_program`): [`hint_with`].
    pub hint: Option<&'static str>,
    /// Outside programs inside the game at the crash, the one closest to the fault first: [`outsiders`].
    pub outside: Vec<Outsider>,
    /// Windows' memory at its limit when the game closed: the last `system commit A of B` line of
    /// play.log, in percent, only from [`COMMIT_FULL_PCT`] up ([`commit_percent`]).
    pub commit_full: Option<u32>,
    /// A mod (put in by hand, or one of the launcher's) was in the game at the crash and larp.exe
    /// can start without mods (`LARP_NO_MODS=1`): the card offers "Abrir uma vez sem mods".
    pub no_mods: bool,
}

/// From this share of Windows' commit limit up (the last `system commit A of B` line of play.log),
/// the card says Windows' memory was at its limit. The 5060 Ti crash of 14/12 was at 98.5%.
pub const COMMIT_FULL_PCT: f64 = 97.0;

/// The share (percent) of Windows' commit limit in use at the last `system commit A of B MB` line of
/// `log` (larp-gpu host.rs memory line), or none when no line says it.
pub fn commit_percent(log: &str) -> Option<f64> {
    log.lines().rev().find_map(|l| {
        let rest = &l[l.find("system commit ")? + "system commit ".len()..];
        let mut w = rest.split_whitespace();
        let used: f64 = w.next()?.parse().ok()?;
        (w.next()? == "of").then_some(())?;
        let limit: f64 = w.next()?.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
        (limit > 0.0).then(|| used * 100.0 / limit)
    })
}

/// [`commit_percent`] rounded, only from [`COMMIT_FULL_PCT`] up.
pub fn commit_full(log: &str) -> Option<u32> {
    commit_percent(log).filter(|p| *p >= COMMIT_FULL_PCT).map(|p| p.floor().min(100.0) as u32)
}

/// Whether a mod that `LARP_NO_MODS` keeps out was in the game at the crash: one put in by hand
/// (`mod` among `outs`, in the stack or only loaded) that play.log says the built-in loader took
/// ([`log_mods`]: loaded by it, or left to a plugin host it loaded), or a file of the launcher's own
/// mods (`shipped`) in the crash record's stack. An .asi or DLL loaded some other way (a proxy put
/// beside the game by hand) still loads without mods, so it does not count.
pub fn mods_involved(record: Option<&str>, log: Option<&str>, outs: &[Outsider], shipped: &[String]) -> bool {
    let loaded = log.map(log_mods).unwrap_or_default();
    outs.iter().any(|o| o.id == "mod" && loaded.iter().any(|m| m.eq_ignore_ascii_case(&o.module)))
        || record.map(stack_modules).unwrap_or_default().into_iter().flatten().any(|m| shipped.iter().any(|s| s.eq_ignore_ascii_case(&m)))
}

/// A known cause in the crash record or play.log, with a concrete next step on the screen
/// (VODKA 0.5.5 launcher process.rs hints, V18-04/V20-02):
/// - `pagefile`: Windows error 1455 or 1450 (paging file too small / no system resources). The
///   title's memory section is charged to the commit limit at once (LARP larp-hle xmem.rs:1020-1024),
///   so a small or fixed pagefile ends the run; the fix is a larger or system-managed pagefile.
/// - `d3d12_runtime`: 0x887E0003, Windows refusing Direct3D 12 for a D3D12\D3D12Core.dll of another
///   Agility SDK version than the exe asks for (LARP apps/larp/src/agility.rs:36-37).
///
/// Without play.log's mods: the stack's known programs only; the launcher uses [`hint_with`].
#[cfg(test)]
pub fn hint_for(record: Option<&str>, log: Option<&str>) -> Option<&'static str> {
    hint_with(record, log, &outsiders(record, log, &[]))
}

/// The known cause, with the outside programs already found ([`outsiders`]). An outside program that
/// owns the fault ([`Outsider::at_fault`]) comes before every other cause; one only further down the
/// stack comes after them; one only in play.log gives no hint (the screen still lists it).
pub fn hint_with(record: Option<&str>, log: Option<&str>, outs: &[Outsider]) -> Option<&'static str> {
    if outs.iter().any(|o| o.at_fault) {
        return Some("outside_program");
    }
    let has = |needle: &str| [record, log].iter().flatten().any(|t| t.to_ascii_lowercase().contains(needle));
    if has("os error 1455") || has("os error 1450") || has("error_commitment_limit") {
        Some("pagefile")
    } else if has("887e0003") {
        Some("d3d12_runtime")
    } else if outs.iter().any(|o| o.in_stack) {
        Some("outside_program")
    } else {
        None
    }
}

// ------------------------------------------------------------------ outside programs in the game

/// A program from outside (overlay, capture, mod put in by hand) found inside the game at the crash:
/// in the crash record's stack (`#N module.dll+0x..`) or loaded as a mod per play.log.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Outsider {
    /// Which program: `obs`, `rtss`, `overwolf`, `discord`, `steam`, `reshade`, `specialk`,
    /// `nvidia_overlay`, `amd_overlay`, `medal`, `tiktok`, `mod` (a mod the launcher did not put there).
    pub id: &'static str,
    /// The file as the record or play.log names it (`graphics-hook64.dll`).
    pub module: String,
    /// In the crash record's stack (else only loaded, per play.log or LARP's own list).
    pub in_stack: bool,
    /// The stack's first frame outside Windows, the graphics driver and the upscalers is this
    /// program's: the error happened inside it, not in ShieldSix.
    pub at_fault: bool,
}

/// Program names and next steps, plain PT-BR, for the report file and the post to the team (the
/// screen has its own words in i18n, `crash.outside`).
pub fn outsider_text(id: &str) -> (&'static str, &'static str) {
    match id {
        "obs" => ("OBS (captura de jogo)", "no OBS, troque a fonte Captura de jogo por Captura de janela, ou feche o OBS antes de jogar"),
        "rtss" => ("RivaTuner / MSI Afterburner (contador na tela)", "feche o RivaTuner e o MSI Afterburner, ou coloque o jogo na lista de excecoes do RivaTuner"),
        "overwolf" => ("Overwolf", "feche o Overwolf antes de jogar"),
        "discord" => ("Discord (sobreposicao no jogo)", "no Discord, desligue a sobreposicao em Configuracoes > Sobreposicao de jogo"),
        "steam" => ("Steam (sobreposicao no jogo)", "na Steam, desligue a sobreposicao em Configuracoes > Em jogo, ou abra o jogo sem passar pela Steam"),
        "reshade" => ("ReShade", "tire os arquivos do ReShade da pasta do jogo"),
        "specialk" => ("Special K", "feche o Special K ou tire o jogo da lista dele"),
        "nvidia_overlay" => ("NVIDIA App / GeForce Experience (sobreposicao e gravacao)", "no app da NVIDIA, desligue a sobreposicao no jogo (Alt+Z) e a gravacao instantanea"),
        "amd_overlay" => ("AMD Software (sobreposicao no jogo)", "no AMD Software, desligue a sobreposicao no jogo (Alt+R)"),
        "medal" => ("Medal", "feche o Medal antes de jogar"),
        "tiktok" => ("TikTok LIVE Studio", "no TikTok LIVE Studio, use a captura de janela ou feche o programa antes de jogar"),
        _ => ("mod de fora", "tire esse arquivo da pasta mods do jogo (ou desinstale o mod) e abra de novo"),
    }
}

/// The known outside program a module (file name, any case) belongs to.
fn known_outsider(module: &str) -> Option<&'static str> {
    let m = module.to_ascii_lowercase();
    let id = if m.starts_with("graphics-hook") {
        "obs"
    } else if m.starts_with("rtsshooks") {
        "rtss"
    } else if m == "owclient.dll" || m.starts_with("ow-graphics") || m.starts_with("ow-overlay") {
        "overwolf"
    } else if m.starts_with("discordhook") {
        "discord"
    } else if m.starts_with("gameoverlayrenderer") {
        "steam"
    } else if m.starts_with("reshade") {
        "reshade"
    } else if m.starts_with("specialk") {
        "specialk"
    } else if m.starts_with("nvspcap") {
        "nvidia_overlay"
    } else if m.starts_with("amdihk") {
        "amd_overlay"
    } else if m.starts_with("medal") {
        "medal"
    } else if m.contains("tiktok") {
        "tiktok"
    } else if m == "vise_core.dll" {
        "mod"
    } else {
        return None;
    };
    Some(id)
}

/// Modules that are neither ShieldSix nor an outside program: Windows, the graphics drivers and the
/// upscaler runtimes. The fault's owner is the first frame past these.
fn passive(module: &str) -> bool {
    let m = module.to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "ntdll.dll", "kernel32.dll", "kernelbase.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "gdi32.dll", "gdi32full.dll",
        "combase.dll", "rpcrt4.dll", "msvcrt.dll", "dxgi.dll", "d3d11.dll", "d3d12.dll", "d3d12core.dll", "d3d12sdklayers.dll",
        "dxcore.dll", "d3dcompiler_47.dll", "dxcompiler.dll", "dxil.dll", "winmm.dll", "ws2_32.dll", "advapi32.dll", "sechost.dll",
        "shell32.dll", "ole32.dll", "oleaut32.dll", "xinput1_4.dll", "dinput8.dll", "hid.dll", "setupapi.dll", "cfgmgr32.dll",
    ];
    // NVIDIA (nvwgf2umx, nvldumdx, nvapi64, nvngx), AMD (amdxc64, amdxx64, atidxx64; not amdihk64, the
    // in-game overlay's hook), Intel (igd*, igxe*), the upscalers and frame generation the launcher
    // ships, and the C/C++ runtimes
    const PREFIX: &[&str] = &[
        "nvwgf2um", "nvldumd", "nvapi", "nvngx", "nvoglv", "nvgpucomp", "amdxc", "amdxx", "atidxx", "atiumd", "amdenc",
        "igd", "igxe", "igc", "libxess", "amd_fidelityfx", "ffx_", "sl.", "dlss", "msvcp", "vcruntime", "concrt",
    ];
    EXACT.contains(&m.as_str()) || PREFIX.iter().any(|p| m.starts_with(p))
}

/// The module of each `#N module+0x..` frame of a crash record, in order (closest to the fault
/// first); `None` for a frame with only an address (`#0  0x19b34573fa4`).
pub fn stack_modules(record: &str) -> Vec<Option<String>> {
    record
        .lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix('#')?;
            let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits == 0 || !rest[digits..].starts_with(char::is_whitespace) {
                return None;
            }
            let tok = rest[digits..].split_whitespace().next()?;
            Some(tok.split_once('+').map(|(m, _)| m.to_string()).filter(|m| !m.is_empty() && !m.starts_with("0x")))
        })
        .collect()
}

/// Text without terminal colour codes (`ESC[2m`), as play.log has them.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            it.next();
            for d in it.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The files of the game's mods folder that play.log says were loaded (`mod loaded mod_name=x
/// path=..\mods\x.dll`, `mod left to its plugin host ... path=..\mods\x.asi`, `Mod x loaded (..)`), in order.
pub fn log_mods(log: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in log.lines() {
        let l = strip_ansi(raw);
        let path = if l.contains("mod loaded") || l.contains("mod left to its plugin host") {
            l.split_once("path=").map(|(_, p)| p.split_whitespace().next().unwrap_or("").to_string())
        } else if let Some(rest) = l.trim().strip_prefix("Mod ") {
            rest.split_once(" loaded (").map(|(_, p)| p.trim_end_matches(['.', ')']).to_string())
        } else {
            None
        };
        let Some(p) = path.map(|p| p.trim_matches('"').to_string()) else { continue };
        let low = p.to_ascii_lowercase().replace('/', "\\");
        if !low.contains("\\mods\\") {
            continue;
        }
        let f = file_name(&p).to_string();
        if !f.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&f)) {
            out.push(f);
        }
    }
    out
}

/// The files LARP's own list in a crash record names (`  outside programs in the process: OBS game
/// capture (graphics-hook64.dll), ...`, LARP_INJECT_WATCH), in order.
pub fn engine_outside(record: &str) -> Vec<String> {
    let Some(list) = record.lines().find_map(|l| l.split_once("outside programs in the process:").map(|(_, r)| r)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for part in list.split("), ") {
        let Some((_, file)) = part.rsplit_once(" (") else { continue };
        let f = file.trim().trim_end_matches(')').trim().to_string();
        if !f.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&f)) {
            out.push(f);
        }
    }
    out
}

/// Files with a Windows DLL's name that were not Windows' own in this run: a proxy beside larp.exe
/// per play.log (`winmm.dll path=.. kind="proxy beside larp"`), or a graphics DLL from outside
/// Windows per LARP's list. A stack frame of one of these is not passed over as Windows'.
fn proxies(log: Option<&str>, engine: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in log.unwrap_or("").lines() {
        let l = strip_ansi(raw);
        if !l.contains("proxy beside larp") {
            continue;
        }
        let name = l.split_whitespace().map(|t| t.trim_end_matches(':')).find(|t| t.to_ascii_lowercase().ends_with(".dll"));
        if let Some(n) = name {
            out.push(file_name(n).to_string());
        }
    }
    out.extend(engine.iter().filter(|f| known_outsider(f).is_none()).cloned());
    out
}

/// The outside programs inside the game at the crash: the stack's first (closest to the fault
/// first), then the mods play.log names that are not the launcher's (`shipped`: file names the
/// launcher's mods put in, any case), then what LARP's own list in the record names. A module of
/// the stack that play.log loaded from the mods folder counts as a mod too, and so does any `.asi`
/// there.
///
/// The fault's owner is the first frame that is not Windows, a driver or an upscaler: a file of the
/// launcher's mods, a frame with only an address (LARP's own code made at run time; only the first
/// frame of a jump to bad memory, `execute 0x..`, is passed over), or any other module. A file with
/// a Windows DLL's name counts as Windows' only when nothing says it was a proxy or a mod.
pub fn outsiders(record: Option<&str>, log: Option<&str>, shipped: &[String]) -> Vec<Outsider> {
    let is_shipped = |f: &str| shipped.iter().any(|s| s.eq_ignore_ascii_case(f));
    let mods: Vec<String> = log.map(log_mods).unwrap_or_default().into_iter().filter(|m| !is_shipped(m)).collect();
    let engine = record.map(engine_outside).unwrap_or_default();
    let proxy = proxies(log, &engine);
    let is_mod = |f: &str| mods.iter().any(|x| x.eq_ignore_ascii_case(f));
    let is_proxy = |f: &str| proxy.iter().any(|x| x.eq_ignore_ascii_case(f));
    // a jump to bad memory: the first frame is that address, not code of anyone's
    let jumped = record
        .and_then(|r| r.lines().find(|l| !l.trim().is_empty() && header(l).is_none()))
        .is_some_and(|h| h.contains("(execute 0x") || h.contains(" execute 0x"));
    let mut out: Vec<Outsider> = Vec::new();
    let mut owner_seen = false;
    for (i, m) in record.map(stack_modules).unwrap_or_default().into_iter().enumerate() {
        let Some(m) = m else {
            if !(i == 0 && jumped) {
                owner_seen = true;
            }
            continue;
        };
        if is_shipped(&m) {
            owner_seen = true;
            continue;
        }
        let id = known_outsider(&m).or_else(|| (m.to_ascii_lowercase().ends_with(".asi") || is_mod(&m)).then_some("mod"));
        let at_fault = !owner_seen && id.is_some();
        if id.is_some() || is_proxy(&m) || !passive(&m) {
            owner_seen = true;
        }
        let Some(id) = id else { continue };
        if let Some(o) = out.iter_mut().find(|o| o.module.eq_ignore_ascii_case(&m)) {
            o.at_fault |= at_fault;
            continue;
        }
        out.push(Outsider { id, module: m, in_stack: true, at_fault });
    }
    let loaded = mods.into_iter().map(|m| (known_outsider(&m).unwrap_or("mod"), m));
    let listed = engine.into_iter().filter_map(|f| known_outsider(&f).filter(|id| *id != "mod").map(|id| (id, f)));
    for (id, m) in loaded.chain(listed) {
        if !out.iter().any(|o| o.module.eq_ignore_ascii_case(&m)) {
            out.push(Outsider { id, module: m, in_stack: false, at_fault: false });
        }
    }
    out
}

/// The outside programs in plain PT-BR (report file, post to the team), or `None` when there is none:
/// who owns the fault, then each program with its next step.
pub fn outside_summary(outs: &[Outsider]) -> Option<String> {
    use std::fmt::Write as _;
    if outs.is_empty() {
        return None;
    }
    let mut o = String::new();
    if let Some(f) = outs.iter().find(|o| o.at_fault) {
        let _ = writeln!(o, "O erro aconteceu dentro de {} ({}), nao no ShieldSix.", f.module, outsider_text(f.id).0);
    } else if outs.iter().any(|o| o.in_stack) {
        let _ = writeln!(o, "Um programa de fora estava dentro do jogo na hora do erro.");
    } else {
        let _ = writeln!(o, "Programas de fora estavam ligados ao jogo nesta abertura.");
    }
    for x in outs {
        let (name, fix) = outsider_text(x.id);
        if x.in_stack {
            let _ = writeln!(o, "- {} ({name}, no caminho do erro): {fix}.", x.module);
        } else {
            let _ = writeln!(o, "- {} ({name}, carregado pelo jogo): se o erro voltar, tente abrir sem ele.", x.module);
        }
    }
    Some(o.trim_end().to_string())
}

/// File names the launcher's own mods put in (`Backups\mods\<id>\installed.json`, not removed).
pub fn shipped_mod_files(larp: &Larp) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(larp.root.join("Backups").join("mods")) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| crate::mods::read_record(larp, &e.file_name().to_string_lossy()))
        .filter(|r| r.status != crate::mods::RecStatus::Removed)
        .flat_map(|r| r.files.into_iter().map(|f| file_name(&f.path).to_string()))
        .collect()
}

/// The whole play.log of this run (first 8 MB; the mods are named near its start), none when older.
fn log_all(larp: &Larp, started: DateTime<Utc>) -> Option<String> {
    use std::io::Read as _;
    let p = larp.play_log();
    let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
    if DateTime::<Utc>::from(m) < started - chrono::Duration::seconds(5) {
        return None;
    }
    let mut buf = Vec::new();
    std::fs::File::open(&p).ok()?.take(8 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The exit code as the screen reads it: HRESULT/NTSTATUS codes in hex (`0x887a0005`), others in decimal.
pub fn exit_text(code: i32) -> String {
    let u = code as u32;
    if u >= 0x8000_0000 {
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
    /// Outside programs inside the game ([`outsiders`]).
    pub outside: &'a [Outsider],
    /// Windows' memory at its limit at the end ([`commit_full`]), in percent.
    pub commit_full: Option<u32>,
    /// Windows' own events around the end (video drivers, WHEA, LiveKernelEvent): winevents.rs.
    pub win_events: Option<&'a str>,
    pub home: Option<&'a str>,
    pub user: Option<&'a str>,
}

/// play.log lines read back for the last memory line (written about once a minute).
const COMMIT_LINES: usize = 5000;

/// The report's text (plain, for a person or an AI to read).
pub fn render(i: &ReportInput) -> String {
    use std::fmt::Write as _;
    let sc = |s: &str| scrub(s, i.home, i.user);
    let mut o = String::new();
    let _ = writeln!(o, "ShieldSix: relatorio do jogo que fechou com erro");
    let what = match (i.kind, i.record) {
        ("headless", _) => "o jogo continuou rodando sem janela".to_string(),
        ("unfinished", _) => "a ultima sessao nao terminou bem: o ShieldSix nao viu o jogo fechar (o PC desligou ou travou, ou o launcher foi fechado a forca); fim = ultima vez que o jogo foi visto aberto".to_string(),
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
    if let Some(p) = i.commit_full {
        let _ = writeln!(o, "memoria:     Windows no limite ({p}% da memoria virtual em uso no fim): aumente o arquivo de paginacao ou feche programas antes de jogar");
    }
    if let Some(t) = outside_summary(i.outside) {
        let _ = writeln!(o, "\n--- programas de fora dentro do jogo");
        let _ = writeln!(o, "{}", sc(&t));
    }
    if let Some(w) = i.win_events.map(str::trim_end).filter(|w| !w.is_empty()) {
        let _ = writeln!(o, "\n--- eventos do Windows (placa de video, hardware)");
        let _ = writeln!(o, "{}", sc(w));
    }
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
/// (user folders scrubbed; the outside program's file when one owns the fault) and the known cause ([`hint_with`]).
pub fn early_reason(larp: &Larp, started: DateTime<Utc>) -> (Option<String>, Option<&'static str>) {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    let tail = log_tail(larp, started);
    let record = latest_since(larp, started.timestamp() - 2);
    let rec = record.as_ref().map(|r| r.text.as_str());
    let outs = outsiders(rec, log_all(larp, started).as_deref(), &shipped_mod_files(larp));
    let hint = hint_with(rec, tail.as_deref(), &outs);
    // an outside program owning the fault: its file is the detail (the screen words it)
    let blame = outs.iter().find(|o| o.at_fault && hint == Some("outside_program")).map(|o| o.module.clone());
    let detail = blame
        .or_else(|| record.as_ref().map(|r| r.head.trim_start_matches("larp: ").chars().take(200).collect::<String>()))
        .or_else(|| tail.as_deref().and_then(last_error_line))
        .map(|d| scrub(&d, home.as_deref(), user.as_deref()));
    (detail, hint)
}

/// Writes the report into `dir` when the run ended badly; the brief for the screen.
#[allow(clippy::too_many_arguments)]
pub fn write_in(dir: &Path, larp: &Larp, started: DateTime<Utc>, exit_code: Option<i32>, headless: bool, profile: Option<&str>, home: Option<&str>, user: Option<&str>) -> Option<CrashBrief> {
    write_with(dir, larp, started, exit_code, headless, profile, home, user, None, &|_| None)
}

/// [`write_in`] with the kind given (`unfinished`: no judging, the end is `ended`) and Windows'
/// events read around the end by `events` (only once the run is judged bad).
#[allow(clippy::too_many_arguments)]
fn write_with(
    dir: &Path,
    larp: &Larp,
    started: DateTime<Utc>,
    exit_code: Option<i32>,
    headless: bool,
    profile: Option<&str>,
    home: Option<&str>,
    user: Option<&str>,
    unfinished: Option<DateTime<Utc>>,
    events: &dyn Fn(DateTime<Utc>) -> Option<String>,
) -> Option<CrashBrief> {
    // a record a few seconds before the start may be of this run's own process (clocks round down)
    let record = latest_since(larp, started.timestamp() - 2);
    let kind = match unfinished {
        Some(_) => "unfinished",
        None => judge(record.as_ref(), exit_code, headless)?,
    };
    let now = Local::now();
    let ended = unfinished.map(|e| e.with_timezone(&Local)).unwrap_or(now);
    if let Ok(mut g) = LAST_BAD_RUN.lock() {
        *g = Some((started, ended.with_timezone(&Utc)));
    }
    let win = events(ended.with_timezone(&Utc));
    let tail = log_tail(larp, started);
    let rec = record.as_ref().map(|r| r.text.as_str());
    let shipped = shipped_mod_files(larp);
    let all = log_all(larp, started);
    let outside = outsiders(rec, all.as_deref(), &shipped);
    // the memory line comes about once a minute: read further back than the report's tail
    let commit = tail.as_ref().and_then(|_| crate::sessions::tail_log(larp, COMMIT_LINES).ok()).as_deref().and_then(commit_full);
    let no_mods = mods_involved(rec, all.as_deref(), &outside, &shipped) && crate::mods::builtin_loader(larp) == Some(true);
    let text = render(&ReportInput {
        kind,
        started: started.with_timezone(&Local),
        ended,
        exit_code,
        profile,
        record: record.as_ref(),
        log_tail: tail.as_deref(),
        outside: &outside,
        commit_full: commit,
        win_events: win.as_deref(),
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
        at: ended.format("%Y-%m-%dT%H:%M:%S").to_string(),
        // panic text or a host failure, short, without the program's own prefix
        head: record.as_ref().filter(|r| r.kind != "exception").map(|r| scrub(r.head.trim_start_matches("larp: "), home, user).chars().take(140).collect()),
        hint: hint_with(rec, tail.as_deref(), &outside),
        outside,
        commit_full: commit,
        no_mods,
    })
}

/// After the game closed (or lost its window for good): the report, when the run ended badly.
pub fn after_run(larp: &Larp, started: DateTime<Utc>, exit_code: Option<i32>, headless: bool) -> Option<CrashBrief> {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    let profile = crate::kit::recorded_profile(larp);
    write_with(&reports_dir(), larp, started, exit_code, headless, profile.as_deref(), home.as_deref(), user.as_deref(), None, &|m| Some(crate::winevents::read_around(m)))
}

/// The last run that ended badly (start, end), for "Reparar" on the card.
static LAST_BAD_RUN: std::sync::Mutex<Option<(DateTime<Utc>, DateTime<Utc>)>> = std::sync::Mutex::new(None);

pub fn last_bad_run() -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    LAST_BAD_RUN.lock().ok().and_then(|g| *g)
}

// ------------------------------------------------------------------ the session that did not end

/// Written when Jogar starts the game, touched about once a minute while the launcher watches it,
/// removed when the launcher sees it close. Still there at the next start of the launcher (and no
/// game open): the PC went down, or the launcher was killed, with the game open. The idea is
/// Kelvaroq 0.3.1's (launcher/UnfinishedSession.cs:24-44, GPL-3.0-or-later), rewritten: there the
/// engine writes the mark; here the launcher does, and the report is made at the next start.
const RUNNING_MARK: &str = "sessao-aberta.txt";

pub fn mark_path() -> PathBuf {
    crate::sessions::root().join(RUNNING_MARK)
}

/// The mark's line: the start in unix seconds and the game's folder (for the report's log).
pub fn mark_text(started: DateTime<Utc>, root: &Path) -> String {
    format!("{} {}\n", started.timestamp(), root.display())
}

/// The start and the game's folder in a mark (None when it does not read as one).
pub fn parse_mark(text: &str) -> Option<(DateTime<Utc>, PathBuf)> {
    let line = text.lines().next()?.trim();
    let (unix, root) = line.split_once(' ')?;
    let started = DateTime::<Utc>::from_timestamp(unix.parse().ok()?, 0)?;
    let root = root.trim();
    (!root.is_empty()).then(|| (started, PathBuf::from(root)))
}

pub fn mark_running(started: DateTime<Utc>, root: &Path) {
    let _ = crate::prefs::write_atomic(&mark_path(), mark_text(started, root).as_bytes());
}

/// Brings the mark's time up to now (the report takes it as the last moment the game was seen).
pub fn touch_mark() {
    let p = mark_path();
    if let Ok(t) = std::fs::read(&p) {
        let _ = crate::prefs::write_atomic(&p, &t);
    }
}

pub fn clear_mark() {
    let _ = std::fs::remove_file(mark_path());
}

/// At the launcher's start: a mark left by a session it never saw end becomes a report (kind
/// "unfinished", with Windows' events around the mark's last touch). The mark goes either way.
/// Nothing while a game is open (it may be that session, started before this launcher). The report
/// and the game folder the mark names (the session's own, which the report's send must use too).
pub fn unfinished_at_start() -> Option<(CrashBrief, Larp)> {
    let home = std::env::var("USERPROFILE").ok();
    let user = std::env::var("USERNAME").ok();
    unfinished_in(&mark_path(), crate::game::running(), &|larp, started, seen| {
        let profile = crate::kit::recorded_profile(larp);
        write_with(&reports_dir(), larp, started, None, false, profile.as_deref(), home.as_deref(), user.as_deref(), Some(seen), &|m| Some(crate::winevents::read_around(m)))
    })
}

/// [`unfinished_at_start`] on the mark at `mark`, with whether a game is open now and the report's
/// writer (`larp`, when the session started, the mark's last touch) passed in. A game open: the mark
/// stays and nothing is written. Else the mark goes, and a mark that names no folder still there
/// makes no report.
fn unfinished_in(mark: &Path, running: bool, write: &dyn Fn(&Larp, DateTime<Utc>, DateTime<Utc>) -> Option<CrashBrief>) -> Option<(CrashBrief, Larp)> {
    let text = std::fs::read_to_string(mark).ok()?;
    if running {
        return None;
    }
    let seen: DateTime<Utc> = std::fs::metadata(mark).and_then(|m| m.modified()).ok()?.into();
    let _ = std::fs::remove_file(mark);
    let (started, root) = parse_mark(&text)?;
    let larp = root.is_dir().then(|| Larp::new(root))?;
    let brief = write(&larp, started, seen)?;
    Some((brief, larp))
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
        assert_eq!(exit_text(0x887A_0005_u32 as i32), "0x887a0005");
        assert_eq!(exit_text(0x887A_0006_u32 as i32), "0x887a0006");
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
        for (code, text) in [
            (0x887A_0005_u32 as i32, "0x887a0005"),
            (0x887A_0006_u32 as i32, "0x887a0006"),
        ] {
            let brief = write_in(&dir, &clean, started, Some(code), false, None, None, None).unwrap();
            assert_eq!(brief.code.as_deref(), Some(text));
            assert_eq!(brief.exit_code, Some(code));
        }
    }

    #[test]
    fn unfinished_session_report_carries_windows_events() {
        let t = Tmp::new("unfinished");
        let started = Utc::now() - chrono::Duration::seconds(600);
        let seen = started + chrono::Duration::seconds(300);
        let log: String = (1..=5).map(|i| format!("linha {i}\n")).collect();
        let l = fake(&t.0.join("larp"), None, &log);
        let dir = t.0.join("reports");
        let asked = std::sync::Mutex::new(None);
        let b = write_with(&dir, &l, started, None, false, None, None, None, Some(seen), &|m| {
            *asked.lock().unwrap() = Some(m);
            Some("resumo: nvlddmkm 153\neventos: 1\n".into())
        })
        .unwrap();
        assert_eq!(b.kind, "unfinished");
        assert_eq!(*asked.lock().unwrap(), Some(seen), "the events around the last time the game was seen");
        let text = std::fs::read_to_string(dir.join(format!("{}.txt", b.id))).unwrap();
        assert!(text.contains("a ultima sessao nao terminou bem"));
        assert!(text.contains("--- eventos do Windows (placa de video, hardware)\nresumo: nvlddmkm 153"));
        assert!(text.contains("linha 5"));
        assert!(!text.contains('\u{2014}'));
        // a clean end is never judged when it is not an unfinished session, and no events are read
        let clean = fake(&t.0.join("clean"), None, &log);
        let read = std::sync::atomic::AtomicBool::new(false);
        let none = write_with(&dir, &clean, started, Some(0), false, None, None, None, None, &|_| {
            read.store(true, std::sync::atomic::Ordering::SeqCst);
            None
        });
        assert_eq!(none, None);
        assert!(!read.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn the_running_mark_reads_back() {
        let started = DateTime::<Utc>::from_timestamp(1_796_851_200, 0).unwrap();
        let text = mark_text(started, Path::new(r"D:\Jogos\Larp"));
        assert_eq!(parse_mark(&text), Some((started, PathBuf::from(r"D:\Jogos\Larp"))));
        assert_eq!(parse_mark(""), None);
        assert_eq!(parse_mark("x D:\\a"), None);
        assert_eq!(parse_mark("1796851200 "), None);
    }

    #[test]
    fn unfinished_mark_kept_with_the_game_open_and_its_folder_given_back() {
        let t = Tmp::new("unfinished");
        let game = t.0.join("Larp");
        std::fs::create_dir_all(&game).unwrap();
        let mark = t.0.join("sessao-aberta.txt");
        let started = DateTime::<Utc>::from_timestamp(1_796_851_200, 0).unwrap();
        let brief = |id: &str| CrashBrief { id: id.into(), kind: "unfinished".into(), code: None, location: None, exit_code: None, at: String::new(), head: None, hint: None, outside: Vec::new(), commit_full: None, no_mods: false };
        let wrote = std::cell::Cell::new(0);
        let write = |l: &Larp, s: DateTime<Utc>, _seen: DateTime<Utc>| {
            wrote.set(wrote.get() + 1);
            assert_eq!((l.root.as_path(), s), (game.as_path(), started));
            Some(brief("r1"))
        };
        // no mark: nothing
        assert!(unfinished_in(&mark, false, &write).is_none());
        std::fs::write(&mark, mark_text(started, &game)).unwrap();
        // a game open (maybe that very session): the mark stays, no report
        assert!(unfinished_in(&mark, true, &write).is_none());
        assert!(mark.is_file() && wrote.get() == 0);
        // closed: the report, with the mark's own folder for the send; the mark goes
        let (b, l) = unfinished_in(&mark, false, &write).unwrap();
        assert_eq!((b.id.as_str(), l.root.as_path()), ("r1", game.as_path()));
        assert!(!mark.exists() && wrote.get() == 1);
        // a mark whose folder is gone: the mark goes, no report
        std::fs::write(&mark, mark_text(started, &t.0.join("sumiu"))).unwrap();
        assert!(unfinished_in(&mark, false, &write).is_none());
        assert!(!mark.exists() && wrote.get() == 1);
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

    const OUT_REC: &str = include_str!("../tests/fixtures/crash-outside.crashes.log");
    const OUT_LOG: &str = include_str!("../tests/fixtures/crash-outside.play.log");

    #[test]
    fn stack_modules_in_order() {
        let r = parse(OUT_REC).remove(0);
        let m = stack_modules(&r.text);
        assert_eq!(m.len(), 34);
        assert_eq!(m[0], None, "address only");
        assert_eq!(m[1].as_deref(), Some("nvwgf2umx.dll"));
        assert_eq!(m[18].as_deref(), Some("vise_core.dll"));
        assert_eq!(m[19].as_deref(), Some("graphics-hook64.dll"));
        // register dumps and code bytes are not frames
        assert!(stack_modules("  rax -> 0x1: 2 3\n  code 9a 01\n  #x y\n").is_empty());
    }

    #[test]
    fn log_mods_from_play_log() {
        assert_eq!(log_mods(OUT_LOG), vec!["ViceHook.dll", "vise_core.dll", "Kerosene.asi", "vise-loader.asi"]);
        // the coloured form play.log really has, and Windows' own winmm.dll is no mod
        let ansi = "\u{1b}[2mx\u{1b}[0m INFO \u{1b}[2mlarp::mods\u{1b}[0m mod loaded \u{1b}[3mmod_name\u{1b}[0m\u{1b}[2m=\u{1b}[0mfoo \u{1b}[3mpath\u{1b}[0m\u{1b}[2m=\u{1b}[0mD:\\G\\mods\\foo.dll\nmods winmm.dll: C:\\WINDOWS\\SYSTEM32\\WINMM.dll";
        assert_eq!(log_mods(ansi), vec!["foo.dll"]);
    }

    #[test]
    fn real_crash_names_the_outside_programs() {
        let r = parse(OUT_REC).remove(0);
        let outs = outsiders(Some(&r.text), Some(OUT_LOG), &[]);
        let ids: Vec<(&str, &str, bool, bool)> = outs.iter().map(|o| (o.id, o.module.as_str(), o.in_stack, o.at_fault)).collect();
        assert_eq!(
            ids,
            vec![
                ("mod", "vise_core.dll", true, true),
                ("obs", "graphics-hook64.dll", true, false),
                ("mod", "ViceHook.dll", false, false),
                ("mod", "Kerosene.asi", false, false),
                ("mod", "vise-loader.asi", false, false),
            ]
        );
        assert_eq!(hint_with(Some(&r.text), None, &outs), Some("outside_program"));
        assert_eq!(hint_for(Some(&r.text), None), Some("outside_program"), "known modules need no play.log");
        let t = outside_summary(&outs).unwrap();
        assert!(t.starts_with("O erro aconteceu dentro de vise_core.dll (mod de fora), nao no ShieldSix."), "{t}");
        assert!(t.contains("graphics-hook64.dll (OBS (captura de jogo), no caminho do erro): no OBS, troque a fonte Captura de jogo por Captura de janela"), "{t}");
        assert!(t.contains("ViceHook.dll (mod de fora, carregado pelo jogo)"), "{t}");
        assert!(!t.contains('\u{2014}'), "no em dash");
        // a mod the launcher put there is not an outside one
        let shipped = vec!["vicehook.dll".to_string(), "KEROSENE.asi".to_string()];
        let o2 = outsiders(Some(&r.text), Some(OUT_LOG), &shipped);
        assert!(!o2.iter().any(|o| o.module == "ViceHook.dll" || o.module == "Kerosene.asi"));
    }

    #[test]
    fn outside_program_precedence() {
        // the fault in the title's own code with OBS further down: the error is not OBS's
        let rec = "larp: unhandled exception 0xc0000005 at larp.exe+0x10\n  #0  larp.exe+0x10\n  #1  graphics-hook64.dll+0x20\n  #2  ntdll.dll+0x1\n";
        let outs = outsiders(Some(rec), None, &[]);
        assert_eq!((outs.len(), outs[0].id, outs[0].at_fault, outs[0].in_stack), (1, "obs", false, true));
        assert_eq!(hint_with(Some(rec), None, &outs), Some("outside_program"));
        let t = outside_summary(&outs).unwrap();
        assert!(t.starts_with("Um programa de fora estava dentro do jogo"), "{t}");
        // the pagefile stays first when the outside program does not own the fault
        assert_eq!(hint_with(Some(rec), Some("map failed (os error 1455)"), &outs), Some("pagefile"));
        // owning the fault beats the pagefile
        let rec2 = "larp: unhandled exception 0xc0000005 at RTSSHooks64.dll+0x10\n  #0  RTSSHooks64.dll+0x10\n  #1  larp.exe+0x1\n";
        let o2 = outsiders(Some(rec2), None, &[]);
        assert_eq!((o2[0].id, o2[0].at_fault), ("rtss", true));
        assert_eq!(hint_with(Some(rec2), Some("os error 1455"), &o2), Some("outside_program"));
        // through the driver and Windows to the overlay
        let rec3 = "larp: unhandled exception 0xc0000005 at 0x1234 (execute 0x1234: nothing there)\n  #0  0x1234\n  #1  amdxc64.dll+0x1\n  #2  D3D12Core.dll+0x2\n  #3  DiscordHook64.dll+0x3\n  #4  GameOverlayRenderer64.dll+0x4\n  #5  nvspcap64.dll+0x5\n  #6  OWClient.dll+0x6\n  #7  SpecialK64.dll+0x7\n  #8  ReShade64.dll+0x8\n  #9  medal-hook64.dll+0x9\n  #10 x.asi+0xa\n";
        let o3 = outsiders(Some(rec3), None, &[]);
        let ids: Vec<&str> = o3.iter().map(|o| o.id).collect();
        assert_eq!(ids, vec!["discord", "steam", "nvidia_overlay", "overwolf", "specialk", "reshade", "medal", "mod"]);
        assert!(o3[0].at_fault && o3[1..].iter().all(|o| !o.at_fault));
        // only in play.log: listed, no hint; nothing at all: nothing
        let o4 = outsiders(Some(rec.split("  #1").next().unwrap()), Some(OUT_LOG), &[]);
        assert!(o4.iter().all(|o| !o.in_stack) && o4.len() == 4);
        assert_eq!(hint_with(None, None, &o4), None);
        assert!(outsiders(None, None, &[]).is_empty() && outside_summary(&[]).is_none());
        // the old record of the launcher's own module: nothing outside
        assert!(outsiders(Some(LOG), None, &[]).is_empty());
    }

    #[test]
    fn engine_note_does_not_break_the_records() {
        // a LARP build that ended the head line with its list: the record still starts there
        let old = "unix time 1797281334, process 67092; outside programs in the process: Steam overlay (GameOverlayRenderer64.dll)\n\
larp: unhandled exception 0xc0000005 at larp.exe+0x10 (read 0x0)\n  #0  larp.exe+0x10\n\
unix time 1797281400, process 67100\nlarp: panic on thread \"x\": y\n";
        let r = parse(old);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].unix, r[0].pid, r[0].kind), (1_797_281_334, 67092, "exception"));
        assert_eq!(r[1].pid, 67100);
        assert_eq!(header("unix time 1, process x"), None);
        // the list on a line of its own after the text: read as loaded programs, not in the stack
        let new = "unix time 1797281334, process 67092\nlarp: unhandled exception 0xc0000005 at larp.exe+0x10 (read 0x0)\n  #0  larp.exe+0x10\n\
  outside programs in the process: Steam overlay (GameOverlayRenderer64.dll), OBS game capture (graphics-hook64.dll), AMD Software overlay (amdihk64.dll), a graphics DLL from outside Windows (ReShade or another injector) (dxgi.dll)\n\
  run: 40 s since the start\n";
        let r = parse(new).remove(0);
        assert_eq!(r.head, "larp: unhandled exception 0xc0000005 at larp.exe+0x10 (read 0x0)");
        assert_eq!(engine_outside(&r.text), vec!["GameOverlayRenderer64.dll", "graphics-hook64.dll", "amdihk64.dll", "dxgi.dll"]);
        let outs = outsiders(Some(&r.text), None, &[]);
        let ids: Vec<(&str, bool, bool)> = outs.iter().map(|o| (o.id, o.in_stack, o.at_fault)).collect();
        assert_eq!(ids, vec![("steam", false, false), ("obs", false, false), ("amd_overlay", false, false)]);
        assert_eq!(hint_with(Some(&r.text), None, &outs), None, "only loaded: no hint");
    }

    #[test]
    fn amd_overlay_is_named_not_passed_over() {
        let rec = "larp: unhandled exception 0xc0000005 at amdihk64.dll+0x10\n  #0  amdihk64.dll+0x10\n  #1  graphics-hook64.dll+0x2\n  #2  larp.exe+0x1\n";
        let outs = outsiders(Some(rec), None, &[]);
        assert_eq!((outs[0].id, outs[0].at_fault), ("amd_overlay", true));
        assert_eq!((outs[1].id, outs[1].at_fault), ("obs", false));
        assert!(outside_summary(&outs).unwrap().contains("Alt+R"));
    }

    #[test]
    fn owner_is_found_the_right_way() {
        // a file of the launcher's own mods owns the fault, even one with a known name
        let rec = "larp: unhandled exception 0xc0000005 at vise_core.dll+0x1\n  #0  vise_core.dll+0x1\n  #1  graphics-hook64.dll+0x2\n";
        let outs = outsiders(Some(rec), None, &["VISE_CORE.dll".to_string()]);
        assert_eq!(outs.iter().map(|o| (o.module.as_str(), o.at_fault)).collect::<Vec<_>>(), vec![("graphics-hook64.dll", false)]);
        // an address-only frame past the first (LARP's code made at run time) owns the fault
        let rec = "larp: unhandled exception 0xc0000005 at 0x7ff0 (read 0x0)\n  #0  0x7ff0\n  #1  graphics-hook64.dll+0x2\n";
        assert!(!outsiders(Some(rec), None, &[])[0].at_fault);
        let rec = "larp: unhandled exception 0xc0000005 at 0x7ff0 (execute 0x7ff0: nothing)\n  #0  0x7ff0\n  #1  0x7ff8\n  #2  graphics-hook64.dll+0x2\n";
        assert!(!outsiders(Some(rec), None, &[])[0].at_fault);
        // a jump to bad memory: the first frame is passed over
        let rec = "larp: unhandled exception 0xc0000005 at 0x7ff0 (execute 0x7ff0: nothing)\n  #0  0x7ff0\n  #1  graphics-hook64.dll+0x2\n";
        assert!(outsiders(Some(rec), None, &[])[0].at_fault);
        // a mod with a Windows DLL's name owns the fault alone
        let log = "x INFO larp::mods: mod loaded mod_name=dinput8 path=D:\\G\\mods\\dinput8.dll\n";
        let rec = "larp: unhandled exception 0xc0000005 at dinput8.dll+0x1\n  #0  dinput8.dll+0x1\n  #1  graphics-hook64.dll+0x2\n";
        let outs = outsiders(Some(rec), Some(log), &[]);
        assert_eq!(outs.iter().map(|o| (o.id, o.at_fault)).collect::<Vec<_>>(), vec![("mod", true), ("obs", false)]);
        // a proxy beside larp.exe (not Windows' own) is not passed over as Windows'
        let log = "x INFO larp::mods: winmm.dll path=D:\\G\\bin\\winmm.dll kind=\"proxy beside larp\" when=\"loaded now\" host=real name\n";
        let rec = "larp: unhandled exception 0xc0000005 at winmm.dll+0x1\n  #0  winmm.dll+0x1\n  #1  graphics-hook64.dll+0x2\n";
        assert!(!outsiders(Some(rec), Some(log), &[])[0].at_fault);
        // Windows' own winmm.dll stays passive
        let log = "x INFO larp::mods: winmm.dll path=C:\\WINDOWS\\SYSTEM32\\WINMM.dll kind=\"Windows' own\" when=x\n";
        assert!(outsiders(Some(rec), Some(log), &[])[0].at_fault);
        // a graphics DLL from outside Windows per LARP's list is not passed over either
        let rec = "larp: unhandled exception 0xc0000005 at dxgi.dll+0x1\n  #0  dxgi.dll+0x1\n  #1  graphics-hook64.dll+0x2\n  outside programs in the process: a graphics DLL from outside Windows (ReShade or another injector) (dxgi.dll)\n";
        assert!(!outsiders(Some(rec), None, &[])[0].at_fault);
    }

    #[test]
    fn report_lists_outside_programs() {
        let t = Tmp::new("outside");
        let started = Utc::now() - chrono::Duration::seconds(30);
        let rec = OUT_REC.replace("unix time 1797281334", &format!("unix time {}", started.timestamp() + 10));
        let l = fake(&t.0.join("larp"), Some(&rec), OUT_LOG);
        let b = write_in(&t.0.join("reports"), &l, started, Some(-1_073_741_819), false, None, None, None).unwrap();
        assert_eq!(b.hint, Some("outside_program"));
        assert_eq!((b.outside[0].module.as_str(), b.outside[0].at_fault), ("vise_core.dll", true));
        let text = std::fs::read_to_string(t.0.join("reports").join(format!("{}.txt", b.id))).unwrap();
        assert!(text.contains("--- programas de fora dentro do jogo\nO erro aconteceu dentro de vise_core.dll"), "{text}");
        let (detail, hint) = early_reason(&l, started);
        assert_eq!((detail.as_deref(), hint), (Some("vise_core.dll"), Some("outside_program")));
    }

    /// The last `system commit A of B` line of play.log (larp-gpu host.rs) gives the share; from 97%
    /// up the card and the report say Windows' memory was at its limit (the 14/12 crash: 98.5%).
    #[test]
    fn windows_memory_at_its_limit() {
        let line = |a: u64, b: u64| format!("\x1b[2m2026-12-14T20:48:06Z\x1b[0m INFO larp_gpu::shadow: memory: process 8218 MB private and resident; process commit 23081 MB; system commit {a} of {b} MB\n");
        let log = format!("{}{}x\n", line(65732, 76964), line(75829, 76964));
        assert!((commit_percent(&log).unwrap() - 98.52).abs() < 0.01);
        assert_eq!(commit_full(&log), Some(98));
        // only the last line counts
        assert_eq!(commit_full(&format!("{}{}", line(75829, 76964), line(65732, 76964))), None);
        assert_eq!(commit_full(&line(74700, 76964)), Some(97));
        assert_eq!(commit_full(&line(74000, 76964)), None);
        assert_eq!(commit_percent("; process commit 6144 MB; system commit unknown\n"), None);
        assert_eq!(commit_percent("system commit 5 of 0 MB"), None);
        assert_eq!(commit_percent(""), None);
        // in the brief and in the report, from a play.log longer than the report's tail
        let t = Tmp::new("commit");
        let started = Utc::now() - chrono::Duration::seconds(30);
        let rec = format!("unix time {}, process 7\nlarp: unhandled exception 0xc0000005 at larp.exe+0x1234 (read 0x8)\n", started.timestamp() + 10);
        let mut log = line(75829, 76964);
        log.extend((1..=200).map(|i| format!("linha {i}\n")));
        let l = fake(&t.0.join("larp"), Some(&rec), &log);
        let b = write_in(&t.0.join("reports"), &l, started, Some(-1_073_741_819), false, None, None, None).unwrap();
        assert_eq!(b.commit_full, Some(98));
        let text = std::fs::read_to_string(t.0.join("reports").join(format!("{}.txt", b.id))).unwrap();
        assert!(text.contains("memoria:     Windows no limite (98%"), "{text}");
        // a calm one: nothing
        let t2 = Tmp::new("commit-ok");
        let l2 = fake(&t2.0.join("larp"), Some(&rec), &line(40000, 76964));
        assert_eq!(write_in(&t2.0.join("reports"), &l2, started, Some(-1_073_741_819), false, None, None, None).unwrap().commit_full, None);
    }

    /// "Abrir uma vez sem mods": a mod put in by hand that the built-in loader took (in the stack or
    /// only loaded) or one of the launcher's own in the stack; an overlay alone is not a mod, nor is
    /// one loaded some other way (LARP_NO_MODS would not keep it out).
    #[test]
    fn mods_in_the_crash() {
        let shipped = vec!["vise_core.dll".to_string()];
        let rec = "larp: unhandled exception 0xc0000005 at vise_core.dll+0x10\n  #0  vise_core.dll+0x10\n  #1  larp.exe+0x1\n";
        // the launcher's own mod in the stack: not an outsider, still a mod
        let outs = outsiders(Some(rec), None, &shipped);
        assert!(outs.is_empty());
        assert!(mods_involved(Some(rec), None, &outs, &shipped));
        // by hand, in the stack, loaded by the built-in loader per play.log
        let vise = "x INFO larp::mods: mod loaded mod_name=vise_core path=C:\\L\\mods\\vise_core.dll\n";
        let outs = outsiders(Some(rec), Some(vise), &[]);
        assert!(mods_involved(Some(rec), Some(vise), &outs, &[]));
        // the same in the stack with no play.log line: loaded some other way, the button would not help
        let outs = outsiders(Some(rec), None, &[]);
        assert!(outs.iter().any(|o| o.id == "mod"));
        assert!(!mods_involved(Some(rec), None, &outs, &[]));
        let asi = "larp: unhandled exception 0xc0000005 at Hand.asi+0x10\n  #0  Hand.asi+0x10\n";
        let outs = outsiders(Some(asi), Some(vise), &[]);
        assert!(outs.iter().any(|o| o.id == "mod" && o.module == "Hand.asi"));
        assert!(!mods_involved(Some(asi), Some("x INFO larp::mods: nothing\n"), &outsiders(Some(asi), None, &[]), &[]));
        // only loaded, per play.log
        let log = "x INFO larp::mods: mod loaded mod_name=Kero path=C:\\L\\mods\\Kero.asi\n";
        let outs = outsiders(None, Some(log), &[]);
        assert!(outs.iter().any(|o| o.id == "mod" && !o.in_stack));
        assert!(mods_involved(None, Some(log), &outs, &[]));
        // OBS only: no mod
        let rec = "larp: unhandled exception 0xc0000005 at graphics-hook64.dll+0x10\n  #0  graphics-hook64.dll+0x10\n";
        let outs = outsiders(Some(rec), None, &shipped);
        assert!(!mods_involved(Some(rec), None, &outs, &shipped));
        // the real crash: vise_core by hand, loaded by the built-in loader
        let r = OUT_REC.to_string();
        let outs = outsiders(Some(&r), Some(OUT_LOG), &[]);
        assert!(mods_involved(Some(&r), Some(OUT_LOG), &outs, &[]));
    }

    /// The brief's `no_mods`: only with a build that has the built-in loader (LARP_NO_MODS in larp.exe).
    #[test]
    fn no_mods_only_with_the_built_in_loader() {
        let started = Utc::now() - chrono::Duration::seconds(30);
        let rec = format!("unix time {}, process 7\nlarp: unhandled exception 0xc0000005 at vise_core.dll+0x10 (read 0x8)\n  #0  vise_core.dll+0x10\n  #1  larp.exe+0x1\n", started.timestamp() + 10);
        let log = "x INFO larp::mods: mod loaded mod_name=vise_core path=C:\\L\\mods\\vise_core.dll\n";
        for (name, exe, want) in [("nomods-with", &b"xx LARP_NO_MODS xx"[..], true), ("nomods-without", &b"xx no loader xx"[..], false)] {
            let t = Tmp::new(name);
            let l = fake(&t.0.join("larp"), Some(&rec), log);
            std::fs::create_dir_all(l.bin()).unwrap();
            std::fs::write(l.exe(), exe).unwrap();
            let b = write_in(&t.0.join("reports"), &l, started, Some(-1_073_741_819), false, None, None, None).unwrap();
            assert_eq!(b.no_mods, want, "{name}");
        }
    }

    #[test]
    fn bad_ids_refused() {
        for id in ["", "..", "a/b", "..\\x", "2026x"] {
            assert!(report_path(id).is_err(), "{id}");
        }
    }
}
