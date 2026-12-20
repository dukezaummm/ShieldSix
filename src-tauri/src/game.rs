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
    } else if let (Some("outside_program"), Some(d)) = (hint, detail) {
        format!("o erro aconteceu dentro de {d}, um programa de fora, não no ShieldSix. Feche esse programa (ou tire esse arquivo da pasta mods) e abra de novo.")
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
    let status = status.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "o jogo demorou demais e foi interrompido"))?;
    Ok(std::process::Output { status, stdout, stderr })
}

/// The larp.exe processes that are not one of the launcher's own command-line runs.
fn game_pids(all: Vec<u32>, own: &[u32]) -> Vec<u32> {
    all.into_iter().filter(|p| !own.contains(p)).collect()
}

/// Running: ours, the shaders' preparation ([`prepare_shaders`], the game started only to make
/// them), or a shield.exe (larp.exe of an older install) started some other way (not a command-line run of the launcher).
pub fn running() -> bool {
    if current().running || preparing() {
        return true;
    }
    let own = OWN_CLI.lock().unwrap_or_else(|p| p.into_inner());
    !game_pids(sys::game_pids(), &own).is_empty()
}

/// What the screens show as "in game": [`running`], except while the automatic preparation runs
/// in the background (Jogar stays there, and it stops that preparation). The guards keep [`running`].
pub fn running_for_screen() -> bool {
    if crate::autoprep::background() {
        return current().running;
    }
    running()
}

