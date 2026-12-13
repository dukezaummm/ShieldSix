//! One run of the game: start (fixed command line), find larp.exe (child of the
//! PowerShell we started), tail logs\play.log every 2 s for live samples, and on
//! exit keep the session.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::larp::{self, Larp, PlayMode};
use crate::perf::{LogParser, Sample};
use crate::{sessions, sys};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GameState {
    pub running: bool,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
    pub mode: Option<PlayMode>,
}

#[derive(Serialize, Clone, Debug)]
pub struct GameExit {
    pub code: Option<i32>,
    pub session_id: Option<String>,
    /// The game never started (the script failed before larp.exe ran): why, in Portuguese.
    pub error: Option<String>,
    /// larp.exe ran but closed within [`EARLY_EXIT`] without ever showing its window.
    pub early: Option<EarlyExit>,
}

/// A run that closed right at the start (larp.exe seen, no window ever, under [`EARLY_EXIT`]).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EarlyExit {
    pub secs: u64,
    /// The saved game folder's problem now ([`crate::onboard::verify`] code), when it has one.
    pub problem: Option<String>,
    /// With problem "files_missing": the files that are missing ("appdata0.rpf, ...").
    pub missing: Option<String>,
    /// The crash report's known cause ([`crate::crash::hint_for`]), when there is one.
    pub hint: Option<String>,
    /// The last error line of logs\play.log of this run (user folders scrubbed).
    pub detail: Option<String>,
    /// The whole message, in Portuguese, as written to the launcher's log.
    pub message: String,
}

/// A game that ends this soon after the start, never having shown a window, "closed on opening".
pub const EARLY_EXIT: Duration = Duration::from_secs(20);

/// Whether a run counts as closed on opening.
pub fn is_early_exit(saw_game: bool, saw_window: bool, ran: Duration) -> bool {
    saw_game && !saw_window && ran < EARLY_EXIT
}

/// The message for a run closed on opening, most concrete reason first.
pub fn early_message(secs: u64, problem: Option<&str>, missing: Option<&str>, hint: Option<&str>, detail: Option<&str>) -> String {
    let why = if let Some(p) = problem {
        crate::onboard::problem_text(p, missing)
    } else if hint == Some("pagefile") {
        "o arquivo de paginação do Windows é pequeno demais (veja PC Setup).".to_string()
    } else if hint == Some("d3d12_runtime") {
        "o Windows recusou o Direct3D 12 (uma DLL de outra versão na pasta do jogo).".to_string()
    } else if let Some(d) = detail {
        format!("último erro registrado: {d}")
    } else {
        "sem motivo registrado. Confira a pasta do jogo em Sobre e o registro na aba Log.".to_string()
    };
    format!("O jogo fechou ao abrir ({secs} s, sem chegar a mostrar a janela): {why}")
}

/// Set while one `play` is between its checks and the game counting as running: a second click
/// (both run at once off the async runtime) is refused instead of starting a second game.
static STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Starting;
impl Starting {
    fn take() -> Option<Starting> {
        use std::sync::atomic::Ordering;
        STARTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Starting)
    }
}
impl Drop for Starting {
    fn drop(&mut self) {
        STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// A `play` is between its checks and the game counting as running (the saves restore waits).
pub fn starting() -> bool {
    STARTING.load(std::sync::atomic::Ordering::SeqCst)
}

/// The last lines a script wrote (stdout and stderr), for the error when the game did not start.
type Lines = std::sync::Arc<Mutex<std::collections::VecDeque<String>>>;

fn keep_lines(r: impl Read + Send + 'static, into: Lines) {
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut rd = std::io::BufReader::new(r);
        let mut buf = Vec::new();
        while rd.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let line = crate::kit::decode_text(&buf).trim().to_string();
            buf.clear();
            if line.is_empty() {
                continue;
            }
            if let Ok(mut q) = into.lock() {
                if q.len() >= 40 {
                    q.pop_front();
                }
                q.push_back(line);
            }
        }
    });
}

