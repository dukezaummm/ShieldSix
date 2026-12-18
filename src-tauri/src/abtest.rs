//! Comparar A/B: two kept sessions side by side (FPS, FPS on screen, 1% and 0.1% low, stutters a
//! minute, longest frame), the difference of B against A in %, a plain verdict ("B foi 6% mais
//! rápido") and the reasons the two games may not be comparable.
//!
//! The numbers ([`side_of`], [`compare`]) are pure, so the tests feed them synthetic sessions:
//! - stutters a minute and the longest frame leave out the first [`WARMUP_S`] in the world (the game
//!   makes its shaders there) when the session has [`2 x WARMUP_S`](WARMUP_S) or more;
//! - the verdict is the average FPS (the game's own frames): under [`TIE_PCT`] apart is a tie; the
//!   percentage is the faster against the slower ("B foi 6% mais rápido" = B / A = 1.06);
//! - not comparable: a session under [`MIN_S`] (2 min) or with no world, durations more than
//!   [`MAX_RATIO`] apart, the first game after an update (by the larp.exe's hash), different
//!   resolution, different quality settings, a quality setting changed during the game, different
//!   builds.
//!
//! "Testar um ajuste": the newest session is kept as A in `comparar-ab.json` (the launcher's own
//! folder); the next game with a world becomes B ([`after_session`], after the run is saved). The
//! player changes the setting in between. Everything stays on this PC: nothing is sent anywhere.

use crate::perf::{Session, SessionSummary, QUALITY_KEYS};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A session shorter than this in the world is too short to compare (2 minutes).
pub const MIN_S: f64 = 120.0;
/// Durations further apart than this (longer / shorter) are not comparable.
pub const MAX_RATIO: f64 = 2.5;
/// Seconds at the start of the world left out of stutters and the longest frame.
pub const WARMUP_S: f64 = 60.0;
/// Average FPS closer than this (in %) is a tie.
pub const TIE_PCT: f64 = 2.0;
/// A row whose two values are closer than this share (1%) has no better side.
const SAME: f64 = 0.01;
/// The plan file, in the launcher's own folder.
const FILE: &str = "comparar-ab.json";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    A,
    B,
}

/// One side's numbers.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Side {
    pub id: String,
    pub label: String,
    pub started_at: String,
    /// Seconds measured in the world.
    pub duration_s: f64,
    pub world: bool,
    pub fps_avg: Option<f64>,
    /// The FPS on screen: with frame generation the shown frames, without it the game's own.
    pub fps_screen: Option<f64>,
    /// Frame generation was on (the on-screen FPS counts generated frames).
    pub generated: bool,
    pub low1: Option<f64>,
    pub low01: Option<f64>,
    pub stutters_pm: Option<f64>,
    pub longest_ms: Option<f64>,
    /// The first [`WARMUP_S`] were left out of stutters and the longest frame.
    pub warmup_out: bool,
    pub resolution: Option<String>,
    pub build: Option<String>,
    /// The start variables this side's game really got where the two differ (`NAME=value`, `NAME=`
    /// when this side had none), read from its log: the side's own label, whatever it was called.
    /// Empty when the two agree or one log does not say.
    pub vars: Vec<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    FpsAvg,
    FpsScreen,
    Low1,
    Low01,
    StuttersPm,
    LongestMs,
}