/// `no_mods`: "Abrir uma vez sem mods" (crash card), a normal start with LARP_NO_MODS=1 for this run only.
/// `bench`: "Teste de desempenho", a normal start with LARP_BENCH=1 for this run only (bench.rs).
pub fn play(app: &AppHandle, larp: &Larp, mode: PlayMode, live: bool, minimize: bool, no_mods: bool, bench: bool) -> Result<(), String> {
    // the game first: the automatic preparation in the background stops (it starts again later)
    if crate::autoprep::background() && !crate::autoprep::yield_to_game() {
        return Err(PREPARING_REFUSAL.into());
    }
    if preparing() {
        return Err(PREPARING_REFUSAL.into());
    }
    let _starting = match Starting::take() {
        Some(s) => s,
        // the background preparation took the start in between the checks: the game still comes first
        None if crate::autoprep::background() => {
            if !crate::autoprep::yield_to_game() {
                return Err(PREPARING_REFUSAL.into());
            }
            Starting::take().ok_or("O jogo ja esta abrindo.")?
        }
        None => return Err("O jogo ja esta abrindo.".into()),
    };
    if preparing() {
        return Err(PREPARING_REFUSAL.into());
    }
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
    // OptiScaler active on an AMD or Intel card: its card disguise left on auto turned off (Dxgi=false),
    // so the game and the build's card rules see the real card. NVIDIA (or an NVIDIA card in the PC too,
    // a laptop the game may run on), an unknown card, no OptiScaler or the disguise set on by the
    // player: nothing written.
    let hw = crate::sys::hardware();
    let other_card = matches!(hw.gpu_vendor, "amd" | "intel") && !hw.has_nvidia;
    if let Some(line) = crate::optiscaler::no_spoof(larp, !other_card) {
        crate::kit::invalidate_status();
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
    // The NVIDIA profile checked before the start (read in the background at the launcher's start,
    // never here: the start does not wait): a line when the driver heap is under this card's
    // recommendation, never a reason not to start.
    if let Some(line) = crate::pcsetup::heap_before_play(larp, false) {
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
    // Saves backed up (at most 2 s, else after the game closes) and the memory advice: lines in
    // the log, never a reason not to start.
    for line in crate::saves::before_play(larp).into_iter().chain(crate::memcheck::on_play()) {
        let _ = app.emit("kit-output", GuardLine { action: "play", line });
    }
    // Once per PC, before the engine reads them: an old stream number in options.ini or in the F10
    // menu's file goes back to the default on a card that needs no limit (options.rs
    // migrate_stream_budget). One plain line when it does, never a reason not to start.
    {
        let _w = crate::prefs::write_lock();
        let ctx = crate::options::Ctx::real(larp.clone());
        if let Some(note) = crate::options::migrate_stream_budget(&ctx, hw.vram_mb.unwrap_or(0), hw.gpu_vendor, hw.gpu_integrated) {
            let _ = app.emit("kit-output", GuardLine { action: "play", line: format!("Memória de streaming: {}", note.pt) });
        }
        // the same, once per PC, for old start choices that cap the engine below its own (options.rs
        // migrate_old_choices): memory rows of older bases, the older DLSS model
        if let Some(note) = crate::options::migrate_old_choices(&ctx) {
            crate::kit::invalidate_status();
            let _ = app.emit("kit-output", GuardLine { action: "play", line: format!("Opções de abertura: {}", note.pt) });
        }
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
    let ctx = crate::options::Ctx::real(larp.clone());
    let bench = bench && mode == PlayMode::Normal;
    let args = if bench {
        let a = crate::options::launch_args_bench(&ctx, crate::kit::chosen_series_x(larp))?;
        let _ = app.emit("kit-output", GuardLine { action: "play", line: format!("Teste de desempenho: aperte {} no começo e no fim de cada trecho.", crate::bench::KEY) });
        a
    } else if no_mods && mode == PlayMode::Normal {
        let a = crate::options::launch_args_no_mods(&ctx, crate::kit::chosen_series_x(larp))?;
        let _ = app.emit("kit-output", GuardLine { action: "play", line: "Abrindo uma vez sem mods (só nesta abertura).".to_string() });
        a
    } else {
        crate::options::launch_args(&ctx, mode, crate::kit::chosen_series_x(larp))
    };
    let mut child = larp::ps_command(larp, &args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Nao consegui abrir o jogo: {e}"))?;
    // the session's label at the close (only once the game is on its way)
    crate::bench::arm(bench);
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

/// Set while [`prepare_shaders`] has the game open to make its shaders: it counts as the game
/// running ([`running`]), and Jogar says why it waits.
static PREPARING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const PREPARING_REFUSAL: &str = "Os shaders estão sendo preparados: espere terminar para jogar.";

/// BELOW_NORMAL_PRIORITY_CLASS as a CreateProcess flag.
const BELOW_NORMAL_PRIORITY: u32 = 0x0000_4000;

struct Preparing;
impl Preparing {
    fn take() -> Option<Preparing> {
        use std::sync::atomic::Ordering;
        PREPARING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Preparing)
    }
}
impl Drop for Preparing {
    fn drop(&mut self) {
        PREPARING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The shaders' preparation is running.
pub fn preparing() -> bool {
    PREPARING.load(std::sync::atomic::Ordering::SeqCst)
}

/// What a shaders' preparation came to.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ShaderPrep {
    /// "done": the build made the listed pipelines and left by itself; "no_list": no earlier game
    /// listed any yet (nothing started); "unfinished": the game closed some other way (its window
    /// closed by hand, an error, or a build without the preparation run); "cancelled": stopped from
    /// the launcher (the automatic one, by Cancelar or by Jogar).
    pub state: &'static str,
    pub secs: u64,
    /// Pipelines the build made, as its last line says.
    pub made: Option<u64>,
    /// The game's exit code (None: stopped from the launcher, or no code).
    pub code: Option<i32>,
    /// [`Self::code`] as the screen reads it ([`crate::crash::exit_text`]).
    pub code_text: Option<String>,
    /// The build wrote its "preload done" line: the pipelines are made and on disk, even when the
    /// game then closed with an error code (still not "done").
    pub pipelines_done: bool,
}

impl ShaderPrep {
    /// A run that came to no code of its own ("no_list", "cancelled").
    pub fn without_code(state: &'static str, secs: u64) -> Self {
        ShaderPrep { state, secs, made: None, code: None, code_text: None, pipelines_done: false }
    }
}

/// The line the build writes when a preparation run is done and leaves (larp-gpu make.rs `preload_done`).
const PRELOAD_DONE: &str = "preload done, leaving";

/// Whether the run's log says the preparation ended as it should, and how many pipelines it made
/// (`made=N` on that line). An exit code other than 0 is never "done".
pub fn preload_outcome(code: Option<i32>, log: &str) -> (bool, Option<u64>) {
    let (seen, made) = preload_line(log);
    (seen && code == Some(0), made)
}

/// Whether the build's "preload done" line is in the run's log, and its `made=N`.
pub fn preload_line(log: &str) -> (bool, Option<u64>) {
    let Some(line) = log.lines().rev().map(crate::perf::strip_ansi).find(|l| l.contains(PRELOAD_DONE)) else {
        return (false, None);
    };
    let made = line.split_whitespace().find_map(|w| w.strip_prefix("made=")).and_then(|n| n.trim_matches(|c: char| !c.is_ascii_digit()).parse().ok());
    (true, made)
}

/// What a preparation run that ended as it should (exit 0 and the build's last line) tells the player first.
const PREP_READY: &str = "Shaders prontos. Aperte Jogar.";

/// The launcher's last line about a finished preparation run.
pub fn prep_result_text(done: bool, pipelines_done: bool, made: Option<u64>, code: Option<i32>, secs: u64) -> String {
    let code_text = code.map(crate::crash::exit_text);
    match (done, pipelines_done, made, code_text) {
        (true, _, Some(n), _) => format!("{PREP_READY} Preparados em {secs} s ({n} pipelines)."),
        (true, _, None, _) => format!("{PREP_READY} Preparados em {secs} s."),
        (false, true, Some(n), Some(c)) => format!("O jogo fez as {n} pipelines, mas fechou com erro (código {c}). Os shaders já estão prontos."),
        (false, true, None, Some(c)) => format!("O jogo fez as pipelines, mas fechou com erro (código {c}). Os shaders já estão prontos."),
        (false, _, _, Some(c)) => format!("A preparação não terminou: o jogo fechou antes do fim (código {c})."),
        (false, _, _, None) => "A preparação não terminou: o jogo fechou antes do fim.".to_string(),
    }
}

/// The line added to prepare.log with the game's exit code, after the build's own lines.
pub fn exit_code_line(code: Option<i32>) -> String {
    match code {
        Some(c) => format!("[ShieldSix] o jogo fechou com o código {} ({c})", crate::crash::exit_text(c)),
        None => "[ShieldSix] o jogo fechou sem código de saída".to_string(),
    }
}

/// Appends [`exit_code_line`] to logs\prepare.log (written by [`put_play_log_back`]).
fn note_exit_code(logs: &std::path::Path, code: Option<i32>) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs.join(PREPARE_LOG)) {
        let _ = writeln!(f, "\n{}", exit_code_line(code));
    }
}

/// The run's log file names under logs\: the build writes play.log for any start, so the last
/// game's log is set aside first and put back after; the preparation's own goes to prepare.log.
const PLAY_LOG: &str = "play.log";
const PLAY_LOG_KEPT: &str = "play.before-prepare.log";
const PREPARE_LOG: &str = "prepare.log";

/// Sets the last game's play.log aside (renamed) before a preparation run. Whether one was.
pub fn set_play_log_aside(logs: &std::path::Path) -> bool {
    let kept = logs.join(PLAY_LOG_KEPT);
    let _ = std::fs::remove_file(&kept);
    std::fs::rename(logs.join(PLAY_LOG), &kept).is_ok()
}

/// After a preparation run: its play.log becomes prepare.log, and the last game's goes back.
/// The text of the run's log ("" when there is none).
pub fn put_play_log_back(logs: &std::path::Path, kept: bool) -> String {
    let play = logs.join(PLAY_LOG);
    let text = std::fs::read(&play).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let prepare = logs.join(PREPARE_LOG);
    let _ = std::fs::remove_file(&prepare);
    let _ = std::fs::rename(&play, &prepare);
    if kept {
        let _ = std::fs::rename(logs.join(PLAY_LOG_KEPT), &play);
    }
    text
}

/// Whether earlier games left a list of pipelines for a preparation run to make
/// (`<cache>\pipelines\created-pipelines.bin`, larp-gpu pipeline/created.rs).
pub fn has_pipeline_list(cache: &std::path::Path) -> bool {
    std::fs::metadata(cache.join("pipelines").join("created-pipelines.bin")).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// Ferramentas' "Preparar shaders": the game started as Jogar starts it, with the build's preparation
/// switch ([`crate::options::prepare_args`]): its loading screen makes every pipeline earlier games
/// listed, writes them to the cache and the game leaves by itself, so the next start is not held
/// compiling them. Waits for it to close (minutes, at most as long as the start's own hold). `say`
/// gets the lines for the launcher's log. Err: why it did not start.
pub fn prepare_shaders(larp: &Larp, say: &dyn Fn(String)) -> Result<ShaderPrep, String> {
    prepare_shaders_with(larp, say, PrepRun::default())
}

/// How a preparation runs: Ferramentas' (default: as it always ran) or the automatic one after an
/// update ([`crate::autoprep`]): below normal priority and stopped from outside.
#[derive(Default)]
pub struct PrepRun<'a> {
    /// The game's processes below normal priority (the PC's other work goes first).
    pub low_priority: bool,
    /// Set from outside to stop the run: the game is closed, the state is "cancelled".
    pub cancel: Option<&'a std::sync::atomic::AtomicBool>,
    /// Gets the pipelines the build queued, once its log says it (once).
    pub queued: Option<&'a dyn Fn(u64)>,
}

/// The line of the log that tells how many pipelines the run queued (larp-gpu make.rs:
/// "those of the title's creations in earlier runs are queued listed=N queued=N").
pub fn queued_from_log(log: &str) -> Option<u64> {
    log.lines().filter(|l| l.contains("pipelines:") && l.contains(" are queued")).find_map(|l| {
        crate::perf::strip_ansi(l).split_whitespace().find_map(|w| w.strip_prefix("queued=")).and_then(|n| n.trim_matches(|c: char| !c.is_ascii_digit()).parse().ok())
    })
}

/// The head of a log file, at most `max` bytes ("" when there is none).
fn read_head(path: &std::path::Path, max: u64) -> String {
    let mut s = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(max).read_to_end(&mut s);
    }
    String::from_utf8_lossy(&s).into_owned()
}

/// [`prepare_shaders`] with the run's own way ([`PrepRun`]).
pub fn prepare_shaders_with(larp: &Larp, say: &dyn Fn(String), run: PrepRun) -> Result<ShaderPrep, String> {
    if preparing() {
        return Err("Os shaders já estão sendo preparados.".into());
    }
    let Some(starting) = Starting::take() else {
        return Err("O jogo está abrindo: espere ele fechar para preparar os shaders.".into());
    };
    if running() {
        return Err("Feche o jogo antes de preparar os shaders.".into());
    }
    if crate::kit::rebuilding() || crate::vault::restoring() || crate::dist::syncing() || crate::dist::cache_busy() || crate::saves::restoring() || crate::saves_import::importing() {
        return Err("Outra tarefa do launcher está rodando: espere terminar para preparar os shaders.".into());
    }
    crate::onboard::ready_to_play(larp)?;
    if !has_pipeline_list(&crate::tools::cache_to_clear(&larp.root)) {
        return Ok(ShaderPrep::without_code("no_list", 0));
    }
    let ctx = crate::options::Ctx::real(larp.clone());
    let Some(args) = crate::options::prepare_args(&ctx, crate::kit::chosen_series_x(larp)) else {
        return Err("Esta ferramenta precisa dos arquivos do kit: instale-os na tela Kit.".into());
    };
    // the kit's lock until the game counts as running, as Jogar takes it (a background vault sync does not stop it)
    let held = match crate::kit::hold() {
        Some(h) => Some(h),
        None if crate::vault::busy() && !crate::vault::restoring() => None,
        None => return Err("Uma ação do kit está rodando: espere terminar para preparar os shaders.".into()),
    };
    let _preparing = Preparing::take().ok_or_else(|| "Os shaders já estão sendo preparados.".to_string())?;
    // as on Jogar: the kit's OptiScaler (bin\dxgi.dll) loads in any profile, so outside its own it
    // goes first (by hash only), or the preparation run would start with it loaded
    if crate::optiscaler::guard(larp, crate::kit::recorded_profile(larp).as_deref()).into_iter().inspect(|l| say(l.clone())).count() > 0 {
        crate::kit::invalidate_status();
    }
    let logs = larp.logs();
    let _ = std::fs::create_dir_all(&logs);
    let kept = set_play_log_aside(&logs);
    let began = Instant::now();
    let mut cmd = larp::ps_command(larp, &args);
    if run.low_priority {
        // the script and what it starts (larp.exe inherits a below normal class) after the PC's other work
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(larp::CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY);
    }
    let mut child = match cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            put_play_log_back(&logs, kept);
            return Err(format!("Não consegui abrir o jogo: {e}"));
        }
    };
    // counted as running from here on (PREPARING): the kit's lock and the start's guard can go
    drop(held);
    drop(starting);
    say("Preparando os shaders: a janela do jogo abre e fecha sozinha no fim.".to_string());
    let lines: Lines = Default::default();
    if let Some(o) = child.stdout.take() {
        keep_lines(o, lines.clone());
    }
    if let Some(e) = child.stderr.take() {
        keep_lines(e, lines.clone());
    }
    let shell = child.id();
    // the run's processes as seen (larp.exe and what the script started), lowered once each
    let mut tree: Vec<u32> = Vec::new();
    let mut queued_told = run.queued.is_none();
    let mut last_look: Option<Instant> = None;
    let mut cancelled = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) => {}
            Err(_) => break child.wait().ok().and_then(|s| s.code()),
        }
        if run.cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst)) {
            crate::kit::kill_tree(&mut child);
            let _ = child.wait();
            cancelled = true;
            break None;
        }
        if last_look.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
            last_look = Some(Instant::now());
            if run.low_priority || run.cancel.is_some() {
                for p in sys::descendants(shell, &sys::processes()) {
                    if !tree.contains(&p.pid) && (!run.low_priority || sys::set_below_normal(p.pid)) {
                        tree.push(p.pid);
                    }
                }
            }
            if !queued_told {
                if let (Some(f), Some(n)) = (run.queued, queued_from_log(&read_head(&logs.join(PLAY_LOG), 8 << 20))) {
                    f(n);
                    queued_told = true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if cancelled {
        // the files of the run are let go before the logs move (at most 5 s)
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end && tree.iter().any(|&p| sys::pid_alive(p)) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let secs = began.elapsed().as_secs();
    let log = put_play_log_back(&logs, kept);
    note_exit_code(&logs, code);
    if cancelled {
        say("Preparação dos shaders interrompida: ela recomeça mais tarde.".to_string());
        return Ok(ShaderPrep::without_code("cancelled", secs));
    }
    let (done, made) = preload_outcome(code, &log);
    let pipelines_done = preload_line(&log).0;
    if !done {
        let tail: Vec<String> = lines.lock().map(|q| q.iter().rev().take(6).rev().cloned().collect()).unwrap_or_default();
        for l in tail {
            say(l);
        }
    }
    let state = if done { "done" } else { "unfinished" };
    say(prep_result_text(done, pipelines_done, made, code, secs));
    Ok(ShaderPrep { state, secs, made, code, code_text: code.map(crate::crash::exit_text), pipelines_done })
}

#[allow(clippy::too_many_arguments)]
fn watch(app: AppHandle, larp: Larp, mut child: std::process::Child, mut st: GameState, started: DateTime<Utc>, live: bool, build: crate::build_id::BuildIdentity, lines: Lines) {
    let shell = child.id();
    let mut tail = live.then(|| Tail::new(larp.play_log(), started));
    let mut last_poll = Instant::now();
    // the session's mark: still there at the launcher's next start = this game was never seen to
    // close (crash.rs, "a ultima sessao nao terminou bem"); its time is the last moment seen open
    crate::crash::mark_running(started, &larp.root);
    let mut last_mark = Instant::now();
    let mut keep_mark = move || {
        if last_mark.elapsed() >= Duration::from_secs(60) {
            last_mark = Instant::now();
            crate::crash::touch_mark();
        }
    };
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
            if let Some(p) = procs.into_iter().find(|p| p.pid != shell && ours.contains(&p.parent) && larp::is_game_exe(&p.exe)) {
                st.pid = Some(p.pid);
                set(&app, Some(st.clone()));
                // "Prioridade do jogo acima do normal" (About, off by default): once, as soon as it is seen
                if crate::prefs::load().game_priority {
                    let line = if sys::set_above_normal(p.pid) { "Prioridade do jogo: acima do normal." } else { "Prioridade do jogo: o Windows não deixou mudar (segue normal)." };
                    let _ = app.emit("kit-output", GuardLine { action: "play", line: line.to_string() });
                }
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
        keep_mark();
        std::thread::sleep(Duration::from_millis(500));
    };
    // The script waits for the game; if it went first, wait for the game too.
    if let Some(pid) = st.pid {
        while sys::pid_alive(pid) {
            window_check(Some(pid));
            keep_mark();
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    let ended = Utc::now();
    crate::crash::clear_mark();
    // The shell is gone and no game process of ours was ever seen (nor one running now): the start
    // failed. Give the reader threads a moment for the last lines, then say why.
    let error = if st.pid.is_none() && sys::game_pids().is_empty() {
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
    let label = if crate::bench::take() { Some(crate::bench::LABEL) } else { st.mode.and_then(|m| m.label()) };
    let session_id = sessions::save_run(&sessions::root(), &larp, started, label, Some(&build), played_s).unwrap_or(None);
    // Ajuste automático: reads this game and the ones before it (one step at most, for the next start).
    // Before the game counts as closed: until the decision is written, Jogar, Desfazer and the switch
    // still see the game open and wait, so the files and the record never cross another write.
    let tuned = if session_id.is_some() && error.is_none() {
        crate::autotune::after_session(&crate::options::Ctx::real(larp.clone()), &sessions::root())
    } else {
        None
    };
    set(&app, None);
    if let Some(e) = tuned {
        let _ = app.emit("autotune-changed", e);
    }
    // "Testar um ajuste": a waiting test takes this game as its B (abtest.rs)
    if let Some(id) = session_id.as_deref() {
        let _ = crate::abtest::after_session(&crate::abtest::plan_path(), &sessions::root(), id);
    }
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
    // the NVIDIA driver's shader cache: the files this game wrote recorded as its own, and those
    // past this PC's cap set aside (drivercache.rs), game closed
    let a = app.clone();
    std::thread::spawn(move || {
        for line in crate::drivercache::tidy_after_game(started).lines() {
            let _ = a.emit("kit-output", GuardLine { action: "play", line });
        }
    });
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
    fn the_queued_count_comes_from_the_builds_queue_line() {
        let log = "\u{1b}[32m INFO\u{1b}[0m larp_gpu::pipeline::make: pipelines: graphics pipeline residency keep_graphics_pipelines=false\n\u{1b}[32m INFO\u{1b}[0m larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued listed=83556 queued=83556 quad_mask_variants=438 ms=1180\n";
        assert_eq!(queued_from_log(log), Some(83556));
        assert_eq!(queued_from_log("pipelines: every queued one is made made=3"), None);
        assert_eq!(queued_from_log(""), None);
    }

    #[test]
    fn preparation_is_done_only_with_the_builds_last_line_and_exit_0() {
        let log = "\u{1b}[32m INFO\u{1b}[0m larp_gpu::pipeline::make: pipelines: every queued one is made\n\u{1b}[32m INFO\u{1b}[0m larp_gpu::pipeline::make: pipelines: preload done, leaving made=74632 blobs_not_written=0\nexit 0";
        assert_eq!(preload_outcome(Some(0), log), (true, Some(74632)));
        // the window closed by hand, or a build that never had the switch: no such line
        assert_eq!(preload_outcome(Some(0), "INFO pipelines: every queued one is made\nexit 0"), (false, None));
        // the line but an error code: not done
        assert!(!preload_outcome(Some(1), "pipelines: preload done, leaving made=3").0);
        assert!(!preload_outcome(None, "").0);
        // a line without the count still counts
        assert_eq!(preload_outcome(Some(0), "pipelines: preload done, leaving"), (true, None));
    }

    #[test]
    fn a_run_that_made_the_pipelines_but_closed_with_an_error_says_so_and_is_not_done() {
        let log = "INFO pipelines: preload done, leaving made=74632 blobs_not_written=0";
        let code = Some(0xC000_0005_u32 as i32);
        assert_eq!(preload_outcome(code, log), (false, Some(74632)), "still not done");
        assert_eq!(preload_line(log), (true, Some(74632)));
        assert_eq!(
            prep_result_text(false, true, Some(74632), code, 40),
            "O jogo fez as 74632 pipelines, mas fechou com erro (código 0xc0000005). Os shaders já estão prontos."
        );
        // no "preload done" line: the old message, with the code
        assert_eq!(preload_line("INFO pipelines: every queued one is made"), (false, None));
        assert_eq!(prep_result_text(false, false, None, Some(1), 40), "A preparação não terminou: o jogo fechou antes do fim (código 1).");
        assert_eq!(prep_result_text(false, false, None, None, 40), "A preparação não terminou: o jogo fechou antes do fim.");
        assert_eq!(prep_result_text(true, true, Some(3), Some(0), 9), "Shaders prontos. Aperte Jogar. Preparados em 9 s (3 pipelines).");
        assert_eq!(prep_result_text(true, true, None, Some(0), 9), "Shaders prontos. Aperte Jogar. Preparados em 9 s.");
        // the real end of a preparation run: exit 0 and the build's last line
        let (done, made) = preload_outcome(Some(0), "INFO pipelines: preload done, leaving made=74632 blobs_not_written=0");
        assert!(prep_result_text(done, true, made, Some(0), 94).starts_with(PREP_READY));
        // the engine's own failure line is no "preload done"
        assert!(!preload_line("ERROR pipelines: the preload's blobs or lists are not all saved, leaving with an error code=2").0);
    }

    #[test]
    fn the_exit_code_line_reads_as_the_crash_screen_does() {
        assert_eq!(exit_code_line(Some(0)), "[ShieldSix] o jogo fechou com o código 0 (0)");
        assert_eq!(exit_code_line(Some(0xC000_0409_u32 as i32)), "[ShieldSix] o jogo fechou com o código 0xc0000409 (-1073740791)");
        assert_eq!(exit_code_line(None), "[ShieldSix] o jogo fechou sem código de saída");
    }

    #[test]
    fn the_last_games_log_is_set_aside_and_put_back() {
        let logs = std::env::temp_dir().join(format!("shieldsix-prep-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&logs);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("play.log"), "last game").unwrap();
        assert!(set_play_log_aside(&logs));
        assert!(!logs.join("play.log").exists());
        std::fs::write(logs.join("play.log"), "preparation").unwrap();
        assert_eq!(put_play_log_back(&logs, true), "preparation");
        assert_eq!(std::fs::read_to_string(logs.join("play.log")).unwrap(), "last game");
        assert_eq!(std::fs::read_to_string(logs.join("prepare.log")).unwrap(), "preparation");
        assert!(!logs.join("play.before-prepare.log").exists());
        // no earlier game: nothing to put back, the run's log still goes to prepare.log
        std::fs::remove_file(logs.join("play.log")).unwrap();
        assert!(!set_play_log_aside(&logs));
        std::fs::write(logs.join("play.log"), "second").unwrap();
        assert_eq!(put_play_log_back(&logs, false), "second");
        assert!(!logs.join("play.log").exists());
        assert_eq!(std::fs::read_to_string(logs.join("prepare.log")).unwrap(), "second");
        let _ = std::fs::remove_dir_all(&logs);
    }

    #[test]
    fn a_preparation_needs_a_list_left_by_earlier_games() {
        let cache = std::env::temp_dir().join(format!("shieldsix-prep-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        assert!(!has_pipeline_list(&cache));
        std::fs::create_dir_all(cache.join("pipelines")).unwrap();
        std::fs::write(cache.join("pipelines").join("created-pipelines.bin"), b"").unwrap();
        assert!(!has_pipeline_list(&cache), "an empty list is no list");
        std::fs::write(cache.join("pipelines").join("created-pipelines.bin"), b"VICPSOS1").unwrap();
        assert!(has_pipeline_list(&cache));
        let _ = std::fs::remove_dir_all(&cache);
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
        let m = early_message(3, None, None, Some("outside_program"), Some("graphics-hook64.dll"));
        assert!(m.contains("dentro de graphics-hook64.dll, um programa de fora, não no ShieldSix"), "{m}");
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
