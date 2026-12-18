//! The DUKE-LARP-XESS kit: duke.ps1 run with fixed argument lists, its
//! `status -Json` read into the contract's KitStatus and Profile, and the
//! NVIDIA shader heap through `larp.exe nv-profile` (elevated).

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::larp::{self, Larp};
use crate::perf::strip_ansi;
use crate::sys;

/// How an action ended, for the screen: done, done with something left (yellow), or failed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok,
    Warn,
    #[default]
    Fail,
}

impl Outcome {
    /// duke.ps1's exit codes: 0 done; 2 finished, but something could not be done (update, native);
    /// 3 a step is left for after the game has run once (profile, setup); anything else failed.
    pub fn of_duke(code: Option<i32>) -> Outcome {
        match code {
            Some(0) => Outcome::Ok,
            // 4: setup installed and applied the profile, only the final check found a FAIL
            Some(2) | Some(3) | Some(4) => Outcome::Warn,
            _ => Outcome::Fail,
        }
    }
    fn rank(self) -> u8 {
        match self {
            Outcome::Ok => 0,
            Outcome::Warn => 1,
            Outcome::Fail => 2,
        }
    }
    /// The worse of two outcomes (for an action made of several steps).
    pub fn worst(self, o: Outcome) -> Outcome {
        if o.rank() > self.rank() {
            o
        } else {
            self
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionResult {
    /// Exit code 0.
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub output: String,
    #[serde(default)]
    pub outcome: Outcome,
    /// On a warning: the kit's line that says what was left undone.
    #[serde(default)]
    pub note: Option<String>,
    /// LARP install: the owner's files kept as they were; the zip's copy of each was written beside it as `<name>.larp-new`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<String>,
    /// A refusal the screen says in its own language: a key of `t.versao.codes` (i18n); `output` keeps
    /// the Portuguese text for the log. Absent on everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// What fills the code's text ({arg}): a tag, or the kit's own reasons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_arg: Option<String>,
}

impl ActionResult {
    pub fn refused(why: impl Into<String>) -> Self {
        ActionResult { ok: false, exit_code: None, output: why.into(), outcome: Outcome::Fail, note: None, kept: Vec::new(), code: None, code_arg: None }
    }
    /// [`refused`](Self::refused) with a code the screen translates (`t.versao.codes[code]`, `{arg}` = `arg`).
    pub fn refused_code(code: &str, arg: Option<&str>, why: impl Into<String>) -> Self {
        ActionResult { code: Some(code.to_string()), code_arg: arg.map(str::to_string), ..Self::refused(why) }
    }
    /// A step that only succeeds or fails (no warning).
    pub fn done(ok: bool, exit_code: Option<i32>, output: String) -> Self {
        let outcome = if ok { Outcome::Ok } else { Outcome::Fail };
        ActionResult { ok, exit_code, output, outcome, note: None, kept: Vec::new(), code: None, code_arg: None }
    }
    /// A duke.ps1 run, read by its exit code (2, 3 and 4 are warnings, with the line that says why).
    pub fn from_duke(exit_code: Option<i32>, output: String) -> Self {
        let outcome = Outcome::of_duke(exit_code);
        let note = if exit_code == Some(4) {
            Some(check_failed_note(&output))
        } else {
            (outcome == Outcome::Warn).then(|| warn_note(&output)).flatten()
        };
        ActionResult { ok: exit_code == Some(0), exit_code, output, outcome, note, kept: Vec::new(), code: None, code_arg: None }
    }
}

/// setup's exit 4 (as PERFIL-*.bat / INSTALAR-TUDO.bat report it): the kit and the profile WERE
/// applied, only the final check found FAIL lines, which are listed.
pub fn check_failed_note(output: &str) -> String {
    let fails: Vec<&str> = output.lines().filter_map(|l| l.trim().strip_prefix("FAIL")).map(str::trim).filter(|l| !l.is_empty()).collect();
    let what = if fails.is_empty() { "falhas (veja o Log)".to_string() } else { fails.join(" | ") };
    let mut s = format!("Aplicado, mas a verificação final acusou: {what}");
    if s.chars().count() > 600 {
        s = s.chars().take(600).collect::<String>() + "...";
    }
    s
}

/// The line of duke.ps1's output that says what was left undone: the list `update` prints after
/// "this could NOT be done:", else a WARNING (the one saying NOT first), else the last line.
pub fn warn_note(output: &str) -> Option<String> {
    let lines: Vec<&str> = output.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let cut = |s: String| -> String {
        if s.chars().count() > 600 {
            let mut t: String = s.chars().take(600).collect();
            t.push_str("...");
            t
        } else {
            s
        }
    };
    if let Some(i) = lines.iter().rposition(|l| l.contains("could NOT be done")) {
        let items: Vec<&str> = lines[i + 1..].iter().filter_map(|l| l.strip_prefix("- ")).map(str::trim).collect();
        if !items.is_empty() {
            return Some(cut(items.join(" | ")));
        }
    }
    let warns: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("WARNING:")).map(str::trim).filter(|w| !w.is_empty()).collect();
    if let Some(w) = warns.iter().find(|w| w.contains(" NOT ")).or(warns.last()) {
        return Some(cut(w.to_string()));
    }
    lines.last().map(|l| cut(l.to_string()))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KitAction {
    Check,
    Update,
    NativeInstall,
    NativeRemove,
    Diag,
    Export,
    Restore,
    /// Installer\reconstruir.ps1, not duke.ps1: see [`rebuild`].
    Rebuild,
}

impl KitAction {
    /// The duke.ps1 arguments for an action. Fixed lists (empty for `rebuild`, which is not duke.ps1).
    pub fn args(self) -> &'static [&'static str] {
        match self {
            KitAction::Check => &["check"],
            KitAction::Update => &["update"],
            KitAction::NativeInstall => &["native", "install"],
            KitAction::NativeRemove => &["native", "remove"],
            KitAction::Diag => &["diag"],
            KitAction::Export => &["export"],
            KitAction::Restore => &["restore"],
            KitAction::Rebuild => &[],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            KitAction::Check => "check",
            KitAction::Update => "update",
            KitAction::NativeInstall => "native_install",
            KitAction::NativeRemove => "native_remove",
            KitAction::Diag => "diag",
            KitAction::Export => "export",
            KitAction::Restore => "restore",
            KitAction::Rebuild => "rebuild",
        }
    }
    /// Actions that change the game's files: never while it runs.
    pub fn changes_game(self) -> bool {
        // `restore` without -Name only lists the backups.
        matches!(self, KitAction::Update | KitAction::NativeInstall | KitAction::NativeRemove)
    }
}

// ------------------------------------------------------------------ running duke.ps1

static BUSY: Mutex<()> = Mutex::new(());

/// The console's OEM code page (850 on a Portuguese Windows, 437 on an English one): what
/// Windows PowerShell writes to a pipe when the script does not set an output encoding.
pub const CP_OEMCP: u32 = 1;

/// Bytes in a code page as text, through Windows (MultiByteToWideChar). None when Windows
/// does not know the code page or the bytes do not convert.
pub fn decode_cp(bytes: &[u8], cp: u32) -> Option<String> {
    use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    if bytes.is_empty() {
        return Some(String::new());
    }
    // SAFETY: a size query (no output buffer) over a live slice.
    let n = unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None) };
    if n <= 0 {
        return None;
    }
    let mut wide = vec![0u16; n as usize];
    // SAFETY: the buffer has the size the query above returned.
    let n = unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide)) };
    (n > 0).then(|| String::from_utf16_lossy(&wide[..n as usize]))
}

/// PowerShell output as text: UTF-8 when it is (the kit sets UTF-8 output), else the console's
/// OEM code page (accents from Windows itself, such as its error messages), else byte by byte.
pub fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode_cp(bytes, CP_OEMCP).unwrap_or_else(|| bytes.iter().map(|&b| b as char).collect()),
    }
}

/// One line of output: decoded as [`decode_text`], line end and colour codes taken off.
fn decode(bytes: &[u8]) -> String {
    let s = decode_text(bytes);
    strip_ansi(s.trim_end_matches(['\r', '\n']))
}

/// Shown when Windows refused to run the kit's scripts (an execution policy set by Group Policy,
/// which `-ExecutionPolicy Bypass` cannot override, or AllSigned).
pub const POLICY_BLOCKED: &str = "O Windows bloqueou os scripts do kit (politica de execucao do PowerShell). \
Neste PC a politica vem de uma regra do Windows (Diretiva de Grupo, AllSigned ou o antivirus) que o launcher nao pode passar por cima. \
Peca a quem administra o PC para liberar os scripts da pasta do kit, ou use um PC sem essa restricao.";

/// Whether PowerShell's output says the script was refused by the execution policy
/// (English and Portuguese Windows; the error id is the same in every language).
pub fn policy_blocked(output: &str) -> bool {
    let o = output.to_lowercase();
    [
        // the help topic every language's message points to, and the error's category
        "about_execution_policies",
        "pssecurityexception",
        "running scripts is disabled",
        "is not digitally signed",
        "execucao de scripts foi desabilitada",
        "execução de scripts foi desabilitada",
        "nao esta assinado digitalmente",
        "não está assinado digitalmente",
    ]
    .iter()
    .any(|k| o.contains(k))
}

pub type Held = std::sync::MutexGuard<'static, ()>;

