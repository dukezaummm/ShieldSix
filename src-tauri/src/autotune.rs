//! Ajuste automático: after each game, reads the kept sessions (summary.json and play.log of
//! %LOCALAPPDATA%\ShieldSix\sessions\<id>) and moves one memory knob one step when two comparable
//! games in a row show the same problem.
//!
//! The rules, all here and pure ([`decide`]), so the tests feed them synthetic sessions:
//! - the player's own choice always wins: a knob the player set (a start variable in the kit's record,
//!   a line in the file that is not ours, a kit choice) is never touched;
//! - evidence from two comparable sessions (same build, same quality settings, both after the last
//!   change) with the same problem: hysteresis, a single bad game moves nothing;
//! - one step of one knob at a time, inside fixed ladders (never below the floors of each ladder);
//! - the next valid game after a change is compared with the two before it: worse, and the step is
//!   undone and that value is never tried again;
//! - a step takes effect on the next start only (start variables at the start, files written with
//!   the game closed);
//! - sessions that do not count: no log or a log with no world, shorter than [`MIN_WORLD_S`], the
//!   first one after the build changed (the shaders are being made), an unknown build, many errors.
//!
//! Everything stays on this PC: the state and the history are `ajuste-automatico.json` in the
//! launcher's own folder. Nothing is sent anywhere.

use crate::options::{self, Ctx, Txt};
use crate::perf::SessionSummary;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The state file, next to the options' history.
const FILE: &str = "ajuste-automatico.json";
/// A game shorter than this in the world is not evidence (3 minutes).
pub const MIN_WORLD_S: f64 = 180.0;
/// So many ERROR lines in play.log: an unstable game, not evidence.
pub const MAX_ERRORS: u32 = 20;
/// The newest kept sessions read after each game.
const READ_LAST: usize = 12;
/// History entries kept.
const KEEP_HISTORY: usize = 60;

/// Video memory short: the card's own use at this share of its budget (or more)...
pub const VRAM_SHORT_PCT: f64 = 0.93;
/// ...or the PC's memory shared with the card grew this much during the game (spill).
pub const SPILL_MB: f64 = 1536.0;
/// The PC's memory short: the system commit at this share of its limit (the commit counts every
/// program of the PC, so the line is high: near it Windows starts refusing memory).
pub const RAM_SHORT_PCT: f64 = 0.92;
/// Stutters a minute at which the game counts as stuttering...
pub const STUTTER_PM: f64 = 3.0;
/// ...or a frame this long together with [`STUTTER_PM_WITH_LONG`] stutters a minute (a single long
/// frame is often a loading screen, not a problem of the game).
pub const LONG_FRAME_MS: f64 = 1000.0;
pub const STUTTER_PM_WITH_LONG: f64 = 1.5;
/// A heap knob grows only with this much of the card free.
pub const HEAP_ROOM_PCT: f64 = 0.80;

// ------------------------------------------------------------------ knobs

/// What each knob is and where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// A start variable, passed at the start only.
    Env(&'static str),
    /// A key of options.ini (`options`) or menu_style.ini (`menu`).
    File(&'static str, &'static str),
}

pub const STREAM: &str = "stream";
pub const RESERVE: &str = "reserve";
pub const ALLOCATOR: &str = "allocator";
pub const HEAP: &str = "heap";
pub const TEXHEAP: &str = "texheap";

pub fn knob_where(knob: &str) -> Option<Where> {
    Some(match knob {
        STREAM => Where::File("options", "stream_budget"),
        RESERVE => Where::File("menu", "card_budget"),
        ALLOCATOR => Where::Env("LARP_ALLOCATOR"),
        HEAP => Where::Env("LARP_HEAP_MB"),
        TEXHEAP => Where::Env("LARP_TEXHEAP_MB"),
        _ => return None,
    })
}

/// The stream budgets of the kit's list below the title's own (kit::STREAM_BUDGETS); 2500 is the
/// floor (2000 or less starves the title's pool).
const STREAM_STEPS: &[u32] = &[5000, 4000, 3000, 2500];
/// menu_style.ini card_budget values of the catalog's list; 6144 is the floor.
const RESERVE_STEPS: &[u32] = &[12288, 10240, 8192, 6144];
/// At least this much of the card left to Windows and the other programs by the first step.
const RESERVE_ROOM_MB: u32 = 700;
/// The engine's line for a small card (cardmem.rs `SHARE_UNDER`): a launch budget under it makes a
/// larger card behave as one of 8 GB (texture heaps of 32 MB, small copies packed, the pool shared).
pub const SMALL_BUDGET_MB: u32 = 10240;
/// The most own memory of a small card for the engine (cardmem.rs `SMALL_CARD_MOST`: 10 GiB + 512 MiB;
/// a 10 GB card says 10,240 MB). A card above it never gets a reserve step under [`SMALL_BUDGET_MB`].
pub const SMALL_CARD_MOST_MB: u32 = 10752;
/// Cards whose own memory is under this get the sized texture heaps by default (cardmem.rs
/// `VRAM_PACK_UNDER`, 13 GiB: a 12 GB card counts, a 16 GB one does not).
pub const VRAM_PACK_UNDER_MB: u32 = 13312;
/// The bigger texture heap (128 MB) only on a card of 12 GB or more (a 12 GB card says about 12,288 MB).
pub const TEXHEAP_MIN_CARD_MB: u32 = 11776;

/// Whether the reserve may go under [`SMALL_BUDGET_MB`]: only on a card the engine already treats as
/// small (own memory up to [`SMALL_CARD_MOST_MB`]; with it unknown, a system budget under the line).
/// On a 12 GB card a card_budget of 8192 would turn on every small-card default of the engine.
fn reserve_may_go_small(card_mb: Option<u32>, budget_mb: Option<u32>) -> bool {
    match card_mb.filter(|&c| c > 0) {
        Some(c) => c <= SMALL_CARD_MOST_MB,
        None => budget_mb.is_some_and(|b| b < SMALL_BUDGET_MB),
    }
}

/// Whether the sessions show a card the engine does not treat as small: its own memory over
/// [`SMALL_CARD_MOST_MB`] or, with it unknown, a system budget at the line or over it. Nothing known
/// (no session told card nor budget): not big, so a reserve of ours is never taken back on no facts.
fn known_big_card(card_mb: Option<u32>, budget_mb: Option<u32>) -> bool {
    match card_mb.filter(|&c| c > 0) {
        Some(c) => c > SMALL_CARD_MOST_MB,
        None => budget_mb.is_some_and(|b| b >= SMALL_BUDGET_MB),
    }
}

/// Whether the engine keeps the textures in sized heaps (LARP_TEXHEAP_SIZED): the player's word when
/// there is one, else on for a card under [`VRAM_PACK_UNDER_MB`] (texheap.rs `sized_for`).
pub fn texheap_sized_on(player: Option<&str>, card_mb: Option<u32>) -> bool {
    match player.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => false,
        Some("1" | "on" | "true" | "yes") => true,
        _ => card_mb.is_some_and(|c| c > 0 && c < VRAM_PACK_UNDER_MB),
    }
}

/// Whether the adjustment may ask for texture heaps of 128 MB: a card of 12 GB or more whose texture
/// heaps are not sized. On a smaller card it would undo the engine's 32 MB heaps; with the sized
/// heaps on, it would fight them. Card unknown: never.
pub fn texheap_step_ok(card_mb: Option<u32>, sized_player: Option<&str>) -> bool {
    card_mb.is_some_and(|c| c >= TEXHEAP_MIN_CARD_MB) && !texheap_sized_on(sized_player, card_mb)
}

/// The stream budget LARP uses with no line: the title's own as the console (3977 Series S, 6236
/// Series X), a third of the card under 10 GiB when that is lower.
pub fn stream_effective(series_s: bool, card_mb: Option<u32>) -> u32 {
    let own = if series_s { 3977 } else { 6236 };
    match card_mb {
        Some(v) if v > 0 && v < 10240 => own.min(v / 3),
        _ => own,
    }
}

/// The values of a knob, in the order the steps take them (at most two steps a knob).
pub fn ladder(knob: &str, k: &Knobs) -> Vec<String> {
    let nums = |v: Vec<u32>| v.into_iter().take(2).map(|n| n.to_string()).collect::<Vec<_>>();
    match knob {
        STREAM => {
            let eff = stream_effective(k.series_s, k.card_mb);
            nums(STREAM_STEPS.iter().copied().filter(|&s| s + 200 < eff).collect())
        }
        RESERVE => match k.budget_mb {
            Some(b) if b > 0 => {
                let small_ok = reserve_may_go_small(k.card_mb, k.budget_mb);
                nums(RESERVE_STEPS.iter().copied().filter(|&s| s + RESERVE_ROOM_MB < b && (small_ok || s >= SMALL_BUDGET_MB)).collect())
            }
            _ => Vec::new(),
        },
        ALLOCATOR => vec!["system".into()],
        HEAP => vec!["192".into(), "256".into()],
        TEXHEAP if texheap_step_ok(k.card_mb, k.texheap_sized.as_deref()) => vec!["128".into()],
        _ => Vec::new(),
    }
}

