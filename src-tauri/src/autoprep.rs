//! Preparar shaders sozinho: after bin\larp.exe changed (an update, a new build), the same
//! preparation as Ferramentas' "Preparar shaders" ([`crate::game::prepare_shaders_with`]) runs in
//! the background, below normal priority, so the first game of the new build is not held making
//! them.
//!
//! The rules:
//! - only when larp.exe's SHA-256 is not the last one prepared, earlier games left a list of
//!   pipelines and the kit is there (the switch needs medir.ps1);
//! - never with the game open, nor while another task of the launcher runs;
//! - the game first: Jogar stops it ([`yield_to_game`]) and it starts again later (the build is
//!   still not prepared); Cancelar stops it too and it waits until the launcher opens again;
//! - a run the build did not finish (its window closed, an error) counts as a try: after
//!   [`MAX_TRIES`] for the same larp.exe it is only offered, never started by itself;
//! - "Preparar automaticamente após atualizar" switches the automatic start off (the offer stays).
//!
//! The first time this sees an installation, its larp.exe counts as prepared (nothing known about
//! it, no start out of the blue). Everything stays on this PC: `preparo-shaders.json` in the
//! launcher's own folder.

use crate::game::{self, PrepRun, ShaderPrep};
use crate::larp::Larp;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FILE: &str = "preparo-shaders.json";
/// Unfinished automatic runs of one larp.exe after which it is only offered.
pub const MAX_TRIES: u32 = 2;
/// How long Jogar waits for the background run to close.
const YIELD_WAIT: Duration = Duration::from_secs(20);

// ------------------------------------------------------------------ the record (on disk)

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Record {
    /// "Preparar automaticamente após atualizar".
    pub enabled: bool,
    /// SHA-256 of the last larp.exe prepared (or seen first).
    pub prepared_sha: Option<String>,
    /// Seconds of the last finished run (the bar's estimate).
    pub last_secs: Option<u64>,
    /// Unfinished automatic runs of `tries_sha`.
    pub tries_sha: Option<String>,
    pub tries: u32,
    /// The game's exit code in the last run (None: stopped, nothing started, or no code).
    #[serde(default)]
    pub last_code: Option<i32>,
}

impl Default for Record {
    fn default() -> Self {
        Record { enabled: true, prepared_sha: None, last_secs: None, tries_sha: None, tries: 0, last_code: None }
    }
}

pub fn path() -> PathBuf {
    crate::prefs::data_dir().join(FILE)
}

pub fn load_from(p: &Path) -> Record {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_to(p: &Path, r: &Record) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?;
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    crate::prefs::write_atomic(p, &bytes)
}

/// The record's lock: the background thread and the screen's calls write it.
static FILE_LOCK: Mutex<()> = Mutex::new(());

fn update(p: &Path, f: impl FnOnce(&mut Record)) -> Record {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = load_from(p);
    let before = r.clone();
    f(&mut r);
    if r != before {
        let _ = save_to(p, &r);
    }
    r
}

// ------------------------------------------------------------------ the rules (pure)

/// The first larp.exe seen counts as prepared. Whether the record changed.
pub fn baseline(r: &mut Record, sha: &str) -> bool {
    if r.prepared_sha.is_none() {
        r.prepared_sha = Some(sha.to_string());
        return true;
    }
    false
}

/// larp.exe is not the one prepared and a run has something to make.
pub fn pending(r: &Record, sha: Option<&str>, has_list: bool, has_kit: bool) -> bool {
    match (sha, r.prepared_sha.as_deref()) {
        (Some(s), Some(p)) => !s.eq_ignore_ascii_case(p) && has_list && has_kit,
        _ => false,
    }
}

/// The automatic start may go (switched on, under [`MAX_TRIES`] unfinished runs of this larp.exe).
pub fn auto_allowed(r: &Record, sha: &str) -> bool {
    r.enabled && !(r.tries_sha.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(sha)) && r.tries >= MAX_TRIES)
}