/// The kit's lock, for a caller that runs several steps as one (the LARP update).
/// A lock left poisoned by a panic is taken over, not left closed forever.
pub fn hold() -> Option<Held> {
    match BUSY.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// True while a kit action (or the LARP update, a vault sync or restore) holds the kit's lock.
pub fn busy() -> bool {
    matches!(BUSY.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// How long a kit action waits for a background vault sync (app_info reports no kit_busy then).
const SYNC_WAIT: std::time::Duration = std::time::Duration::from_secs(45);

/// As [`hold`], but while the lock belongs to a background vault sync (not a restore) it waits
/// for it, up to [`SYNC_WAIT`]: the screen shows the kit free meanwhile, so a click is not refused.
pub fn hold_patient() -> Option<Held> {
    wait_for(SYNC_WAIT, hold, || crate::vault::busy() && !crate::vault::restoring())
}

fn wait_for<T>(wait: std::time::Duration, take: impl Fn() -> Option<T>, syncing: impl Fn() -> bool) -> Option<T> {
    let end = std::time::Instant::now() + wait;
    loop {
        if let Some(h) = take() {
            return Some(h);
        }
        if !syncing() || std::time::Instant::now() >= end {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Runs PowerShell with `args` in the LARP folder, each output line to `emit`, and collects them.
/// One kit run at a time (a background vault sync is waited for).
pub fn run_ps(larp: &Larp, args: Vec<String>, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    let Some(held) = hold_patient() else {
        return ActionResult::refused("Outra acao do kit ainda esta rodando. Espere ela terminar.");
    };
    run_ps_held(larp, args, emit, &held)
}

/// How long a kit action may run before it is taken for hung and stopped (the lock and the Jogar
/// button would be held forever otherwise).
const ACTION_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// `duke status -Json` takes 2 s; a minute means it hung.
const STATUS_TIMEOUT: Duration = Duration::from_secs(60);
/// The native rebuild compiles the build (development folder only).
const REBUILD_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);

/// Shown when a kit script was stopped for running too long.
pub const TIMED_OUT: &str = "O kit demorou demais para responder e foi interrompido. Tente de novo; se continuar, reinicie o PC.";

/// Stops a PowerShell run and whatever it started (taskkill /T), so its pipes close.
pub(crate) fn kill_tree(child: &mut std::process::Child) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(larp::CREATE_NO_WINDOW)
        .status();
    let _ = child.kill();
}

/// Waits for `child` up to `limit`; past it the run is stopped. None: it was stopped (timed out).
fn wait_or_kill(child: &mut std::process::Child, limit: Duration) -> Option<std::process::ExitStatus> {
    wait_until(limit, || child.try_wait().ok().flatten()).or_else(|| {
        kill_tree(child);
        let _ = child.wait();
        None
    })
}

/// Polls `done` until it gives a value or `limit` passes.
fn wait_until<T>(limit: Duration, mut done: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(v) = done() {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// As [`run_ps`], under the lock the caller already holds.
fn run_ps_held(larp: &Larp, args: Vec<String>, emit: &(dyn Fn(String) + Sync), held: &Held) -> ActionResult {
    run_ps_held_for(larp, args, emit, held, ACTION_TIMEOUT)
}

/// As [`run_ps_held`], stopped after `limit`.
fn run_ps_held_for(larp: &Larp, args: Vec<String>, emit: &(dyn Fn(String) + Sync), held: &Held, limit: Duration) -> ActionResult {
    // a ShieldSix root whose kit has no record yet: `duke install` first (one more try after a failed one at start)
    if duke_command(larp, &args).is_some_and(needs_record) {
        // the install runs in silence (10 to 30 s): one line so the action does not look stopped
        if register_due(crate::dist::is_root(&larp.root), registered(larp), FORCE_PENDING.load(Ordering::SeqCst)) {
            emit(PREPARING.to_string());
        }
        if let Some(why) = record_refusal(ensure_registered_held(larp, held), || registered(larp)) {
            emit(why.clone());
            return ActionResult::refused_code("kit_unregistered", None, why);
        }
    }
    let mut child = match larp::ps_command(larp, &args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return ActionResult::refused(format!("Nao consegui iniciar o PowerShell: {e}")),
    };
    let out = Arc::new(Mutex::new(String::new()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut timed_out = false;
    let mut code = None;
    std::thread::scope(|s| {
        let pump = |r: Box<dyn Read + Send>| {
            let out = out.clone();
            move || {
                let mut r = BufReader::new(r);
                let mut buf = Vec::new();
                while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                    let line = decode(&buf);
                    buf.clear();
                    if let Ok(mut o) = out.lock() {
                        o.push_str(&line);
                        o.push('\n');
                    }
                    emit(line);
                }
            }
        };
        if let Some(o) = stdout {
            s.spawn(pump(Box::new(o)));
        }
        if let Some(e) = stderr {
            s.spawn(pump(Box::new(e)));
        }
        // the pumps end when the pipes close: at the script's end, or when a hung one is stopped
        match wait_or_kill(&mut child, limit) {
            Some(st) => code = st.code(),
            None => timed_out = true,
        }
    });
    let output = out.lock().map(|o| o.clone()).unwrap_or_default();
    invalidate_status();
    if timed_out {
        emit(TIMED_OUT.to_string());
        let mut r = ActionResult::from_duke(None, format!("{output}{TIMED_OUT}\n"));
        r.outcome = Outcome::Fail;
        r.ok = false;
        r.note = Some(TIMED_OUT.to_string());
        r.code = Some("kit_timeout".into());
        return r;
    }
    with_policy_note(ActionResult::from_duke(code, output))
}

/// A failed run whose output is the execution policy's refusal carries the plain explanation.
fn with_policy_note(mut r: ActionResult) -> ActionResult {
    if r.outcome == Outcome::Fail && policy_blocked(&r.output) {
        r.note = Some(POLICY_BLOCKED.to_string());
        r.output = format!("{POLICY_BLOCKED}\n\n{}", r.output);
    }
    r
}

fn duke_args(larp: &Larp, tail: &[&str]) -> Vec<String> {
    let mut a: Vec<String> = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"].iter().map(|s| s.to_string()).collect();
    a.push(larp.duke_ps1().to_string_lossy().into_owned());
    a.extend(tail.iter().map(|s| s.to_string()));
    a.push("-LarpDir".into());
    a.push(larp.root.to_string_lossy().into_owned());
    a
}

/// A larp.exe anywhere, or a start by this launcher still on its way (PowerShell up, game not yet).
pub fn game_running() -> bool {
    crate::game::running()
}

pub fn run_action(larp: &Larp, action: KitAction, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    if action == KitAction::Rebuild {
        let r = rebuild(larp, emit);
        return ActionResult::done(r.ok, r.exit_code, r.output);
    }
    let Some(held) = hold_patient() else {
        return ActionResult::refused("Outra acao do kit ainda esta rodando. Espere ela terminar.");
    };
    run_action_held(larp, action, emit, &held)
}

/// As [`run_action`], under the lock the caller already holds.
pub fn run_action_held(larp: &Larp, action: KitAction, emit: &(dyn Fn(String) + Sync), held: &Held) -> ActionResult {
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    if action == KitAction::Rebuild {
        return ActionResult::refused("A reconstrucao da build nativa roda sozinha, nao dentro de outra acao.");
    }
    if action.changes_game() && game_running() {
        return ActionResult::refused("Feche o jogo antes: esta acao mexe nos arquivos do jogo.");
    }
    // the kit refuses update and native while a version swap is on record (duke.ps1 versao): said here plainly
    if action.changes_game() {
        if let Some(tag) = versao_record(larp) {
            let why = versao_blocked(&tag);
            emit(why.clone());
            return ActionResult::refused_code("versao_blocked", Some(&tag), why);
        }
    }
    if action == KitAction::NativeInstall {
        let folder = match native_install_folder(larp) {
            Ok(f) => f,
            Err(e) => {
                emit(e.clone());
                return ActionResult::refused(e);
            }
        };
        emit(format!("Build nativa escolhida: {folder}"));
        return run_ps_held(larp, duke_args(larp, &["native", "install", "-Stage", &folder]), emit, held);
    }
    run_ps_held(larp, duke_args(larp, action.args()), emit, held)
}

/// A Fonte\ folder name or stage handed to `-Stage`: never read as a switch, nothing but letters, digits, - _ .
fn valid_stage(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The native build to install for an official exe of hash `official_sha`: the saved stage when
/// one fits, else the highest stage letter (C before A); among builds of one stage, by folder name.
/// Never by file date. Returns (Fonte\ folder, stage).
#[cfg(test)]
pub fn pick_native(manifests: &[(String, larp::NativeBuild)], official_sha: &str, saved: Option<&str>) -> Option<(String, String)> {
    let fit: Vec<&(String, larp::NativeBuild)> =
        manifests.iter().filter(|(_, m)| !official_sha.is_empty() && m.replaces_sha256.eq_ignore_ascii_case(official_sha)).collect();
    pick_among(fit, saved)
}

/// The saved stage when one fits, else the highest stage letter, then the folder name.
fn pick_among(mut fit: Vec<&(String, larp::NativeBuild)>, saved: Option<&str>) -> Option<(String, String)> {
    fit.sort_by(|a, b| b.1.stage.cmp(&a.1.stage).then_with(|| b.0.cmp(&a.0)));
    let chosen = saved.and_then(|s| fit.iter().find(|(_, m)| m.stage == s)).or(fit.first())?;
    (valid_stage(&chosen.0) && valid_stage(&chosen.1.stage)).then(|| (chosen.0.clone(), chosen.1.stage.clone()))
}

/// The native build for a LARP folder by its VERSION, never by the hash of bin\larp.exe: the builds
/// whose `forBuild` is the release BUILD.txt's first line `line` names (FULL or UPDATE alike), when
/// the package's key files are there (`missing` empty). The exe in place (official, the kit's own,
/// renamed, modded or unknown) does not count: the kit keeps it by its own hash before the swap.
pub fn pick_native_for_folder(manifests: &[(String, larp::NativeBuild)], line: Option<&str>, missing: &[String], saved: Option<&str>) -> Option<(String, String)> {
    let fit: Vec<&(String, larp::NativeBuild)> = manifests.iter().filter(|(_, m)| larp::native_folder_ok(line, &m.for_build, missing)).collect();
    pick_among(fit, saved)
}

/// The official exe a LARP folder stands on: bin\larp.exe, or, when that is a native build of
/// the kit, the official exe that build took the place of.
#[cfg(test)]
pub fn official_sha(manifests: &[(String, larp::NativeBuild)], exe_sha: &str) -> String {
    manifests
        .iter()
        .find(|(_, m)| m.is_exe(exe_sha))
        .map(|(_, m)| m.replaces_sha256.clone())
        .unwrap_or_else(|| exe_sha.to_string())
}

/// The Fonte\ folder `native install` gets as `-Stage`, chosen as [`pick_native_for_folder`] does.
pub fn native_install_folder(larp: &Larp) -> Result<String, String> {
    let manifests = larp::native_manifests_for(larp);
    if manifests.is_empty() {
        return Err("O kit não tem a build do ShieldSix (Fonte\\<etapa>\\BUILD-NATIVA.json).".into());
    }
    let line = larp::build_line(larp);
    let missing = larp::native_folder_missing(larp);
    pick_native_for_folder(&manifests, line.as_deref(), &missing, None).map(|(f, _)| f).ok_or_else(|| {
        folder_reason(line.as_deref(), &newest_for_build(&manifests).unwrap_or_default(), &missing)
    })
}

/// The `forBuild` of the kit's most complete native build (the release it was made for).
fn newest_for_build(manifests: &[(String, larp::NativeBuild)]) -> Option<String> {
    let mut all: Vec<&(String, larp::NativeBuild)> = manifests.iter().collect();
    all.sort_by(|a, b| b.1.stage.cmp(&a.1.stage).then_with(|| b.0.cmp(&a.0)));
    all.first().map(|(_, m)| m.for_build.clone())
}

/// Why the build of the kit does not go in this LARP folder, calmly: another release, or the
/// package is not whole. The exe is never touched then.
pub fn folder_reason(line: Option<&str>, for_build: &str, missing: &[String]) -> String {
    let want = larp::version_of(for_build).unwrap_or_else(|| for_build.to_string());
    let same = !for_build.is_empty() && line.is_some_and(|l| larp::build_family(l) == larp::build_family(for_build));
    match line {
        _ if same && !missing.is_empty() => format!("A pasta do jogo está incompleta (falta {}). Nada foi mudado no larp.exe.", missing.join(", ")),
        Some(l) => match larp::version_of(l) {
            // same version, another package (another card's): the whole names say the difference
            Some(v) if v == want => format!("Sua versão é {}; a build do ShieldSix é para {}. Nada foi mudado no larp.exe.", larp::build_family(l), larp::build_family(for_build)),
            v => format!("Sua versão é {}; a build do ShieldSix é para {want}. Nada foi mudado no larp.exe.", v.unwrap_or_else(|| l.to_string())),
        },
        None => format!("A pasta não diz a versão (BUILD.txt); a build do ShieldSix é para {want}. Nada foi mudado no larp.exe."),
    }
}

/// When bin\larp.exe already is one of the kit's native builds (by hash): the Fonte\ folder of it.
pub fn native_in_place(manifests: &[(String, larp::NativeBuild)], exe_sha: &str) -> Option<String> {
    manifests
        .iter()
        .find(|(_, m)| m.is_exe(exe_sha))
        .map(|(f, _)| f.clone())
        .filter(|f| valid_stage(f))
}

// ------------------------------------------------------------------ native build in one click

/// Whether the kit's prebuilt native build (the ShieldSix build: every profile runs on it) can go in
/// for this LARP, and what it is. It goes in once (first profile, or the Kit button), by the
/// folder's version, whatever exe is there (kept by its own hash); never again by itself after
/// "back to the official LARP" (`opted_out`) until installed by asking.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct NativeOffer {
    /// The folder is the package a native build of the kit was made for, the build is not in place
    /// and the owner did not go back to the official LARP: it goes in at the next profile apply.
    pub ok: bool,
    /// bin\larp.exe already is one of the kit's native builds.
    pub in_place: bool,
    /// The kit has native builds at all (Fonte\*\BUILD-NATIVA.json).
    pub has_builds: bool,
    /// This LARP folder is the package (version and key files) a native build of the kit is for.
    pub compatible: bool,
    /// "Voltar ao LARP oficial" was asked for (state.json `nativeOptOut`): profiles 7 and 8 stay
    /// unavailable and nothing puts the build in by itself until it is installed again in Kit.
    pub opted_out: bool,
    /// Calm reason when the folder is not compatible ("Sua versão é v1.3.1; a build ... é para v1.3.0").
    pub reason: Option<String>,
    /// BUILD.txt's first line.
    pub build_line: Option<String>,
    /// Key files of the package that are not there.
    pub missing_files: Vec<String>,
    pub folder: Option<String>,
    pub stage: Option<String>,
    /// The LARP version the build was made for ("v1.3.0"): the fitting one, else the kit's newest.
    pub for_version: Option<String>,
    /// The LARP version of the folder (BUILD.txt).
    pub installed_version: Option<String>,
    /// What it replaces.
    pub file: String,
    pub bytes: Option<u64>,
    pub sha256: Option<String>,
    /// The build's source changes (changes.diff) are in its Fonte\ folder.
    pub source: bool,
    /// Intel's DLLs the native build loads from bin\xess, as the kit's XeSS\MANIFEST.json records
    /// them (version, size, SHA-256, signer); empty when the kit has no manifest.
    pub dlls: Vec<NativeDll>,
    /// Where the kit's Intel DLLs come from (manifest origin + tag), for the confirmation.
    pub dll_origin: Option<String>,
    /// A LARP version swap is on the kit's record (`duke.ps1 versao`, its tag): the kit refuses
    /// `native` until `versao -Restore`, so nothing is offered meanwhile.
    pub versao: Option<String>,
}

/// One Intel DLL of the kit (XeSS\MANIFEST.json `files[]`).
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct NativeDll {
    pub name: String,
    pub component: Option<String>,
    pub version: Option<String>,
    pub bytes: Option<u64>,
    pub sha256: Option<String>,
    pub signer: Option<String>,
}

/// The Intel DLLs and their origin from the text of XeSS\MANIFEST.json (nothing on a bad file).
pub fn xess_manifest_dlls(text: &str) -> (Vec<NativeDll>, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return (Vec::new(), None);
    };
    let s = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
    let dlls = v
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let name = s(f, "name")?;
                    Some(NativeDll {
                        name,
                        component: s(f, "component"),
                        version: s(f, "version"),
                        bytes: f.get("bytes").and_then(Value::as_u64),
                        sha256: s(f, "sha256").map(|h| h.to_uppercase()),
                        signer: s(f, "signer"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let origin = match (s(&v, "origin"), s(&v, "tag")) {
        (Some(o), Some(t)) => Some(format!("{o} {t}")),
        (o, _) => o,
    };
    (dlls, origin)
}

/// [`NativeOffer`] from the manifests, the hash of bin\larp.exe and what was read of the folder
/// (BUILD.txt's first line, the key files missing, the opt-out of state.json). No file reads.
pub fn native_offer_of(manifests: &[(String, larp::NativeBuild)], exe_sha: &str, line: Option<&str>, missing: &[String], opted_out: bool) -> NativeOffer {
    let in_place = native_in_place(manifests, exe_sha).is_some();
    // "dist própria": the ShieldSix root carries the build itself (larp.exe is it, BUILD.txt has our
    // line): the folder is the one the build was made for, nothing to install and nothing to refuse.
    if let Some((folder, m)) = manifests.iter().find(|(_, m)| larp::dist_gate(line, exe_sha, m)) {
        return NativeOffer {
            ok: false,
            in_place: true,
            has_builds: true,
            compatible: true,
            opted_out: false,
            reason: None,
            build_line: line.map(str::to_string),
            missing_files: missing.to_vec(),
            folder: Some(folder.clone()),
            stage: Some(m.stage.clone()),
            for_version: larp::version_of(&m.for_build),
            installed_version: line.and_then(larp::version_of),
            file: "bin\\larp.exe".into(),
            bytes: None,
            sha256: Some(m.sha256.to_uppercase()),
            source: false,
            dlls: Vec::new(),
            dll_origin: None,
            versao: None,
        };
    }
    let picked = pick_native_for_folder(manifests, line, missing, None);
    let newest = {
        let mut all: Vec<&(String, larp::NativeBuild)> = manifests.iter().collect();
        all.sort_by(|a, b| b.1.stage.cmp(&a.1.stage).then_with(|| b.0.cmp(&a.0)));
        all.first().map(|(_, m)| m.clone())
    };
    let chosen = picked.as_ref().and_then(|(f, _)| manifests.iter().find(|(g, _)| g == f)).map(|(_, m)| m.clone());
    let compatible = picked.is_some();
    let reason = (!compatible && !manifests.is_empty()).then(|| folder_reason(line, &newest.as_ref().map(|m| m.for_build.clone()).unwrap_or_default(), missing));
    NativeOffer {
        ok: !in_place && compatible && !opted_out,
        in_place,
        has_builds: !manifests.is_empty(),
        compatible,
        opted_out,
        reason,
        build_line: line.map(str::to_string),
        missing_files: missing.to_vec(),
        folder: picked.as_ref().map(|(f, _)| f.clone()),
        stage: picked.map(|(_, s)| s),
        for_version: chosen.as_ref().or(newest.as_ref()).and_then(|m| larp::version_of(&m.for_build)),
        installed_version: line.and_then(larp::version_of),
        file: "bin\\larp.exe".into(),
        bytes: None,
        sha256: chosen.map(|m| m.sha256.to_uppercase()),
        source: false,
        dlls: Vec::new(),
        dll_origin: None,
        versao: None,
    }
}

/// The kit's record (Backups\state.json): "back to the official LARP" was asked for
/// (`nativeOptOut`), and the native build on record (`replaced[0].nativeSha256`), read without PowerShell.
fn native_record(larp: &Larp) -> (bool, Option<String>) {
    let Ok(t) = std::fs::read_to_string(larp.kit().join("Backups").join("state.json")) else { return (false, None) };
    native_record_of(&t)
}

/// [`native_record`] from the text of state.json. A record written before the opt-out existed (the
/// owner's install of the earlier build included) reads as installed, not opted out.
pub fn native_record_of(text: &str) -> (bool, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return (false, None) };
    let opted = v.get("nativeOptOut").and_then(Value::as_bool).unwrap_or(false);
    let sha = v
        .get("replaced")
        .and_then(|r| if r.is_array() { r.get(0).cloned() } else { Some(r.clone()) })
        .and_then(|r| r.get("nativeSha256").and_then(Value::as_str).map(str::to_string))
        .filter(|s| !s.is_empty());
    (opted, sha)
}

/// What `native_install_apply` would install for this LARP (hashes bin\larp.exe).
pub fn native_offer(larp: &Larp) -> NativeOffer {
    let manifests = larp::native_manifests_for(larp);
    // kept by size and modification time: the screen asks for it often
    let sha = crate::build_id::sha_cached(&larp.exe()).unwrap_or_default();
    let line = larp::build_line(larp);
    let missing = larp::native_folder_missing(larp);
    let (opted_out, _) = native_record(larp);
    let mut o = native_offer_of(&manifests, &sha, line.as_deref(), &missing, opted_out);
    if let Some(f) = o.folder.as_deref() {
        let dir = larp.kit().join("Fonte").join(f);
        // the kit's copy: shield.exe from 0.6.2 on, larp.exe in the folders made before
        o.bytes = std::fs::metadata(larp::exe_in(&dir)).ok().map(|m| m.len());
        o.source = dir.join("changes.diff").is_file();
        // the exe the manifest names must be there: else nothing to install
        o.ok = o.ok && o.bytes.is_some();
    }
    if let Ok(t) = std::fs::read_to_string(larp.kit().join("XeSS").join("MANIFEST.json")) {
        (o.dlls, o.dll_origin) = xess_manifest_dlls(&t);
    }
    if let Some(tag) = versao_record(larp) {
        o.ok = false;
        o.reason = Some(versao_blocked(&tag));
        o.versao = Some(tag);
    }
    o
}

/// `requires` of Profiles\<id>.json.
fn profile_requires(larp: &Larp, id: &str) -> Vec<String> {
    let t = std::fs::read_to_string(larp.profiles_dir().join(format!("{id}.json"))).unwrap_or_default();
    serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}'))
        .ok()
        .and_then(|v| v.get("requires").and_then(Value::as_array).cloned())
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

pub fn needs_native(requires: &[String]) -> bool {
    requires.iter().any(|r| r == "xess_sr" || r == "xefg_native")
}

fn joined(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}\n{b}")
    }
}

/// Installs the kit's native build (when it is not in place) and applies profile `id`, as one
/// action under one lock, with the game closed: the first profile on a compatible folder puts the
/// ShieldSix build in, once (no profile change takes it out again). When the install fails, a
/// profile that needs it is not applied (and the exe this call put in goes back); one that runs on
/// any exe (1-6, 9) is applied on the exe in place, with the reason said. When the profile fails,
/// the exe this call put in goes back (`native undo`: no opt-out recorded).
pub fn native_install_apply(larp: &Larp, id: &str, emit_native: &(dyn Fn(String) + Sync), emit_profile: &(dyn Fn(String) + Sync)) -> ActionResult {
    native_install_apply_with(larp, id, false, emit_native, emit_profile)
}

/// As [`native_install_apply`], with the OptiScaler choice of profile 9.
pub fn native_install_apply_with(larp: &Larp, id: &str, replace_optiscaler: bool, emit_native: &(dyn Fn(String) + Sync), emit_profile: &(dyn Fn(String) + Sync)) -> ActionResult {
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    if !profile_ids(larp).iter().any(|p| p == id) {
        return ActionResult::refused(format!("Perfil desconhecido: {id}"));
    }
    let Some(held) = hold() else {
        return ActionResult::refused("Outra acao do kit ainda esta rodando. Espere ela terminar.");
    };
    if game_running() {
        return ActionResult::refused("Feche o jogo antes: esta ação troca o executável do jogo e muda o perfil.");
    }
    let offer = native_offer(larp);
    let needs = needs_native(&profile_requires(larp, id));
    if !offer.ok && !offer.in_place && needs {
        let why = if offer.opted_out {
            "Arquivos do ShieldSix incompletos. Reinstale o ShieldSix. Nada foi mudado.".to_string()
        } else {
            offer.reason.clone().unwrap_or_else(|| "A build do ShieldSix não serve para esta pasta do jogo. Nada foi mudado.".to_string())
        };
        if let Some(tag) = offer.versao.as_deref() {
            return ActionResult::refused_code("versao_blocked", Some(tag), why);
        }
        return ActionResult::refused(why);
    }
    let fresh = offer.ok;
    let mut output = String::new();
    let mut native_note: Option<String> = None;
    if fresh {
        let r = run_action_held(larp, KitAction::NativeInstall, emit_native, &held);
        output = r.output.clone();
        if r.outcome != Outcome::Ok {
            // exit 2: the exe went in but Intel's DLLs did not; the exe in place goes back
            let undo = undo_native(larp, offer.sha256.as_deref(), emit_native, &held);
            output = joined(&output, &undo);
            let why = format!("A build do ShieldSix NAO entrou{}", r.note.map(|n| format!(": {n}")).unwrap_or_default());
            if needs {
                let mut f = ActionResult::from_duke(r.exit_code, output);
                f.ok = false;
                f.outcome = Outcome::Fail;
                f.note = Some(why);
                return f;
            }
            native_note = Some(format!("{why}. O perfil {id} roda no executável que já estava."));
        }
    }
    let p = apply_profile_held_with(larp, id, replace_optiscaler, emit_profile, &held);
    output = joined(&output, &p.output);
    let put_in = fresh && native_note.is_none();
    if p.outcome == Outcome::Fail {
        let undo = if put_in { undo_native(larp, offer.sha256.as_deref(), emit_native, &held) } else { String::new() };
        let mut f = ActionResult::from_duke(p.exit_code, joined(&output, &undo));
        f.ok = false;
        f.outcome = Outcome::Fail;
        f.note = if p.output.contains("settings.ini yet") {
            // LARP que nunca rodou: o jogo cria data\<id>\settings.ini na primeira abertura
            Some("Abra o jogo uma vez e feche, depois escolha o perfil de novo. Nada foi mudado (o executável do jogo ficou como estava).".into())
        } else {
            p.note.or(Some(format!("O perfil {id} NAO foi aplicado.")))
        };
        return f;
    }
    match native_note {
        Some(n) => ActionResult { output, outcome: p.outcome.worst(Outcome::Warn), note: Some(n), ..p },
        None => ActionResult { output, ..p },
    }
}

/// `native undo` when bin\larp.exe is the native build `sha` (what this call put in): the exe that
/// was there goes back, with no "back to the official LARP" on record. Its output.
fn undo_native(larp: &Larp, sha: Option<&str>, emit: &(dyn Fn(String) + Sync), held: &Held) -> String {
    let now = larp::sha256_file(&larp.exe()).unwrap_or_default();
    if sha.is_none_or(|s| !s.eq_ignore_ascii_case(&now)) {
        return String::new();
    }
    emit("Desfazendo: o executável do jogo que estava volta para o lugar.".into());
    let r = run_duke_held(larp, &["native", "undo"], emit, held);
    if r.outcome == Outcome::Fail {
        format!("{}\nNAO deu para pôr o executável do jogo de volta. Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.", r.output)
    } else {
        r.output
    }
}

/// The ShieldSix build was on record in this folder and bin\larp.exe is another file now (the LARP
/// updater, a repair, a hand change): when the folder still is the package it was made for, it goes
/// back in (the exe found there kept by its own hash). None when there is nothing to do, or it
/// cannot run now (game open, another kit action); the version reason stays on the offer.
pub fn native_heal(larp: &Larp, emit: &(dyn Fn(String) + Sync)) -> Option<ActionResult> {
    if !larp.kit_found() || game_running() {
        return None;
    }
    let (_, recorded) = native_record(larp);
    let recorded = recorded?;
    let now = larp::sha256_file(&larp.exe()).ok()?;
    if recorded.eq_ignore_ascii_case(&now) {
        return None;
    }
    let offer = native_offer(larp);
    if !offer.ok {
        return None;
    }
    let held = hold()?;
    emit("O bin\\larp.exe foi trocado; a pasta continua na mesma versão: a build do ShieldSix volta para o lugar.".into());
    Some(run_action_held(larp, KitAction::NativeInstall, emit, &held))
}

/// The profile in use by the kit's own record (Backups\state.json), read without PowerShell.
pub fn recorded_profile(larp: &Larp) -> Option<String> {
    let t = std::fs::read_to_string(larp.kit().join("Backups").join("state.json")).ok()?;
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    v.get("profile").and_then(Value::as_str).map(str::to_string).filter(|p| valid_id(p))
}

/// The Xbox the game starts as, by the kit's own record (Backups\state.json `choices.console.value`,
/// `duke.ps1 option -Key console`), read without PowerShell. With no valid choice there, the console
/// this PC carries ([`default_series_x`]): Series X on a card of 15000 MB or more, else Series S.
pub fn chosen_series_x(larp: &Larp) -> bool {
    let hw = crate::sys::hardware();
    chosen_series_x_in(larp, default_series_x(hw.vram_mb.unwrap_or(0), hw.gpu_integrated, hw.ram_gb))
}

/// [`chosen_series_x`] with the default for no choice given (tests).
fn chosen_series_x_in(larp: &Larp, default_x: bool) -> bool {
    let Ok(t) = std::fs::read_to_string(larp.kit().join("Backups").join("state.json")) else { return default_x };
    let Ok(v) = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) else { return default_x };
    match v.pointer("/choices/console/value").and_then(Value::as_str) {
        Some("series-x") => true,
        Some("series-s") => false,
        _ => default_x,
    }
}

/// Card memory from which a start with no console chosen is a Series X: the kit's `recommended` fit
/// (duke.ps1 Get-SeriesXFit) and the engine's own advice (lane-V recommend.rs asks Series S only up to
/// its 12 GB tier).
pub const SERIES_X_FROM_MB: u64 = 15000;
/// RAM (GB) a Series X start needs beside that card (mysetup.rs and duke.ps1 Get-DefaultConsole: 15).
pub const SERIES_X_MIN_RAM_GB: f64 = 15.0;

/// Whether a PC with no console chosen starts as a Series X (pure): a card of [`SERIES_X_FROM_MB`] or
/// more that is not integrated, with [`SERIES_X_MIN_RAM_GB`] of RAM (0: not read, the card decides).
pub fn default_series_x(vram_mb: u64, integrated: bool, ram_gb: f64) -> bool {
    !integrated && vram_mb >= SERIES_X_FROM_MB && (ram_gb <= 0.0 || ram_gb >= SERIES_X_MIN_RAM_GB)
}

// ------------------------------------------------------------------ the kit's record on a ShieldSix root

/// duke.ps1 commands that refuse on a kit with no record ("not installed: run install first").
const NEEDS_RECORD: &[&str] = &["profile", "option", "tweak", "update", "sdl3", "native", "versao"];

/// The command refuses without the kit's record.
pub fn needs_record(cmd: &str) -> bool {
    NEEDS_RECORD.iter().any(|c| c.eq_ignore_ascii_case(cmd))
}

/// The duke.ps1 command in a PowerShell argument list made by `duke_args` (the one after the script).
fn duke_command<'a>(larp: &Larp, args: &'a [String]) -> Option<&'a str> {
    let duke = larp.duke_ps1();
    let at = args.iter().position(|a| Path::new(a) == duke)?;
    args.get(at + 1).map(String::as_str)
}

/// The kit's record (`Backups\state.json`): the first backup and what each profile changed.
pub fn registered(larp: &Larp) -> bool {
    larp.kit().join("Backups").join("state.json").is_file()
}

/// `duke install` is due: a ShieldSix root whose kit has no record, or `force` (after the Intel XeSS
/// or MFG package came, so that install copies the Intel pair beside the MFG Unlocker). Pure.
pub fn register_due(is_dist: bool, registered: bool, force: bool) -> bool {
    is_dist && (force || !registered)
}

/// Why the last automatic `duke install` failed (None: it went well, or never ran).
static REGISTER_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn register_error() -> Option<String> {
    REGISTER_ERROR.lock().ok().and_then(|g| g.clone())
}

fn set_register_error(e: Option<String>) {
    if let Ok(mut g) = REGISTER_ERROR.lock() {
        *g = e;
    }
}

const REGISTER_FAILED: &str = "O kit nao conseguiu se preparar nesta pasta. Feche o jogo e tente de novo; se continuar, abra o launcher de novo.";

/// A forced `duke install` (after the Intel XeSS or MFG package) that has not run yet: the lock was
/// taken by another action, or it failed. The next kit action that needs the record runs it.
static FORCE_PENDING: AtomicBool = AtomicBool::new(false);

const PREPARING: &str = "Preparando o kit nesta pasta antes da acao...";

const REGISTER_LATER: &str = "Outra acao do kit estava rodando: o kit se prepara na proxima acao.";

/// The decision of [`register_held`], with the install given: `force` or a pending forced one makes
/// it due on a ShieldSix root. Not due: any old error goes (nothing is left to promise). A failed
/// forced install stays pending; one that went well clears both.
fn register_core(is_dist: bool, registered: bool, force: bool, install: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let force = force || FORCE_PENDING.load(Ordering::SeqCst);
    if !register_due(is_dist, registered, force) {
        FORCE_PENDING.store(false, Ordering::SeqCst);
        set_register_error(None);
        return Ok(());
    }
    let r = install();
    FORCE_PENDING.store(force && r.is_err(), Ordering::SeqCst);
    set_register_error(r.as_ref().err().cloned());
    r
}

/// The decision of [`register`]: the lock not taken keeps a forced install pending for the next action.
fn register_take<H>(is_dist: bool, registered: bool, force: bool, take: impl FnOnce() -> Option<H>, install: impl FnOnce(&H) -> Result<(), String>) -> Result<(), String> {
    if !register_due(is_dist, registered, force || FORCE_PENDING.load(Ordering::SeqCst)) {
        return register_core(is_dist, registered, force, || Ok(()));
    }
    let Some(held) = take() else {
        if force {
            FORCE_PENDING.store(true, Ordering::SeqCst);
        }
        set_register_error(Some(REGISTER_LATER.to_string()));
        return Err(REGISTER_LATER.to_string());
    };
    install(&held)
}

/// `duke install` (never setup: it applies no profile and changes no setting of the player) under
/// the lock the caller holds, when [`register_due`] (or a forced one is pending). Err: the player's
/// message (kept for later).
fn register_held(larp: &Larp, force: bool, held: &Held) -> Result<(), String> {
    register_core(crate::dist::is_root(&larp.root), registered(larp), force, || install_held(larp, held))
}

fn install_held(larp: &Larp, held: &Held) -> Result<(), String> {
    if !larp.kit_found() {
        return Err("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.".to_string());
    }
    if game_running() {
        return Err("Feche o jogo: o kit se prepara com o jogo fechado.".to_string());
    }
    let out = run_ps_held(larp, duke_args(larp, &["install"]), &|_| {}, held);
    if out.outcome == Outcome::Fail || !registered(larp) {
        Err(out.note.clone().unwrap_or_else(|| REGISTER_FAILED.to_string()))
    } else {
        Ok(())
    }
}

/// As [`register_held`] without force: what a profile, option or tweak runs first (a forced install
/// left pending runs here).
fn ensure_registered_held(larp: &Larp, held: &Held) -> Result<(), String> {
    register_held(larp, false, held)
}

/// Whether a command that needs the record is refused after [`ensure_registered_held`]: only when the
/// kit is still without its record. A forced install (the Intel pair) that failed on a registered kit
/// stays pending and the command goes on. Some: the player's message.
fn record_refusal(r: Result<(), String>, registered: impl FnOnce() -> bool) -> Option<String> {
    r.err().filter(|_| !registered())
}

/// Registers the kit of a ShieldSix root (at start, and again with `force` after the Intel XeSS or
/// MFG package). Takes the kit's lock (`patient`: waits for a vault sync). Never blocks the caller:
/// a failure (or the lock taken) is kept and the next profile, option or tweak tries once more.
pub fn register(larp: &Larp, force: bool, patient: bool) -> Result<(), String> {
    register_take(
        crate::dist::is_root(&larp.root),
        registered(larp),
        force,
        || if patient { hold_patient() } else { hold() },
        |held| register_held(larp, force, held),
    )
}

/// duke.ps1 with a fixed list of arguments, under the lock the caller holds.
/// Every value in `tail` comes from a fixed set or was checked by the caller.
pub fn run_duke_held(larp: &Larp, tail: &[&str], emit: &(dyn Fn(String) + Sync), held: &Held) -> ActionResult {
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    run_ps_held(larp, duke_args(larp, tail), emit, held)
}

// ------------------------------------------------------------------ native rebuild

static REBUILDING: AtomicBool = AtomicBool::new(false);

/// True while reconstruir.ps1 runs (the game may not start meanwhile).
pub fn rebuilding() -> bool {
    REBUILDING.load(Ordering::SeqCst)
}

struct Flag(&'static AtomicBool);
impl Drop for Flag {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub fn reconstruir_ps1(larp: &Larp) -> std::path::PathBuf {
    larp.kit().join("Installer").join("reconstruir.ps1")
}

/// `vX.Y.Z` or `vX.Y.Z-suffix` (letters, digits, dots): the only tags handed to reconstruir.ps1.
pub fn valid_rebuild_tag(t: &str) -> bool {
    let Some(rest) = t.strip_prefix('v') else { return false };
    let (core, pre) = match rest.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (rest, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
        && pre.is_none_or(|p| !p.is_empty() && p.len() <= 40 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'))
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RebuildInfo {
    /// reconstruir.ps1 is in the kit.
    pub available: bool,
    pub script: String,
    /// The installed version, the tag a rebuild is made for.
    pub tag: Option<String>,
    /// bin\larp.exe is an official exe no native build of the kit fits (a LARP update replaced it).
    pub needed: bool,
    /// A native build made for this official exe is in the kit, not installed yet.
    pub ready: bool,
    pub native_in_place: bool,
    pub running: bool,
    /// Developer tools reconstruir.ps1 needs that are not in PATH (`git`, `cargo`): a cheap check
    /// before running it (it still checks MSVC itself and exits 3 when something is missing).
    pub missing_tools: Vec<String>,
}

/// The tools of `names` that no folder of `path` (a PATH value) has as `<name>.exe`.
pub fn missing_in_path(names: &[&str], path: Option<&std::ffi::OsStr>) -> Vec<String> {
    let dirs: Vec<std::path::PathBuf> = path.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    names
        .iter()
        .filter(|n| !dirs.iter().any(|d| d.join(format!("{n}.exe")).is_file() || d.join(n).is_file()))
        .map(|n| n.to_string())
        .collect()
}

/// What a native rebuild would be for, and whether one is needed (hashes bin\larp.exe).
pub fn rebuild_info(larp: &Larp) -> RebuildInfo {
    let script = reconstruir_ps1(larp);
    let manifests = larp::native_manifests_for(larp);
    let sha = larp::sha256_file(&larp.exe()).unwrap_or_default();
    let native_in_place = !sha.is_empty() && manifests.iter().any(|(_, m)| m.is_exe(&sha));
    let fits = !sha.is_empty() && manifests.iter().any(|(_, m)| m.replaces_sha256.eq_ignore_ascii_case(&sha));
    let (tag, _) = larp::installed(larp);
    RebuildInfo {
        available: script.is_file(),
        script: script.to_string_lossy().into_owned(),
        tag,
        needed: !manifests.is_empty() && !native_in_place && !fits,
        // a version swap on record: the kit refuses `native` until it is restored
        ready: !native_in_place && fits && versao_record(larp).is_none(),
        native_in_place,
        running: rebuilding(),
        missing_tools: missing_in_path(&["git", "cargo"], std::env::var_os("PATH").as_deref()),
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RebuildResult {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub output: String,
    /// Only ok or fail: reconstruir.ps1's codes are its own (3 is "no toolchain", a failure).
    pub outcome: Outcome,
    pub note: Option<String>,
    pub tag: Option<String>,
    pub work_dir: Option<String>,
    /// WorkDir\CONFLITOS.txt when the rebuild stopped on conflicts.
    pub conflicts: Option<String>,
}

/// The work folder reconstruir.ps1 names in its output ("pasta de trabalho: X").
pub fn work_dir_in(output: &str) -> Option<String> {
    output.lines().rev().find_map(|l| {
        let i = l.find("pasta de trabalho: ")?;
        let p = l[i + "pasta de trabalho: ".len()..].trim();
        (p.len() > 3 && p.chars().nth(1) == Some(':')).then(|| p.to_string())
    })
}

/// The work folder for a rebuild of `tag`: `<data>\rebuild\<tag>` (`%LOCALAPPDATA%\ShieldSix\rebuild\<tag>`),
/// on any PC and with any user name.
pub fn rebuild_work_dir(tag: &str, data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("rebuild").join(tag)
}

/// `reconstruir.ps1 -Tag <installed> -LarpDir <larp> -WorkDir <work>`: downloads the source of
/// that version, reapplies the kit's changes, builds and tests (10+ minutes).
/// Installs nothing. Exit 0 built, 1 stopped (conflicts in CONFLITOS.txt), 3 no toolchain.
pub fn rebuild(larp: &Larp, emit: &(dyn Fn(String) + Sync)) -> RebuildResult {
    let refused = |why: &str, tag: Option<String>| RebuildResult {
        ok: false,
        exit_code: None,
        output: why.to_string(),
        outcome: Outcome::Fail,
        note: None,
        tag,
        work_dir: None,
        conflicts: None,
    };
    let script = reconstruir_ps1(larp);
    if !script.is_file() {
        return refused("O reconstruir.ps1 ainda nao esta no kit (Installer\\reconstruir.ps1).", None);
    }
    let Some(held) = hold() else {
        return refused("Outra acao do kit ainda esta rodando. Espere ela terminar.", None);
    };
    if game_running() {
        return refused("Feche o jogo antes de reconstruir a build nativa.", None);
    }
    let (tag, _) = larp::installed(larp);
    let Some(tag) = tag.filter(|t| valid_rebuild_tag(t)) else {
        return refused("Nao deu para saber a versao instalada (BUILD.txt) num formato vX.Y.Z.", None);
    };
    REBUILDING.store(true, Ordering::SeqCst);
    let _flag = Flag(&REBUILDING);
    let mut args: Vec<String> = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"].iter().map(|s| s.to_string()).collect();
    args.push(script.to_string_lossy().into_owned());
    let work_dir = rebuild_work_dir(&tag, &crate::prefs::data_dir());
    if let Some(parent) = work_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let work_arg = work_dir.to_string_lossy().into_owned();
    args.extend(["-Tag".to_string(), tag.clone(), "-LarpDir".to_string(), larp.root.to_string_lossy().into_owned()]);
    // an older reconstruir.ps1 without -WorkDir picks its own folder (and names it in its output)
    if std::fs::read_to_string(&script).is_ok_and(|t| t.contains("$WorkDir")) {
        args.extend(["-WorkDir".to_string(), work_arg.clone()]);
    }
    emit(format!("Reconstruindo a build nativa para {tag} (pode levar mais de 10 minutos)..."));
    let r = run_ps_held_for(larp, args, emit, &held, REBUILD_TIMEOUT);
    let work = work_dir_in(&r.output).unwrap_or(work_arg);
    let conflicts = (r.exit_code == Some(1))
        .then(|| {
            let f = Path::new(&work).join("CONFLITOS.txt");
            let mut t = std::fs::read(&f).ok()?;
            t.truncate(64 * 1024);
            Some(String::from_utf8_lossy(&t).into_owned())
        })
        .flatten();
    let outcome = if r.ok { Outcome::Ok } else { Outcome::Fail };
    RebuildResult { ok: r.ok, exit_code: r.exit_code, output: r.output, outcome, note: r.note, tag: Some(tag), work_dir: Some(work), conflicts }
}

/// Profile ids are the names of Profiles\*.json, nothing else.
pub fn profile_ids(larp: &Larp) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(larp.profiles_dir())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    (p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("json")) && p.is_file())
                        .then(|| p.file_stem()?.to_str().map(str::to_string))
                        .flatten()
                })
                .filter(|id| valid_id(id))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

/// Starts with a letter or digit, so PowerShell never reads it as a switch ("-DryRun").
fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Applies a profile. `replace_optiscaler`: the user chose to use the kit's OptiScaler over one of
/// their own (`-ReplaceOptiScaler`: theirs goes to the kit's backup, hash checked, and comes back
/// with any other profile); duke.ps1 refuses profile 9 without it while a foreign one is in bin\.
pub fn apply_profile_with(larp: &Larp, id: &str, replace_optiscaler: bool, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    if !profile_ids(larp).iter().any(|p| p == id) {
        return ActionResult::refused(format!("Perfil desconhecido: {id}"));
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes de trocar de perfil.");
    }
    // before the first game: the build's own default settings.ini, which the profile edits
    let _ = crate::options::ensure_default_settings(larp);
    let mut tail = vec!["profile", "-Name", id];
    if replace_optiscaler {
        tail.push("-ReplaceOptiScaler");
    }
    run_ps(larp, duke_args(larp, &tail), emit)
}

/// As [`apply_profile_with`] without the OptiScaler choice, under the lock the caller already holds.
pub fn apply_profile_held(larp: &Larp, id: &str, emit: &(dyn Fn(String) + Sync), held: &Held) -> ActionResult {
    apply_profile_held_with(larp, id, false, emit, held)
}

/// As [`apply_profile_with`], under the lock the caller already holds.
pub fn apply_profile_held_with(larp: &Larp, id: &str, replace_optiscaler: bool, emit: &(dyn Fn(String) + Sync), held: &Held) -> ActionResult {
    if !profile_ids(larp).iter().any(|p| p == id) {
        return ActionResult::refused(format!("Perfil desconhecido: {id}"));
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes de trocar de perfil.");
    }
    // before the first game: the build's own default settings.ini, which the profile edits
    let _ = crate::options::ensure_default_settings(larp);
    let mut tail = vec!["profile", "-Name", id];
    if replace_optiscaler {
        tail.push("-ReplaceOptiScaler");
    }
    run_ps_held(larp, duke_args(larp, &tail), emit, held)
}

// ------------------------------------------------------------------ status -Json

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Check {
    pub level: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct KitSettings {
    pub upscaler: Option<String>,
    pub upscaler_mode: Option<String>,
    pub frame_generation: Option<String>,
    pub frame_generator: Option<String>,
    pub reflex: Option<String>,
    pub object_detail_distance: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct KitStatus {
    pub checks: Vec<Check>,
    pub ok: u32,
    pub warn: u32,
    pub fail: u32,
    pub profile: Option<String>,
    pub capabilities: std::collections::BTreeMap<String, bool>,
    pub native_stage: Option<String>,
    /// SHA-256 of the native build in bin\larp.exe (only while one is in place).
    pub native_sha256: Option<String>,
    /// The official exe the native build replaced is kept in the kit's Backups.
    pub official_kept: bool,
    pub heap_mb: Option<u32>,
    pub settings: KitSettings,
    /// data\<id>\menu_style.ini: what the game's menu chose.
    pub menu: KitMenu,
    /// MFG Unlocker's own choice in bin\RTXMFG-Universal.json (`unlocker.xemfgStandalone`): "1" its
    /// XeMFG (XeSS-FG) in place of DLSS-G while the Streamline backend is on; none when the file is not there.
    #[serde(default)]
    pub xemfg_standalone: Option<String>,
    /// BUILD.txt's first line.
    pub installed_build: Option<String>,
    /// The profile the kit recommends for this PC's card (`recommended`), when it says.
    #[serde(default)]
    pub recommended: Option<String>,
    /// The card as the kit read it (`gpu`), when it says.
    #[serde(default)]
    pub gpu: Option<KitGpu>,
    /// OptiScaler: the kit's (profile 9) and any installed by hand (`optiscaler`), when the kit says.
    #[serde(default)]
    pub optiscaler: Option<KitOpti>,
    /// The heap for the launcher to preselect (`recommended_heap_mb`; none on a card that is not NVIDIA).
    #[serde(default)]
    pub recommended_heap_mb: Option<u32>,
    /// What the kit warns about the profile in use (`warnings`: HAGS, driver), in Portuguese.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Third-party and LARP parts the Streamline profiles need, as found (`parts`).
    #[serde(default)]
    pub parts: Option<KitParts>,
    /// The game has not run once in this LARP folder yet (no data\<id>\settings.ini): profiles
    /// wait for the first run (`needs_first_run`).
    #[serde(default)]
    pub needs_first_run: bool,
    /// Optional tweaks apart from the profiles (`tweaks`): today only `desempenho`.
    #[serde(default)]
    pub tweaks: Vec<KitTweak>,
    /// options.ini's stream_budget as the kit reads it (`options.stream_budget`), when it says.
    #[serde(default)]
    pub stream_budget: Option<KitStreamBudget>,
    /// The Xbox the game starts as, as the kit reads it (`options.console`), when it says.
    #[serde(default)]
    pub console: Option<KitConsole>,
    /// A LARP version swap on the kit's record (`versao`, duke.ps1 versao): a known state, not a
    /// stray exe. None when there is none or the kit is older.
    #[serde(default)]
    pub versao: Option<VersaoActive>,
    /// The folder is the ShieldSix build's own root (the exe came with the launcher, not from
    /// `duke native install`): no official version to go back to, nothing to install or rebuild.
    #[serde(default)]
    pub dist: bool,
}

/// `options.console` of `duke.ps1 status -Json`: the console chosen (series-s unless Series X was
/// asked for), the one recommended for this card and how a Series X start fits it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitConsole {
    /// "series-s" or "series-x".
    pub current: String,
    pub chosen_by_kit: bool,
    pub recommended: Option<String>,
    /// "recommended", "possible", "not_recommended", "blocked" (integrated graphics) or "unknown".
    pub series_x_fit: Option<String>,
    pub vram_mb: Option<u64>,
    /// The game's own stream budget as this console: 3977 (Series S) or 6236 (Series X).
    pub title_stream_mb: Option<u64>,
    /// The F10 menu's own choice (menu_style.ini `console =`), read only.
    pub menu_console: Option<String>,
    /// Series X chosen but the F10 menu says series-s: with no --console LARP follows the menu.
    pub menu_overrides: bool,
}

/// The consoles the launcher offers (a fixed list: no other value ever reaches duke.ps1).
pub const CONSOLES: &[&str] = &["series-s", "series-x"];

/// `duke.ps1 option -Key console -Value <v>`: the kit's record only, no LARP file. Never while the game runs.
pub fn set_console(larp: &Larp, value: &str, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    let Some(value) = CONSOLES.iter().copied().find(|v| *v == value) else {
        return ActionResult::refused(format!("Console desconhecido: {value}"));
    };
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes: o console vale na próxima abertura.");
    }
    run_ps(larp, duke_args(larp, &console_tail(value)), emit)
}

fn console_tail(value: &str) -> [&str; 5] {
    ["option", "-Key", "console", "-Value", value]
}

/// `options.stream_budget` of `duke.ps1 status -Json`: the value now, the one recommended for this
/// card's memory and what LARP makes of it as a Series S (LARP only ever lowers the title's own).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitStreamBudget {
    /// "default" or a number of MB, lower case.
    pub current: String,
    /// The value is one of STREAM_BUDGETS (false: set by hand to another number).
    pub valid_choice: bool,
    pub recommended: Option<String>,
    pub vram_mb: Option<u64>,
    /// The console the figures are for ("series-s" or "series-x", `option -Key console`).
    pub console: Option<String>,
    /// The title's own budget as the game is started: 3977 as a Series S, 6236 as a Series X.
    pub title_own_mb: Option<u64>,
    pub title_own_mb_series_x: Option<u64>,
    /// About what LARP uses: the number asked for, LARP's automatic third, or the title's own.
    pub effective_mb: Option<u64>,
    /// "asked", "auto" or "title".
    pub effective_source: Option<String>,
    /// A number at or above the title's own: LARP keeps the title's, it changes nothing.
    pub no_effect: bool,
    /// Chosen through the kit (profiles leave it alone from then on).
    pub chosen_by_kit: bool,
    /// The value before the first choice through the kit.
    pub previous: Option<String>,
}

/// The stream budgets the launcher offers (a fixed list: no other value ever reaches duke.ps1).
pub const STREAM_BUDGETS: &[&str] = &["default", "5000", "4000", "3000", "2500", "2000"];

/// `duke.ps1 option -Key stream_budget -Value <v>`. Never while the game runs.
pub fn set_stream_budget(larp: &Larp, value: &str, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    let Some(value) = STREAM_BUDGETS.iter().copied().find(|v| *v == value) else {
        return ActionResult::refused(format!("Valor de memória de streaming desconhecido: {value}"));
    };
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes: a memória de streaming muda o options.ini do jogo.");
    }
    run_ps(larp, duke_args(larp, &stream_budget_tail(value)), emit)
}

fn stream_budget_tail(value: &str) -> [&str; 5] {
    ["option", "-Key", "stream_budget", "-Value", value]
}

/// One of `tweaks` of `duke.ps1 status -Json` (and `tweak -Json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitTweak {
    pub name: String,
    /// Read from settings.ini itself: values set by hand count as on.
    pub on: bool,
    /// The values now, key by key (none: no line).
    pub values: std::collections::BTreeMap<String, Option<String>>,
    /// The values the tweak writes.
    pub tweak_values: std::collections::BTreeMap<String, Option<String>>,
    /// What turning it off puts back: the values kept when the kit turned it on, else LARP's `default`.
    pub previous: std::collections::BTreeMap<String, Option<String>>,
    /// The kit kept the values before (false: set by hand, or off).
    pub previous_recorded: bool,
}

/// The tweaks the launcher knows (a fixed list: no other name ever reaches duke.ps1).
pub const TWEAKS: &[&str] = &["desempenho"];

/// `duke.ps1 tweak -Name <name> -On|-Off`. Never while the game runs.
pub fn set_tweak(larp: &Larp, name: &str, on: bool, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    let Some(name) = TWEAKS.iter().copied().find(|t| *t == name) else {
        return ActionResult::refused(format!("Ajuste desconhecido: {name}"));
    };
    if !larp.kit_found() {
        return ActionResult::refused("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.");
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes: o ajuste muda a configuracao do jogo.");
    }
    run_ps(larp, duke_args(larp, &tweak_tail(name, on)), emit)
}

fn tweak_tail(name: &str, on: bool) -> [&str; 4] {
    ["tweak", "-Name", name, if on { "-On" } else { "-Off" }]
}

/// `parts` of `duke.ps1 status -Json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitParts {
    pub mfg_unlocker: Option<KitUnlocker>,
    pub streamline: Option<KitStreamline>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitUnlocker {
    pub present: bool,
    pub version: Option<String>,
    pub sha256: Option<String>,
    pub source: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitStreamline {
    pub ok: bool,
    pub problems: Vec<String>,
}

/// `optiscaler` of `duke.ps1 status -Json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitOpti {
    /// The profile that installs and activates it ("9-optiscaler-dlss-xefg").
    pub profile: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    /// The package in bin\optiscaler: "absent", "installed", "modified"; "unavailable" when the kit has none.
    pub package: String,
    /// bin\dxgi.dll is the kit's OptiScaler (by hash): it runs at the next start.
    pub active: bool,
    /// bin\dxgi.dll: "absent", "ours", "foreign" (an OptiScaler not the kit's), "unknown" (another DLL).
    pub dxgi: String,
    /// What profile 9 copies, for the confirmation (path and size).
    pub files: Vec<KitOptiFile>,
    /// OptiScaler installed by hand, in the LARP folder or bin\.
    pub foreign: Vec<KitOptiForeign>,
    /// The user's own OptiScaler files kept in the kit's backup while profile 9 is in use.
    pub foreign_backup: Vec<KitOptiForeign>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitOptiFile {
    pub path: String,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitOptiForeign {
    pub path: String,
    pub name: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
    /// In bin\ under a name larp.exe loads: runs in every profile.
    pub active: bool,
    /// "dll", "asi", "ini" or "log".
    pub kind: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct KitGpu {
    pub vendor: Option<String>,
    pub name: Option<String>,
    pub vram_mb: Option<u64>,
    /// NVIDIA driver version, when the kit read it.
    #[serde(default)]
    pub driver: Option<String>,
    /// Hardware-accelerated GPU scheduling: "on", "off" or "unknown".
    #[serde(default)]
    pub hags: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct KitMenu {
    pub mfg_unlocker: Option<String>,
    pub fg_backend: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ProfileTech {
    pub upscaler: Option<String>,
    pub frame_generator: Option<String>,
    pub frame_generation: Option<String>,
    /// The menu's frame generation backend the profile sets ("streamline" or "ngx"), when it names one.
    #[serde(default)]
    pub fg_backend: Option<String>,
    /// MFG Unlocker's xemfgStandalone the profile sets ("1": XeMFG in place of DLSS-G), when it names one.
    #[serde(default)]
    pub xemfg_standalone: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub requires: Vec<String>,
    pub available: bool,
    pub blocked_reason: Option<String>,
    pub active: bool,
    pub tech: ProfileTech,
    /// What the kit warns about this profile on this PC (HAGS off, old driver), in Portuguese.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Placeholder read from Profiles\*.json because the kit's status could not be read: nothing is
    /// known about it yet (the screens wait and read again instead of calling it unavailable).
    #[serde(default)]
    pub unread: bool,
}

fn s(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn opt_s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(s).filter(|x| !x.is_empty())
}

/// A list of strings (a lone string, or anything else, reads as none).
fn str_list(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(s).filter(|x| !x.trim().is_empty()).collect()).unwrap_or_default()
}

/// Reads the one JSON object `duke.ps1 status -Json` prints (anything else on stdout is skipped).
pub fn parse_status(stdout: &str) -> Result<(KitStatus, Vec<Profile>), String> {
    let start = stdout.find('{').ok_or("o kit nao devolveu o estado (sem JSON na saida)")?;
    let end = stdout.rfind('}').ok_or("o kit devolveu um estado cortado")?;
    let v: Value = serde_json::from_str(&stdout[start..=end]).map_err(|e| format!("estado do kit ilegivel: {e}"))?;
    let checks: Vec<Check> = v
        .get("checks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let level = opt_s(c, "level")?;
                    let level = if ["ok", "warn", "fail", "info"].contains(&level.as_str()) { level } else { "info".into() };
                    Some(Check { level, text: opt_s(c, "text").unwrap_or_default() })
                })
                .collect()
        })
        .unwrap_or_default();
    let count = |k: &str, level: &str| -> u32 {
        v.get(k).and_then(Value::as_u64).map(|n| n as u32).unwrap_or_else(|| checks.iter().filter(|c| c.level == level).count() as u32)
    };
    let capabilities = v
        .get("capabilities")
        .and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, b)| (k.clone(), b.as_bool().unwrap_or(false))).collect())
        .unwrap_or_default();
    let st = v.get("settings").cloned().unwrap_or(Value::Null);
    let settings = KitSettings {
        upscaler: opt_s(&st, "upscaler"),
        upscaler_mode: opt_s(&st, "upscaler_mode"),
        frame_generation: opt_s(&st, "frame_generation"),
        frame_generator: opt_s(&st, "frame_generator"),
        reflex: opt_s(&st, "reflex"),
        object_detail_distance: opt_s(&st, "object_detail_distance"),
    };
    let status = KitStatus {
        ok: count("ok", "ok"),
        warn: count("warn", "warn"),
        fail: count("fail", "fail"),
        checks,
        profile: opt_s(&v, "profile"),
        capabilities,
        native_stage: opt_s(&v, "native_stage"),
        native_sha256: opt_s(&v, "native_sha256"),
        official_kept: v.get("official_kept").and_then(Value::as_bool).unwrap_or(false),
        heap_mb: v.get("heap_mb").and_then(Value::as_u64).map(|n| n as u32),
        settings,
        menu: {
            let m = v.get("menu").cloned().unwrap_or(Value::Null);
            KitMenu { mfg_unlocker: opt_s(&m, "mfg_unlocker"), fg_backend: opt_s(&m, "fg_backend") }
        },
        xemfg_standalone: v.get("unlocker").and_then(|u| opt_s(u, "xemfgStandalone")),
        installed_build: opt_s(&v, "installed_build"),
        // a profile id, or an object naming one ({"id": ...} / {"profile": ...})
        recommended: v
            .get("recommended")
            .and_then(|r| if r.is_object() { opt_s(r, "id").or_else(|| opt_s(r, "profile")) } else { s(r) })
            .filter(|id| valid_id(id)),
        gpu: v.get("gpu").filter(|g| g.is_object()).map(|g| KitGpu {
            vendor: opt_s(g, "vendor").map(|x| x.to_ascii_lowercase()),
            name: opt_s(g, "name"),
            vram_mb: g.get("vram_mb").and_then(Value::as_u64),
            driver: opt_s(g, "driver"),
            hags: opt_s(g, "hags").map(|x| x.to_ascii_lowercase()),
        }),
        optiscaler: v.get("optiscaler").filter(|o| o.is_object()).and_then(|o| serde_json::from_value::<KitOpti>(o.clone()).ok()),
        recommended_heap_mb: v.get("recommended_heap_mb").and_then(Value::as_u64).map(|n| n as u32).filter(|n| *n == 1024 || *n == 2048),
        warnings: str_list(&v, "warnings"),
        parts: v.get("parts").filter(|o| o.is_object()).and_then(|o| serde_json::from_value::<KitParts>(o.clone()).ok()),
        needs_first_run: v.get("needs_first_run").and_then(Value::as_bool).unwrap_or(false),
        tweaks: v
            .get("tweaks")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| serde_json::from_value::<KitTweak>(t.clone()).ok()).filter(|t| !t.name.is_empty()).collect())
            .unwrap_or_default(),
        stream_budget: v
            .get("options")
            .and_then(|o| o.get("stream_budget"))
            .filter(|o| o.is_object())
            .and_then(|o| serde_json::from_value::<KitStreamBudget>(o.clone()).ok())
            .filter(|b| !b.current.is_empty()),
        console: v
            .get("options")
            .and_then(|o| o.get("console"))
            .filter(|o| o.is_object())
            .and_then(|o| serde_json::from_value::<KitConsole>(o.clone()).ok())
            .filter(|c| CONSOLES.contains(&c.current.as_str())),
        versao: v.get("versao").and_then(versao_active_of),
        dist: false,
    };
    let profiles = v
        .get("profiles")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let id = opt_s(p, "id")?;
                    let tech = p.get("tech").cloned().unwrap_or(Value::Null);
                    Some(Profile {
                        name: opt_s(p, "name").unwrap_or_else(|| id.clone()),
                        notes: opt_s(p, "notes").unwrap_or_default(),
                        requires: p
                            .get("requires")
                            .and_then(Value::as_array)
                            .map(|r| r.iter().filter_map(s).collect())
                            .unwrap_or_default(),
                        available: p.get("available").and_then(Value::as_bool).unwrap_or(false),
                        blocked_reason: opt_s(p, "blocked_reason"),
                        active: p.get("active").and_then(Value::as_bool).unwrap_or(false),
                        tech: ProfileTech {
                            upscaler: opt_s(&tech, "upscaler"),
                            frame_generator: opt_s(&tech, "frame_generator"),
                            frame_generation: opt_s(&tech, "frame_generation"),
                            fg_backend: opt_s(&tech, "fg_backend"),
                            xemfg_standalone: opt_s(&tech, "xemfg_standalone"),
                        },
                        warnings: str_list(p, "warnings"),
                        unread: false,
                        id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((status, profiles))
}

/// (when, root, generation it was read in, status, profiles).
type Cached = (Instant, std::path::PathBuf, u64, KitStatus, Vec<Profile>);
static STATUS: Mutex<Option<Cached>> = Mutex::new(None);
/// Bumped by every change to the folder ([`invalidate_status`]): a `duke status` that started before a
/// change (it read the old files) never serves a caller after it, even if it ends later.
static STATUS_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Held while `duke status` runs: a second caller waits and takes the same result, not a second run.
static STATUS_RUN: Mutex<()> = Mutex::new(());
const STATUS_TTL: Duration = Duration::from_secs(15);

pub(crate) fn invalidate_status() {
    STATUS_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut c) = STATUS.lock() {
        *c = None;
    }
}

/// A cached read serves only while fresh, for the same root and with no change since it started.
fn kept_fresh(c: &Cached, root: &Path, gen_now: u64) -> bool {
    c.0.elapsed() < STATUS_TTL && c.1 == root && c.2 == gen_now
}

/// As `Command::output`, stopped after `limit` (Err: the player's message).
fn output_within(mut cmd: std::process::Command, limit: Duration) -> Result<std::process::Output, String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Nao consegui iniciar o PowerShell: {e}"))?;
    let read = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut b);
            }
            b
        })
    };
    let o = read(child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let e = read(child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let st = wait_or_kill(&mut child, limit);
    let (stdout, stderr) = (o.join().unwrap_or_default(), e.join().unwrap_or_default());
    let status = st.ok_or_else(|| TIMED_OUT.to_string())?;
    Ok(std::process::Output { status, stdout, stderr })
}

/// The status kept for `larp`, while fresh.
fn status_kept(larp: &Larp) -> Option<(KitStatus, Vec<Profile>)> {
    let c = STATUS.lock().ok()?;
    let hit = c.as_ref()?;
    kept_fresh(hit, &larp.root, STATUS_GEN.load(std::sync::atomic::Ordering::SeqCst)).then(|| (hit.3.clone(), hit.4.clone()))
}

/// `duke.ps1 status -Json` (read-only), kept for a few seconds so the status
/// and the profile list of one screen come from one run.
pub fn status(larp: &Larp) -> Result<(KitStatus, Vec<Profile>), String> {
    // before the first game: the build's own default settings.ini, so no step waits for a first run
    if !game_running() && matches!(crate::options::ensure_default_settings(larp), Ok(true)) {
        invalidate_status();
    }
    if let Some(hit) = status_kept(larp) {
        return Ok(hit);
    }
    if !larp.kit_found() {
        return Err("Arquivos do ShieldSix incompletos. Reinstale o ShieldSix.".into());
    }
    let _run = STATUS_RUN.lock().unwrap_or_else(|p| p.into_inner());
    // another caller ran it while this one waited
    if let Some(hit) = status_kept(larp) {
        return Ok(hit);
    }
    let gen = STATUS_GEN.load(std::sync::atomic::Ordering::SeqCst);
    let out = output_within(larp::ps_command(larp, &duke_args(larp, &["status", "-Json"])), STATUS_TIMEOUT)?;
    let stdout = decode_text(&out.stdout);
    let parsed = parse_status(&stdout).map_err(|e| {
        let err = decode(&out.stderr);
        if policy_blocked(&err) || policy_blocked(&stdout) {
            POLICY_BLOCKED.to_string()
        } else if err.trim().is_empty() {
            e
        } else {
            format!("{e}: {}", err.lines().last().unwrap_or("").trim())
        }
    })?;
    if let Ok(mut c) = STATUS.lock() {
        // kept with the generation it started in: a change during the run leaves it unused
        *c = Some((Instant::now(), larp.root.clone(), gen, parsed.0.clone(), parsed.1.clone()));
    }
    Ok(parsed)
}

/// Profiles straight from Profiles\*.json, when the kit's status cannot be read.
pub fn profiles_from_files(larp: &Larp, why: &str) -> Vec<Profile> {
    profile_ids(larp)
        .into_iter()
        .filter_map(|id| {
            let text = std::fs::read_to_string(larp.profiles_dir().join(format!("{id}.json"))).ok()?;
            let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
            let st = v.get("settings").cloned().unwrap_or(Value::Null);
            Some(Profile {
                name: opt_s(&v, "title").unwrap_or_else(|| id.clone()),
                notes: opt_s(&v, "notes").unwrap_or_default(),
                requires: v.get("requires").and_then(Value::as_array).map(|r| r.iter().filter_map(s).collect()).unwrap_or_default(),
                available: false,
                blocked_reason: Some(why.to_string()),
                active: false,
                tech: ProfileTech {
                    upscaler: opt_s(&st, "upscaler"),
                    frame_generator: opt_s(&st, "frame_generator"),
                    frame_generation: opt_s(&st, "frame_generation"),
                    fg_backend: v.get("menu").and_then(|m| opt_s(m, "fg_backend")),
                    xemfg_standalone: v.get("unlocker").and_then(|u| u.get("xemfgStandalone")).map(|x| x.to_string()),
                },
                warnings: Vec::new(),
                unread: true,
                id,
            })
        })
        .collect()
}

// ------------------------------------------------------------------ shader heap

pub const HEAP_NVIDIA_ONLY: &str = "O heap de shader e um ajuste do driver NVIDIA (perfil do jogo no painel da NVIDIA): esta placa nao e NVIDIA, entao nao ha o que mudar.";

/// `larp.exe nv-profile --mb N` as administrator, then `larp.exe nv-profile` to show the result.
pub fn set_heap(larp: &Larp, mb: u32, emit: &(dyn Fn(String) + Sync)) -> ActionResult {
    if mb != 1024 && mb != 2048 {
        return ActionResult::refused("O heap so pode ser 1024 ou 2048 MiB.");
    }
    if !sys::hardware().is_nvidia() {
        return ActionResult::refused(HEAP_NVIDIA_ONLY);
    }
    if game_running() {
        return ActionResult::refused("Feche o jogo antes de mudar o heap.");
    }
    let Some(_held) = hold_patient() else {
        return ActionResult::refused("Outra acao do kit ainda esta rodando. Espere ela terminar.");
    };
    let mut output = String::new();
    let mut say = |l: String| {
        output.push_str(&l);
        output.push('\n');
        emit(l);
    };
    let value = if mb == 2048 { "2048" } else { "1024" };
    let exe_name = larp.exe_name();
    say(format!("Pedindo administrador para: {exe_name} nv-profile --mb {value}"));
    // a shield.exe of our own, not the game: kept out of game::running while it runs
    let r = sys::run_elevated_with(&larp.exe(), &["nv-profile", "--mb", value], &larp.bin(), crate::game::own_pid);
    let (ok, code) = match r {
        sys::Elevated::Exited(c) => {
            say(format!("{exe_name} nv-profile terminou com codigo {c}"));
            (c == 0, Some(c as i32))
        }
        sys::Elevated::Cancelled => {
            say("Cancelado: o Windows nao deu permissao de administrador.".into());
            (false, None)
        }
        sys::Elevated::Failed(e) => {
            say(format!("Nao consegui pedir administrador: {e}"));
            (false, None)
        }
    };
    if ok {
        let probe = larp::probe_exe(larp);
        let (exe, dir) = match &probe {
            Some(c) => (c.clone(), c.parent().map(Path::to_path_buf).unwrap_or_else(|| larp.bin())),
            None => (larp.exe(), larp.bin()),
        };
        for l in nv_profile_now(&exe, &dir) {
            say(l);
        }
        say(format!("Pronto: heap de shader em {value} MiB. Vale na proxima vez que o jogo abrir."));
    }
    // the check before Jogar reads the profile again
    crate::pcsetup::forget_heap();
    invalidate_status();
    ActionResult::done(ok, code, output)
}

/// What the driver profile holds now (read-only form, no elevation).
fn nv_profile_now(exe: &Path, dir: &Path) -> Vec<String> {
    use std::os::windows::process::CommandExt;
    // a larp.exe of our own, not the game (game::spawn_own)
    // with a limit: it runs under the kit's lock (a hung driver would hold it forever otherwise)
    crate::game::output_own(std::process::Command::new(exe).arg("nv-profile").current_dir(dir).creation_flags(larp::CREATE_NO_WINDOW), Duration::from_secs(30))
        .map(|o| {
            let mut t = String::from_utf8_lossy(&o.stdout).to_string();
            t.push_str(&String::from_utf8_lossy(&o.stderr));
            t.lines().map(strip_ansi).filter(|l| !l.trim().is_empty()).collect()
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------------ LARP version swap (duke.ps1 versao)

/// A LARP version swap on the kit's record (`versao -List -Json` `active`, `status -Json` `versao`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct VersaoActive {
    pub tag: String,
    /// BUILD.txt's first line of the version put in.
    pub build_line: Option<String>,
    /// BUILD.txt's first line before the swap (what Restore brings back).
    pub previous_build_line: Option<String>,
    /// "installed", or "installing" (a swap cut short: Restore finishes it).
    pub state: Option<String>,
    pub installed_at: Option<String>,
    /// Every copy kept by the swap is there and matches its hash.
    pub backup_ok: bool,
    pub files_total: u32,
    pub files_ok: u32,
    /// Files changed since the swap (Restore refuses them by name).
    pub files_changed: Vec<String>,
    /// The native stage the swap set aside (back with Restore).
    pub native_stage: Option<String>,
    /// Where the kit copied data\ before the swap (newer kits; relative to the kit folder).
    #[serde(default)]
    pub data_backup: Option<String>,
    /// How many files of data\ the kit copied and their size (the kit's `data_snapshot`).
    #[serde(default)]
    pub data_files: Option<u32>,
    #[serde(default)]
    pub data_bytes: Option<u64>,
    /// The kit's note on the shader cache for this swap (newer kits), as it wrote it.
    #[serde(default)]
    pub cache_note: Option<String>,
}

/// A list of strings, or a lone string (PowerShell's ConvertTo-Json writes a one-item array so).
fn str_or_list(v: &Value, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::String(x)) if !x.trim().is_empty() => vec![x.clone()],
        _ => str_list(v, k),
    }
}

fn num(v: &Value, k: &str) -> u32 {
    v.get(k).and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32).unwrap_or(0)
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// The data\ backup a newer kit names: `data_backup` (or `dataBackup`) as a path, or an object with
/// `path`/`dir`. Absent on older kits.
fn data_backup_of(v: &Value) -> Option<String> {
    let d = v.get("data_backup").or_else(|| v.get("dataBackup"))?;
    match d {
        Value::String(_) => opt_s(v, if v.get("data_backup").is_some() { "data_backup" } else { "dataBackup" }),
        Value::Object(_) => opt_s(d, "path").or_else(|| opt_s(d, "dir")),
        _ => None,
    }
}

/// The data\ copy of a swap as duke.ps1 records it: `data_snapshot` {files, bytes} (null when it kept
/// none), the copies under `<backup>\data` (`backup` is "Backups\<name>"; a `backup` inside the
/// snapshot wins). Falls back to the [`data_backup_of`] names. Returns (path, files, bytes).
fn data_snapshot_of(v: &Value) -> (Option<String>, Option<u32>, Option<u64>) {
    let Some(snap) = v.get("data_snapshot").filter(|s| s.is_object()) else {
        return (data_backup_of(v), None, None);
    };
    let path = opt_s(snap, "backup")
        .or_else(|| data_backup_of(v))
        .or_else(|| opt_s(v, "backup").map(|b| format!("{}\\data", b.trim_end_matches(['\\', '/']))));
    let files = snap.get("files").and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32);
    (path, files, snap.get("bytes").and_then(Value::as_u64))
}