/// What the rules need to know about this PC and the player's choices, read once per decision.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    pub series_s: bool,
    /// The card's own memory in MB (play.log `gpu` line).
    pub card_mb: Option<u32>,
    /// The system's video memory budget for the game in MB (play.log).
    pub budget_mb: Option<u32>,
    /// The player's LARP_TEXHEAP_SIZED (None: not chosen, the engine decides by the card).
    pub texheap_sized: Option<String>,
    /// Per knob: the player chose it (it is never touched).
    pub player: BTreeMap<String, bool>,
    /// Per knob: the installed build reads it / its file is there.
    pub usable: BTreeMap<String, bool>,
}

impl Knobs {
    fn free(&self, knob: &str) -> bool {
        self.usable.get(knob).copied().unwrap_or(false) && !self.player.get(knob).copied().unwrap_or(false)
    }
}

// ------------------------------------------------------------------ what a session says

/// Why a session does not count.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Skip {
    /// No play.log in the folder.
    Missing,
    /// A log with no world (corrupt, cut, a menu-only run).
    Corrupt,
    /// Shorter than [`MIN_WORLD_S`] in the world.
    Short,
    /// The first game of a build: the shaders are being made.
    FirstOfBuild,
    /// The build of the run was not recorded.
    NoBuild,
    /// Too many errors in play.log.
    Errors,
}

/// The numbers of one valid session.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Obs {
    pub fps_avg: f64,
    pub low1: f64,
    pub low01: f64,
    pub stutters_pm: f64,
    pub longest_ms: f64,
    pub prep_ms: f64,
    /// The card's own use at its peak, share of the budget.
    pub vram_pct: Option<f64>,
    /// Growth of the PC's memory shared with the card, MB.
    pub spill_mb: Option<f64>,
    /// The system commit at its peak, share of the limit.
    pub commit_pct: Option<f64>,
    /// Pages the pager gave up (MB, the last count of the game).
    pub pager_mb: Option<f64>,
    pub errors: u32,
}

/// One kept session as the rules see it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Seen {
    pub id: String,
    /// Local "YYYY-MM-DDTHH:MM:SS".
    pub started_at: String,
    pub build: Option<String>,
    /// The quality settings as they stood (comparable only when equal).
    pub settings: String,
    pub world_s: f64,
    pub card_mb: Option<u32>,
    pub budget_mb: Option<u32>,
    pub obs: Obs,
    pub skip: Option<Skip>,
}

/// What play.log says beyond summary.json: memory counts, errors, the card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogFacts {
    pub card_mb: Option<u32>,
    pub budget_mb: Option<u32>,
    pub vram_peak_mb: Option<u32>,
    pub spill_mb: Option<f64>,
    pub commit_pct: Option<f64>,
    pub pager_mb: Option<f64>,
    pub errors: u32,
}

fn num_after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let at = s.find(key)? + key.len();
    let rest = s[at..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Reads the counts the rules use from a play.log text (ANSI codes stripped).
pub fn log_facts(text: &str) -> LogFacts {
    let mut f = LogFacts::default();
    // the spill is counted from the first sample in the world: loading the title alone grows the
    // shared count by several hundred MB (measured on this PC's logs: about 700 MB before the world)
    let mut in_world = false;
    let mut shared_first: Option<f64> = None;
    let mut shared_max: Option<f64> = None;
    for raw in text.lines() {
        let line = crate::perf::strip_ansi(raw);
        if let Some(i) = line.find(" draws/frame") {
            let draws = line[..i].rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<u32>().ok());
            if draws.is_some_and(|d| d >= crate::perf::WORLD_DRAWS) {
                in_world = true;
            }
        }
        if line.starts_with("gpu ") || line.starts_with("gpu\t") {
            if let Some(i) = line.find(" MB of its own memory") {
                let head = &line[..i];
                let n = head.rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok());
                f.card_mb = f.card_mb.or(n);
            }
            continue;
        }
        if line.contains(" ERROR ") {
            f.errors += 1;
        }
        if line.contains("card memory, the system's count") {
            let own = num_after(&line, "the card's own in use").and_then(|n| n.parse::<u32>().ok());
            let budget = num_after(&line, "of a budget of").and_then(|n| n.parse::<u32>().ok());
            let shared = num_after(&line, "the PC's shared with the card in use").and_then(|n| n.parse::<f64>().ok());
            if let Some(b) = budget.filter(|b| *b > 0) {
                f.budget_mb = Some(b);
            }
            if let Some(o) = own {
                f.vram_peak_mb = Some(f.vram_peak_mb.map_or(o, |m| m.max(o)));
            }
            if let Some(s) = shared.filter(|_| in_world) {
                shared_first.get_or_insert(s);
                shared_max = Some(shared_max.map_or(s, |m: f64| m.max(s)));
            }
        } else if let Some(at) = line.find("system commit ") {
            let rest = &line[at + "system commit ".len()..];
            let used = num_after(rest, "").and_then(|n| n.parse::<f64>().ok());
            let limit = num_after(rest, " of ").and_then(|n| n.parse::<f64>().ok());
            if let (Some(u), Some(l)) = (used, limit.filter(|l| *l > 0.0)) {
                let p = u / l;
                f.commit_pct = Some(f.commit_pct.map_or(p, |m: f64| m.max(p)));
            }
        } else if line.contains("larp_gpu::pager") && line.contains("streamed memory:") {
            if let Some(n) = num_after(&line, "streamed memory:").and_then(|n| n.parse::<f64>().ok()) {
                f.pager_mb = Some(n);
            }
        }
    }
    if let (Some(a), Some(b)) = (shared_first, shared_max) {
        f.spill_mb = Some((b - a).max(0.0));
    }
    f
}

/// One session from its summary and its log's facts (no validity checks of the build order).
pub fn seen_of(id: &str, m: &SessionSummary, facts: &LogFacts) -> Seen {
    let build = m.exe_build.as_ref().and_then(|b| b.sha256.clone()).map(|s| s.to_ascii_uppercase());
    let settings = m.settings_effective.as_ref().or(m.settings.as_ref()).and_then(|s| serde_json::to_string(s).ok()).unwrap_or_default();
    let world_s = m.duration_s;
    let budget = facts.budget_mb;
    let peak = match (facts.vram_peak_mb, m.vram_max_mb) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let vram_pct = match (peak, budget) {
        (Some(p), Some(b)) if b > 0 => Some(p as f64 / b as f64),
        _ => None,
    };
    let obs = Obs {
        fps_avg: m.fps_avg,
        low1: m.low1_fps,
        low01: m.low01_fps,
        stutters_pm: if world_s > 0.0 { m.stutters as f64 / (world_s / 60.0) } else { 0.0 },
        longest_ms: m.longest_ms,
        prep_ms: m.prep_ms_median,
        vram_pct,
        spill_mb: facts.spill_mb,
        commit_pct: facts.commit_pct,
        pager_mb: facts.pager_mb,
        errors: facts.errors,
    };
    let skip = if world_s <= 0.0 || m.fps_avg <= 0.0 {
        Some(Skip::Corrupt)
    } else if build.is_none() {
        Some(Skip::NoBuild)
    } else if world_s < MIN_WORLD_S {
        Some(Skip::Short)
    } else if facts.errors >= MAX_ERRORS {
        Some(Skip::Errors)
    } else {
        None
    };
    Seen { id: id.to_string(), started_at: m.started_at.clone(), build, settings, world_s, card_mb: facts.card_mb, budget_mb: budget, obs, skip }
}

/// Marks the first sessions of each build (in time order) as [`Skip::FirstOfBuild`]: the game made
/// its shaders then. A build stays new until one of its games had [`MIN_WORLD_S`] in the world (a
/// short first game does not finish the shaders, so the next one is still the build's first). The
/// oldest session read has no known predecessor and is left as it is.
pub fn mark_first_of_build(seen: &mut [Seen]) {
    let mut fresh = false;
    // the last known build before this session (a session without one says nothing)
    let mut last = seen.first().and_then(|s| s.build.clone());
    for i in 1..seen.len() {
        let cur = seen[i].build.clone();
        if cur.is_none() {
            continue;
        }
        if last.is_some() && last != cur {
            fresh = true;
        }
        last = cur;
        if !fresh {
            continue;
        }
        match seen[i].skip {
            None => {
                seen[i].skip = Some(Skip::FirstOfBuild);
                fresh = false;
            }
            Some(Skip::Short) => seen[i].skip = Some(Skip::FirstOfBuild),
            // skipped for another reason, but long enough in the world to have made the shaders
            Some(_) if seen[i].world_s >= MIN_WORLD_S => fresh = false,
            Some(_) => {}
        }
    }
}