impl Metric {
    const ALL: [Metric; 6] = [Metric::FpsAvg, Metric::FpsScreen, Metric::Low1, Metric::Low01, Metric::StuttersPm, Metric::LongestMs];
    fn lower_is_better(self) -> bool {
        matches!(self, Metric::StuttersPm | Metric::LongestMs)
    }
    /// The floor of the base of a relative difference (0 stutters against 0.05 is no 100%).
    fn eps(self) -> f64 {
        match self {
            Metric::StuttersPm => 0.1,
            Metric::LongestMs => 10.0,
            _ => 0.0,
        }
    }
    fn of(self, s: &Side) -> Option<f64> {
        match self {
            Metric::FpsAvg => s.fps_avg,
            Metric::FpsScreen => s.fps_screen,
            Metric::Low1 => s.low1,
            Metric::Low01 => s.low01,
            Metric::StuttersPm => s.stutters_pm,
            Metric::LongestMs => s.longest_ms,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub metric: Metric,
    pub a: Option<f64>,
    pub b: Option<f64>,
    /// B against A in %, signed by the value (+6 = B has 6% more; -50 = B has half).
    pub diff_pct: Option<f64>,
    pub lower_is_better: bool,
    /// The better side (None: no data on one side or under 1% apart).
    pub better: Option<Which>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Verdict {
    /// `who` was `pct`% faster (average FPS, the faster against the slower).
    Faster { who: Which, pct: f64 },
    /// Under [`TIE_PCT`] apart.
    Tie { pct: f64 },
    /// One side has no average FPS.
    NoData,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Warn {
    /// `side` is under [`MIN_S`] in the world.
    Short { side: Which, duration_s: f64 },
    /// `side` has no frames in the world.
    NoWorld { side: Which },
    /// One lasted `ratio` times the other.
    Duration { ratio: f64 },
    /// `side` is the first game after an update (the game was making its shaders).
    FirstAfterUpdate { side: Which },
    /// Different output resolution.
    Resolution { a: String, b: String },
    /// Different quality settings (the keys of [`QUALITY_KEYS`] but the resolution).
    Preset { keys: Vec<String> },
    /// A quality setting changed in the menu during `side`'s game.
    ChangedDuring { side: Which, keys: Vec<String> },
    /// Different larp.exe.
    Build,
    /// Different start variables (the names; each side's values are in [`Side::vars`]).
    Vars { keys: Vec<String> },
    /// Start variables set on one side only, or written differently, that still gave the game the
    /// same value (one side left it to LARP's default, which is that value): the two ran alike there.
    VarsSame { keys: Vec<String> },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Comparison {
    pub a: Side,
    pub b: Side,
    pub rows: Vec<Row>,
    pub verdict: Verdict,
    /// B had more steady frames (1% low) or fewer stutters than A, or the other way round, by enough
    /// to say (only when it tells something the verdict does not).
    pub steadier: Option<Which>,
    pub warnings: Vec<Warn>,
    /// No warning (a planned test's own quality change does not count).
    pub comparable: bool,
}

fn fin(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// One session's numbers for the comparison.
pub fn side_of(s: &Session) -> Side {
    let m = &s.summary;
    let world = !s.samples.is_empty() && m.fps_avg > 0.0;
    let dur = m.duration_s.max(0.0);
    let warmup_out = world && dur >= 2.0 * WARMUP_S;
    let mut stutters_pm = None;
    // 0: no presentation data at all (the parser sums from 0), not a "0 ms" frame
    let mut longest = (m.longest_ms > 0.0).then_some(m.longest_ms).and_then(fin);
    if world {
        if warmup_out {
            let n = s.stutter_times.iter().filter(|&&t| t >= WARMUP_S).count();
            stutters_pm = Some(n as f64 / ((dur - WARMUP_S) / 60.0));
            let after = s.samples.iter().filter(|x| x.t >= WARMUP_S).filter_map(|x| x.present_longest_ms).filter(|v| v.is_finite()).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))));
            if after.is_some() {
                longest = after;
            }
        } else {
            stutters_pm = Some(m.stutters as f64 / (dur / 60.0).max(1.0 / 60.0));
        }
    }
    let generated = m.out_fps_avg.is_some() || m.tech.frame_generator.is_some();
    let res = m.settings_effective.as_ref().and_then(|q| q.resolution.clone()).or_else(|| m.settings.as_ref().and_then(|q| q.resolution.clone()));
    Side {
        id: m.id.clone(),
        label: m.label.clone(),
        started_at: m.started_at.clone(),
        duration_s: dur,
        world,
        fps_avg: world.then_some(m.fps_avg).and_then(fin),
        fps_screen: if world { m.out_fps_avg.or(Some(m.fps_avg)).and_then(fin) } else { None },
        generated,
        low1: (world && m.low1_fps > 0.0).then_some(m.low1_fps).and_then(fin),
        low01: (world && m.low01_fps > 0.0).then_some(m.low01_fps).and_then(fin),
        stutters_pm: stutters_pm.and_then(fin).map(round2),
        longest_ms: if world { longest } else { None },
        warmup_out,
        resolution: res,
        build: m.exe_build.as_ref().and_then(|b| b.sha256.clone()).map(|s| s.to_ascii_uppercase()),
        vars: Vec::new(),
    }
}

/// `NAME=value` pairs of a summary's start variables (None: the log did not say).
fn vars_of(m: &SessionSummary) -> Option<Vec<(String, String)>> {
    let v = m.start_vars.as_ref()?;
    Some(v.iter().filter_map(|x| x.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

/// How the two sides' start variables differ.
#[derive(Debug, Default, PartialEq)]
pub struct VarsDiff {
    /// Each side's `NAME=value` for every name in `keys` and then `same` (`NAME=` when that side had none).
    pub a: Vec<String>,
    pub b: Vec<String>,
    /// The names whose value the game really got differs, in order.
    pub keys: Vec<String>,
    /// The names written differently that gave the game the same value (one side left it to a
    /// default that is that value, or `on` against `1`).
    pub same: Vec<String>,
}

/// The start variables that differ, by name in order, with what each side's game really ran with:
/// a variable left out counts as LARP's own default ([`crate::options::env_effective`]), so a side
/// without LARP_DEFER_LISTS (on by default) and one with LARP_DEFER_LISTS=1 ran alike. Empty when
/// one of the two logs does not say.
pub fn vars_diff(a: &SessionSummary, b: &SessionSummary) -> VarsDiff {
    vars_diff_with(a, b, &crate::options::env_effective)
}

/// [`vars_diff`] with the effective value of a variable (`name`, the value given) passed in.
fn vars_diff_with(a: &SessionSummary, b: &SessionSummary, effective: &dyn Fn(&str, Option<&str>) -> Option<String>) -> VarsDiff {
    let (Some(x), Some(y)) = (vars_of(a), vars_of(b)) else { return VarsDiff::default() };
    let get = |l: &[(String, String)], k: &str| l.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mut names: Vec<String> = x.iter().chain(y.iter()).map(|(k, _)| k.clone()).collect();
    names.sort();
    names.dedup();
    let (mut keys, mut same) = (Vec::new(), Vec::new());
    for k in names {
        let (gx, gy) = (get(&x, &k), get(&y, &k));
        if gx == gy {
            continue;
        }
        // unknown on either side (no default in words, not in the catalog): the written values decide
        let (ex, ey) = (effective(&k, gx.as_deref()), effective(&k, gy.as_deref()));
        if ex.is_some() && ex == ey {
            same.push(k);
        } else {
            keys.push(k);
        }
    }
    let side = |l: &[(String, String)]| keys.iter().chain(&same).map(|k| format!("{k}={}", get(l, k).unwrap_or_default())).collect();
    VarsDiff { a: side(&x), b: side(&y), keys, same }
}

fn row(metric: Metric, a: &Side, b: &Side) -> Row {
    let (va, vb) = (metric.of(a), metric.of(b));
    let lower = metric.lower_is_better();
    let mut diff_pct = None;
    let mut better = None;
    if let (Some(x), Some(y)) = (va, vb) {
        let base = x.abs().max(metric.eps());
        if base > 0.0 {
            diff_pct = Some(round2((y - x) / base * 100.0));
        }
        let spread = (y - x).abs() / x.abs().max(y.abs()).max(metric.eps()).max(1e-9);
        if spread >= SAME {
            better = Some(if (y < x) == lower { Which::B } else { Which::A });
        }
    }
    Row { metric, a: va, b: vb, diff_pct, lower_is_better: lower, better }
}

/// The verdict on the average FPS: the faster against the slower, a tie under [`TIE_PCT`].
pub fn verdict_of(a: Option<f64>, b: Option<f64>) -> Verdict {
    match (a, b) {
        (Some(x), Some(y)) if x > 0.0 && y > 0.0 => {
            let (who, pct) = if y >= x { (Which::B, (y / x - 1.0) * 100.0) } else { (Which::A, (x / y - 1.0) * 100.0) };
            if pct < TIE_PCT {
                Verdict::Tie { pct: round2(pct) }
            } else {
                Verdict::Faster { who, pct: round2(pct) }
            }
        }
        _ => Verdict::NoData,
    }
}

/// The side with steadier frames, when the 1% low (5% or more) and the stutters (0.5 a minute and
/// 25% or more) do not disagree and at least one of them says so.
fn steadier_of(rows: &[Row]) -> Option<Which> {
    let get = |m: Metric| rows.iter().find(|r| r.metric == m);
    let low = get(Metric::Low1).and_then(|r| {
        let d = r.diff_pct?;
        (d.abs() >= 5.0).then_some(if d > 0.0 { Which::B } else { Which::A })
    });
    let stut = get(Metric::StuttersPm).and_then(|r| {
        let (a, b) = (r.a?, r.b?);
        let hi = a.max(b);
        ((a - b).abs() >= 0.5 && (a - b).abs() / hi >= 0.25).then_some(if b < a { Which::B } else { Which::A })
    });
    match (low, stut) {
        (Some(x), Some(y)) if x != y => None,
        (x, y) => x.or(y),
    }
}

fn settings_of(m: &SessionSummary) -> Option<&crate::perf::QualitySettings> {
    m.settings_effective.as_ref().or(m.settings.as_ref())
}

/// The quality keys (not the resolution) that differ, when both summaries say their settings.
pub fn preset_diff(a: &SessionSummary, b: &SessionSummary) -> Vec<String> {
    let (Some(x), Some(y)) = (settings_of(a), settings_of(b)) else { return Vec::new() };
    QUALITY_KEYS.iter().filter(|k| **k != "resolution").filter(|k| x.get(k) != y.get(k)).map(|k| k.to_string()).collect()
}

fn changed_during(m: &SessionSummary) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in &m.settings_changes {
        if !out.contains(&c.key) {
            out.push(c.key.clone());
        }
    }
    out
}

/// Whether the session `id` is still a first game after an update: the sessions before it with the
/// same larp.exe were all short (under [`MIN_S`] in the world, not enough to make the shaders) and the
/// one before them (with a recorded build) ran another larp.exe. Unknown builds say nothing.
pub fn first_after_update(list: &[SessionSummary], id: &str) -> bool {
    let mut by_time: Vec<&SessionSummary> = list.iter().collect();
    by_time.sort_by(|a, b| a.started_at.cmp(&b.started_at).then(a.id.cmp(&b.id)));
    let Some(i) = by_time.iter().position(|s| s.id == id) else { return false };
    let sha = |s: &SessionSummary| s.exe_build.as_ref().and_then(|b| b.sha256.clone()).map(|v| v.to_ascii_uppercase());
    let Some(cur) = sha(by_time[i]) else { return false };
    for s in by_time[..i].iter().rev() {
        match sha(s) {
            None => continue,
            Some(p) if p == cur => {
                if s.duration_s >= MIN_S {
                    return false;
                }
            }
            Some(_) => return true,
        }
    }
    false
}

/// What the comparison needs beyond the two sessions.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ctx {
    pub a_first_after_update: bool,
    pub b_first_after_update: bool,
    /// The two games are a planned test ("Testar um ajuste"): a quality change between them is the
    /// point, not a reason they cannot be compared.
    pub planned: bool,
}

/// A side by side of two sessions, B against A.
pub fn compare(sa: &Session, sb: &Session, ctx: Ctx) -> Comparison {
    let (mut a, mut b) = (side_of(sa), side_of(sb));
    let vd = vars_diff(&sa.summary, &sb.summary);
    a.vars = vd.a;
    b.vars = vd.b;
    let rows: Vec<Row> = Metric::ALL.iter().map(|&m| row(m, &a, &b)).collect();
    let verdict = verdict_of(a.fps_avg, b.fps_avg);
    let steadier = steadier_of(&rows);
    let mut warnings = Vec::new();
    for (side, s, first) in [(Which::A, &a, ctx.a_first_after_update), (Which::B, &b, ctx.b_first_after_update)] {
        if !s.world {
            warnings.push(Warn::NoWorld { side });
        } else if s.duration_s < MIN_S {
            warnings.push(Warn::Short { side, duration_s: s.duration_s });
        }
        if first {
            warnings.push(Warn::FirstAfterUpdate { side });
        }
    }
    if a.world && b.world && a.duration_s > 0.0 && b.duration_s > 0.0 {
        let ratio = a.duration_s.max(b.duration_s) / a.duration_s.min(b.duration_s);
        if ratio > MAX_RATIO {
            warnings.push(Warn::Duration { ratio: round2(ratio) });
        }
    }
    if let (Some(ra), Some(rb)) = (&a.resolution, &b.resolution) {
        if ra != rb {
            warnings.push(Warn::Resolution { a: ra.clone(), b: rb.clone() });
        }
    }
    let keys = preset_diff(&sa.summary, &sb.summary);
    let preset = !keys.is_empty();
    if preset {
        warnings.push(Warn::Preset { keys });
    }
    for (side, m) in [(Which::A, &sa.summary), (Which::B, &sb.summary)] {
        let keys = changed_during(m);
        if !keys.is_empty() {
            warnings.push(Warn::ChangedDuring { side, keys });
        }
    }
    if let (Some(x), Some(y)) = (&a.build, &b.build) {
        if x != y {
            warnings.push(Warn::Build);
        }
    }
    if !vd.keys.is_empty() {
        warnings.push(Warn::Vars { keys: vd.keys });
    }
    if !vd.same.is_empty() {
        warnings.push(Warn::VarsSame { keys: vd.same });
    }
    // a planned test changes one thing on purpose: a quality setting or a start variable; a
    // variable that gave both games the same value is a note, not a difference
    let comparable = warnings
        .iter()
        .all(|w| matches!(w, Warn::VarsSame { .. }) || (ctx.planned && matches!(w, Warn::Preset { .. } | Warn::Vars { .. })));
    Comparison { a, b, rows, verdict, steadier, warnings, comparable }
}

/// Loads two kept sessions and compares them (the first-after-update check reads the list).
pub fn compare_in(root: &Path, a: &str, b: &str) -> Result<Comparison, String> {
    if a == b {
        return Err("Escolha duas sessões diferentes para comparar.".into());
    }
    let sa = crate::sessions::load_in(root, a)?;
    let sb = crate::sessions::load_in(root, b)?;
    let list = crate::sessions::list_in(root);
    let planned = load(&plan_path()).is_some_and(|p| p.a == a && p.b.as_deref() == Some(b));
    let ctx = Ctx { a_first_after_update: first_after_update(&list, a), b_first_after_update: first_after_update(&list, b), planned };
    Ok(compare(&sa, &sb, ctx))
}

// ------------------------------------------------------------------ "Testar um ajuste"

/// A planned test: A is kept, the next game becomes B.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Plan {
    pub a: String,
    /// Local "YYYY-MM-DDTHH:MM:SS" the test was started.
    pub at: String,
    /// The next game with a world (None: still waiting).
    #[serde(default)]
    pub b: Option<String>,
}

pub fn plan_path() -> PathBuf {
    crate::prefs::data_dir().join(FILE)
}

/// The plan on disk; a missing or corrupt file is no plan.
pub fn load(path: &Path) -> Option<Plan> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
}

fn save(path: &Path, p: &Plan) -> Result<(), String> {
    let t = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(path, t.as_bytes())
}

/// Starts a test: `a` (or the newest session with a world) is kept as A.
pub fn start_in(path: &Path, root: &Path, a: Option<&str>, now: &str) -> Result<Plan, String> {
    let list = crate::sessions::list_in(root);
    let a = match a {
        Some(id) => list.iter().find(|s| s.id == id).map(|s| s.id.clone()).ok_or("Essa sessão não foi encontrada.")?,
        None => list.first().map(|s| s.id.clone()).ok_or("Jogue uma partida antes: ela vira a sessão A.")?,
    };
    let p = Plan { a, at: now.to_string(), b: None };
    save(path, &p)?;
    Ok(p)
}

pub fn clear(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            eprintln!("comparar A/B: {e}");
            Err("Não deu para encerrar o teste agora. Tente de novo.".into())
        }
    }
}