/// The swap on record from its JSON block (None: null, not an object, or a tag not of the vX.Y.Z form).
pub fn versao_active_of(v: &Value) -> Option<VersaoActive> {
    let tag = opt_s(v, "tag").filter(|t| valid_rebuild_tag(t))?;
    let native = v.get("native_at_swap").cloned().unwrap_or(Value::Null);
    let (data_backup, data_files, data_bytes) = data_snapshot_of(v);
    Some(VersaoActive {
        tag,
        build_line: opt_s(v, "build_line"),
        previous_build_line: opt_s(v, "previous_build_line"),
        state: opt_s(v, "state"),
        installed_at: opt_s(v, "installed_at"),
        backup_ok: flag(v, "backup_ok"),
        files_total: num(v, "files_total"),
        files_ok: num(v, "files_ok"),
        files_changed: str_or_list(v, "files_changed"),
        native_stage: opt_s(&native, "stage"),
        data_backup,
        data_files,
        data_bytes,
        cache_note: opt_s(v, "cache_note"),
    })
}

/// The tag of the version swap on the kit's record (Backups\state.json `versao`), from its text.
pub fn versao_record_of(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let r = v.get("versao").filter(|r| r.is_object())?;
    // a record with a tag the launcher would not pass on still blocks: shown as "?"
    Some(opt_s(r, "tag").filter(|t| valid_rebuild_tag(t)).unwrap_or_else(|| "?".into()))
}