/// The newest kept sessions, oldest first.
pub fn collect(root: &Path) -> Vec<Seen> {
    let mut ids: Vec<String> = std::fs::read_dir(root)
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().map(str::to_string)).collect())
        .unwrap_or_default();
    ids.retain(|id| id.len() >= 15 && id.as_bytes()[..8].iter().all(u8::is_ascii_digit));
    ids.sort();
    // one more than read, so the oldest read has a predecessor for the build check
    let from = ids.len().saturating_sub(READ_LAST + 1);
    let mut out: Vec<Seen> = ids[from..].iter().map(|id| seen_in(root, id)).collect();
    out.sort_by(|a, b| a.started_at.cmp(&b.started_at).then(a.id.cmp(&b.id)));
    mark_first_of_build(&mut out);
    if out.len() > READ_LAST {
        out.remove(0);
    }
    out
}

fn folder_started(id: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(id.get(..15).unwrap_or(""), "%Y%m%d-%H%M%S").map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string()).unwrap_or_default()
}

fn seen_in(root: &Path, id: &str) -> Seen {
    let log = root.join(id).join("play.log");
    if !log.is_file() {
        return Seen { id: id.to_string(), started_at: folder_started(id), skip: Some(Skip::Missing), ..Default::default() };
    }
    match crate::sessions::load_in(root, id) {
        Ok(s) => {
            let text = std::fs::read(&log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let mut seen = seen_of(id, &s.summary, &log_facts(&text));
            if seen.started_at.is_empty() {
                seen.started_at = folder_started(id);
            }
            seen
        }
        Err(_) => Seen { id: id.to_string(), started_at: folder_started(id), skip: Some(Skip::Corrupt), ..Default::default() },
    }
}

// ------------------------------------------------------------------ the problem of a game

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Vram,
    Ram,
    Stutter,
}

pub fn problem_of(o: &Obs) -> Option<Problem> {
    let vram = o.vram_pct.is_some_and(|p| p >= VRAM_SHORT_PCT) || o.spill_mb.is_some_and(|s| s >= SPILL_MB);
    if vram {
        return Some(Problem::Vram);
    }
    if o.commit_pct.is_some_and(|p| p >= RAM_SHORT_PCT) {
        return Some(Problem::Ram);
    }
    if o.stutters_pm >= STUTTER_PM || (o.longest_ms >= LONG_FRAME_MS && o.stutters_pm >= STUTTER_PM_WITH_LONG) {
        return Some(Problem::Stutter);
    }
    None
}

/// The knobs that answer each problem, in the order they are tried.
fn remedies(p: Problem) -> &'static [&'static str] {
    match p {
        Problem::Vram => &[STREAM, RESERVE],
        Problem::Ram => &[ALLOCATOR],
        Problem::Stutter => &[HEAP, TEXHEAP],
    }
}

/// The next game ran worse than the two before the change.
pub fn worse(base: &Obs, after: &Obs) -> bool {
    (base.fps_avg > 0.0 && after.fps_avg < base.fps_avg * 0.92)
        || (base.low1 > 0.0 && after.low1 < base.low1 * 0.90)
        || (after.stutters_pm > base.stutters_pm * 1.5 && after.stutters_pm - base.stutters_pm >= 1.0)
}

fn mean(a: &Obs, b: &Obs) -> Obs {
    let m = |x: f64, y: f64| (x + y) / 2.0;
    let mo = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => Some(m(x, y)),
        (x, y) => x.or(y),
    };
    Obs {
        fps_avg: m(a.fps_avg, b.fps_avg),
        low1: m(a.low1, b.low1),
        low01: m(a.low01, b.low01),
        stutters_pm: m(a.stutters_pm, b.stutters_pm),
        longest_ms: a.longest_ms.max(b.longest_ms),
        prep_ms: m(a.prep_ms, b.prep_ms),
        vram_pct: mo(a.vram_pct, b.vram_pct),
        spill_mb: mo(a.spill_mb, b.spill_mb),
        commit_pct: mo(a.commit_pct, b.commit_pct),
        pager_mb: mo(a.pager_mb, b.pager_mb),
        errors: a.errors.max(b.errors),
    }
}

// ------------------------------------------------------------------ state

/// A value written to a file by the adjustment and what the line held before.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Written {
    pub ours: String,
    pub previous: Option<String>,
}

/// A step waiting for the next game's verdict.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Pending {
    pub knob: String,
    pub from: Option<String>,
    pub to: String,
    pub at: String,
    pub build: Option<String>,
    pub settings: String,
    pub base: Obs,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Change,
    Kept,
    UndoWorse,
    UndoAll,
    Off,
    On,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: String,
    pub kind: Kind,
    #[serde(default)]
    pub knob: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    /// The sessions the decision read.
    #[serde(default)]
    pub sessions: Vec<String>,
    /// What happened, in plain words.
    pub msg: Txt,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct State {
    pub enabled: bool,
    /// The value each knob holds by the adjustment (absent: untouched).
    pub values: BTreeMap<String, String>,
    /// File knobs: what was written and the line before.
    pub written: BTreeMap<String, Written>,
    /// Values that made a game worse, never tried again.
    pub bad: BTreeMap<String, Vec<String>>,
    pub pending: Option<Pending>,
    /// Only sessions started after this count (the last change, undo or switch on).
    pub since: String,
    pub history: Vec<Entry>,
    /// The card's own memory (MB) the last decision read: the start checks the texture heap step
    /// against it ([`texheap_step_ok`]); unknown (an older record): the step is not passed.
    pub card_mb: Option<u32>,
}

impl Default for State {
    fn default() -> Self {
        State { enabled: true, values: BTreeMap::new(), written: BTreeMap::new(), bad: BTreeMap::new(), pending: None, since: String::new(), history: Vec::new(), card_mb: None }
    }
}

impl State {
    fn push(&mut self, e: Entry) {
        self.history.push(e);
        let n = self.history.len();
        if n > KEEP_HISTORY {
            self.history.drain(..n - KEEP_HISTORY);
        }
    }
}

pub fn path_of(ctx: &Ctx) -> PathBuf {
    ctx.store.join(FILE)
}

/// The state on disk; a missing or corrupt file is a fresh state (switched on, nothing applied).
pub fn load(path: &Path) -> State {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

pub(crate) fn save(path: &Path, st: &State) -> Result<(), String> {
    let t = serde_json::to_string_pretty(st).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(path, t.as_bytes())
}

pub fn now_local() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

// ------------------------------------------------------------------ words

fn t(pt: &str, en: &str) -> Txt {
    Txt { pt: pt.to_string(), en: en.to_string() }
}

fn change_msg(knob: &str, two: bool) -> Txt {
    let (pt_when, en_when) = if two { ("nas duas últimas partidas", "in the last two games") } else { ("na última partida", "in the last game") };
    match knob {
        STREAM => t(
            &format!("Reduzimos o uso de memória de vídeo para texturas porque ela faltou {pt_when}."),
            &format!("We lowered the video memory used for textures because it ran short {en_when}."),
        ),
        RESERVE => t(
            &format!("Deixamos uma folga na memória de vídeo porque ela ficou no limite {pt_when}."),
            &format!("We left some video memory free because it hit the limit {en_when}."),
        ),
        ALLOCATOR => t(
            &format!("Passamos a gastar menos memória do PC porque ela ficou quase cheia {pt_when}."),
            &format!("We now use less of the PC's memory because it was nearly full {en_when}."),
        ),
        _ => t(
            &format!("Aumentamos a reserva de memória do jogo para reduzir os engasgos que apareceram {pt_when}."),
            &format!("We raised the game's memory reserve to cut the stutters seen {en_when}."),
        ),
    }
}

/// A knob and its value in plain words, for the card's "in use now" list.
pub fn value_text(knob: &str, v: &str) -> Txt {
    match knob {
        STREAM => t(&format!("Memória de vídeo para texturas: {v} MB"), &format!("Video memory for textures: {v} MB")),
        RESERVE => t(&format!("Memória de vídeo usada: até {v} MB"), &format!("Video memory used: up to {v} MB")),
        ALLOCATOR => t("Memória do PC: modo econômico", "PC memory: saving mode"),
        HEAP => t(&format!("Reserva de memória do jogo: {v} MB por bloco"), &format!("Game memory reserve: {v} MB per block")),
        _ => t(&format!("Reserva para texturas: {v} MB por bloco"), &format!("Texture reserve: {v} MB per block")),
    }
}

// ------------------------------------------------------------------ the decision

/// What one decision did to the knobs (the caller writes files and the state).
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub knob: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// The valid, comparable sessions after `since`, oldest first.
fn valid_after<'a>(seen: &'a [Seen], since: &str) -> Vec<&'a Seen> {
    seen.iter().filter(|s| s.skip.is_none() && s.started_at.as_str() > since).collect()
}

/// The next value of a knob from its value now (None: at the end of its ladder, or the next one made
/// a game worse before).
fn next_value(ladder: &[String], now: Option<&str>, bad: &[String]) -> Option<String> {
    let next = match now {
        None => ladder.first().cloned(),
        Some(v) => ladder.iter().position(|l| l == v).and_then(|i| ladder.get(i + 1).cloned()),
    }?;
    (!bad.contains(&next)).then_some(next)
}