/// The plan after a game was saved as `id` with or without a world: a waiting plan takes it as B.
pub fn take_b(p: &mut Plan, id: &str, world: bool) -> bool {
    if p.b.is_some() || !world || p.a == id {
        return false;
    }
    p.b = Some(id.to_string());
    true
}

/// After a game closed and was saved: the waiting test, if any, gets its B. Never fails the run.
pub fn after_session(path: &Path, root: &Path, id: &str) -> Option<Plan> {
    let mut p = load(path)?;
    let world = crate::sessions::load_in(root, id).map(|s| s.summary.duration_s > 0.0 && s.summary.fps_median > 0.0).unwrap_or(false);
    if take_b(&mut p, id, world) {
        save(path, &p).ok()?;
        return Some(p);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_id::{BuildIdentity, BuildKind};
    use crate::perf::{QualitySettings, Sample, SettingChange};

    fn sample(t: f64, longest: f64) -> Sample {
        Sample {
            t,
            clock: String::new(),
            fps: 30.0,
            ms_frame: 33.3,
            prep_ms: 5.0,
            draws: 3000,
            busy_pct: 50.0,
            present_median_ms: Some(33.0),
            present_p99_ms: Some(50.0),
            present_longest_ms: Some(longest),
            present_frames: Some(150),
            sleep_ms: None,
            vram_mb: None,
            out_fps: None,
        }
    }

    /// A session of `dur` seconds in the world at `fps`, stutters at `stut` (seconds from the world).
    fn sess(id: &str, dur: f64, fps: f64, low1: f64, stut: &[f64]) -> Session {
        let samples: Vec<Sample> = (0..(dur / 5.0) as usize).map(|i| sample(i as f64 * 5.0, if i == 0 { 900.0 } else { 80.0 })).collect();
        Session {
            summary: SessionSummary {
                id: id.into(),
                label: id.into(),
                started_at: format!("2026-12-1{}T20:00:00", id.len() % 10),
                duration_s: dur,
                fps_avg: fps,
                fps_median: fps,
                low1_fps: low1,
                low01_fps: low1 * 0.6,
                stutters: stut.len() as u32,
                longest_ms: 900.0,
                ..Default::default()
            },
            samples,
            stutter_times: stut.to_vec(),
        }
    }

    fn with_settings(mut s: Session, res: &str, mode: &str) -> Session {
        s.summary.settings = Some(QualitySettings { resolution: Some(res.into()), upscaler: Some("xess".into()), upscaler_mode: Some(mode.into()), ..Default::default() });
        s
    }

    fn build(sha: &str) -> Option<BuildIdentity> {
        Some(BuildIdentity { kind: BuildKind::Native, sha256: Some(sha.into()), ..Default::default() })
    }

    #[test]
    fn verdict_is_the_faster_against_the_slower_with_a_tie_band() {
        assert_eq!(verdict_of(Some(50.0), Some(53.0)), Verdict::Faster { who: Which::B, pct: 6.0 });
        assert_eq!(verdict_of(Some(53.0), Some(50.0)), Verdict::Faster { who: Which::A, pct: 6.0 });
        assert_eq!(verdict_of(Some(50.0), Some(50.5)), Verdict::Tie { pct: 1.0 });
        assert_eq!(verdict_of(Some(50.0), None), Verdict::NoData);
        assert_eq!(verdict_of(Some(0.0), Some(30.0)), Verdict::NoData);
    }

    #[test]
    fn rows_give_the_difference_of_b_against_a_and_the_better_side() {
        let a = sess("a", 600.0, 50.0, 40.0, &[10.0, 100.0, 200.0, 300.0, 400.0, 500.0]);
        let b = sess("b", 600.0, 53.0, 30.0, &[100.0, 200.0]);
        let c = compare(&a, &b, Ctx::default());
        let get = |m: Metric| c.rows.iter().find(|r| r.metric == m).unwrap().clone();
        let fps = get(Metric::FpsAvg);
        assert_eq!(fps.diff_pct, Some(6.0));
        assert_eq!(fps.better, Some(Which::B));
        let low = get(Metric::Low1);
        assert_eq!(low.diff_pct, Some(-25.0));
        assert_eq!(low.better, Some(Which::A));
        // the stutter at 10 s is in the warm-up: A has 5 in 9 minutes, B 2
        let st = get(Metric::StuttersPm);
        assert_eq!(st.a, Some(round2(5.0 / 9.0)));
        assert_eq!(st.b, Some(round2(2.0 / 9.0)));
        assert_eq!(st.better, Some(Which::B));
        assert!(st.lower_is_better);
        // the 900 ms frame of the first window is in the warm-up too
        assert_eq!(get(Metric::LongestMs).a, Some(80.0));
        assert_eq!(get(Metric::LongestMs).better, None);
        // without frame generation the FPS on screen is the game's own
        assert_eq!(get(Metric::FpsScreen).b, Some(53.0));
        assert!(!c.b.generated);
        assert_eq!(c.verdict, Verdict::Faster { who: Which::B, pct: 6.0 });
        // 1% low says A; 0.33 fewer stutters a minute is too little to say B: A is steadier
        assert_eq!(c.steadier, Some(Which::A));
        assert!(c.comparable, "{:?}", c.warnings);
    }

    #[test]
    fn short_sessions_keep_the_warm_up_and_the_whole_count() {
        let a = sess("a", 90.0, 40.0, 30.0, &[10.0, 20.0, 30.0]);
        let s = side_of(&a);
        assert!(!s.warmup_out);
        assert_eq!(s.stutters_pm, Some(2.0));
        assert_eq!(s.longest_ms, Some(900.0));
    }

    #[test]
    fn steadier_needs_a_clear_and_agreeing_difference() {
        let a = sess("a", 600.0, 50.0, 30.0, &[100.0, 150.0, 200.0, 250.0, 300.0, 350.0]);
        let b = sess("b", 600.0, 50.4, 33.0, &[100.0]);
        let c = compare(&a, &b, Ctx::default());
        assert!(matches!(c.verdict, Verdict::Tie { .. }));
        assert_eq!(c.steadier, Some(Which::B));
        let b2 = sess("b", 600.0, 50.4, 30.5, &[100.0, 150.0, 200.0, 250.0, 300.0, 350.0]);
        assert_eq!(compare(&a, &b2, Ctx::default()).steadier, None);
        // 1% low says A, far fewer stutters say B: no claim either way
        let b3 = sess("b", 600.0, 50.4, 27.0, &[100.0]);
        assert_eq!(compare(&a, &b3, Ctx::default()).steadier, None);
        // far fewer stutters on B and its 1% low a little worse (under 5%): B, and the screen's sentence
        // then cites only the stutters (AbResult), as the table marks the 1% low for A
        let b4 = sess("b", 600.0, 50.4, 29.4, &[100.0]);
        let c4 = compare(&a, &b4, Ctx::default());
        assert_eq!(c4.steadier, Some(Which::B));
        assert_eq!(c4.rows.iter().find(|r| r.metric == Metric::Low1).unwrap().better, Some(Which::A));
    }

    #[test]
    fn no_world_and_short_games_are_not_comparable() {
        let a = sess("a", 100.0, 40.0, 30.0, &[]);
        let mut b = sess("b", 300.0, 42.0, 31.0, &[]);
        b.samples.clear();
        let c = compare(&a, &b, Ctx::default());
        assert!(c.warnings.contains(&Warn::Short { side: Which::A, duration_s: 100.0 }));
        assert!(c.warnings.contains(&Warn::NoWorld { side: Which::B }));
        assert_eq!(c.verdict, Verdict::NoData);
        assert!(!c.comparable);
        // exactly 2 minutes is enough
        let a2 = sess("a", 120.0, 40.0, 30.0, &[]);
        let b2 = sess("b", 240.0, 41.0, 30.0, &[]);
        assert!(compare(&a2, &b2, Ctx::default()).comparable);
    }

    #[test]
    fn durations_far_apart_are_not_comparable() {
        let a = sess("a", 200.0, 40.0, 30.0, &[]);
        let b = sess("b", 600.0, 40.0, 30.0, &[]);
        let c = compare(&a, &b, Ctx::default());
        assert!(c.warnings.contains(&Warn::Duration { ratio: 3.0 }));
        let b2 = sess("b", 500.0, 40.0, 30.0, &[]);
        assert!(compare(&a, &b2, Ctx::default()).warnings.is_empty());
    }

    #[test]
    fn resolution_preset_and_menu_changes_are_reported() {
        let a = with_settings(sess("a", 600.0, 40.0, 30.0, &[]), "1920x1080", "performance");
        let b = with_settings(sess("b", 600.0, 44.0, 33.0, &[]), "2560x1440", "balanced");
        let c = compare(&a, &b, Ctx::default());
        assert!(c.warnings.contains(&Warn::Resolution { a: "1920x1080".into(), b: "2560x1440".into() }));
        assert!(c.warnings.contains(&Warn::Preset { keys: vec!["upscaler_mode".into()] }));
        assert!(!c.comparable);
        // a planned test changes a setting on purpose: that alone keeps them comparable
        let b2 = with_settings(sess("b", 600.0, 44.0, 33.0, &[]), "1920x1080", "balanced");
        let planned = compare(&a, &b2, Ctx { planned: true, ..Default::default() });
        assert_eq!(planned.warnings, vec![Warn::Preset { keys: vec!["upscaler_mode".into()] }]);
        assert!(planned.comparable);
        assert!(!compare(&a, &b2, Ctx::default()).comparable);
        // the effective settings win over the start's
        let mut b3 = b2.clone();
        b3.summary.settings_effective = a.summary.settings.clone();
        b3.summary.settings_changes = vec![SettingChange { key: "upscaler_mode".into(), from: "balanced".into(), to: "performance".into(), t: Some(30.0), clock: None }];
        let c3 = compare(&a, &b3, Ctx::default());
        assert_eq!(c3.warnings, vec![Warn::ChangedDuring { side: Which::B, keys: vec!["upscaler_mode".into()] }]);
        // an older summary without settings says nothing about the preset
        let old = sess("b", 600.0, 44.0, 33.0, &[]);
        assert!(compare(&a, &old, Ctx::default()).warnings.is_empty());
    }

    #[test]
    fn start_variables_really_passed_label_each_side() {
        let with = |id: &str, vars: Option<&[&str]>| {
            let mut s = sess(id, 600.0, 40.0, 30.0, &[]);
            s.summary.start_vars = vars.map(|v| v.iter().map(|x| x.to_string()).collect());
            s
        };
        // switched off on one side: a real difference, each side says what its game got
        let a = with("defer-on", Some(&["LARP_DEFER_LISTS=1", "LARP_FRAME_RATE=120"]));
        let b = with("defer-off", Some(&["LARP_DEFER_LISTS=0", "LARP_FRAME_RATE=120"]));
        let c = compare(&a, &b, Ctx::default());
        assert_eq!(c.a.vars, ["LARP_DEFER_LISTS=1"]);
        assert_eq!(c.b.vars, ["LARP_DEFER_LISTS=0"]);
        assert_eq!(c.warnings, vec![Warn::Vars { keys: vec!["LARP_DEFER_LISTS".into()] }]);
        assert!(!c.comparable);
        assert!(compare(&a, &b, Ctx { planned: true, ..Default::default() }).comparable);
        // the "OFF" game run without the variable: LARP's default is on, so both ran with the lists
        // deferred; a note that they got the same, not the planned change
        let unset = with("defer-unset", Some(&["LARP_FRAME_RATE=120"]));
        let c = compare(&a, &unset, Ctx { planned: true, ..Default::default() });
        assert_eq!(c.warnings, vec![Warn::VarsSame { keys: vec!["LARP_DEFER_LISTS".into()] }]);
        assert_eq!((c.a.vars.as_slice(), c.b.vars.as_slice()), (&["LARP_DEFER_LISTS=1".to_string()][..], &["LARP_DEFER_LISTS=".to_string()][..]));
        assert!(c.comparable && compare(&a, &unset, Ctx::default()).comparable);
        let d = vars_diff(&a.summary, &unset.summary);
        assert!(d.keys.is_empty() && d.same == ["LARP_DEFER_LISTS"]);
        // `on` reads as 1 for a switch; an off-by-default switch left out is 0
        let on = with("on", Some(&["LARP_DEFER_LISTS=on", "LARP_FRAME_RATE=120"]));
        assert_eq!(vars_diff(&a.summary, &on.summary).same, ["LARP_DEFER_LISTS"]);
        let int8 = vars_diff(&with("p", Some(&["LARP_DLSS_INT8_FG=0"])).summary, &with("q", Some(&[])).summary);
        assert!(int8.keys.is_empty() && int8.same == ["LARP_DLSS_INT8_FG"]);
        // a variable whose default is no one value (by the card), or not in the catalog: as written
        let pack = vars_diff(&with("r", Some(&["LARP_PACK_COPIES=1"])).summary, &with("s", Some(&[])).summary);
        assert_eq!(pack.keys, ["LARP_PACK_COPIES"]);
        let odd = vars_diff(&with("t", Some(&["LARP_NOT_A_THING=1"])).summary, &with("u", Some(&[])).summary);
        assert_eq!(odd.keys, ["LARP_NOT_A_THING"]);
        // the same variables, or a log that does not say: nothing
        let same = compare(&a, &with("x", Some(&["LARP_FRAME_RATE=120", "LARP_DEFER_LISTS=1"])), Ctx::default());
        assert!(same.warnings.is_empty() && same.a.vars.is_empty());
        assert!(compare(&a, &with("y", None), Ctx::default()).warnings.is_empty());
        // a value changed
        let d = vars_diff(&a.summary, &with("z", Some(&["LARP_DEFER_LISTS=auto", "LARP_FRAME_RATE=120"])).summary);
        assert_eq!(d.keys, ["LARP_DEFER_LISTS"]);
        assert_eq!((d.a, d.b), (vec!["LARP_DEFER_LISTS=1".to_string()], vec!["LARP_DEFER_LISTS=auto".to_string()]));
        // the lookup passed in: no default known means the written values decide
        let none = vars_diff_with(&a.summary, &unset.summary, &|_, g| g.map(str::to_string));
        assert_eq!(none.keys, ["LARP_DEFER_LISTS"]);
    }

    #[test]
    fn first_game_after_an_update_by_the_exe_hash() {
        let mk = |id: &str, at: &str, sha: Option<&str>| SessionSummary { id: id.into(), started_at: at.into(), duration_s: 600.0, exe_build: sha.and_then(build), ..Default::default() };
        let list = vec![
            mk("s4", "2026-12-04T20:00:00", Some("bbb")),
            mk("s1", "2026-12-01T20:00:00", Some("aaa")),
            mk("s2", "2026-12-02T20:00:00", None),
            mk("s3", "2026-12-03T20:00:00", Some("BBB")),
        ];
        assert!(!first_after_update(&list, "s1"), "the oldest has nothing before it");
        assert!(!first_after_update(&list, "s2"), "an unknown build says nothing");
        assert!(first_after_update(&list, "s3"), "skips the unknown one to the last known build");
        assert!(!first_after_update(&list, "s4"), "same hash, any case");
        assert!(!first_after_update(&list, "nope"));
        // a short first game of the new build did not make the shaders: the next one is still the first
        let mut short = list.clone();
        short.iter_mut().find(|s| s.id == "s3").unwrap().duration_s = 60.0;
        assert!(first_after_update(&short, "s4"), "the short one before it does not count");
        let a = sess("a", 600.0, 40.0, 30.0, &[]);
        let b = sess("b", 600.0, 40.0, 30.0, &[]);
        let c = compare(&a, &b, Ctx { b_first_after_update: true, ..Default::default() });
        assert_eq!(c.warnings, vec![Warn::FirstAfterUpdate { side: Which::B }]);
    }

    #[test]
    fn different_builds_are_reported() {
        let mut a = sess("a", 600.0, 40.0, 30.0, &[]);
        let mut b = sess("b", 600.0, 40.0, 30.0, &[]);
        a.summary.exe_build = build("aaa");
        b.summary.exe_build = build("AAA");
        assert!(compare(&a, &b, Ctx::default()).comparable);
        b.summary.exe_build = build("ccc");
        assert_eq!(compare(&a, &b, Ctx::default()).warnings, vec![Warn::Build]);
    }

    #[test]
    fn frame_generation_shows_the_frames_on_screen() {
        let mut a = sess("a", 600.0, 40.0, 30.0, &[]);
        a.summary.out_fps_avg = Some(80.0);
        let s = side_of(&a);
        assert!(s.generated);
        assert_eq!(s.fps_screen, Some(80.0));
        assert_eq!(s.fps_avg, Some(40.0));
    }

    #[test]
    fn a_waiting_test_takes_the_next_game_with_a_world_as_b() {
        let mut p = Plan { a: "s1".into(), at: "2026-12-14T10:00:00".into(), b: None };
        assert!(!take_b(&mut p, "s1", true), "A itself is not B");
        assert!(!take_b(&mut p, "s2", false), "a menu-only run is not B");
        assert!(take_b(&mut p, "s3", true));
        assert_eq!(p.b.as_deref(), Some("s3"));
        assert!(!take_b(&mut p, "s4", true), "B is kept once taken");
    }

    #[test]
    fn plan_file_round_trip_and_corrupt_file() {
        let d = std::env::temp_dir().join(format!("shieldsix-abtest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join(FILE);
        assert_eq!(load(&path), None);
        let p = Plan { a: "s1".into(), at: "2026-12-14T10:00:00".into(), b: Some("s2".into()) };
        save(&path, &p).unwrap();
        assert_eq!(load(&path), Some(p));
        std::fs::write(&path, "{nope").unwrap();
        assert_eq!(load(&path), None);
        clear(&path).unwrap();
        clear(&path).unwrap();
        assert!(!path.exists());
        // starting with no sessions at all says what to do
        let root = d.join("sessions");
        std::fs::create_dir_all(&root).unwrap();
        assert!(start_in(&path, &root, None, "x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