/// What a run of larp.exe `sha` leaves in the record.
pub fn after_run(r: &mut Record, sha: &str, p: &ShaderPrep, auto: bool) {
    r.last_code = p.code;
    match p.state {
        "done" => {
            r.prepared_sha = Some(sha.to_string());
            r.last_secs = Some(p.secs);
            r.tries_sha = None;
            r.tries = 0;
        }
        // nothing listed yet: the first game makes them anyway
        "no_list" => r.prepared_sha = Some(sha.to_string()),
        "unfinished" if auto => {
            if r.tries_sha.as_deref() == Some(sha) {
                r.tries += 1;
            } else {
                r.tries_sha = Some(sha.to_string());
                r.tries = 1;
            }
        }
        _ => {}
    }
}

/// The bar: share made (0..=95 while it runs) from the last run's time; None without one.
pub fn percent(elapsed_s: u64, expected_s: Option<u64>) -> Option<u8> {
    let e = expected_s.filter(|&e| e > 0)?;
    Some(((elapsed_s.saturating_mul(100) / e).min(95)) as u8)
}

// ------------------------------------------------------------------ the run (this session)

/// The background run's thread is on (from its checks to the logs put back).
static BG: AtomicBool = AtomicBool::new(false);
/// Asked to stop (Cancelar or Jogar).
static CANCEL: AtomicBool = AtomicBool::new(false);
/// The run in progress: when it began, larp.exe's SHA, the pipelines queued.
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// larp.exe the player said "not now" to (Cancelar, Agora não): only offered until the launcher opens again.
static DISMISSED: Mutex<Option<String>> = Mutex::new(None);
/// The last run's outcome, numbered so the screen tells it once.
static LAST: Mutex<Option<LastRun>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(0);

struct Live {
    began: Instant,
    sha: String,
    queued: Option<u64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LastRun {
    pub seq: u64,
    /// "done", "no_list", "unfinished", "cancelled", "paused" (stopped by Jogar), "error".
    pub state: String,
    pub secs: u64,
    pub made: Option<u64>,
    /// Why it did not start ("error").
    pub message: Option<String>,
    /// The game's exit code as the screen reads it ([`crate::crash::exit_text`]).
    pub code_text: Option<String>,
    /// The build wrote its "preload done" line (the shaders are on disk even with an error code).
    pub pipelines_done: bool,
}

/// The background run is on.
pub fn background() -> bool {
    BG.load(Ordering::SeqCst)
}

fn dismissed(sha: &str) -> bool {
    DISMISSED.lock().map(|d| d.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(sha))).unwrap_or(false)
}

fn dismiss_sha(sha: Option<String>) {
    if let (Ok(mut d), Some(s)) = (DISMISSED.lock(), sha) {
        *d = Some(s);
    }
}

/// Another task, the game or its start: nothing starts now.
fn busy_now() -> bool {
    (game::running() && !background())
        || game::starting()
        || crate::kit::rebuilding()
        || crate::vault::restoring()
        || crate::dist::syncing()
        || crate::dist::cache_busy()
        || crate::saves::restoring()
        || crate::saves_import::importing()
        || (crate::kit::busy() && !(crate::vault::busy() && !crate::vault::restoring()))
}

#[derive(Serialize, Clone, Debug)]
pub struct Status {
    /// "Preparar automaticamente após atualizar".
    pub enabled: bool,
    /// The installed larp.exe is not prepared and there is something to make.
    pub pending: bool,
    /// The background run is on.
    pub running: bool,
    /// Ferramentas' own preparation is on.
    pub manual: bool,
    /// The automatic start may count down (switched on, not dismissed, tries left).
    pub auto: bool,
    /// Nothing stops a start now (game closed, no other task).
    pub can_start: bool,
    /// The player said "not now" (Agora não, Cancelar) to this larp.exe: Início hides the card until
    /// the launcher opens again (Ferramentas > Preparar shaders stays).
    pub dismissed: bool,
    pub elapsed_s: Option<u64>,
    pub expected_s: Option<u64>,
    /// 0..=95 while it runs, from the last run's time; None: no estimate yet.
    pub percent: Option<u8>,
    pub queued: Option<u64>,
    pub last: Option<LastRun>,
}