/// One decision over the sessions read: verifies the pending step, else moves one knob one step when
/// the two newest valid sessions after the last change are comparable and show the same problem.
/// Changes `st` (values, pending, since, history) and returns the step for the caller to apply.
pub fn decide(st: &mut State, seen: &[Seen], k: &Knobs, now: &str) -> Option<Step> {
    if !st.enabled {
        return None;
    }
    // 1. a step waiting for its verdict: the first valid game after it
    if let Some(p) = st.pending.clone() {
        let after = valid_after(seen, &p.at);
        let Some(first) = after.first() else { return None };
        st.pending = None;
        if first.build != p.build || first.settings != p.settings {
            // another build or other settings: no fair comparison; the step stays
            return None;
        }
        if worse(&p.base, &first.obs) {
            match &p.from {
                Some(v) => st.values.insert(p.knob.clone(), v.clone()),
                None => st.values.remove(&p.knob),
            };
            st.bad.entry(p.knob.clone()).or_default().push(p.to.clone());
            st.since = first.started_at.clone();
            st.push(Entry {
                at: now.to_string(),
                kind: Kind::UndoWorse,
                knob: Some(p.knob.clone()),
                from: Some(p.to.clone()),
                to: p.from.clone(),
                sessions: vec![first.id.clone()],
                msg: t("Desfizemos o último ajuste porque a partida seguinte ficou pior.", "We undid the last adjustment because the next game ran worse."),
            });
            return Some(Step { knob: p.knob, from: Some(p.to), to: p.from });
        }
        st.push(Entry {
            at: now.to_string(),
            kind: Kind::Kept,
            knob: Some(p.knob.clone()),
            from: p.from.clone(),
            to: Some(p.to.clone()),
            sessions: vec![first.id.clone()],
            msg: t("O último ajuste ficou: a partida seguinte não piorou.", "The last adjustment stays: the next game did not get worse."),
        });
        // the verdict's game can be the first of the next pair
    }
    // 2. two comparable games with the same problem
    let after = valid_after(seen, &st.since);
    let [.., a, b] = after.as_slice() else { return None };
    if a.build != b.build || a.settings != b.settings {
        return None;
    }
    let (pa, pb) = (problem_of(&a.obs), problem_of(&b.obs));
    let Some(problem) = pa.filter(|p| Some(*p) == pb) else { return None };
    if problem == Problem::Stutter && [a, b].iter().any(|s| s.obs.vram_pct.is_some_and(|p| p >= HEAP_ROOM_PCT)) {
        return None;
    }
    let knobs = Knobs { card_mb: b.card_mb.or(k.card_mb), budget_mb: b.budget_mb.or(k.budget_mb), ..k.clone() };
    for knob in remedies(problem) {
        if !knobs.free(knob) {
            continue;
        }
        let lad = ladder(knob, &knobs);
        let now_v = st.values.get(*knob).cloned();
        let bad = st.bad.get(*knob).cloned().unwrap_or_default();
        let Some(to) = next_value(&lad, now_v.as_deref(), &bad) else { continue };
        st.values.insert(knob.to_string(), to.clone());
        st.since = b.started_at.clone();
        st.pending = Some(Pending { knob: knob.to_string(), from: now_v.clone(), to: to.clone(), at: now.to_string(), build: b.build.clone(), settings: b.settings.clone(), base: mean(&a.obs, &b.obs) });
        st.push(Entry { at: now.to_string(), kind: Kind::Change, knob: Some(knob.to_string()), from: now_v.clone(), to: Some(to.clone()), sessions: vec![a.id.clone(), b.id.clone()], msg: change_msg(knob, true) });
        return Some(Step { knob: knob.to_string(), from: now_v, to: Some(to) });
    }
    None
}

// ------------------------------------------------------------------ the real PC

/// The knobs' facts on this PC: the player's choices, the build, the files.
fn knobs_of(ctx: &Ctx, st: &State, seen: &[Seen]) -> Knobs {
    let player_env = options::player_env(ctx);
    let base_auto = options::base_auto_keys(ctx);
    let newest = seen.iter().rev().find(|s| s.card_mb.is_some() || s.budget_mb.is_some());
    let mut k = Knobs {
        series_s: options::starts_series_s(ctx),
        card_mb: newest.and_then(|s| s.card_mb),
        budget_mb: newest.and_then(|s| s.budget_mb),
        texheap_sized: player_env.get("LARP_TEXHEAP_SIZED").cloned(),
        ..Default::default()
    };
    for knob in [STREAM, RESERVE, ALLOCATOR, HEAP, TEXHEAP] {
        let (usable, player) = match knob_where(knob) {
            Some(Where::Env(var)) => {
                // an empty ladder (the texture heap on a card that keeps its own): not usable, so a
                // value of ours from before is let go (release_taken)
                let lad = ladder(knob, &k);
                let reads = !lad.is_empty() && lad.iter().all(|v| options::env_value_ok(ctx, var, v));
                (reads && !base_auto.iter().any(|a| a == var), player_env.contains_key(var))
            }
            Some(Where::File(store, key)) => match options::file_key(ctx, store, key) {
                None => (false, false),
                Some(now) => {
                    let ours = st.written.get(knob).map(|w| w.ours.as_str());
                    let set_by_player = match now.as_deref() {
                        None => false,
                        Some(v) if Some(v) == ours => false,
                        Some(v) => !(store == "options" && v.eq_ignore_ascii_case("default")),
                    };
                    let kit = knob == STREAM && options::kit_chose(ctx, "stream_budget") && now.as_deref() != ours;
                    (true, set_by_player || kit)
                }
            },
            None => (false, false),
        };
        k.usable.insert(knob.to_string(), usable);
        k.player.insert(knob.to_string(), player);
    }
    k
}

/// Puts a file knob's value in its file (Some) or puts back what the line held (None). A line the
/// player changed since is left as it is.
pub(crate) fn apply_file(ctx: &Ctx, st: &mut State, knob: &str, to: Option<&str>) -> Result<(), String> {
    let Some(Where::File(store, key)) = knob_where(knob) else { return Ok(()) };
    let now = options::file_key(ctx, store, key).ok_or("o arquivo de opções do jogo não está mais lá")?;
    let ours = st.written.get(knob).cloned();
    if let Some(w) = &ours {
        if now.as_deref() != Some(w.ours.as_str()) {
            // the player changed the line after us: theirs wins, we let go of it
            st.written.remove(knob);
            st.values.remove(knob);
            if st.pending.as_ref().is_some_and(|p| p.knob == knob) {
                st.pending = None;
            }
            return Ok(());
        }
    }
    match to {
        Some(v) => {
            let previous = ours.map(|w| w.previous).unwrap_or(now);
            options::put_file_key(ctx, store, key, Some(v))?;
            st.written.insert(knob.to_string(), Written { ours: v.to_string(), previous });
        }
        None => {
            if let Some(w) = ours {
                options::put_file_key(ctx, store, key, w.previous.as_deref())?;
            }
            st.written.remove(knob);
        }
    }
    Ok(())
}

/// Every knob back to what it was: start variables dropped, file lines put back (when still ours).
/// The values that made a game worse stay out for good ([`State::bad`]); with `refused`, the values
/// put back join them too (the player undid them: they are not tried again).
fn revert_all(ctx: &Ctx, st: &mut State, refused: bool) {
    for knob in st.written.keys().cloned().collect::<Vec<_>>() {
        let _ = apply_file(ctx, st, &knob, None);
    }
    if refused {
        for (knob, v) in std::mem::take(&mut st.values) {
            let bad = st.bad.entry(knob).or_default();
            if !bad.contains(&v) {
                bad.push(v);
            }
        }
    }
    st.values.clear();
    st.written.clear();
    st.pending = None;
}

/// The record's lock: the decision after a game and the screen's Desfazer and switch each read,
/// change and write `ajuste-automatico.json` (and the game's files) under it, never crossed.
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets go of the knobs the player took since (a choice in the kit, a line changed) or the installed
/// build no longer reads: their values are no longer passed, so they are no longer ours, and a step
/// waiting on one gets no verdict (the next game did not run our value). Whether anything changed.
fn release_taken(st: &mut State, k: &Knobs) -> bool {
    let gone: Vec<String> = st.values.keys().filter(|knob| !k.free(knob)).cloned().collect();
    for knob in &gone {
        st.values.remove(knob);
        st.written.remove(knob);
        if st.pending.as_ref().is_some_and(|p| &p.knob == knob) {
            st.pending = None;
        }
    }
    !gone.is_empty()
}