/// Why the game did not start, in Portuguese, from the script's own last lines (launch.ps1 throws
/// in English) and its exit code.
pub fn start_failure(code: Option<i32>, lines: &[String]) -> String {
    let all = lines.join("\n");
    let low = all.to_lowercase();
    let why = if low.contains("game-dir.txt") {
        "a pasta do jogo não está configurada. Configure em Sobre > Jogo.".to_string()
    } else if low.contains("no game at") {
        "a pasta do jogo salva não tem o jogo. Escolha a pasta de novo em Sobre > Jogo.".to_string()
    } else if crate::kit::policy_blocked(&all) {
        crate::kit::POLICY_BLOCKED.to_string()
    } else {
        match code {
            Some(c) if c != 0 => format!("o script de início terminou com erro (código {c})."),
            _ => "o script de início terminou sem abrir o jogo.".to_string(),
        }
    };
    // the script's own words, last few lines, for whoever reads the Log
    let tail: Vec<&str> = lines.iter().rev().take(6).rev().map(String::as_str).collect();
    if tail.is_empty() {
        format!("O jogo não abriu: {why}")
    } else {
        format!("O jogo não abriu: {why}\nDetalhe: {}", tail.join(" | "))
    }
}

/// A line for the launcher's log (same shape as the kit's output lines).
#[derive(Serialize, Clone)]
struct GuardLine {
    action: &'static str,
    line: String,
}

static STATE: Mutex<Option<GameState>> = Mutex::new(None);

pub fn current() -> GameState {
    STATE.lock().ok().and_then(|g| g.clone()).unwrap_or(GameState { running: false, pid: None, started_at: None, mode: None })
}

fn set(app: &AppHandle, s: Option<GameState>) {
    if let Ok(mut g) = STATE.lock() {
        *g = s.clone();
    }
    let _ = app.emit("game-state", s.unwrap_or(GameState { running: false, pid: None, started_at: None, mode: None }));
}

/// larp.exe runs of the launcher's own for a command-line answer (`nv-profile`, `zip-logs`): they
/// last up to a few seconds and are not the game (the Play button never says "in game" for them).
static OWN_CLI: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A larp.exe started by [`spawn_own`]: counted as the game again only once this is dropped.
pub struct OwnCli {
    pub child: std::process::Child,
}

impl Drop for OwnCli {
    fn drop(&mut self) {
        let pid = self.child.id();
        if let Ok(mut v) = OWN_CLI.lock() {
            v.retain(|p| *p != pid);
        }
    }
}

/// A larp.exe pid started some other way by the launcher (the elevated `nv-profile --mb`), kept out
/// of [`running`] until this is dropped. Drop it before the process handle closes (pid reuse).
pub struct OwnPid(u32);

impl Drop for OwnPid {
    fn drop(&mut self) {
        if let Ok(mut v) = OWN_CLI.lock() {
            v.retain(|p| *p != self.0);
        }
    }
}

/// Counts `pid` (a command-line larp.exe of the launcher, never the game) as ours while the guard lives.
pub fn own_pid(pid: u32) -> OwnPid {
    OWN_CLI.lock().unwrap_or_else(|p| p.into_inner()).push(pid);
    OwnPid(pid)
}

/// Starts a command-line larp.exe (never the game) kept out of [`running`]. The pid goes in under
/// the same lock `running` reads the process list with, so no reading sees it as the game.
pub fn spawn_own(cmd: &mut std::process::Command) -> std::io::Result<OwnCli> {
    let mut v = OWN_CLI.lock().unwrap_or_else(|p| p.into_inner());
    let child = cmd.spawn()?;
    v.push(child.id());
    Ok(OwnCli { child })
}