/// The state for Início. Sets the first larp.exe seen as prepared.
pub fn status(larp: &Larp) -> Status {
    let p = path();
    let sha = crate::build_id::exe_sha(larp);
    let rec = match sha.as_deref() {
        Some(s) => update(&p, |r| {
            baseline(r, s);
        }),
        None => load_from(&p),
    };
    let has_list = game::has_pipeline_list(&crate::tools::cache_to_clear(&larp.root));
    let has_kit = larp.medir_ps1().is_file();
    let running = background();
    let live = LIVE.lock().ok().and_then(|l| l.as_ref().map(|l| (l.began.elapsed().as_secs(), l.queued)));
    let pend = pending(&rec, sha.as_deref(), has_list, has_kit);
    let elapsed_s = live.map(|l| l.0);
    Status {
        enabled: rec.enabled,
        pending: pend,
        running,
        manual: game::preparing() && !running,
        auto: pend && sha.as_deref().is_some_and(|s| auto_allowed(&rec, s) && !dismissed(s)),
        can_start: pend && !running && !game::preparing() && !busy_now(),
        dismissed: sha.as_deref().is_some_and(dismissed),
        elapsed_s,
        expected_s: rec.last_secs,
        percent: elapsed_s.and_then(|e| percent(e, rec.last_secs)),
        queued: live.and_then(|l| l.1),
        last: LAST.lock().ok().and_then(|l| l.clone()),
    }
}

fn set_last(state: &str, secs: u64, made: Option<u64>, message: Option<String>) {
    set_last_run(state, secs, made, message, None, false);
}

fn set_last_run(state: &str, secs: u64, made: Option<u64>, message: Option<String>, code_text: Option<String>, pipelines_done: bool) {
    let seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut l) = LAST.lock() {
        *l = Some(LastRun { seq, state: state.to_string(), secs, made, message, code_text, pipelines_done });
    }
}

/// Clears BG when the thread ends, whatever way it ends.
struct BgGuard;
impl Drop for BgGuard {
    fn drop(&mut self) {
        if let Ok(mut l) = LIVE.lock() {
            *l = None;
        }
        BG.store(false, Ordering::SeqCst);
    }
}