/// A reserve of ours under [`SMALL_BUDGET_MB`] on a card the engine does not treat as small (a step
/// taken before the floor existed): goes back to the lowest value its ladder allows now, or to the line
/// as it was before us. The value under the line joins the bad ones (never tried again).
fn reserve_back_up(st: &mut State, k: &Knobs, now: &str) -> Option<Step> {
    let v = st.values.get(RESERVE)?.clone();
    let n: u32 = v.trim().parse().ok()?;
    if n >= SMALL_BUDGET_MB || !known_big_card(k.card_mb, k.budget_mb) || !k.free(RESERVE) {
        return None;
    }
    let to = ladder(RESERVE, k).last().cloned();
    match &to {
        Some(t) => st.values.insert(RESERVE.to_string(), t.clone()),
        None => st.values.remove(RESERVE),
    };
    let bad = st.bad.entry(RESERVE.to_string()).or_default();
    if !bad.contains(&v) {
        bad.push(v.clone());
    }
    if st.pending.as_ref().is_some_and(|p| p.knob == RESERVE) {
        st.pending = None;
    }
    st.push(Entry {
        at: now.to_string(),
        kind: Kind::Change,
        knob: Some(RESERVE.to_string()),
        from: Some(v.clone()),
        to: to.clone(),
        sessions: Vec::new(),
        msg: t(
            "Devolvemos parte da memória de vídeo: o limite anterior era baixo demais para esta placa.",
            "We gave back some video memory: the previous limit was too low for this card.",
        ),
    });
    Some(Step { knob: RESERVE.to_string(), from: Some(v), to })
}

/// After a game closed: reads the sessions and decides (one step at most). Never while the game runs.
pub fn after_session(ctx: &Ctx, sessions_root: &Path) -> Option<Entry> {
    let _g = lock();
    let path = path_of(ctx);
    let mut st = load(&path);
    if !st.enabled {
        return None;
    }
    let seen = collect(sessions_root);
    let k = knobs_of(ctx, &st, &seen);
    let released = release_taken(&mut st, &k);
    let card_changed = st.card_mb != k.card_mb;
    st.card_mb = k.card_mb;
    let before = st.history.len();
    // a reserve of ours under the small-card line on a card above it (a record from before): back up
    // first, no other step this time
    let step = match reserve_back_up(&mut st, &k, &now_local()) {
        Some(s) => Some(s),
        None => decide(&mut st, &seen, &k, &now_local()),
    };
    if let Some(s) = &step {
        if matches!(knob_where(&s.knob), Some(Where::File(..))) {
            let _w = crate::prefs::write_lock();
            if let Err(e) = apply_file(ctx, &mut st, &s.knob, s.to.as_deref()) {
                // nothing written: the step does not stand
                eprintln!("ajuste automatico: {e}");
                return None;
            }
            // a step back to the first state is no line of ours at all
            if s.to.is_none() {
                st.values.remove(&s.knob);
            }
        }
    }
    if st.history.len() != before || step.is_some() || released || card_changed {
        let _ = save(&path, &st);
    }
    (st.history.len() != before).then(|| st.history.last().cloned()).flatten()
}

/// The start variables of the adjustment for the next start, each only where neither the player
/// (`env`) nor the launcher's own rules (`auto`) set it and the installed build reads it.
pub fn env_for(ctx: &Ctx, env: &[(String, String)], auto: &[(String, String)]) -> Vec<(String, String)> {
    let st = load(&path_of(ctx));
    if !st.enabled {
        return Vec::new();
    }
    st.values
        .iter()
        .filter_map(|(knob, v)| match knob_where(knob)? {
            Where::Env(var) => Some((var, v)),
            Where::File(..) => None,
        })
        .filter(|(var, v)| !env.iter().chain(auto).any(|(k, _)| k == var) && options::env_value_ok(ctx, var, v))
        .filter(|(var, _)| *var != "LARP_TEXHEAP_MB" || texheap_step_ok(st.card_mb, env.iter().find(|(k, _)| k == "LARP_TEXHEAP_SIZED").map(|(_, v)| v.as_str())))
        .map(|(var, v)| (var.to_string(), v.clone()))
        .collect()
}

// ------------------------------------------------------------------ the screen

#[derive(Serialize, Clone, Debug)]
pub struct Active {
    pub knob: String,
    pub value: String,
    pub text: Txt,
}

#[derive(Serialize, Clone, Debug)]
pub struct Status {
    pub enabled: bool,
    pub last: Option<Entry>,
    pub active: Vec<Active>,
    /// A step waits for the next game's verdict.
    pub pending: bool,
    /// Valid games since the last change (the rules need 2 comparable ones).
    pub counted: usize,
    pub history: Vec<Entry>,
}

/// The valid games since `since` that pair with the newest one (same build and settings), up to 2:
/// at 2 the rules had a fair pair to read.
fn counted_of(seen: &[Seen], since: &str) -> usize {
    let after = valid_after(seen, since);
    let Some(newest) = after.last() else { return 0 };
    after.iter().filter(|s| s.build == newest.build && s.settings == newest.settings).count().min(2)
}

pub fn status_of(st: &State, seen: &[Seen]) -> Status {
    Status {
        enabled: st.enabled,
        last: st.history.last().cloned(),
        active: st.values.iter().map(|(k, v)| Active { knob: k.clone(), value: v.clone(), text: value_text(k, v) }).collect(),
        pending: st.pending.is_some(),
        counted: counted_of(seen, &st.since),
        history: st.history.iter().rev().take(10).cloned().collect(),
    }
}

pub fn status(ctx: &Ctx, sessions_root: &Path) -> Status {
    let mut st = load(&path_of(ctx));
    let seen = collect(sessions_root);
    // what is really passed on the next start: a knob the player took since is not shown as ours
    let k = knobs_of(ctx, &st, &seen);
    release_taken(&mut st, &k);
    status_of(&st, &seen)
}

/// The file lines the adjustment holds now (switched on, the line still its value), as the options
/// screen's row ids ("options:stream_budget", "menu:card_budget") and the value.
pub fn file_values(ctx: &Ctx) -> Vec<(String, String)> {
    let st = load(&path_of(ctx));
    if !st.enabled {
        return Vec::new();
    }
    st.written
        .iter()
        .filter_map(|(knob, w)| match knob_where(knob)? {
            Where::File(store, key) => {
                let now = options::file_key(ctx, store, key)??;
                (now == w.ours).then(|| (format!("{store}:{key}"), w.ours.clone()))
            }
            Where::Env(_) => None,
        })
        .collect()
}

/// "Desfazer ajustes automáticos": every knob back, the history kept. The values undone are not
/// tried again (the player said no to them); the adjustment stays on for the rest.
pub fn undo_all(ctx: &Ctx) -> Result<(), String> {
    let _g = lock();
    let path = path_of(ctx);
    let mut st = load(&path);
    {
        let _w = crate::prefs::write_lock();
        revert_all(ctx, &mut st, true);
    }
    let now = now_local();
    st.since = now.clone();
    st.push(Entry {
        at: now,
        kind: Kind::UndoAll,
        knob: None,
        from: None,
        to: None,
        sessions: Vec::new(),
        msg: t(
            "Os ajustes automáticos foram desfeitos e esses valores não serão usados de novo. O ajuste continua ligado para o resto: desligue a chave se não quiser nenhum.",
            "The automatic adjustments were undone and those values will not be used again. The adjustment stays on for the rest: switch it off if you want none.",
        ),
    });
    save(&path, &st)
}