/// [`versao_record_of`] of this LARP's kit, read without PowerShell.
pub fn versao_record(larp: &Larp) -> Option<String> {
    let t = std::fs::read_to_string(larp.kit().join("Backups").join("state.json")).ok()?;
    versao_record_of(&t)
}

/// Why update and native wait while a swap is on record.
pub fn versao_blocked(tag: &str) -> String {
    format!("A versão {tag} do LARP foi posta pelo kit (Kit > Versão do LARP). Volte a versão anterior lá antes de mexer na build do ShieldSix ou atualizar o kit. Nada foi mudado.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hung_script_is_stopped_after_its_time() {
        // a PowerShell that would sleep a minute is stopped after the limit, its pipes closed
        let mut c = std::process::Command::new(larp::powershell());
        c.args(["-NoProfile", "-Command", "Write-Output inicio; Start-Sleep -Seconds 60; Write-Output fim"]);
        let t = Instant::now();
        let r = output_within(c, Duration::from_secs(2));
        assert_eq!(r.err().as_deref(), Some(TIMED_OUT));
        assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
        // a quick one ends normally, its output whole
        let mut c = std::process::Command::new(larp::powershell());
        c.args(["-NoProfile", "-Command", "Write-Output pronto; exit 3"]);
        let o = output_within(c, Duration::from_secs(60)).unwrap();
        assert_eq!(o.status.code(), Some(3));
        assert!(String::from_utf8_lossy(&o.stdout).contains("pronto"));
        // the poll gives up at the limit, not before
        let t = Instant::now();
        assert_eq!(wait_until(Duration::from_millis(200), || None::<()>), None);
        assert!(t.elapsed() >= Duration::from_millis(200));
        assert_eq!(wait_until(Duration::from_secs(5), || Some(7)), Some(7));
    }

    #[test]
    fn the_kit_is_registered_on_a_shieldsix_root_only_when_due() {
        // a ShieldSix root with no record: due; with one: only when forced (after xess or mfg)
        assert!(register_due(true, false, false));
        assert!(!register_due(true, true, false));
        assert!(register_due(true, true, true));
        // any other folder (the kit's own, a hand-made LARP folder): never, forced or not
        assert!(!register_due(false, false, false));
        assert!(!register_due(false, false, true));
        // the commands that refuse with no record; install, status, check and setup do not
        for c in ["profile", "option", "tweak", "update", "sdl3", "native", "versao", "Profile"] {
            assert!(needs_record(c), "{c}");
        }
        for c in ["install", "status", "check", "setup", "diag", "restore", "uninstall", ""] {
            assert!(!needs_record(c), "{c}");
        }
        // the command is the argument after the kit's script, whatever comes before it
        let l = Larp { root: std::path::PathBuf::from(r"C:\x\game") };
        let a = duke_args(&l, &console_tail("series-s"));
        assert_eq!(duke_command(&l, &a), Some("option"));
        let a = duke_args(&l, &["install"]);
        assert_eq!(duke_command(&l, &a), Some("install"));
        // another script (the native rebuild) is not a duke.ps1 command
        let other = vec!["-File".to_string(), r"C:\x\game\DUKE-LARP-XESS\Installer\reconstruir.ps1".to_string(), "profile".to_string()];
        assert_eq!(duke_command(&l, &other), None);
    }

    /// The tests that read or change FORCE_PENDING and REGISTER_ERROR (shared by the whole process).
    static REG_STATE: Mutex<()> = Mutex::new(());

    fn reg_state() -> std::sync::MutexGuard<'static, ()> {
        let g = REG_STATE.lock().unwrap_or_else(|p| p.into_inner());
        FORCE_PENDING.store(false, Ordering::SeqCst);
        set_register_error(None);
        g
    }

    #[test]
    fn a_forced_install_refused_by_a_busy_lock_runs_on_the_next_action() {
        let _g = reg_state();
        let runs = std::cell::Cell::new(0);
        // the XeSS package came while another kit action held the lock: nothing ran, the error says later
        let r = register_take(true, true, true, || None::<()>, |_| -> Result<(), String> { panic!("no lock, no install") });
        assert_eq!(r, Err(REGISTER_LATER.to_string()));
        assert!(FORCE_PENDING.load(Ordering::SeqCst));
        assert_eq!(register_error().as_deref(), Some(REGISTER_LATER));
        // the next profile (ensure_registered_held: no force) runs the install although the kit is registered
        let r = register_core(true, true, false, || {
            runs.set(runs.get() + 1);
            Ok(())
        });
        assert_eq!(r, Ok(()));
        assert_eq!(runs.get(), 1);
        assert!(!FORCE_PENDING.load(Ordering::SeqCst));
        assert_eq!(register_error(), None);
        // and the one after it runs nothing more
        let r = register_core(true, true, false, || -> Result<(), String> { panic!("already done") });
        assert_eq!(r, Ok(()));
    }

    #[test]
    fn a_failed_forced_install_stays_pending_and_a_due_less_call_clears_an_old_error() {
        let _g = reg_state();
        let r = register_core(true, true, true, || Err("Feche o jogo".to_string()));
        assert!(r.is_err());
        assert!(FORCE_PENDING.load(Ordering::SeqCst));
        assert_eq!(register_error().as_deref(), Some("Feche o jogo"));
        // retried at the next action; it fails again and stays pending
        assert!(register_core(true, true, false, || Err("de novo".to_string())).is_err());
        assert!(FORCE_PENDING.load(Ordering::SeqCst));
        // the lock taken by a plain start-up register keeps it pending (it was already)
        assert!(register_take(true, true, false, || None::<()>, |_| Ok(())).is_err());
        assert!(FORCE_PENDING.load(Ordering::SeqCst));
        // it goes well: both cleared
        assert_eq!(register_take(true, true, false, || Some(()), |_| register_core(true, true, false, || Ok(()))), Ok(()));
        assert!(!FORCE_PENDING.load(Ordering::SeqCst));
        assert_eq!(register_error(), None);
        // a plain install that failed leaves no pending force; once registered, nothing is due and the error goes
        assert!(register_core(true, false, false, || Err("x".to_string())).is_err());
        assert!(!FORCE_PENDING.load(Ordering::SeqCst));
        assert_eq!(register_error().as_deref(), Some("x"));
        assert_eq!(register_core(true, true, false, || -> Result<(), String> { panic!("not due") }), Ok(()));
        assert_eq!(register_error(), None);
        // outside a ShieldSix root nothing is ever due, pending or not
        FORCE_PENDING.store(true, Ordering::SeqCst);
        assert_eq!(register_take(false, false, true, || -> Option<()> { panic!("no lock needed") }, |_| Ok(())), Ok(()));
        assert!(!FORCE_PENDING.load(Ordering::SeqCst));
    }

    #[test]
    fn a_failed_forced_install_on_a_registered_kit_does_not_refuse_the_command() {
        let _g = reg_state();
        FORCE_PENDING.store(true, Ordering::SeqCst);
        // the Intel pair install fails (DLL held by the antivirus): the kit already has its record
        let r = register_core(true, true, false, || Err("Feche o jogo".to_string()));
        assert_eq!(record_refusal(r, || true), None);
        // still pending: the next action tries the install again
        assert!(FORCE_PENDING.load(Ordering::SeqCst));
        // the kit without its record after the try: refused with the reason
        let r = register_core(true, false, false, || Err("x".to_string()));
        assert_eq!(record_refusal(r, || false).as_deref(), Some("x"));
        // it went well: nothing to refuse, the record is not even looked at
        assert_eq!(record_refusal(Ok(()), || panic!("not read")), None);
    }

    #[test]
    fn a_shieldsix_root_without_payload_record_is_never_registered() {
        let _g = reg_state();
        // a LARP folder with no SHIELDSIX-PAYLOAD.json: register is a no-op and runs nothing
        let d = std::env::temp_dir().join(format!("shieldsix-kit-reg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        let l = Larp { root: d.clone() };
        assert!(!registered(&l));
        assert_eq!(register(&l, false, false), Ok(()));
        assert_eq!(register(&l, true, false), Ok(()));
        assert!(!d.join("DUKE-LARP-XESS").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Proof on a copy of a ShieldSix root (never the owner's game): `SHIELDSIX_TEST_DIST_COPY`
    /// names it. Registers the kit, then a profile and the console go through (exit 0).
    #[test]
    #[ignore]
    fn register_then_profile_and_console_on_a_copy() {
        let Some(root) = std::env::var_os("SHIELDSIX_TEST_DIST_COPY") else { return };
        let l = Larp { root: std::path::PathBuf::from(root) };
        assert!(crate::dist::is_root(&l.root), "not a ShieldSix root");
        let had = registered(&l);
        // SHIELDSIX_TEST_SKIP_REGISTER: as when the install at start failed, the profile itself registers first
        if std::env::var_os("SHIELDSIX_TEST_SKIP_REGISTER").is_none() {
            assert_eq!(register(&l, false, false), Ok(()), "{:?}", register_error());
            assert!(registered(&l), "no Backups\\state.json after install (had before: {had})");
        }
        let p = std::env::var("SHIELDSIX_TEST_PROFILE").unwrap_or_else(|_| "1-sem-fg".into());
        let r = apply_profile_with(&l, &p, false, &|s| eprintln!("profile| {s}"));
        assert_eq!(r.exit_code, Some(0), "{}", r.output);
        assert!(registered(&l));
        let r = set_console(&l, "series-s", &|s| eprintln!("console| {s}"));
        assert_eq!(r.exit_code, Some(0), "{}", r.output);
    }

    #[test]
    fn refusal_codes_and_data_backup_shapes() {
        // data_backup as an object (path) and the camel-case name
        assert_eq!(data_backup_of(&serde_json::json!({"data_backup":{"path":"Backups\\d"}})).as_deref(), Some("Backups\\d"));
        assert_eq!(data_backup_of(&serde_json::json!({"dataBackup":"Backups\\e"})).as_deref(), Some("Backups\\e"));
        assert_eq!(data_backup_of(&serde_json::json!({"data_backup":7})), None);
        // the code travels to the screen only when set
        let t = serde_json::to_string(&ActionResult::refused("x")).unwrap();
        assert!(!t.contains("\"code\"") && !t.contains("code_arg"), "{t}");
        let t = serde_json::to_string(&ActionResult::refused_code("busy", None, "x")).unwrap();
        assert!(t.contains("\"code\":\"busy\"") && !t.contains("code_arg"));
    }

    #[test]
    fn versao_record_blocks_native_and_update() {
        assert_eq!(versao_record_of(r#"{"profile":"7-intel-nativo"}"#), None);
        assert_eq!(versao_record_of(r#"{"versao":null}"#), None);
        assert_eq!(versao_record_of("lixo"), None);
        assert_eq!(versao_record_of("\u{feff}{\"versao\":{\"tag\":\"v1.3.1-rc.4\",\"status\":\"installing\"}}").as_deref(), Some("v1.3.1-rc.4"));
        assert_eq!(versao_record_of(r#"{"versao":{"tag":"v1 -x"}}"#).as_deref(), Some("?"));
        assert!(versao_blocked("v1.3.1-rc.4").contains("v1.3.1-rc.4"));
        // status -Json carries the same block
        let (st, _) = parse_status(r#"{"checks":[],"versao":{"tag":"v1.3.1-rc.4","state":"installed","files_changed":"bin\\launch.ps1"}}"#).unwrap();
        let v = st.versao.unwrap();
        assert_eq!(v.state.as_deref(), Some("installed"));
        assert_eq!(v.files_changed, vec!["bin\\launch.ps1".to_string()]);
        assert_eq!(parse_status(r#"{"checks":[],"versao":null}"#).unwrap().0.versao, None);
    }

    #[test]
    fn setup_exit_4_is_applied_with_a_failed_check() {
        let out = "=== setup 3/3: check\n  OK    larp.exe\n  FAIL  no game folder: run configure.cmd\n  FAIL  heap missing\nsetup: installed and profile 1-sem-fg applied, but the check found 2 failure(s) (the FAIL lines above).";
        let r = ActionResult::from_duke(Some(4), out.into());
        assert_eq!(r.outcome, Outcome::Warn);
        assert!(!r.ok);
        assert_eq!(r.note.as_deref(), Some("Aplicado, mas a verificação final acusou: no game folder: run configure.cmd | heap missing"));
        assert_eq!(check_failed_note("nada"), "Aplicado, mas a verificação final acusou: falhas (veja o Log)");
        // 1 is still a stop with nothing after the error
        assert_eq!(Outcome::of_duke(Some(1)), Outcome::Fail);
        assert_eq!(Outcome::of_duke(Some(4)), Outcome::Warn);
    }

    #[test]
    fn patient_hold_waits_for_sync_only() {
        use std::sync::{Arc, Mutex as M};
        let m: Arc<M<()>> = Arc::new(M::new(()));
        let m2 = m.clone();
        let take = move || m2.try_lock().ok().map(|_| ());
        let (tx, rx) = std::sync::mpsc::channel();
        let m3 = m.clone();
        let h = std::thread::spawn(move || {
            let _g = m3.lock().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(400));
        });
        rx.recv().unwrap();
        // not a sync holding it: refused at once
        let t0 = std::time::Instant::now();
        assert!(wait_for(std::time::Duration::from_secs(5), &take, || false).is_none());
        assert!(t0.elapsed() < std::time::Duration::from_millis(300));
        // a sync holding it: waits, and gets it once the sync lets go
        assert!(wait_for(std::time::Duration::from_secs(5), &take, || true).is_some());
        h.join().unwrap();
        // a sync that never ends: gives up at the deadline
        let _g2 = m.lock().unwrap();
        assert!(wait_for(std::time::Duration::from_millis(300), &take, || true).is_none());
    }

    #[test]
    fn rebuild_tools_in_path() {
        let base = std::env::temp_dir().join(format!("ss-tools-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("git.exe"), b"").unwrap();
        let path = std::env::join_paths([&a, &b]).unwrap();
        assert_eq!(missing_in_path(&["git", "cargo"], Some(&path)), ["cargo"]);
        assert_eq!(missing_in_path(&["git", "cargo"], None), ["git", "cargo"]);
        std::fs::write(a.join("cargo.exe"), b"").unwrap();
        assert!(missing_in_path(&["git", "cargo"], Some(&path)).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    fn offer_nb(stage: &str, version: &str, sha: &str, replaces: &str) -> larp::NativeBuild {
        larp::NativeBuild { stage: stage.into(), for_build: format!("LarpCity {version} - Windows NVIDIA (UPDATE)"), sha256: sha.into(), replaces_sha256: replaces.into(), accepted_sha256: Vec::new(), features: None }
    }

    /// "Dist própria" gate: in the ShieldSix root our larp.exe and our BUILD.txt line make the folder
    /// the build's own, with the runtimes missing or not; a LarpCity folder keeps the old rules, and a
    /// root whose exe is not the build (replaced by hand) is not taken as ours.
    #[test]
    fn dist_root_gate_takes_our_exe_and_line() {
        let m = vec![("etapa-Z-v1.3.1".to_string(), offer_nb("Z", "v1.3.1", "E03D", "8E04"))];
        let ours = Some("ShieldSix LARP v1.3.1 - Windows (build v1.3.1-duke-z, own distribution, not an official LarpCity build)");
        let none: Vec<String> = Vec::new();
        let o = native_offer_of(&m, "e03d", ours, &none, false);
        assert!(o.in_place && o.compatible && !o.ok && o.reason.is_none(), "{o:?}");
        assert_eq!(o.stage.as_deref(), Some("Z"));
        assert_eq!(o.installed_version.as_deref(), Some("v1.3.1"));
        // runtimes still to download: still our build, the missing files are said
        let miss = vec!["bin\\D3D12\\D3D12Core.dll".to_string()];
        let o = native_offer_of(&m, "e03d", ours, &miss, false);
        assert!(o.in_place && o.compatible && o.missing_files == miss);
        // our line with another exe: not the gate (the old rules: another version, refused calmly)
        let o = native_offer_of(&m, "beef", ours, &none, false);
        assert!(!o.in_place && !o.ok);
        // our exe in a LarpCity v1.3.1 folder: in place by hash, as before
        assert!(native_offer_of(&m, "e03d", Some("LarpCity v1.3.1 - Windows NVIDIA (UPDATE)"), &none, false).in_place);
        assert!(larp::dist_gate(ours, "E03D", &m[0].1));
        assert!(!larp::dist_gate(Some("LarpCity v1.3.1 - Windows NVIDIA"), "E03D", &m[0].1));
        assert!(!larp::dist_gate(None, "E03D", &m[0].1));
        assert!(!larp::dist_gate(ours, "", &m[0].1));
    }

    #[test]
    fn native_offer_goes_by_the_folder_version_not_the_exe_hash() {
        let m = vec![
            ("etapa-A-xess-sr".to_string(), offer_nb("A", "v1.3.0", "aaaa", "0FF1")),
            ("etapa-C-xefg-xell".to_string(), offer_nb("C", "v1.3.0", "cccc", "0FF1")),
        ];
        let line = Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)");
        let none: Vec<String> = Vec::new();
        // the official exe of a v1.3.0 folder: stage C is offered
        let o = native_offer_of(&m, "0ff1", line, &none, false);
        assert!(o.ok && !o.in_place && o.has_builds && o.compatible && o.reason.is_none());
        assert_eq!(o.folder.as_deref(), Some("etapa-C-xefg-xell"));
        assert_eq!(o.stage.as_deref(), Some("C"));
        assert_eq!(o.for_version.as_deref(), Some("v1.3.0"));
        assert_eq!(o.installed_version.as_deref(), Some("v1.3.0"));
        assert_eq!(o.sha256.as_deref(), Some("CCCC"));
        // an unknown exe (renamed, modded) in the same folder: offered too (the kit keeps it by its hash)
        let o = native_offer_of(&m, "beef", line, &none, false);
        assert!(o.ok && o.compatible);
        // the FULL package of the same release counts as the same folder
        assert!(native_offer_of(&m, "beef", Some("LarpCity v1.3.0 - Windows NVIDIA (FULL)"), &none, false).ok);
        // another LARP version: nothing to offer, the calm reason names both versions
        let o = native_offer_of(&m, "0ff1", Some("LarpCity v1.3.1 - Windows NVIDIA (UPDATE)"), &none, false);
        assert!(!o.ok && !o.in_place && !o.compatible && o.folder.is_none());
        assert_eq!(o.for_version.as_deref(), Some("v1.3.0"));
        assert_eq!(o.installed_version.as_deref(), Some("v1.3.1"));
        assert_eq!(o.reason.as_deref(), Some("Sua versão é v1.3.1; a build do ShieldSix é para v1.3.0. Nada foi mudado no larp.exe."));
        // same version, another package: the whole names
        let o = native_offer_of(&m, "0ff1", Some("LarpCity v1.3.0 - Windows AMD (UPDATE)"), &none, false);
        assert!(!o.ok && !o.compatible);
        assert!(o.reason.unwrap().contains("Windows AMD"));
        // the package is not whole: refused, with the files said
        let miss = vec!["bin\\D3D12\\D3D12Core.dll".to_string()];
        let o = native_offer_of(&m, "0ff1", line, &miss, false);
        assert!(!o.ok && !o.compatible && o.reason.unwrap().contains("D3D12Core.dll"));
        // no BUILD.txt: not compatible
        assert!(!native_offer_of(&m, "0ff1", None, &none, false).compatible);
        // already in place (by hash or an accepted earlier build): not offered again
        let o = native_offer_of(&m, "CCCC", line, &none, false);
        assert!(!o.ok && o.in_place && o.compatible);
        // back to the official LARP by asking: nothing goes in by itself
        let o = native_offer_of(&m, "0ff1", line, &none, true);
        assert!(!o.ok && o.compatible && o.opted_out);
        // no builds
        let o = native_offer_of(&[], "0ff1", line, &none, false);
        assert!(!o.ok && !o.has_builds && o.for_version.is_none() && o.reason.is_none());
        // no em dash in what the screen says
        assert!(!folder_reason(Some("LarpCity v2.0.0"), "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)", &[]).contains('\u{2014}'));
    }

    #[test]
    fn rc4_native_build_only_for_an_rc4_folder() {
        const RC4_LINE: &str = "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate) (UPDATE)";
        let mut rc4 = offer_nb("D", "v1.3.1-rc.4", "E080", "A8AD");
        rc4.for_build = RC4_LINE.into();
        let m = vec![
            ("etapa-C-xefg-xell".to_string(), offer_nb("C", "v1.3.0", "cccc", "0FF1")),
            ("etapa-D-hudless-fasttrace-v3".to_string(), offer_nb("D", "v1.3.0", "dddd", "0FF1")),
            ("etapa-D-v1.3.1-rc.4".to_string(), rc4),
        ];
        let none: Vec<String> = Vec::new();
        // "(release candidate)" stays in the family, only (FULL)/(UPDATE) goes
        assert_eq!(larp::build_family(RC4_LINE), "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate)");
        // a v1.3.0 folder: the v1.3.0 stage D, never the rc.4 one
        let o = native_offer_of(&m, "0ff1", Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), &none, false);
        assert_eq!(o.folder.as_deref(), Some("etapa-D-hudless-fasttrace-v3"));
        // an rc.4 folder (UPDATE or FULL): only the rc.4 build
        for l in [RC4_LINE, "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate) (FULL)"] {
            let o = native_offer_of(&m, "a8ad", Some(l), &none, false);
            assert!(o.ok && o.compatible, "{l}");
            assert_eq!(o.folder.as_deref(), Some("etapa-D-v1.3.1-rc.4"));
            assert_eq!(o.for_version.as_deref(), Some("v1.3.1-rc.4"));
            assert!(valid_stage(o.folder.as_deref().unwrap()));
        }
        // rc.4 without "(release candidate)" (another release line): not the same package
        assert!(!native_offer_of(&m, "a8ad", Some("LarpCity v1.3.1-rc.4 - Windows NVIDIA (UPDATE)"), &none, false).compatible);
    }

    #[test]
    fn stage_e_on_rc4_is_offered_over_d() {
        const RC4_LINE: &str = "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate) (UPDATE)";
        let rc4 = |stage: &str, sha: &str| {
            let mut b = offer_nb(stage, "v1.3.1-rc.4", sha, "A8AD");
            b.for_build = RC4_LINE.into();
            b
        };
        let mut m = vec![
            ("etapa-D-hudless-fasttrace-v3".to_string(), offer_nb("D", "v1.3.0", "dddd", "0FF1")),
            ("etapa-D-v1.3.1-rc.4".to_string(), rc4("D", "E080")),
            ("etapa-E-v1.3.1-rc.4".to_string(), rc4("E", "EEEE")),
        ];
        let none: Vec<String> = Vec::new();
        let o = native_offer_of(&m, "a8ad", Some(RC4_LINE), &none, false);
        assert!(o.ok && o.compatible);
        assert_eq!((o.folder.as_deref(), o.stage.as_deref()), (Some("etapa-E-v1.3.1-rc.4"), Some("E")));
        assert!(valid_stage("etapa-E-v1.3.1-rc.4"));
        // the saved stage still wins when it fits; a v1.3.0 folder never gets E
        assert_eq!(pick_native_for_folder(&m, Some(RC4_LINE), &none, Some("D")).map(|p| p.0).as_deref(), Some("etapa-D-v1.3.1-rc.4"));
        assert_eq!(native_offer_of(&m, "0ff1", Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), &none, false).stage.as_deref(), Some("D"));
        // E in place (by hash): nothing to offer, in_place
        assert!(native_offer_of(&m, "eeee", Some(RC4_LINE), &none, false).in_place);
        // E left out (CPU or not built): D again
        m.pop();
        assert_eq!(native_offer_of(&m, "a8ad", Some(RC4_LINE), &none, false).folder.as_deref(), Some("etapa-D-v1.3.1-rc.4"));
    }

    #[test]
    fn a_version_swap_on_record_holds_native_and_update() {
        let d = std::env::temp_dir().join(format!("ss-versao-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let l = Larp::new(&d);
        std::fs::create_dir_all(l.kit().join("Backups")).unwrap();
        std::fs::create_dir_all(l.kit().join("Installer")).unwrap();
        std::fs::write(l.duke_ps1(), b"# not run").unwrap();
        assert_eq!(versao_record(&l), None);
        assert!(native_offer(&l).versao.is_none());
        std::fs::write(l.kit().join("Backups").join("state.json"), br#"{"versao":{"tag":"v1.3.1-rc.4","status":"installed"},"replaced":[{"nativeSha256":"AB"}]}"#).unwrap();
        assert_eq!(versao_record(&l).as_deref(), Some("v1.3.1-rc.4"));
        let o = native_offer(&l);
        assert!(!o.ok);
        assert_eq!(o.versao.as_deref(), Some("v1.3.1-rc.4"));
        assert!(o.reason.unwrap().contains("v1.3.1-rc.4"));
        assert!(!rebuild_info(&l).ready);
        // the kit is never run: refused before PowerShell (the game-running check may refuse first)
        let sink = |_: String| {};
        for a in [KitAction::Update, KitAction::NativeInstall, KitAction::NativeRemove] {
            assert!(!run_action(&l, a, &sink).ok, "{a:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_compatibility_by_build_txt_and_key_files() {
        assert_eq!(larp::build_family("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), "LarpCity v1.3.0 - Windows NVIDIA");
        assert_eq!(larp::build_family(" LarpCity v1.3.0 - Windows NVIDIA (FULL) "), "LarpCity v1.3.0 - Windows NVIDIA");
        let fb = "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)";
        assert!(larp::native_folder_ok(Some(fb), fb, &[]));
        assert!(!larp::native_folder_ok(Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), "", &[]));
        assert!(!larp::native_folder_ok(Some("LarpCity v1.3.01 - Windows NVIDIA"), fb, &[]));
        assert!(!larp::native_folder_ok(Some(fb), fb, &["bin\\dlss\\nvngx_dlss.dll".to_string()]));
        // a real folder on disk: the key files
        let d = std::env::temp_dir().join(format!("shieldsix-nativefolder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let l = Larp::new(&d);
        assert_eq!(larp::native_folder_missing(&l).len(), 3);
        for f in larp::NATIVE_FOLDER_FILES {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"x").unwrap();
        }
        assert!(larp::native_folder_missing(&l).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn native_record_reads_the_owner_install_as_valid() {
        // the owner's state.json: the earlier (accepted) build on record, no opt-out field
        let owner = "\u{feff}{\"profile\":\"7-intel-nativo\",\"replaced\":[{\"nativeSha256\":\"91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5\",\"originalSha256\":\"486050EC\",\"stage\":\"C\"}]}";
        let (opted, sha) = native_record_of(owner);
        assert!(!opted);
        assert_eq!(sha.as_deref(), Some("91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5"));
        // a single record (ConvertTo-Json of one item) reads the same
        assert_eq!(native_record_of("{\"replaced\":{\"nativeSha256\":\"AB\"}}").1.as_deref(), Some("AB"));
        // back to the official LARP: opted out, nothing on record
        assert_eq!(native_record_of("{\"replaced\":[],\"nativeOptOut\":true}"), (true, None));
        assert_eq!(native_record_of("lixo"), (false, None));
        // and the accepted build in bin\larp.exe is in place: never offered (no reinstall)
        let t = r#"{"stage":"C","forBuild":"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)","sha256":"C5235EEF","replacesSha256":"486050EC","acceptedSha256":["91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5"]}"#;
        let ms = vec![("etapa-C-xefg-xell".to_string(), serde_json::from_str::<larp::NativeBuild>(t).unwrap())];
        let o = native_offer_of(&ms, "91a75a00b8f8ad46126d45ece92565a7fb4b3c51fde1d4e63fdc8bca3b97ffa5", Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"), &[], false);
        assert!(o.in_place && !o.ok && o.compatible);
    }

    #[test]
    fn xess_manifest_lists_intel_dlls() {
        let j = "\u{feff}{\"origin\":\"https://github.com/intel/xess\",\"tag\":\"v3.0.2\",\"files\":[
            {\"name\":\"libxess_fg.dll\",\"component\":\"XeSS-FG\",\"version\":\"1.3.1.78\",\"bytes\":22957432,\"sha256\":\"ec5e0c65\",\"signer\":\"Intel Corporation\"},
            {\"path\":\"no-name\"}]}";
        let (d, origin) = xess_manifest_dlls(j);
        assert_eq!(origin.as_deref(), Some("https://github.com/intel/xess v3.0.2"));
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].name, "libxess_fg.dll");
        assert_eq!(d[0].version.as_deref(), Some("1.3.1.78"));
        assert_eq!(d[0].bytes, Some(22957432));
        assert_eq!(d[0].sha256.as_deref(), Some("EC5E0C65"));
        assert_eq!(xess_manifest_dlls("not json"), (Vec::new(), None));
    }

    #[test]
    fn status_reads_heap_warnings_parts_and_first_run() {
        let j = r#"{"checks":[],"recommended_heap_mb":1024,"warnings":["HAGS desligado",""],"needs_first_run":true,
            "gpu":{"vendor":"nvidia","name":"RTX 3060","vram_mb":12288,"driver":"566.36","hags":"OFF"},
            "parts":{"mfg_unlocker":{"present":true,"version":"1.2","sha256":"AB","source":"github"},"streamline":{"ok":false,"problems":["sl.pcl.dll ausente"]}},
            "profiles":[{"id":"2-dlss-fg","name":"x","requires":["streamline"],"available":false,"blocked_reason":"Faltam os arquivos do NVIDIA Streamline","warnings":["driver antigo"]}]}"#;
        let (st, pr) = parse_status(j).unwrap();
        assert_eq!(st.recommended_heap_mb, Some(1024));
        assert_eq!(st.warnings, ["HAGS desligado"]);
        assert!(st.needs_first_run);
        let g = st.gpu.unwrap();
        assert_eq!((g.driver.as_deref(), g.hags.as_deref()), (Some("566.36"), Some("off")));
        let parts = st.parts.unwrap();
        assert!(parts.mfg_unlocker.unwrap().present);
        assert_eq!(parts.streamline.unwrap().problems, ["sl.pcl.dll ausente"]);
        assert_eq!(pr[0].warnings, ["driver antigo"]);
        // older kits: none of these fields
        let (st, _) = parse_status(r#"{"checks":[],"recommended_heap_mb":4096}"#).unwrap();
        assert_eq!((st.recommended_heap_mb, st.needs_first_run, st.parts.is_none()), (None, false, true));
    }

    #[test]
    fn native_need_is_xess_sr_or_xefg() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(needs_native(&v(&["nvidia", "xess_sr", "xefg_native"])));
        assert!(needs_native(&v(&["nvidia_rtx", "dlss", "xefg_native"])));
        assert!(!needs_native(&v(&["nvidia_rtx", "dlss", "mfg_unlocker"])));
    }

    /// The shape `duke.ps1 status -Json` prints (Invoke-Status), trimmed.
    const STATUS: &str = r#"WARNING: ignored
{"checks":[{"level":"ok","text":"native build stage C in place"},{"level":"info","text":"the game is running now"},{"level":"warn","text":"low disk"}],"ok":1,"warn":1,"fail":0,"profile":"7-intel-nativo","capabilities":{"dlss":true,"xess_sr":true,"xefg_native":true,"mfg_unlocker":false},"native_stage":"C","native_sha256":"91A7","official_kept":true,"heap_mb":2048,"settings":{"upscaler":"xess","upscaler_mode":"balanced","frame_generation":"2x","frame_generator":"xess","reflex":"boost","object_detail_distance":"0.5"},"menu":{"mfg_unlocker":"0","fg_backend":"ngx"},"installed_build":"LarpCity v1.3.0 - Windows NVIDIA (UPDATE)","profiles":[{"id":"1-sem-fg","name":"LARP sem FG","notes":"Mede o FPS real.","requires":["dlss"],"available":true,"blocked_reason":null,"active":false,"tech":{"upscaler":"dlss","frame_generator":null,"frame_generation":"off"}},{"id":"7-intel-nativo","name":"Tudo Intel nativo","notes":"n","requires":["xess_sr","xefg_native"],"available":true,"blocked_reason":null,"active":true,"tech":{"upscaler":"xess","frame_generator":"xess","frame_generation":"2x"}},{"id":"5-xess-fg","name":"x","notes":"","requires":"xemfg_unlocker","available":false,"blocked_reason":"this install lacks: xemfg_unlocker","active":false,"tech":{}}]}
"#;

    #[test]
    fn a_status_read_before_a_change_is_never_served_after_it() {
        let (st, pr) = parse_status(STATUS).unwrap();
        let root = Path::new("C:/x");
        let c: Cached = (Instant::now(), root.to_path_buf(), 4, st, pr);
        assert!(kept_fresh(&c, root, 4), "same generation, fresh, same root");
        assert!(!kept_fresh(&c, root, 5), "a change (console, profile, option) came after the read started");
        assert!(!kept_fresh(&c, Path::new("C:/y"), 4), "another folder");
    }

    #[test]
    fn status_json_maps_to_contract() {
        let (st, pr) = parse_status(STATUS).unwrap();
        assert_eq!((st.ok, st.warn, st.fail), (1, 1, 0));
        assert_eq!(st.checks.len(), 3);
        assert_eq!(st.checks[1], Check { level: "info".into(), text: "the game is running now".into() });
        assert_eq!(st.profile.as_deref(), Some("7-intel-nativo"));
        assert_eq!(st.native_stage.as_deref(), Some("C"));
        assert_eq!(st.heap_mb, Some(2048));
        assert_eq!(st.capabilities.get("xefg_native"), Some(&true));
        assert_eq!(st.capabilities.get("mfg_unlocker"), Some(&false));
        assert_eq!(st.settings.object_detail_distance.as_deref(), Some("0.5"));
        assert_eq!(st.native_sha256.as_deref(), Some("91A7"));
        assert!(st.official_kept);
        assert_eq!(st.menu, KitMenu { mfg_unlocker: Some("0".into()), fg_backend: Some("ngx".into()) });
        assert_eq!(st.xemfg_standalone, None);
        assert_eq!(parse_status(r#"{"unlocker":{"xemfgStandalone":"1"}}"#).unwrap().0.xemfg_standalone.as_deref(), Some("1"));
        assert_eq!(parse_status(r#"{"unlocker":{"xemfgStandalone":null}}"#).unwrap().0.xemfg_standalone, None);
        assert_eq!(st.installed_build.as_deref(), Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"));
        assert_eq!(pr.len(), 3);
        assert!(pr[1].active && pr[1].available);
        assert_eq!(pr[0].tech.frame_generator, None);
        assert_eq!(pr[0].tech.frame_generation.as_deref(), Some("off"));
        // A lone string where a list is expected reads as no list.
        assert!(pr[2].requires.is_empty());
        assert_eq!(pr[2].blocked_reason.as_deref(), Some("this install lacks: xemfg_unlocker"));
    }

    #[test]
    fn status_reads_the_kits_gpu_and_recommendation() {
        let j = r#"{"checks":[],"profiles":[],"recommended":"7-intel-nativo","gpu":{"vendor":"NVIDIA","name":"NVIDIA GeForce RTX 3060","vram_mb":12288}}"#;
        let (st, _) = parse_status(j).unwrap();
        assert_eq!(st.recommended.as_deref(), Some("7-intel-nativo"));
        assert_eq!(st.gpu, Some(KitGpu { vendor: Some("nvidia".into()), name: Some("NVIDIA GeForce RTX 3060".into()), vram_mb: Some(12288), ..Default::default() }));
        let (st, _) = parse_status(r#"{"recommended":{"id":"4-fsr-fg","why":"x"}}"#).unwrap();
        assert_eq!(st.recommended.as_deref(), Some("4-fsr-fg"));
        // a value that could pass for a switch, or none at all, is no recommendation
        assert_eq!(parse_status(r#"{"recommended":"-DryRun"}"#).unwrap().0.recommended, None);
        let (st, _) = parse_status(r#"{"recommended":null,"gpu":"x"}"#).unwrap();
        assert_eq!((st.recommended, st.gpu), (None, None));
    }

    #[test]
    fn status_reads_stream_budget_and_tail_is_fixed() {
        let j = r#"{"checks":[],"options":{"stream_budget":{"current":"5000","line_present":true,"valid_choice":true,"recommended":"default","vram_mb":12288,"choices":["default","5000"],"console":"series-s","title_own_mb":3977,"title_own_mb_series_x":6236,"effective_mb":3977,"effective_source":"title","no_effect":true,"note":"x","chosen_by_kit":true,"previous":"default","previous_line":"stream_budget = default"}}}"#;
        let (st, _) = parse_status(j).unwrap();
        let b = st.stream_budget.unwrap();
        assert_eq!(b.current, "5000");
        assert!(b.no_effect && b.chosen_by_kit && b.valid_choice);
        assert_eq!((b.title_own_mb, b.effective_mb, b.vram_mb), (Some(3977), Some(3977), Some(12288)));
        assert_eq!(b.recommended.as_deref(), Some("default"));
        assert_eq!(b.previous.as_deref(), Some("default"));
        // an older kit, or a damaged entry, reads as none
        assert!(parse_status(r#"{"checks":[]}"#).unwrap().0.stream_budget.is_none());
        assert!(parse_status(r#"{"options":{"stream_budget":"2500"}}"#).unwrap().0.stream_budget.is_none());
        assert!(parse_status(r#"{"options":{"stream_budget":{"current":""}}}"#).unwrap().0.stream_budget.is_none());
        assert_eq!(stream_budget_tail("2500"), ["option", "-Key", "stream_budget", "-Value", "2500"]);
        assert_eq!(STREAM_BUDGETS, ["default", "5000", "4000", "3000", "2500", "2000"]);
    }

    #[test]
    fn stream_budget_refuses_values_outside_the_list() {
        let l = Larp { root: std::path::PathBuf::from(r"C:\nao-existe-shieldsix") };
        for bad in ["2600", "", "2500; x", "-Value", "DEFAULT"] {
            let r = set_stream_budget(&l, bad, &|_| {});
            assert!(!r.ok, "{bad}");
        }
    }

    #[test]
    fn status_reads_console_and_tail_is_fixed() {
        let j = r#"{"checks":[],"options":{"stream_budget":{"current":"default","console":"series-x","title_own_mb":6236},"console":{"current":"series-x","choices":["series-s","series-x"],"chosen_by_kit":true,"recommended":"series-s","series_x_fit":"possible","vram_mb":12288,"title_stream_mb":6236,"menu_console":"series-s","menu_overrides":true,"script":"series-x.cmd"}}}"#;
        let (st, _) = parse_status(j).unwrap();
        let c = st.console.unwrap();
        assert_eq!(c.current, "series-x");
        assert!(c.chosen_by_kit && c.menu_overrides);
        assert_eq!((c.series_x_fit.as_deref(), c.recommended.as_deref()), (Some("possible"), Some("series-s")));
        assert_eq!((c.title_stream_mb, c.vram_mb), (Some(6236), Some(12288)));
        let b = st.stream_budget.unwrap();
        assert_eq!((b.console.as_deref(), b.title_own_mb), (Some("series-x"), Some(6236)));
        // an older kit, or a value outside the list, reads as none
        assert!(parse_status(r#"{"checks":[]}"#).unwrap().0.console.is_none());
        assert!(parse_status(r#"{"options":{"console":"series-x"}}"#).unwrap().0.console.is_none());
        assert!(parse_status(r#"{"options":{"console":{"current":"-DryRun"}}}"#).unwrap().0.console.is_none());
        assert_eq!(console_tail("series-x"), ["option", "-Key", "console", "-Value", "series-x"]);
        assert_eq!(CONSOLES, ["series-s", "series-x"]);
    }

    #[test]
    fn console_refuses_values_outside_the_list() {
        let l = Larp { root: std::path::PathBuf::from(r"C:\nao-existe-shieldsix") };
        for bad in ["series-z", "", "Series X", "SERIES-X", "series-x; x", "-Value"] {
            assert!(!set_console(&l, bad, &|_| {}).ok, "{bad}");
        }
    }

    #[test]
    fn chosen_console_is_series_s_unless_the_record_says_series_x() {
        let dir = std::env::temp_dir().join(format!("shieldsix-console-{}", std::process::id()));
        let l = Larp::new(&dir);
        let backups = l.kit().join("Backups");
        std::fs::create_dir_all(&backups).unwrap();
        let state = backups.join("state.json");
        assert!(!chosen_series_x_in(&l, false), "no record, a small card");
        assert!(chosen_series_x_in(&l, true), "no record, a card that carries Series X");
        // (text, with a small card, with a 16 GB card): a choice wins, anything else is the card's default
        for (text, small, big) in [
            ("\u{feff}{\"choices\":{\"console\":{\"value\":\"series-x\",\"file\":null}}}", true, true),
            (r#"{"choices":{"console":{"value":"series-s"}}}"#, false, false),
            (r#"{"choices":{"stream_budget":{"value":"2500"}}}"#, false, true),
            (r#"{"choices":{"console":{"value":"SERIES-X"}}}"#, false, true),
            (r#"{"choices":{"console":"series-x"}}"#, false, true),
            ("not json", false, true),
        ] {
            std::fs::write(&state, text).unwrap();
            assert_eq!(chosen_series_x_in(&l, false), small, "{text}");
            assert_eq!(chosen_series_x_in(&l, true), big, "{text}");
        }
        // the default by the PC: 15000 MB of card or more, not integrated, 15 GB of RAM (0: not read)
        assert!(default_series_x(16376, false, 32.0));
        assert!(default_series_x(15000, false, 0.0));
        assert!(!default_series_x(14999, false, 32.0), "12 GB cards stay Series S");
        assert!(!default_series_x(12288, false, 64.0));
        assert!(!default_series_x(16376, true, 32.0), "integrated");
        assert!(!default_series_x(16376, false, 8.0), "too little RAM");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_reads_tweaks() {
        let j = r#"{"checks":[],"tweaks":[{"name":"desempenho","on":true,"values":{"upscaler_mode":"balanced","object_detail_distance":"0.5"},"tweak_values":{"upscaler_mode":"balanced","object_detail_distance":"0.5"},"previous":{"upscaler_mode":"default","object_detail_distance":"default"},"previous_recorded":false},{"on":true},"x"]}"#;
        let (st, _) = parse_status(j).unwrap();
        assert_eq!(st.tweaks.len(), 1);
        let t = &st.tweaks[0];
        assert!(t.on && !t.previous_recorded);
        assert_eq!(t.values.get("upscaler_mode").cloned().flatten().as_deref(), Some("balanced"));
        assert_eq!(t.previous.get("object_detail_distance").cloned().flatten().as_deref(), Some("default"));
        // a value absent from settings.ini reads as none, an older kit as no tweaks
        let (st, _) = parse_status(r#"{"tweaks":[{"name":"desempenho","values":{"upscaler_mode":null}}]}"#).unwrap();
        assert_eq!(st.tweaks[0].values.get("upscaler_mode"), Some(&None));
        assert!(parse_status(r#"{"checks":[]}"#).unwrap().0.tweaks.is_empty());
    }

    #[test]
    fn tweak_args_are_fixed() {
        assert_eq!(tweak_tail("desempenho", true), ["tweak", "-Name", "desempenho", "-On"]);
        assert_eq!(tweak_tail("desempenho", false), ["tweak", "-Name", "desempenho", "-Off"]);
        // a name outside the fixed list never reaches duke.ps1
        let l = Larp::new(r"C:\nada-aqui");
        let r = set_tweak(&l, "-DryRun", true, &|_| {});
        assert!(!r.ok && r.output.contains("desconhecido"));
    }

    #[test]
    fn status_reads_optiscaler() {
        let j = r#"{"checks":[],"profiles":[],"optiscaler":{"profile":"9-optiscaler-dlss-xefg","version":"0.9.5-final.20261116","license":"GPL-3.0","package":"installed","active":true,"dxgi":"ours","files":[{"path":"bin/optiscaler/OptiScaler.dll","bytes":26052912}],"foreign":[{"path":"bin\\winmm.dll","name":"winmm.dll","version":"0.9.4","sha256":"AB","active":true,"kind":"dll"}],"foreign_backup":[]}}"#;
        let (st, _) = parse_status(j).unwrap();
        let o = st.optiscaler.unwrap();
        assert!(o.active);
        assert_eq!(o.dxgi, "ours");
        assert_eq!(o.files[0].bytes, 26052912);
        assert_eq!(o.foreign[0].name, "winmm.dll");
        assert!(o.foreign[0].active);
        // older kits say nothing; a damaged value is no state, not an error
        assert_eq!(parse_status(r#"{"checks":[]}"#).unwrap().0.optiscaler, None);
        assert_eq!(parse_status(r#"{"optiscaler":"x"}"#).unwrap().0.optiscaler, None);
        let (st, _) = parse_status(r#"{"optiscaler":{"package":"absent"}}"#).unwrap();
        assert_eq!(st.optiscaler.unwrap().dxgi, "");
    }

    #[test]
    fn output_decodes_utf8_then_the_oem_code_page() {
        assert_eq!(decode_text("ação".as_bytes()), "ação");
        // "Não é" in code page 850 (Portuguese console): N 0xC6 o, 0x82
        let cp850 = [b'N', 0xC6, b'o', b' ', 0x82];
        assert_eq!(decode_cp(&cp850, 850).as_deref(), Some("Não é"));
        // 437 (English console) has the same "é" and "ç"
        assert_eq!(decode_cp(&[0x87, 0x82], 437).as_deref(), Some("çé"));
        // not UTF-8: read in this PC's OEM code page, never lost
        let t = decode_text(&[b'a', 0x82, b'b']);
        assert!(t.starts_with('a') && t.ends_with('b') && t.chars().count() == 3, "{t}");
        assert_eq!(decode(b"linha
"), "linha");
        assert_eq!(decode_cp(&[], 850).as_deref(), Some(""));
    }

    #[test]
    fn execution_policy_refusal_is_explained() {
        let en = r"File C:\L\duke.ps1 cannot be loaded because running scripts is disabled on this system. For more information, see about_Execution_Policies at https://go.microsoft.com/fwlink/?LinkID=135170.
    + CategoryInfo          : SecurityError: (:) [], PSSecurityException";
        let pt = r"O arquivo C:\L\duke.ps1 não pode ser carregado. O arquivo não está assinado digitalmente.";
        assert!(policy_blocked(en) && policy_blocked(pt));
        assert!(!policy_blocked("Access to the path is denied. UnauthorizedAccessException"));
        let r = with_policy_note(ActionResult::from_duke(Some(1), en.into()));
        assert_eq!(r.note.as_deref(), Some(POLICY_BLOCKED));
        assert!(r.output.starts_with(POLICY_BLOCKED));
        // a run that worked is left alone
        assert_eq!(with_policy_note(ActionResult::from_duke(Some(0), en.into())).note, None);
    }

    #[test]
    fn rebuild_work_dir_is_per_user() {
        let data = std::path::Path::new(r"D:\x\Local\ShieldSix");
        assert_eq!(rebuild_work_dir("v1.3.1", data), data.join("rebuild").join("v1.3.1"));
        assert_eq!(rebuild_work_dir("v1.3.2", data), data.join("rebuild").join("v1.3.2"));
    }

    #[test]
    fn status_without_json_is_an_error() {
        assert!(parse_status("Argument types do not match").is_err());
    }

    #[test]
    fn kit_actions_are_fixed_lists() {
        let a: KitAction = serde_json::from_str(r#""native_install""#).unwrap();
        assert_eq!(a.args(), ["native", "install"]);
        assert!(serde_json::from_str::<KitAction>(r#""uninstall""#).is_err());
        assert!(KitAction::Update.changes_game() && !KitAction::Diag.changes_game());
        // `restore` without -Name only lists the backups.
        assert_eq!(KitAction::Restore.args(), ["restore"]);
        assert!(!KitAction::Restore.changes_game());
        let l = Larp::new(r"C:\L");
        let args = duke_args(&l, KitAction::Check.args());
        assert_eq!(&args[4..], [r"C:\L\DUKE-LARP-XESS\Installer\duke.ps1", "check", "-LarpDir", r"C:\L"]);
    }

    #[test]
    fn rebuild_tags_and_work_dir() {
        for ok in ["v1.3.0", "v1.3.1-rc.2", "v1.3.1-rc.3.test1", "v10.0.12"] {
            assert!(valid_rebuild_tag(ok), "{ok}");
        }
        for bad in ["1.3.0", "v1.3", "v1.3.0-", "v1.3.0 -DryRun", "v1.3.0;x", "-Tag", "v1.3.0-rc_1", "v1.3.0-rc-1", "vx.y.z", ""] {
            assert!(!valid_rebuild_tag(bad), "{bad}");
        }
        let out = "DUKE\nversao pedida: v1.3.1 | instalada: v1.3.1 | pasta de trabalho: D:\\work\\rebuild\\v1.3.1\n[a] x";
        assert_eq!(work_dir_in(out).as_deref(), Some("D:\\work\\rebuild\\v1.3.1"));
        assert_eq!(work_dir_in("nada"), None);
        let a: KitAction = serde_json::from_str(r#""rebuild""#).unwrap();
        assert_eq!((a, a.name(), a.changes_game()), (KitAction::Rebuild, "rebuild", false));
    }

    #[test]
    fn exit_codes_read_as_outcomes() {
        assert_eq!(Outcome::of_duke(Some(0)), Outcome::Ok);
        assert_eq!(Outcome::of_duke(Some(2)), Outcome::Warn);
        assert_eq!(Outcome::of_duke(Some(3)), Outcome::Warn);
        assert_eq!(Outcome::of_duke(Some(1)), Outcome::Fail);
        assert_eq!(Outcome::of_duke(None), Outcome::Fail);
        assert_eq!(Outcome::Ok.worst(Outcome::Warn), Outcome::Warn);
        assert_eq!(Outcome::Fail.worst(Outcome::Warn), Outcome::Fail);

        // update, exit 2: the list after the header.
        let upd = "before: x\nWARNING: something else\n\nupdate finished, but this could NOT be done:\n  - a build nativa nao serve para a versao nova; perfil voltou para 5-xess-fg\n  - Intel DLLs: 1 of the 2\n";
        let r = ActionResult::from_duke(Some(2), upd.into());
        assert_eq!((r.ok, r.outcome), (false, Outcome::Warn));
        assert_eq!(r.note.as_deref(), Some("a build nativa nao serve para a versao nova; perfil voltou para 5-xess-fg | Intel DLLs: 1 of the 2"));
        // profile, exit 3: the warning that says NOT, even with another warning after it.
        let prof = "change in x:\nWARNING: MFG Unlocker has not written bin\\RTXMFG-Universal.json yet, so these choices of profile '5-xess-fg' are NOT set: a=1. Start the game once\nnote: n\nWARNING: frame generation needs card memory\n";
        assert!(ActionResult::from_duke(Some(3), prof.into()).note.unwrap().starts_with("MFG Unlocker has not written"));
        // native remove, exit 2: the last line.
        assert_eq!(warn_note("x\nnative remove finished, but bin\\larp.exe was left as it is (see above).\n").as_deref(), Some("native remove finished, but bin\\larp.exe was left as it is (see above)."));
        // ok and fail carry no note.
        assert_eq!(ActionResult::from_duke(Some(0), "done".into()).note, None);
        assert_eq!(ActionResult::from_duke(Some(1), "x".into()).outcome, Outcome::Fail);
        let j = serde_json::to_value(ActionResult::from_duke(Some(3), "WARNING: y".into())).unwrap();
        assert_eq!(j["outcome"], "warn");
        assert!(j.get("kept").is_none());
    }

    fn nb(folder: &str, stage: &str, sha: &str, rep: &str) -> (String, larp::NativeBuild) {
        (folder.into(), larp::NativeBuild { stage: stage.into(), for_build: "x".into(), sha256: sha.into(), replaces_sha256: rep.into(), accepted_sha256: Vec::new(), features: None })
    }

    #[test]
    fn native_stage_by_letter_never_by_date() {
        let ms = vec![nb("etapa-A-xess-sr", "A", "AA", "OFF1"), nb("etapa-C-xefg-xell", "C", "CC", "OFF1"), nb("etapa-C-v131", "C", "C2", "OFF2")];
        assert_eq!(pick_native(&ms, "off1", None), Some(("etapa-C-xefg-xell".into(), "C".into())));
        assert_eq!(pick_native(&ms, "OFF1", Some("A")), Some(("etapa-A-xess-sr".into(), "A".into())));
        assert_eq!(pick_native(&ms, "OFF2", None), Some(("etapa-C-v131".into(), "C".into())));
        assert_eq!(pick_native(&ms, "OFF3", None), None);
        assert_eq!(pick_native(&ms, "", None), None);
        // With a native build in place, the official exe it replaced decides.
        assert_eq!(official_sha(&ms, "aa"), "OFF1");
        assert_eq!(official_sha(&ms, "OFF2"), "OFF2");
        assert_eq!(native_in_place(&ms, "cc").as_deref(), Some("etapa-C-xefg-xell"));
        assert_eq!(native_in_place(&ms, "OFF1"), None);
        // A folder or stage that could pass for a switch is never handed over.
        assert_eq!(pick_native(&[nb("-DryRun", "C", "X", "OFF1")], "OFF1", None), None);
        assert_eq!(native_in_place(&[nb("-x", "C", "X", "OFF1")], "X"), None);
    }

    #[test]
    fn an_accepted_earlier_build_counts_as_the_native_build() {
        // BUILD-NATIVA.json of a rebuilt stage keeps the hash of the build it replaced.
        let t = r#"{"stage":"C","forBuild":"LarpCity v1.3.0","sha256":"NEW1","replacesSha256":"OFF1","acceptedSha256":["old1"]}"#;
        let m: larp::NativeBuild = serde_json::from_str(t).unwrap();
        assert!(m.is_exe("new1") && m.is_exe("OLD1") && !m.is_exe("OFF1") && !m.is_exe(""));
        let ms = vec![("etapa-C-xefg-xell".to_string(), m)];
        assert_eq!(native_in_place(&ms, "OLD1").as_deref(), Some("etapa-C-xefg-xell"));
        assert_eq!(official_sha(&ms, "OLD1"), "OFF1");
        let o = native_offer_of(&ms, "OLD1", Some("LarpCity v1.3.0"), &[], false);
        assert!(o.in_place && !o.ok);
        // Without the list (older manifests) it reads as before.
        let plain: larp::NativeBuild = serde_json::from_str(r#"{"stage":"C","forBuild":"x","sha256":"NEW1"}"#).unwrap();
        assert!(plain.accepted_sha256.is_empty() && !plain.is_exe("OLD1"));
    }

    #[test]
    fn profile_recorded_by_the_kit() {
        let d = std::env::temp_dir().join(format!("shieldsix-kitstate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let l = Larp::new(&d);
        std::fs::create_dir_all(l.kit().join("Backups")).unwrap();
        assert_eq!(recorded_profile(&l), None);
        std::fs::write(l.kit().join("Backups").join("state.json"), "\u{feff}{\"profile\":\"7-intel-nativo\"}").unwrap();
        assert_eq!(recorded_profile(&l).as_deref(), Some("7-intel-nativo"));
        std::fs::write(l.kit().join("Backups").join("state.json"), r#"{"profile":"-DryRun"}"#).unwrap();
        assert_eq!(recorded_profile(&l), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn profile_ids_reject_odd_names() {
        assert!(valid_id("7-intel-nativo"));
        assert!(!valid_id("..\\x"));
        assert!(!valid_id("a b"));
        assert!(!valid_id(""));
        assert!(!valid_id("-DryRun"));
    }

    /// Read-only: `duke.ps1 status -Json` on the real install.
    /// Run with `cargo test -- --ignored real_status --nocapture`.
    #[test]
    #[ignore]
    fn real_status() {
        let l = Larp::new(crate::larp::default_dir().unwrap());
        let (st, pr) = status(&l).unwrap();
        println!("checks={} ok={} warn={} fail={} profile={:?} stage={:?} heap={:?}", st.checks.len(), st.ok, st.warn, st.fail, st.profile, st.native_stage, st.heap_mb);
        println!("caps={:?}", st.capabilities);
        println!("settings={:?}", st.settings);
        for p in &pr {
            println!("profile {} available={} active={} blocked={:?}", p.id, p.available, p.active, p.blocked_reason);
        }
        assert!(!pr.is_empty());
    }

    /// Read-only: what a rebuild would be for on the real install (hashes bin\larp.exe).
    /// Run with `cargo test -- --ignored real_rebuild_info --nocapture`.
    #[test]
    #[ignore]
    fn real_rebuild_info() {
        let l = Larp::new(crate::larp::default_dir().unwrap());
        println!("{:?}", rebuild_info(&l));
    }

    #[test]
    fn real_profiles_listed_when_present() {
        if let Some(d) = crate::larp::default_dir() {
            let l = Larp::new(d);
            let ids = profile_ids(&l);
            assert!(ids.iter().any(|i| i == "7-intel-nativo"), "{ids:?}");
            let fallback = profiles_from_files(&l, "x");
            assert_eq!(fallback.len(), ids.len());
        }
    }
}