/// As `Command::output`, for a command-line larp.exe (see [`spawn_own`]), stopped after `limit`
/// (Err TimedOut). Only that exact pid is stopped (no taskkill /T): whatever it may have started is
/// left alone, so a stop never takes the game with it; a pipe still held by such a child is given up
/// on after a short wait instead of read to the end.
pub fn output_own(cmd: &mut std::process::Command, limit: Duration) -> std::io::Result<std::process::Output> {
    let mut own = spawn_own(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    // each pipe on its own thread: a full pipe on one side would stop the other
    let read = |r: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut b);
            }
            let _ = tx.send(b);
        });
        rx
    };
    let o = read(own.child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let e = read(own.child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let end = Instant::now() + limit;
    let status = loop {
        if let Some(st) = own.child.try_wait()? {
            break Some(st);
        }
        if Instant::now() >= end {
            let _ = own.child.kill();
            let _ = own.child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let drain = Duration::from_secs(2);
    let (stdout, stderr) = (o.recv_timeout(drain).unwrap_or_default(), e.recv_timeout(drain).unwrap_or_default());
    let status = status.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "o larp.exe demorou demais e foi interrompido"))?;
    Ok(std::process::Output { status, stdout, stderr })
}

/// The larp.exe processes that are not one of the launcher's own command-line runs.
fn game_pids(all: Vec<u32>, own: &[u32]) -> Vec<u32> {
    all.into_iter().filter(|p| !own.contains(p)).collect()
}

/// Running: ours, or a larp.exe started some other way (not a command-line run of the launcher).
pub fn running() -> bool {
    if current().running {
        return true;
    }
    let own = OWN_CLI.lock().unwrap_or_else(|p| p.into_inner());
    !game_pids(sys::pids_of(larp::GAME_EXE), &own).is_empty()
}

pub fn play(app: &AppHandle, larp: &Larp, mode: PlayMode, live: bool, minimize: bool) -> Result<(), String> {
    let Some(_starting) = Starting::take() else {
        return Err("O jogo ja esta abrindo.".into());
    };
    if running() {
        return Err("O jogo ja esta aberto.".into());
    }
    if crate::kit::rebuilding() {
        return Err("A build do ShieldSix esta sendo compilada: espere terminar para jogar.".into());
    }
    if crate::vault::restoring() {
        return Err("A restauracao do cofre esta rodando: espere terminar para jogar.".into());
    }
    if crate::dist::syncing() {
        return Err("A build do ShieldSix esta sendo atualizada: espere terminar para jogar.".into());
    }
    if crate::dist::cache_busy() {
        return Err("O cache esta sendo copiado: espere terminar para jogar.".into());
    }
    if crate::saves::restoring() {
        return Err("A restauração dos saves está rodando: espere terminar para jogar.".into());
    }
    if crate::saves_import::importing() {
        return Err("A cópia de saves de outra instalação está rodando: espere terminar para jogar.".into());
    }
    // The saved game folder, with the same deep check as the wizard and Sobre: an exe that only
    // exists (an unreadable copy, a placeholder) would start a game that never opens.
    // Err starts with "[game_dir:<code>]" for the screen to offer "Escolher a pasta do jogo".
    crate::onboard::ready_to_play(larp)?;
    // The kit's lock, held until the game counts as running, so no kit action starts in between.
    // A background vault sync (it only reads the LARP folder) does not stop the game.
    let _held = match crate::kit::hold() {
        Some(h) => Some(h),
        None if crate::vault::busy() && !crate::vault::restoring() => None,
        None => return Err("Uma acao do kit esta rodando: espere terminar para jogar.".into()),
    };
    let script = match mode {
        PlayMode::Normal => larp.launch_ps1(),
        PlayMode::Test { .. } => larp.medir_ps1(),
    };
    if !script.is_file() {
        return Err(format!("Nao achei {}", script.display()));
    }
    // PlayStation controller support: with PlayStation prompts chosen or a PlayStation pad
    // connected, the kit puts its official SDL3.dll beside larp.exe first (recorded, hash checked,
    // never over another SDL3.dll), under the lock held above. One quiet line when it does.
    if let Some(h) = _held.as_ref() {
        if let Some(r) = crate::padsdl::ensure_held(larp, h, &|_| {}) {
            crate::kit::invalidate_status();
            let line = if r.ok { "Suporte a controle PlayStation instalado (bin\\SDL3.dll, SDL3 do kit).".to_string() } else { format!("Suporte a controle PlayStation nao instalado: {}", r.output.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim()) };
            let _ = app.emit("kit-output", GuardLine { action: "play", line });
        }
    }
    // The kit's OptiScaler (bin\dxgi.dll) loads in any profile while it is there: outside its own
    // profile it is removed now, by hash only (Diagnostics\launcher-guard.log keeps the line).
    let guarded = crate::optiscaler::guard(larp, crate::kit::recorded_profile(larp).as_deref());
    if !guarded.is_empty() {
        crate::kit::invalidate_status();
    }
    for line in guarded {
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
    // Saves backed up (at most 2 s, else after the game closes) and the memory advice: lines in
    // the log, never a reason not to start.
    for line in crate::saves::before_play(larp).into_iter().chain(crate::memcheck::on_play()) {
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
    // "Ray tracing" (rt.rs): the rows follow the choice and the upscaler's mode as settings.ini has it
    // now, F10 changes included; under the lock held above. A failure is a line, never a reason not to start.
    if mode == PlayMode::Normal {
        match crate::rt::reconcile(&crate::options::Ctx::real(larp.clone()), &crate::prefs::load().rt_mode) {
            Ok(0) => {}
            Ok(n) => {
                crate::kit::invalidate_status();
                let _ = app.emit("kit-output", GuardLine { action: "play", line: format!("Ray tracing ajustado antes de abrir ({n} opções do jogo).") });
            }
            Err(e) => {
                let _ = app.emit("kit-output", GuardLine { action: "play", line: format!("Ray tracing não ajustado: {e}") });
            }
        }
    }
    // The larp.exe of this run by hash (kept by size and time: no 18 MB read on a normal start).
    let build = crate::build_id::identify(larp);
    let started = Utc::now();
    // The console from the kit's record: Series S unless Series X was chosen (Tecnologias, Console).
    let mut child = larp::ps_command(larp, &crate::options::launch_args(&crate::options::Ctx::real(larp.clone()), mode, crate::kit::chosen_series_x(larp)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Nao consegui abrir o jogo: {e}"))?;
    // drained all the time (a full pipe would stall the script); the last lines explain a failed start
    let lines: Lines = Default::default();
    if let Some(o) = child.stdout.take() {
        keep_lines(o, lines.clone());
    }
    if let Some(e) = child.stderr.take() {
        keep_lines(e, lines.clone());
    }
    let st = GameState {
        running: true,
        pid: None,
        started_at: Some(started.with_timezone(&Local).format("%Y-%m-%dT%H:%M:%S").to_string()),
        mode: Some(mode),
    };
    set(app, Some(st.clone()));
    if minimize {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.minimize();
        }
    }
    let app = app.clone();
    let larp = larp.clone();
    std::thread::spawn(move || watch(app, larp, child, st, started, live, build, lines));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn watch(app: AppHandle, larp: Larp, mut child: std::process::Child, mut st: GameState, started: DateTime<Utc>, live: bool, build: crate::build_id::BuildIdentity, lines: Lines) {
    let shell = child.id();
    let mut tail = live.then(|| Tail::new(larp.play_log(), started));
    let mut last_poll = Instant::now();
    // a game alive without its window for a while: one quiet report (never killed here)
    let mut win = crate::crash::WindowWatch::new();
    let mut last_win = Instant::now();
    // the game showed a window at least once (asked every loop until it did: a close on opening
    // is told apart from a game that ran)
    let mut presented = false;
    let mut window_check = |pid: Option<u32>| {
        let Some(pid) = pid else { return };
        if !presented && crate::crash::has_window(pid) {
            presented = true;
        }
        if last_win.elapsed() < Duration::from_secs(5) {
            return;
        }
        last_win = Instant::now();
        if win.poll(crate::crash::has_window(pid), Instant::now(), crate::crash::HEADLESS_AFTER) && sys::pid_alive(pid) {
            if let Some(b) = crate::crash::after_run(&larp, started, None, true) {
                let _ = app.emit("game-crash", b.clone());
                crate::report::spawn_on_crash(app.clone(), larp.clone(), b);
            }
        }
    };
    let code = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break status.code();
        }
        window_check(st.pid);
        if st.pid.is_none() {
            // the game is the shell's child, or a few levels down when the package's series-*.cmd starts it
            let procs = sys::processes();
            let mut ours = vec![shell];
            for _ in 0..3 {
                let more: Vec<u32> = procs.iter().filter(|p| ours.contains(&p.parent) && !ours.contains(&p.pid)).map(|p| p.pid).collect();
                ours.extend(more);
            }
            if let Some(p) = procs.into_iter().find(|p| p.pid != shell && ours.contains(&p.parent) && p.exe.eq_ignore_ascii_case(larp::GAME_EXE)) {
                st.pid = Some(p.pid);
                set(&app, Some(st.clone()));
            }
        }
        if let Some(t) = tail.as_mut() {
            if last_poll.elapsed() >= Duration::from_secs(2) {
                last_poll = Instant::now();
                for s in t.poll() {
                    let _ = app.emit("perf-sample", s);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    // The script waits for the game; if it went first, wait for the game too.
    if let Some(pid) = st.pid {
        while sys::pid_alive(pid) {
            window_check(Some(pid));
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    let ended = Utc::now();
    // The shell is gone and no larp.exe of ours was ever seen (nor one running now): the start
    // failed. Give the reader threads a moment for the last lines, then say why.
    let error = if st.pid.is_none() && sys::pids_of(larp::GAME_EXE).is_empty() {
        std::thread::sleep(Duration::from_millis(300));
        let got: Vec<String> = lines.lock().map(|q| q.iter().cloned().collect()).unwrap_or_default();
        let msg = start_failure(code, &got);
        for line in msg.lines() {
            let _ = app.emit("kit-output", GuardLine { action: "play", line: line.to_string() });
        }
        Some(msg)
    } else {
        None
    };
    // larp.exe ran but closed within seconds without a window: "closed on opening", with the likely
    // reason (the folder's problem now, the crash record's known cause, play.log's last error)
    let ran = (Utc::now() - started).to_std().unwrap_or_default();
    let early = if error.is_none() && is_early_exit(st.pid.is_some(), presented, ran) {
        let secs = ran.as_secs();
        let check = crate::onboard::status(Some(&larp)).saved_check;
        let problem = check.as_ref().and_then(|c| c.problem.clone());
        let missing = check.as_ref().and_then(|c| c.missing.clone());
        let (detail, hint) = crate::crash::early_reason(&larp, started);
        let hint = hint.map(str::to_string);
        let message = early_message(secs, problem.as_deref(), missing.as_deref(), hint.as_deref(), detail.as_deref());
        let _ = app.emit("kit-output", GuardLine { action: "play", line: message.clone() });
        Some(EarlyExit { secs, problem, missing, hint, detail, message })
    } else {
        None
    };
    // the real time played: from opening the game to the game closing (the session's "Tempo jogado")
    let played_s = (ended - started).to_std().ok().map(|d| d.as_secs_f64());
    let session_id = sessions::save_run(&sessions::root(), &larp, started, st.mode.and_then(|m| m.label()), Some(&build), played_s).unwrap_or(None);
    set(&app, None);
    // what LARP left when the run ended badly (crashes.log, exit code): a report, a quiet card on Inicio
    let crash = if error.is_none() { crate::crash::after_run(&larp, started, code, false) } else { None };
    let _ = app.emit("game-exit", GameExit { code, session_id, error, early });
    if let Some(b) = crash {
        let _ = app.emit("game-crash", b.clone());
        // the report goes to the team on its own (on by default, About turns it off)
        crate::report::spawn_on_crash(app.clone(), larp.clone(), b);
    }
    // back to the front when out of sight: minimized (by hand or by "Minimizar ao jogar") or in the tray
    crate::tray::on_game_exit(&app);
    // the saves backup Jogar left for later (too big or slow before the start)
    if let Some(line) = crate::saves::after_exit(&larp) {
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
}

/// Reads only the bytes added to play.log since the last poll; starts over
/// when the file is rewritten (shorter than what was read).
pub struct Tail {
    path: PathBuf,
    since: DateTime<Utc>,
    offset: u64,
    partial: Vec<u8>,
    parser: LogParser,
    emitted: usize,
    ready: usize,
}

impl Tail {
    pub fn new(path: PathBuf, since: DateTime<Utc>) -> Self {
        Tail { path, since, offset: 0, partial: Vec::new(), parser: LogParser::new(*Local::now().offset()), emitted: 0, ready: 0 }
    }

    fn reset(&mut self) {
        self.offset = 0;
        self.partial.clear();
        self.parser = LogParser::new(*Local::now().offset());
        self.emitted = 0;
        self.ready = 0;
    }

    /// New world samples of this run. A sample is handed out one poll after it
    /// appears, so the lines written right after it (memory, Reflex) are in.
    pub fn poll(&mut self) -> Vec<Sample> {
        let Ok(meta) = std::fs::metadata(&self.path) else { return Vec::new() };
        // The previous run's log until the game rewrites it.
        if meta.modified().map(|m| DateTime::<Utc>::from(m) < self.since - chrono::Duration::seconds(2)).unwrap_or(true) {
            return Vec::new();
        }
        let len = meta.len();
        if len < self.offset {
            self.reset();
        }
        if len > self.offset {
            if let Ok(mut f) = std::fs::File::open(&self.path) {
                if f.seek(SeekFrom::Start(self.offset)).is_ok() {
                    let mut buf = Vec::new();
                    if let Ok(n) = (&mut f).take(len - self.offset).read_to_end(&mut buf) {
                        self.offset += n as u64;
                        self.partial.extend_from_slice(&buf);
                    }
                }
            }
            if let Some(cut) = self.partial.iter().rposition(|&b| b == b'\n') {
                let whole: Vec<u8> = self.partial.drain(..=cut).collect();
                self.parser.feed_text(&String::from_utf8_lossy(&whole));
            }
        }
        let all = self.parser.world_samples_since(self.since - chrono::Duration::seconds(10));
        let hand = self.ready.min(all.len());
        let out = if hand > self.emitted { all[self.emitted..hand].to_vec() } else { Vec::new() };
        self.emitted = self.emitted.max(hand);
        self.ready = all.len();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn own_command_line_runs_are_not_the_game() {
        assert!(game_pids(vec![10, 20], &[10, 20]).is_empty(), "only our nv-profile runs: not in game");
        assert_eq!(game_pids(vec![10, 30], &[10]), vec![30], "a real larp.exe beside ours still counts");
        assert_eq!(game_pids(vec![30], &[]), vec![30]);
    }

    #[test]
    fn an_own_run_leaves_the_list_when_done() {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "exit", "0"]);
        let mut own = spawn_own(&mut c).expect("cmd runs");
        let pid = own.child.id();
        assert!(OWN_CLI.lock().unwrap().contains(&pid), "counted as ours while it runs");
        assert!(own.child.wait().unwrap().success());
        drop(own);
        assert!(!OWN_CLI.lock().unwrap().contains(&pid), "the pid is gone once the run ended");
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "echo", "ok"]);
        let o = output_own(&mut c, Duration::from_secs(30)).expect("cmd runs");
        assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("ok"));
    }

    #[test]
    fn a_hung_own_run_is_stopped_after_its_limit_and_leaves_the_list() {
        // ping waits ~10 s; the limit is 1 s
        let mut c = std::process::Command::new("ping");
        c.args(["-n", "11", "127.0.0.1"]);
        let t = Instant::now();
        let r = output_own(&mut c, Duration::from_secs(1));
        assert_eq!(r.err().map(|e| e.kind()), Some(std::io::ErrorKind::TimedOut));
        assert!(t.elapsed() < Duration::from_secs(8), "stopped near the limit: {:?}", t.elapsed());
    }

    #[test]
    fn an_own_pid_counts_as_ours_only_while_its_guard_lives() {
        let pid = u32::MAX - 7;
        let g = own_pid(pid);
        assert!(OWN_CLI.lock().unwrap().contains(&pid));
        drop(g);
        assert!(!OWN_CLI.lock().unwrap().contains(&pid));
    }

    #[test]
    fn second_start_refused_while_first_is_starting() {
        let a = Starting::take().expect("first start");
        assert!(Starting::take().is_none(), "double Play refused");
        drop(a);
        let b = Starting::take().expect("free again after the first one finished");
        drop(b);
    }

    #[test]
    fn early_exit_only_without_a_window_and_soon() {
        let s = Duration::from_secs;
        assert!(is_early_exit(true, false, s(5)));
        assert!(!is_early_exit(true, true, s(5)), "it showed its window: it ran");
        assert!(!is_early_exit(true, false, s(25)), "too long to be a close on opening");
        assert!(!is_early_exit(false, false, s(5)), "larp.exe never seen: start_failure says it");
        let m = early_message(3, Some("exe_unreadable"), None, Some("pagefile"), Some("x"));
        assert!(m.starts_with("O jogo fechou ao abrir (3 s") && m.contains("consegue abrir"), "{m}");
        assert!(early_message(3, None, None, Some("pagefile"), None).contains("paginação"));
        assert!(early_message(3, None, None, None, Some("panicked at boom")).contains("panicked at boom"));
        assert!(early_message(3, None, None, None, None).contains("Sobre"));
        assert!(!m.contains('\u{2014}'));
        assert_eq!(crate::crash::last_error_line("ok\n[x] Error: d3d fail\nbye\n").as_deref(), Some("[x] Error: d3d fail"));
        assert_eq!(crate::crash::last_error_line("tudo certo\n"), None);
    }

    #[test]
    fn failed_start_explained_in_portuguese() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let m = start_failure(Some(1), &l(&["no game-dir.txt: run configure.cmd first", "At C:\\L\\bin\\launch.ps1:15 char:5"]));
        assert!(m.starts_with("O jogo não abriu: a pasta do jogo não está configurada"), "{m}");
        assert!(m.contains("Detalhe: no game-dir.txt"));
        let m = start_failure(Some(1), &l(&["no game at D:\\Jogos: run configure.cmd again"]));
        assert!(m.contains("não tem o jogo"), "{m}");
        let m = start_failure(Some(1), &l(&["File C:\\L\\bin\\launch.ps1 cannot be loaded because running scripts is disabled on this system. about_Execution_Policies"]));
        assert!(m.contains("politica de execucao"), "{m}");
        assert_eq!(start_failure(Some(3), &[]), "O jogo não abriu: o script de início terminou com erro (código 3).");
        assert!(start_failure(Some(0), &[]).contains("sem abrir o jogo"));
        // only the last 6 lines go into the detail
        let many: Vec<String> = (0..20).map(|i| format!("linha {i}")).collect();
        let m = start_failure(Some(1), &many);
        assert!(m.contains("linha 19") && m.contains("linha 14") && !m.contains("linha 13"));
    }

    #[test]
    fn script_lines_kept_and_capped() {
        let q: Lines = Default::default();
        let text: String = (0..60).map(|i| format!("l{i}\r\n\r\n")).collect();
        keep_lines(std::io::Cursor::new(text.into_bytes()), q.clone());
        let t0 = Instant::now();
        while q.lock().unwrap().back().map(String::as_str) != Some("l59") && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = q.lock().unwrap();
        assert_eq!(got.len(), 40);
        assert_eq!(got.front().map(String::as_str), Some("l20"));
    }

    #[test]
    fn tail_reads_new_bytes_and_survives_rewrite() {
        let dir = std::env::temp_dir().join(format!("shieldsix-tail-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("play.log");
        let fixture = include_str!("../tests/fixtures/a3-1-filtered.log");
        // Stamps in the fixture are from 2026-12-09; the run "started" before them.
        let since = crate::perf::line_time("2026-12-09T09:00:00.000000Z").unwrap();
        std::fs::write(&path, "").unwrap();
        let mut t = Tail::new(path.clone(), since);
        let bytes = fixture.as_bytes();
        let mut got = Vec::new();
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        for chunk in bytes.chunks(7000) {
            f.write_all(chunk).unwrap();
            f.flush().unwrap();
            got.extend(t.poll());
        }
        got.extend(t.poll());
        got.extend(t.poll());
        assert_eq!(got.len(), 130);
        assert_eq!(got, crate::perf::analyze(fixture, *Local::now().offset(), None).samples);
        // Rewritten shorter: starts over, no duplicates of the old run.
        drop(f);
        std::fs::write(&path, &bytes[..20000]).unwrap();
        let mut again = t.poll();
        again.extend(t.poll());
        assert!(again.len() < 130);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