/// Switches the adjustment on or off. Off puts every knob back as [`undo_all`].
pub fn set_enabled(ctx: &Ctx, on: bool) -> Result<(), String> {
    let _g = lock();
    let path = path_of(ctx);
    let mut st = load(&path);
    if st.enabled == on {
        return Ok(());
    }
    let now = now_local();
    if !on {
        let _w = crate::prefs::write_lock();
        revert_all(ctx, &mut st, false);
    }
    st.enabled = on;
    st.since = now.clone();
    let msg = if on {
        t("Ajuste automático ligado: as próximas partidas serão lidas.", "Automatic adjustment on: the next games will be read.")
    } else {
        t("Ajuste automático desligado: tudo voltou ao que era antes.", "Automatic adjustment off: everything is back as it was.")
    };
    st.push(Entry { at: now, kind: if on { Kind::On } else { Kind::Off }, knob: None, from: None, to: None, sessions: Vec::new(), msg });
    save(&path, &st)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(fps: f64, spm: f64, vram: f64) -> Obs {
        Obs { fps_avg: fps, low1: fps * 0.8, low01: fps * 0.6, stutters_pm: spm, longest_ms: 80.0, prep_ms: 2.0, vram_pct: Some(vram), spill_mb: Some(0.0), commit_pct: Some(0.5), pager_mb: None, errors: 0 }
    }

    fn s(id: &str, at: &str, o: Obs) -> Seen {
        Seen { id: id.into(), started_at: at.into(), build: Some("AAA".into()), settings: "q".into(), world_s: 600.0, card_mb: Some(12288), budget_mb: Some(11340), obs: o, skip: None }
    }

    fn knobs() -> Knobs {
        let mut k = Knobs { series_s: true, card_mb: Some(12288), budget_mb: Some(11340), ..Default::default() };
        for n in [STREAM, RESERVE, ALLOCATOR, HEAP, TEXHEAP] {
            k.usable.insert(n.into(), true);
            k.player.insert(n.into(), false);
        }
        k
    }

    #[test]
    fn a_knob_the_player_took_since_is_let_go_without_a_verdict() {
        let mut st = State::default();
        st.values.insert(HEAP.into(), "192".into());
        st.values.insert(STREAM.into(), "3000".into());
        st.written.insert(STREAM.into(), Written { ours: "3000".into(), previous: None });
        st.pending = Some(Pending { knob: HEAP.into(), to: "192".into(), at: "2026-12-01T12:00:00".into(), ..Default::default() });
        let mut k = knobs();
        assert!(!release_taken(&mut st, &k), "nothing taken: nothing changes");
        // the player chose the heap in the kit: our 192 is no longer passed, so it is not judged
        k.player.insert(HEAP.into(), true);
        assert!(release_taken(&mut st, &k));
        assert!(!st.values.contains_key(HEAP) && st.pending.is_none());
        assert!(st.bad.is_empty(), "no verdict: the value is not marked bad");
        assert_eq!(st.values.get(STREAM).map(String::as_str), Some("3000"), "the others stay");
        // the file is gone (or the build no longer reads it): let go too
        k.usable.insert(STREAM.into(), false);
        assert!(release_taken(&mut st, &k));
        assert!(st.values.is_empty() && st.written.is_empty());
        let shown = status_of(&st, &[]);
        assert!(shown.active.is_empty());
    }

    #[test]
    fn the_count_on_the_card_only_pairs_comparable_games() {
        let a = s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.5));
        let mut b = s("b", "2026-12-01T11:00:00", obs(60.0, 0.5, 0.5));
        assert_eq!(counted_of(&[a.clone(), b.clone()], ""), 2);
        assert_eq!(counted_of(&[a.clone(), b.clone()], "2026-12-01T10:30:00"), 1, "only after the last change");
        b.build = Some("BBB".into());
        assert_eq!(counted_of(&[a.clone(), b.clone()], ""), 1, "another build does not pair");
        b.build = a.build.clone();
        b.settings = "other".into();
        assert_eq!(counted_of(&[a, b], ""), 1, "other settings do not pair");
        assert_eq!(counted_of(&[], ""), 0);
    }

    #[test]
    fn needs_two_comparable_games_with_the_same_problem() {
        let mut st = State::default();
        let one = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97))];
        assert_eq!(decide(&mut st, &one, &knobs(), "2026-12-01T11:00:00"), None, "one game is not evidence");
        let mixed = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.60))];
        assert_eq!(decide(&mut st, &mixed, &knobs(), "2026-12-01T11:00:00"), None, "different problems: nothing");
        let mut other = s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.97));
        other.settings = "other".into();
        let not_cmp = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), other];
        assert_eq!(decide(&mut st, &not_cmp, &knobs(), "2026-12-01T11:00:00"), None, "other settings: not comparable");
        assert!(st.history.is_empty() && st.values.is_empty());
    }

    #[test]
    fn video_memory_short_lowers_the_stream_budget_one_step() {
        let mut st = State::default();
        let two = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.96))];
        let step = decide(&mut st, &two, &knobs(), "2026-12-01T11:00:00").unwrap();
        // Series S: the title's own 3977, so the first step under it is 3000
        assert_eq!(step, Step { knob: STREAM.into(), from: None, to: Some("3000".into()) });
        assert_eq!(st.values[STREAM], "3000");
        assert!(st.pending.is_some());
        let last = st.history.last().unwrap();
        assert_eq!(last.kind, Kind::Change);
        assert!(last.msg.pt.starts_with("Reduzimos o uso de memória de vídeo"));
        // the same two games again: nothing more (only games after the change count, one step at a time)
        assert_eq!(decide(&mut st, &two, &knobs(), "2026-12-01T11:05:00"), None);
    }

    #[test]
    fn player_choice_always_wins() {
        let mut k = knobs();
        k.player.insert(STREAM.into(), true);
        k.player.insert(RESERVE.into(), true);
        let mut st = State::default();
        let two = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.96))];
        assert_eq!(decide(&mut st, &two, &k, "2026-12-01T11:00:00"), None, "both video memory knobs are the player's");
        k.player.insert(RESERVE.into(), false);
        let step = decide(&mut st, &two, &k, "2026-12-01T11:00:00").unwrap();
        assert_eq!((step.knob.as_str(), step.to.as_deref()), (RESERVE, Some("10240")), "the next knob, never the player's");
    }

    #[test]
    fn worse_next_game_undoes_the_step_and_never_tries_it_again() {
        let mut st = State::default();
        let mut seen = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.96))];
        decide(&mut st, &seen, &knobs(), "2026-12-01T11:00:00").unwrap();
        seen.push(s("c", "2026-12-01T12:00:00", obs(50.0, 0.5, 0.80)));
        let back = decide(&mut st, &seen, &knobs(), "2026-12-01T13:00:00").unwrap();
        assert_eq!(back, Step { knob: STREAM.into(), from: Some("3000".into()), to: None });
        assert!(!st.values.contains_key(STREAM));
        assert_eq!(st.bad[STREAM], vec!["3000".to_string()]);
        assert_eq!(st.history.last().unwrap().kind, Kind::UndoWorse);
        // two more short-of-memory games: 3000 is not tried again, the reserve is
        seen.push(s("d", "2026-12-01T14:00:00", obs(60.0, 0.5, 0.97)));
        seen.push(s("e", "2026-12-01T15:00:00", obs(60.0, 0.5, 0.97)));
        let next = decide(&mut st, &seen, &knobs(), "2026-12-01T16:00:00").unwrap();
        assert_eq!(next.knob, RESERVE);
    }

    #[test]
    fn a_game_that_did_not_get_worse_keeps_the_step_and_the_ladder_has_a_floor() {
        let mut st = State::default();
        let mut seen = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.96))];
        decide(&mut st, &seen, &knobs(), "2026-12-01T11:00:00").unwrap();
        seen.push(s("c", "2026-12-01T12:00:00", obs(61.0, 0.5, 0.97)));
        assert_eq!(decide(&mut st, &seen, &knobs(), "2026-12-01T12:30:00"), None, "one game after the verdict: wait for a second");
        assert_eq!(st.history.last().unwrap().kind, Kind::Kept);
        seen.push(s("d", "2026-12-01T13:00:00", obs(61.0, 0.5, 0.97)));
        let step = decide(&mut st, &seen, &knobs(), "2026-12-01T13:30:00").unwrap();
        assert_eq!(step.to.as_deref(), Some("2500"), "the second step");
        // keep going: the stream ladder ends at 2500, then the reserve, which on a 12 GB card stops at
        // 10240 (8192 would make the engine treat it as a small card)
        let mut at = 14;
        let mut steps = vec![];
        for _ in 0..12 {
            seen.push(s(&format!("x{at}"), &format!("2026-12-01T{at:02}:00:00"), obs(61.0, 0.5, 0.97)));
            at += 1;
            if let Some(st2) = decide(&mut st, &seen, &knobs(), &format!("2026-12-01T{:02}:30:00", at - 1)) {
                steps.push((st2.knob, st2.to));
            }
        }
        assert_eq!(steps, vec![(RESERVE.to_string(), Some("10240".to_string()))]);
        assert_eq!(st.values[STREAM], "2500");
    }

    #[test]
    fn the_reserve_never_makes_a_big_card_a_small_one() {
        let mut k = knobs();
        // 12 GB card (12288 MB, budget 11340): 12288 does not fit, 10240 does, 8192 is under the line
        assert_eq!(ladder(RESERVE, &k), vec!["10240"]);
        // 16 GB card: 12288 and 10240, never under the line
        k.card_mb = Some(16376);
        k.budget_mb = Some(15400);
        assert_eq!(ladder(RESERVE, &k), vec!["12288", "10240"]);
        // a 10 GB card is small for the engine already (10,240 MB of its own): 8192 changes no default
        k.card_mb = Some(10240);
        k.budget_mb = Some(9500);
        assert_eq!(ladder(RESERVE, &k), vec!["8192", "6144"]);
        // 8 GB card: as before
        k.card_mb = Some(8192);
        k.budget_mb = Some(7600);
        assert_eq!(ladder(RESERVE, &k), vec!["6144"]);
        // card unknown: the system budget says it
        k.card_mb = None;
        k.budget_mb = Some(11340);
        assert_eq!(ladder(RESERVE, &k), vec!["10240"]);
        k.budget_mb = Some(9500);
        assert_eq!(ladder(RESERVE, &k), vec!["8192", "6144"]);
        // the line itself and the card size it follows
        assert!(reserve_may_go_small(Some(SMALL_CARD_MOST_MB), None));
        assert!(!reserve_may_go_small(Some(SMALL_CARD_MOST_MB + 1), Some(8000)), "the card's size wins over the budget");
        assert!(!reserve_may_go_small(None, None));
    }

    #[test]
    fn a_reserve_under_the_line_from_before_goes_back_up() {
        // a record of an older launcher: 8192 on a 12 GB card, waiting for its verdict
        let mut st = State::default();
        st.values.insert(RESERVE.into(), "8192".into());
        st.written.insert(RESERVE.into(), Written { ours: "8192".into(), previous: None });
        st.pending = Some(Pending { knob: RESERVE.into(), from: Some("10240".into()), to: "8192".into(), ..Default::default() });
        let k = knobs();
        let step = reserve_back_up(&mut st, &k, "2026-12-02T10:00:00").unwrap();
        assert_eq!(step, Step { knob: RESERVE.into(), from: Some("8192".into()), to: Some("10240".into()) });
        assert_eq!(st.values[RESERVE], "10240");
        assert!(st.pending.is_none(), "no verdict for a value that is gone");
        assert_eq!(st.bad.get(RESERVE), Some(&vec!["8192".to_string()]), "never tried again");
        assert_eq!(st.history.last().unwrap().kind, Kind::Change);
        assert_eq!(reserve_back_up(&mut st, &k, "2026-12-02T10:05:00"), None, "once back over the line: nothing");
        // no allowed value left (budget too small for 10240): the line as it was before us
        let mut st = State::default();
        st.values.insert(RESERVE.into(), "8192".into());
        let mut tight = knobs();
        tight.budget_mb = Some(10600);
        let step = reserve_back_up(&mut st, &tight, "2026-12-02T10:00:00").unwrap();
        assert_eq!(step.to, None);
        assert!(!st.values.contains_key(RESERVE));
        // an 8 GB card keeps its 6144; a reserve the player took is not ours
        let mut st = State::default();
        st.values.insert(RESERVE.into(), "6144".into());
        let mut small = knobs();
        small.card_mb = Some(8192);
        small.budget_mb = Some(7600);
        assert_eq!(reserve_back_up(&mut st, &small, "2026-12-02T10:00:00"), None);
        // no session told card nor budget (crashed starts, older ones gone): nothing is taken back
        let mut blind = knobs();
        blind.card_mb = None;
        blind.budget_mb = None;
        assert_eq!(reserve_back_up(&mut st, &blind, "2026-12-02T10:00:00"), None);
        assert_eq!(st.values[RESERVE], "6144");
        assert!(st.bad.is_empty(), "no value marked bad on no facts");
        let mut st = State::default();
        st.values.insert(RESERVE.into(), "8192".into());
        let mut taken = knobs();
        taken.player.insert(RESERVE.into(), true);
        assert_eq!(reserve_back_up(&mut st, &taken, "2026-12-02T10:00:00"), None);
    }

    #[test]
    fn the_texture_heap_step_only_on_big_cards_without_sized_heaps() {
        let mut k = knobs();
        // 12 GB card: the engine keeps sized heaps by default, 128 MB would fight them
        assert!(ladder(TEXHEAP, &k).is_empty());
        // ...unless the player turned the sized heaps off
        k.texheap_sized = Some("0".into());
        assert_eq!(ladder(TEXHEAP, &k), vec!["128"]);
        // 8 GB card: never, even with the sized heaps off (it would undo the engine's 32 MB heaps)
        k.card_mb = Some(8192);
        assert!(ladder(TEXHEAP, &k).is_empty());
        k.texheap_sized = None;
        assert!(ladder(TEXHEAP, &k).is_empty());
        // 16 GB card: sized heaps off by default, the step is there; the player turning them on: not
        k.card_mb = Some(16376);
        assert_eq!(ladder(TEXHEAP, &k), vec!["128"]);
        k.texheap_sized = Some("on".into());
        assert!(ladder(TEXHEAP, &k).is_empty());
        // card unknown: never
        assert!(!texheap_step_ok(None, Some("0")));
        assert!(texheap_sized_on(None, Some(12288)) && !texheap_sized_on(None, Some(16376)) && !texheap_sized_on(Some("no"), Some(8192)));
        assert!(!texheap_sized_on(None, None), "unknown card: the engine says nothing either");
    }

    #[test]
    fn stutters_on_an_8gb_card_never_ask_for_the_big_texture_heap() {
        let mut k = knobs();
        k.card_mb = Some(8192);
        k.budget_mb = Some(7600);
        let mut st = State::default();
        // the heap knob at the end of its ladder: the texture heap would be next
        st.values.insert(HEAP.into(), "256".into());
        let mut a = s("a", "2026-12-01T10:00:00", obs(60.0, 5.0, 0.5));
        let mut b = s("b", "2026-12-01T10:30:00", obs(60.0, 4.0, 0.5));
        a.card_mb = Some(8192);
        b.card_mb = Some(8192);
        assert_eq!(decide(&mut st, &[a.clone(), b.clone()], &k, "2026-12-01T11:00:00"), None);
        assert!(!st.values.contains_key(TEXHEAP));
        // the same on a 16 GB card: the step is taken
        a.card_mb = Some(16376);
        b.card_mb = Some(16376);
        let step = decide(&mut st, &[a, b], &k, "2026-12-01T11:00:00").unwrap();
        assert_eq!((step.knob.as_str(), step.to.as_deref()), (TEXHEAP, Some("128")));
    }

    #[test]
    fn ram_and_stutter_problems_pick_their_knobs() {
        let mut ram = obs(60.0, 0.5, 0.5);
        ram.commit_pct = Some(0.93);
        let mut st = State::default();
        let two = vec![s("a", "2026-12-01T10:00:00", ram.clone()), s("b", "2026-12-01T10:30:00", ram)];
        assert_eq!(decide(&mut st, &two, &knobs(), "2026-12-01T11:00:00").unwrap().to.as_deref(), Some("system"));
        let mut st = State::default();
        let stut = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 5.0, 0.5)), s("b", "2026-12-01T10:30:00", obs(60.0, 4.0, 0.5))];
        let step = decide(&mut st, &stut, &knobs(), "2026-12-01T11:00:00").unwrap();
        assert_eq!((step.knob.as_str(), step.to.as_deref()), (HEAP, Some("192")));
        // stutters with the card almost full: a bigger heap would make it worse, nothing
        let mut st = State::default();
        let full = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 5.0, 0.85)), s("b", "2026-12-01T10:30:00", obs(60.0, 4.0, 0.85))];
        assert_eq!(decide(&mut st, &full, &knobs(), "2026-12-01T11:00:00"), None);
    }

    #[test]
    fn switched_off_decides_nothing() {
        let mut st = State { enabled: false, ..Default::default() };
        let two = vec![s("a", "2026-12-01T10:00:00", obs(60.0, 0.5, 0.97)), s("b", "2026-12-01T10:30:00", obs(60.0, 0.5, 0.96))];
        assert_eq!(decide(&mut st, &two, &knobs(), "2026-12-01T11:00:00"), None);
        assert!(st.history.is_empty());
    }

    #[test]
    fn ladders_follow_the_card_and_the_console() {
        let mut k = knobs();
        assert_eq!(ladder(STREAM, &k), vec!["3000", "2500"], "Series S: under 3977");
        k.series_s = false;
        assert_eq!(ladder(STREAM, &k), vec!["5000", "4000"], "Series X: under 6236");
        k.card_mb = Some(8192);
        assert_eq!(ladder(STREAM, &k), vec!["2500"], "8 GB: a third is 2730, only 2500 under it");
        k.card_mb = Some(6144);
        assert!(ladder(STREAM, &k).is_empty(), "6 GB: 2048 already, no step above the floor");
        k.budget_mb = Some(7600);
        assert_eq!(ladder(RESERVE, &k), vec!["6144"]);
        k.budget_mb = Some(6000);
        assert!(ladder(RESERVE, &k).is_empty(), "under the floor: no reserve step");
        k.budget_mb = None;
        assert!(ladder(RESERVE, &k).is_empty(), "budget unknown: nothing");
    }

    fn summary(world: f64, sha: Option<&str>, at: &str) -> SessionSummary {
        SessionSummary {
            started_at: at.into(),
            duration_s: world,
            fps_avg: 60.0,
            fps_median: 60.0,
            low1_fps: 50.0,
            low01_fps: 40.0,
            stutters: 2,
            longest_ms: 90.0,
            exe_build: sha.map(|s| crate::build_id::BuildIdentity { sha256: Some(s.into()), ..serde_json::from_str(r#"{"kind":"native"}"#).unwrap() }),
            ..Default::default()
        }
    }

    #[test]
    fn short_games_unknown_builds_and_the_first_game_of_a_build_do_not_count() {
        let f = LogFacts::default();
        assert_eq!(seen_of("a", &summary(150.0, Some("A"), "x"), &f).skip, Some(Skip::Short), "under 3 minutes");
        assert_eq!(seen_of("a", &summary(179.9, Some("A"), "x"), &f).skip, Some(Skip::Short));
        assert_eq!(seen_of("a", &summary(180.0, Some("A"), "x"), &f).skip, None);
        assert_eq!(seen_of("a", &summary(600.0, None, "x"), &f).skip, Some(Skip::NoBuild));
        assert_eq!(seen_of("a", &summary(0.0, Some("A"), "x"), &f).skip, Some(Skip::Corrupt), "no world");
        let many = LogFacts { errors: MAX_ERRORS, ..Default::default() };
        assert_eq!(seen_of("a", &summary(600.0, Some("A"), "x"), &many).skip, Some(Skip::Errors));
        let mut seen = vec![
            seen_of("1", &summary(600.0, Some("A"), "2026-12-01T10:00:00"), &f),
            seen_of("2", &summary(600.0, Some("B"), "2026-12-01T11:00:00"), &f),
            seen_of("3", &summary(600.0, Some("B"), "2026-12-01T12:00:00"), &f),
        ];
        mark_first_of_build(&mut seen);
        assert_eq!(seen.iter().map(|s| s.skip).collect::<Vec<_>>(), vec![None, Some(Skip::FirstOfBuild), None], "the update's first game makes shaders");
        // a short first game of the new build does not finish the shaders: the next long one is still its first
        let mut short_first = vec![
            seen_of("1", &summary(600.0, Some("A"), "2026-12-01T10:00:00"), &f),
            seen_of("2", &summary(90.0, Some("B"), "2026-12-01T11:00:00"), &f),
            seen_of("3", &summary(600.0, Some("B"), "2026-12-01T12:00:00"), &f),
            seen_of("4", &summary(600.0, Some("B"), "2026-12-01T13:00:00"), &f),
        ];
        mark_first_of_build(&mut short_first);
        assert_eq!(short_first.iter().map(|s| s.skip).collect::<Vec<_>>(), vec![None, Some(Skip::FirstOfBuild), Some(Skip::FirstOfBuild), None]);
        // a session without a build in between does not hide the change
        let mut gap = vec![
            seen_of("1", &summary(600.0, Some("A"), "2026-12-01T10:00:00"), &f),
            Seen { id: "2".into(), started_at: "2026-12-01T10:30:00".into(), skip: Some(Skip::Missing), ..Default::default() },
            seen_of("3", &summary(600.0, Some("B"), "2026-12-01T11:00:00"), &f),
        ];
        mark_first_of_build(&mut gap);
        assert_eq!(gap[2].skip, Some(Skip::FirstOfBuild));
        // the update's game does not pair with the next one
        let mut st = State::default();
        for x in seen.iter_mut() {
            x.obs.vram_pct = Some(0.97);
            x.card_mb = Some(12288);
            x.budget_mb = Some(11340);
        }
        assert_eq!(decide(&mut st, &seen[1..], &knobs(), "2026-12-01T13:00:00"), None);
    }

    #[test]
    fn log_facts_read_the_memory_lines() {
        let log = "\
gpu            NVIDIA GeForce RTX 3060 (vendor 0x10de, device 0x2487), driver 32.0.16.2147 (NVIDIA 621.47), 12108 MB of its own memory, the system's budget for this process 11340 MB
2026-12-14T02:50:28.838368Z  INFO larp_gpu::host: 54.0 fps, 18.5 ms/frame (0.3 ms preparing), 1 draws/frame; dropped per frame: 0
2026-12-14T02:50:28.838497Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 673 MB of a budget of 11340 MB, the PC's shared with the card in use 359 MB of 15561 MB
2026-12-14T02:50:29.876994Z  INFO larp_gpu::pager: streamed memory: 58.9 MB of loaded textures' pages given up to the system since the process started
2026-12-14T02:50:31.000000Z  INFO larp_gpu::host: 50.0 fps, 20.0 ms/frame (0.6 ms preparing), 2140 draws/frame; dropped per frame: 0
2026-12-14T02:50:31.000100Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 900 MB of a budget of 11340 MB, the PC's shared with the card in use 1050 MB of 15561 MB
2026-12-14T02:50:33.900000Z  INFO larp_gpu::host: 48.0 fps, 20.8 ms/frame (0.6 ms preparing), 2300 draws/frame; dropped per frame: 0
2026-12-14T02:50:33.929763Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use \u{1b}[3m10803\u{1b}[0m MB of a budget of 11340 MB, the PC's shared with the card in use 2700 MB of 15561 MB
2026-12-14T02:51:00.000000Z  INFO larp_gpu::shadow: memory: process 4068 MB private and resident; process commit 9050 MB; system commit 36554 of 40594 MB
2026-12-14T02:51:01.000000Z ERROR larp_gpu::x: something
";
        let f = log_facts(log);
        assert_eq!(f.card_mb, Some(12108));
        assert_eq!(f.budget_mb, Some(11340));
        assert_eq!(f.vram_peak_mb, Some(10803));
        // from the first sample in the world (1050), not the loading screen's (359)
        assert_eq!(f.spill_mb, Some(1650.0));
        let loading_only = log.lines().take(4).collect::<Vec<_>>().join("\n");
        assert_eq!(log_facts(&loading_only).spill_mb, None, "no world yet: no spill");
        assert!((f.commit_pct.unwrap() - 36554.0 / 40594.0).abs() < 1e-9);
        assert_eq!(f.pager_mb, Some(58.9));
        assert_eq!(f.errors, 1);
        assert_eq!(log_facts("garbage \u{0} \u{ffff} no numbers"), LogFacts::default(), "a corrupt log says nothing");
    }

    #[test]
    fn collect_reads_missing_and_corrupt_folders_without_failing() {
        let root = std::env::temp_dir().join(format!("shieldsix-autotune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("20261201-100000")).unwrap();
        std::fs::create_dir_all(root.join("20261201-110000")).unwrap();
        std::fs::write(root.join("20261201-110000").join("play.log"), "\u{0}\u{1} not a log at all").unwrap();
        std::fs::write(root.join("20261201-110000").join("summary.json"), "{ corrupt").unwrap();
        std::fs::create_dir_all(root.join("20261201-120000")).unwrap();
        std::fs::write(root.join("20261201-120000").join("play.log"), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let seen = collect(&root);
        assert_eq!(seen.len(), 3);
        let by = |id: &str| seen.iter().find(|s| s.id == id).unwrap().skip;
        assert_eq!(by("20261201-100000"), Some(Skip::Missing));
        assert_eq!(by("20261201-110000"), Some(Skip::Corrupt));
        assert!(by("20261201-120000").is_some(), "an imported log has no recorded build");
        assert!(seen.iter().all(|s| s.skip.is_some()));
        let mut st = State::default();
        assert_eq!(decide(&mut st, &seen, &knobs(), "2026-12-01T13:00:00"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn state_file_corrupt_is_a_fresh_state() {
        let p = std::env::temp_dir().join(format!("shieldsix-autotune-state-{}.json", std::process::id()));
        std::fs::write(&p, "{ not json").unwrap();
        let st = load(&p);
        assert!(st.enabled && st.values.is_empty());
        let _ = std::fs::remove_file(&p);
        assert!(load(&p).enabled, "no file: switched on");
    }

    /// The kept sessions of this PC as the rules read them (local data, never in CI).
    #[test]
    #[ignore]
    fn real_sessions_of_this_pc() {
        for s in collect(&crate::sessions::root()) {
            println!("{} {:?} world {:.0}s fps {:.1} spm {:.2} vram {:?} spill {:?} commit {:?} errors {} problem {:?}", s.id, s.skip, s.world_s, s.obs.fps_avg, s.obs.stutters_pm, s.obs.vram_pct, s.obs.spill_mb, s.obs.commit_pct, s.obs.errors, problem_of(&s.obs));
        }
    }

    #[test]
    fn problems_of_a_game() {
        assert_eq!(problem_of(&obs(60.0, 0.5, 0.6)), None);
        assert_eq!(problem_of(&obs(60.0, 0.5, 0.93)), Some(Problem::Vram));
        let mut spill = obs(60.0, 0.5, 0.6);
        spill.spill_mb = Some(2000.0);
        assert_eq!(problem_of(&spill), Some(Problem::Vram), "spilled into the PC's memory");
        let mut ram = obs(60.0, 0.5, 0.6);
        ram.commit_pct = Some(0.90);
        assert_eq!(problem_of(&ram), None, "busy but not near the limit");
        ram.commit_pct = Some(0.95);
        assert_eq!(problem_of(&ram), Some(Problem::Ram));
        let mut long = obs(60.0, 0.5, 0.6);
        long.longest_ms = 1500.0;
        assert_eq!(problem_of(&long), None, "one long frame (a loading screen) is not a stuttering game");
        long.stutters_pm = 2.0;
        assert_eq!(problem_of(&long), Some(Problem::Stutter));
        assert_eq!(problem_of(&obs(60.0, 3.0, 0.6)), Some(Problem::Stutter));
    }

    #[test]
    fn worse_rules() {
        let base = obs(60.0, 1.0, 0.9);
        assert!(!worse(&base, &obs(56.0, 1.0, 0.9)), "within 8%");
        assert!(worse(&base, &obs(54.0, 1.0, 0.9)), "fps down 10%");
        assert!(worse(&base, &obs(60.0, 2.5, 0.9)), "stutters up");
        let mut low = obs(60.0, 1.0, 0.9);
        low.low1 = 40.0;
        assert!(worse(&base, &low), "1% low down");
    }
}