/// Starts the background run (on its own thread). `say` gets the lines for the launcher's log.
/// Err: why it does not start now.
pub fn start(larp: Larp, say: impl Fn(String) + Send + 'static) -> Result<(), String> {
    let sha = crate::build_id::exe_sha(&larp).ok_or_else(|| "Não consegui ler o executável do jogo.".to_string())?;
    let rec = load_from(&path());
    let has_list = game::has_pipeline_list(&crate::tools::cache_to_clear(&larp.root));
    if !pending(&rec, Some(&sha), has_list, larp.medir_ps1().is_file()) {
        return Err("Os shaders desta versão já estão preparados.".into());
    }
    if game::preparing() {
        return Err("Os shaders já estão sendo preparados.".into());
    }
    if busy_now() {
        return Err("Feche o jogo e espere as outras tarefas terminarem para preparar os shaders.".into());
    }
    if BG.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("Os shaders já estão sendo preparados.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    YIELDED.store(false, Ordering::SeqCst);
    if let Ok(mut l) = LIVE.lock() {
        *l = Some(Live { began: Instant::now(), sha: sha.clone(), queued: None });
    }
    std::thread::spawn(move || {
        let _bg = BgGuard;
        let queued = |n: u64| {
            if let Ok(mut l) = LIVE.lock() {
                if let Some(l) = l.as_mut() {
                    l.queued = Some(n);
                }
            }
        };
        say("Nova versão do jogo: preparando os shaders em segundo plano, com prioridade baixa.".to_string());
        let r = game::prepare_shaders_with(&larp, &say, PrepRun { low_priority: true, cancel: Some(&CANCEL), queued: Some(&queued) });
        match r {
            Ok(p) => {
                update(&path(), |rec| after_run(rec, &sha, &p, true));
                let state = if p.state == "cancelled" && YIELDED.load(Ordering::SeqCst) { "paused" } else { p.state };
                set_last_run(state, p.secs, p.made, None, p.code_text.clone(), p.pipelines_done);
            }
            // Jogar won the start in between the checks: not an error, it starts again later
            Err(_) if YIELDED.load(Ordering::SeqCst) || game::starting() || game::running() => set_last("paused", 0, None, None),
            Err(e) => {
                say(e.clone());
                set_last("error", 0, None, Some(e));
            }
        }
    });
    Ok(())
}

/// Set when Jogar stopped the run (it starts again later, not dismissed).
static YIELDED: AtomicBool = AtomicBool::new(false);

/// Cancelar: stops the run; this larp.exe is only offered until the launcher opens again.
pub fn cancel() {
    if background() {
        dismiss_sha(LIVE.lock().ok().and_then(|l| l.as_ref().map(|l| l.sha.clone())));
        CANCEL.store(true, Ordering::SeqCst);
    }
}

/// "Agora não" before the start: this larp.exe is only offered until the launcher opens again.
pub fn dismiss(larp: &Larp) {
    dismiss_sha(crate::build_id::exe_sha(larp));
}

/// Jogar: stops the background run and waits for it to close (at most [`YIELD_WAIT`]). Whether it
/// closed. Not dismissed: it starts again later.
pub fn yield_to_game() -> bool {
    if !background() {
        return true;
    }
    YIELDED.store(true, Ordering::SeqCst);
    CANCEL.store(true, Ordering::SeqCst);
    let end = Instant::now() + YIELD_WAIT;
    while background() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    !background()
}

pub fn set_enabled(on: bool) -> Record {
    update(&path(), |r| r.enabled = on)
}

/// Ferramentas' own run: a finished one counts for this larp.exe too.
pub fn after_manual(larp: &Larp, p: &ShaderPrep) {
    if let Some(sha) = crate::build_id::exe_sha(larp) {
        update(&path(), |r| after_run(r, &sha, p, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prep(state: &'static str, secs: u64) -> ShaderPrep {
        ShaderPrep::without_code(state, secs)
    }

    #[test]
    fn the_first_build_seen_counts_as_prepared_and_a_new_one_is_pending() {
        let mut r = Record::default();
        assert!(r.enabled, "on by default");
        assert!(!pending(&r, Some("AA"), true, true), "nothing known yet");
        assert!(baseline(&mut r, "AA"));
        assert!(!baseline(&mut r, "BB"), "only the first one");
        assert!(!pending(&r, Some("aa"), true, true), "same build, any case");
        assert!(pending(&r, Some("BB"), true, true));
        // nothing to make, or no kit to pass the switch: not pending
        assert!(!pending(&r, Some("BB"), false, true));
        assert!(!pending(&r, Some("BB"), true, false));
        assert!(!pending(&r, None, true, true));
    }

    #[test]
    fn the_last_exit_code_is_kept_and_an_error_code_is_never_done() {
        let mut r = Record { prepared_sha: Some("AA".into()), ..Record::default() };
        let failed = ShaderPrep { code: Some(0xC000_0005_u32 as i32), code_text: Some("0xc0000005".into()), pipelines_done: true, made: Some(9), ..prep("unfinished", 30) };
        after_run(&mut r, "BB", &failed, true);
        assert_eq!(r.last_code, Some(0xC000_0005_u32 as i32));
        assert_eq!(r.prepared_sha.as_deref(), Some("AA"), "an error code does not prepare the build");
        assert_eq!(r.tries, 1);
        after_run(&mut r, "BB", &ShaderPrep { code: Some(0), ..prep("done", 30) }, true);
        assert_eq!((r.last_code, r.prepared_sha.as_deref()), (Some(0), Some("BB")));
        // an older record without the field still reads
        let old: Record = serde_json::from_str(r#"{"enabled":true,"prepared_sha":"AA","last_secs":5,"tries_sha":null,"tries":0}"#).unwrap();
        assert_eq!(old.last_code, None);
    }

    #[test]
    fn a_finished_run_prepares_the_build_and_keeps_its_time() {
        let mut r = Record { prepared_sha: Some("AA".into()), tries_sha: Some("BB".into()), tries: 1, ..Record::default() };
        after_run(&mut r, "BB", &prep("done", 94), true);
        assert_eq!((r.prepared_sha.as_deref(), r.last_secs, r.tries), (Some("BB"), Some(94), 0));
        assert!(!pending(&r, Some("BB"), true, true));
        // nothing listed: counts as prepared, the time is not touched
        after_run(&mut r, "CC", &prep("no_list", 0), true);
        assert_eq!((r.prepared_sha.as_deref(), r.last_secs), (Some("CC"), Some(94)));
    }

    #[test]
    fn unfinished_automatic_runs_stop_the_automatic_start_and_cancelled_ones_do_not_count() {
        let mut r = Record { prepared_sha: Some("AA".into()), ..Record::default() };
        assert!(auto_allowed(&r, "BB"));
        after_run(&mut r, "BB", &prep("cancelled", 10), true);
        after_run(&mut r, "BB", &prep("unfinished", 10), false);
        assert_eq!(r.tries, 0, "cancelled and Ferramentas' runs are no tries");
        after_run(&mut r, "BB", &prep("unfinished", 10), true);
        assert!(auto_allowed(&r, "BB"));
        after_run(&mut r, "BB", &prep("unfinished", 10), true);
        assert!(!auto_allowed(&r, "BB"), "{r:?}");
        assert!(pending(&r, Some("BB"), true, true), "still offered");
        // a newer build starts over
        assert!(auto_allowed(&r, "CC"));
        after_run(&mut r, "CC", &prep("unfinished", 10), true);
        assert_eq!((r.tries_sha.as_deref(), r.tries), (Some("CC"), 1));
        // switched off: never by itself
        r.enabled = false;
        assert!(!auto_allowed(&r, "DD"));
    }

    #[test]
    fn the_bar_follows_the_last_runs_time_and_never_says_done_while_it_runs() {
        assert_eq!(percent(30, Some(60)), Some(50));
        assert_eq!(percent(600, Some(60)), Some(95));
        assert_eq!(percent(0, Some(60)), Some(0));
        assert_eq!(percent(30, None), None);
        assert_eq!(percent(30, Some(0)), None);
    }

    #[test]
    fn the_record_round_trips_and_a_broken_file_is_the_default() {
        let d = std::env::temp_dir().join(format!("shieldsix-autoprep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join(FILE);
        assert_eq!(load_from(&p), Record::default());
        let r = Record { enabled: false, prepared_sha: Some("AA".into()), last_secs: Some(5), tries_sha: None, tries: 0, last_code: None };
        save_to(&p, &r).unwrap();
        assert_eq!(load_from(&p), r);
        std::fs::write(&p, b"{ not json").unwrap();
        assert_eq!(load_from(&p), Record::default());
        // an older file without a field keeps the defaults for it
        std::fs::write(&p, br#"{"prepared_sha":"AA"}"#).unwrap();
        assert!(load_from(&p).enabled);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn jogar_with_nothing_running_goes_at_once() {
        assert!(!background());
        assert!(yield_to_game());
    }
}
