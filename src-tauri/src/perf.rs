//! play.log parser and session summary. Pure: no file access, no clock; the
//! caller hands in the text, the local UTC offset and the unlocker status.
//!
//! LarpCity writes one window about every 5 s, in this order (UTC stamps,
//! ANSI colours around the level, target and field names):
//!   times between presents over N frames: shortest .., median M, 95th .., 99th P, longest L; ...
//!   F fps, MS ms/frame (PREP ms preparing: ...), D draws/frame; ...; the card about B% busy
//!     card memory, the system's count: the card's own in use V MB of a budget ...
//!     Reflex: N sleeps before a game tick since the last line, S ms on average, the longest .. ms
//! The session numbers (frame times, percentiles, stutters) are computed in
//! [`analyze`].

use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

/// A window counts as "in the world" from this many draws a frame on.
pub const WORLD_DRAWS: u32 = 500;
/// A frame longer than this is a stutter.
pub const STUTTER_MS: f64 = 100.0;
/// Bumped whenever the summary changes meaning, so cached summaries are redone
/// (sessions::load_in parses the kept play.log again, keeping label and build).
/// 3: quality settings at the start, the menu's changes and the effective ones.
/// 4: the 1% low counts each window's slower half (tail_frame_ms), not only its two slowest.
pub const PARSER_VERSION: u32 = 4;

// ------------------------------------------------------------------ types

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub clock: String,
    pub fps: f64,
    pub ms_frame: f64,
    pub prep_ms: f64,
    pub draws: u32,
    pub busy_pct: f64,
    pub present_median_ms: Option<f64>,
    pub present_p99_ms: Option<f64>,
    pub present_longest_ms: Option<f64>,
    pub present_frames: Option<u32>,
    pub sleep_ms: Option<f64>,
    pub vram_mb: Option<u32>,
    pub out_fps: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Tech {
    pub upscaler: Option<String>,
    pub frame_generator: Option<String>,
    pub recording_threads: Option<u32>,
}

/// The quality settings of a run, as settings.ini (and the environment) gave them.
/// None: not in the log (the title's or LARP's default).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct QualitySettings {
    pub resolution: Option<String>,
    pub upscaler: Option<String>,
    pub upscaler_mode: Option<String>,
    pub frame_generation: Option<String>,
    pub reflex: Option<String>,
    pub object_detail_distance: Option<String>,
    pub frame_rate: Option<String>,
    pub texture_detail: Option<String>,
}

/// The keys of [`QualitySettings`], in its order.
pub const QUALITY_KEYS: [&str; 8] =
    ["resolution", "upscaler", "upscaler_mode", "frame_generation", "reflex", "object_detail_distance", "frame_rate", "texture_detail"];

impl QualitySettings {
    fn slot(&mut self, key: &str) -> Option<&mut Option<String>> {
        Some(match key {
            "resolution" => &mut self.resolution,
            "upscaler" => &mut self.upscaler,
            "upscaler_mode" => &mut self.upscaler_mode,
            "frame_generation" => &mut self.frame_generation,
            "reflex" => &mut self.reflex,
            "object_detail_distance" => &mut self.object_detail_distance,
            "frame_rate" => &mut self.frame_rate,
            "texture_detail" => &mut self.texture_detail,
            _ => return None,
        })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        match key {
            "resolution" => self.resolution.as_deref(),
            "upscaler" => self.upscaler.as_deref(),
            "upscaler_mode" => self.upscaler_mode.as_deref(),
            "frame_generation" => self.frame_generation.as_deref(),
            "reflex" => self.reflex.as_deref(),
            "object_detail_distance" => self.object_detail_distance.as_deref(),
            "frame_rate" => self.frame_rate.as_deref(),
            "texture_detail" => self.texture_detail.as_deref(),
            _ => None,
        }
    }

    fn set(&mut self, key: &str, v: Option<String>) {
        if let Some(s) = self.slot(key) {
            *s = v;
        }
    }

    fn is_empty(&self) -> bool {
        QUALITY_KEYS.iter().all(|k| self.get(k).is_none())
    }
}

/// One change of a quality setting during the run (the layer's menu).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SettingChange {
    pub key: String,
    pub from: String,
    pub to: String,
    /// Seconds from the first window in the world (the samples' `t`; below 0: before it).
    /// None: the log does not say when (the menu's lines carry no time stamp).
    pub t: Option<f64>,
    /// Local HH:MM:SS, when known.
    pub clock: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct XessSr {
    pub executed: u64,
    pub failed: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Xefg {
    pub ok: bool,
    pub reason: Option<String>,
    pub per_present: Option<f64>,
    pub failed: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Xell {
    pub active: bool,
    pub sleep_avg_ms: Option<f64>,
    pub reports_ok: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct SessionSummary {
    pub id: String,
    pub label: String,
    pub started_at: String,
    pub duration_s: f64,
    pub build: Option<String>,
    pub tech: Tech,
    pub fps_avg: f64,
    pub fps_median: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub out_fps_avg: Option<f64>,
    pub stutters: u32,
    pub longest_ms: f64,
    pub prep_ms_median: f64,
    pub draws_median: f64,
    pub vram_max_mb: Option<u32>,
    pub sleep_ms_median: Option<f64>,
    pub xess_sr: Option<XessSr>,
    pub xefg: Option<Xefg>,
    pub xell: Option<Xell>,
    pub dstorage: Option<String>,
    pub notes: Vec<String>,
    /// The larp.exe of the run by its hash (sha256, short, kind, label), recorded when the launcher
    /// started it. None: an older session or an imported log ("build não registrada").
    #[serde(default)]
    pub exe_build: Option<crate::build_id::BuildIdentity>,
    /// The quality settings at the start of the run (settings.ini, then the environment's).
    /// None: an older summary or a log without the settings line.
    #[serde(default)]
    pub settings: Option<QualitySettings>,
    /// The quality settings changed in the layer's menu during the run, in order.
    #[serde(default)]
    pub settings_changes: Vec<SettingChange>,
    /// Each setting as it stood for most of the time in the world. A key changed at an
    /// unknown time is None here (it cannot be told); unchanged keys repeat the start's.
    #[serde(default)]
    pub settings_effective: Option<QualitySettings>,
    /// The real time played, in seconds: from the launcher opening the game to the game closing
    /// (recorded when the run is saved). None: an older session or an imported log; the screens
    /// fall back to `duration_s` (the measured windows).
    #[serde(default)]
    pub played_s: Option<f64>,
    /// The start variables the build says it got (its "launch" line), `NAME=value` in its order,
    /// folders left out. What really reached the game, whatever a session or folder is called.
    /// None: an older summary or a log without the line.
    #[serde(default)]
    pub start_vars: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Session {
    pub summary: SessionSummary,
    pub samples: Vec<Sample>,
    pub stutter_times: Vec<f64>,
}

/// What the MFG Unlocker's `RTXMFG-Universal.status.json` says at the end of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct UnlockerStatus {
    pub generating: bool,
    pub state: String,
    pub output_fps_milli: u64,
    pub base_fps_milli: u64,
}

impl UnlockerStatus {
    /// Frames on screen for each frame of the game, when the unlocker was generating.
    pub fn multiplier(&self) -> Option<f64> {
        if self.generating && self.state == "active" && self.base_fps_milli > 0 && self.output_fps_milli > self.base_fps_milli {
            Some(self.output_fps_milli as f64 / self.base_fps_milli as f64)
        } else {
            None
        }
    }
}

pub fn parse_unlocker_status(text: &str) -> Option<UnlockerStatus> {
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    Some(UnlockerStatus {
        generating: v.get("xemfgGenerating")?.as_bool()?,
        state: v.get("xemfgState").and_then(|s| s.as_str()).unwrap_or("").to_string(),
        output_fps_milli: v.get("xemfgOutputFpsMilli")?.as_u64()?,
        base_fps_milli: v.get("xemfgBaseFpsMilli")?.as_u64()?,
    })
}

// ------------------------------------------------------------------ text helpers

/// Removes ANSI escape sequences (CSI `ESC [ ... final`, and a lone ESC).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn is_num_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

/// The number right after `key` (spaces skipped).
fn num_after(s: &str, key: &str) -> Option<f64> {
    let i = s.find(key)? + key.len();
    lead_num(&s[i..])
}

fn lead_num(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let end = s.char_indices().find(|&(i, c)| !(is_num_char(c) || (i == 0 && c == '-'))).map(|(i, _)| i).unwrap_or(s.len());
    s[..end].trim_end_matches('.').parse().ok()
}

/// The number right before `key` (spaces skipped).
fn num_before(s: &str, key: &str) -> Option<f64> {
    let i = s.find(key)?;
    let head = s[..i].trim_end();
    let start = head.char_indices().rev().take_while(|&(_, c)| is_num_char(c)).last().map(|(i, _)| i)?;
    head[start..].parse().ok()
}

/// The `key=value` value (up to a comma, space or semicolon) after `key=`.
fn kv(s: &str, key: &str) -> Option<String> {
    let rest = after_key(s, key)?;
    let end = rest.find([',', ' ', ';']).unwrap_or(rest.len());
    let v = rest[..end].trim_matches('"').to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// The text after a whole `key=` (not the tail of a longer key, as `frame_upscaler=`).
fn after_key<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=");
    let mut from = 0;
    while let Some(rel) = s[from..].find(&pat) {
        let i = from + rel;
        let ok = i == 0 || !s[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if ok {
            return Some(&s[i + pat.len()..]);
        }
        from = i + pat.len();
    }
    None
}

/// A `key=value` value that may be quoted with spaces (`upscaler="the title's own"`).
fn kv_quoted(s: &str, key: &str) -> Option<String> {
    let rest = after_key(s, key)?;
    let v = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next().unwrap_or(""),
        None => rest.split([' ', ',']).next().unwrap_or(""),
    };
    (!v.is_empty()).then(|| v.to_string())
}

/// `key=value` pairs of a list joined by ", " (a value may hold spaces, as
/// "ultra quality", or a ", " of its own: a piece without `=` goes on the value before it).
fn kv_list(s: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for piece in s.split(", ") {
        match piece.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') => {
                out.push((k.to_string(), v.trim().trim_matches('"').to_string()));
            }
            _ => {
                if let Some(last) = out.last_mut() {
                    last.1.push_str(", ");
                    last.1.push_str(piece);
                }
            }
        }
    }
    out
}

/// The quality settings of the "N of M options set: ...; fixed by the environment: ..." line.
fn options_set(line: &str) -> QualitySettings {
    let mut q = QualitySettings::default();
    let Some(i) = line.find("options set:") else { return q };
    let rest = &line[i + "options set:".len()..];
    let (ini, env) = match rest.find("; fixed by the environment:") {
        Some(j) => (&rest[..j], Some(&rest[j + "; fixed by the environment:".len()..])),
        None => (rest, None),
    };
    for (k, v) in kv_list(ini.trim().trim_end_matches(';')) {
        q.set(&k, Some(v).filter(|v| !v.is_empty()));
    }
    if let Some(env) = env {
        // "frame_rate=60 (LARP_FRAME_RATE), reflex=off (LARP_REFLEX)": the value before the name.
        for (k, v) in kv_list(env.trim().trim_end_matches(';')) {
            let v = v.split(" (").next().unwrap_or("").trim().to_string();
            if !v.is_empty() {
                q.set(&k, Some(v));
            }
        }
    }
    q
}

/// The start variables of the build's "launch" line: "launch         {options}; {variables}", as in
/// "launch         no --console (...) --execute 1 arguments for the title; LARP_CACHE_DIR=<path>
/// LARP_DEFER_LISTS=1 ..." or "launch         no option; no LARP_* variable set" (the options never
/// hold a ';'). `NAME=value` in the line's order, the folders (`<path>`) left out; empty when none
/// was set. None for any other line.
fn launch_vars(line: &str) -> Option<Vec<String>> {
    let rest = line.strip_prefix("launch ")?;
    let (_, vars) = rest.split_once("; ")?;
    Some(
        vars.split_whitespace()
            .filter(|t| t.starts_with("LARP_") && t.contains('=') && !t.ends_with("=<path>"))
            .map(str::to_string)
            .collect(),
    )
}

/// A menu change: "settings       menu: upscaler_mode balanced -> quality, at the title's frame
/// reset, ...; written to ...". None for other lines, and for a change left for the next start.
fn menu_change(line: &str) -> Option<(String, String, String)> {
    let rest = line.strip_prefix("settings")?.trim_start().strip_prefix("menu: ")?;
    let (key, rest) = rest.split_once(' ')?;
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return None;
    }
    let (from, rest) = rest.split_once(" -> ")?;
    let (to, when) = rest.split_once(", at ")?;
    if when.starts_with("the next start") {
        return None;
    }
    Some((key.to_string(), from.trim().to_string(), to.trim().to_string()))
}

/// The upscaler mode of a render scale (LARP's one table for every upscaler).
fn mode_of_scale(scale: f64) -> Option<&'static str> {
    const MODES: [(&str, f64); 6] = [
        ("native", 1.0),
        ("ultra quality", 0.77),
        ("quality", 2.0 / 3.0),
        ("balanced", 0.58),
        ("performance", 0.5),
        ("ultra performance", 1.0 / 3.0),
    ];
    MODES.iter().find(|(_, s)| (scale - s).abs() < 0.02).map(|(m, _)| *m)
}

/// The settings' name of an upscaler as the frame reset line names it.
fn upscaler_key(name: &str) -> String {
    match name {
        "the title's own" => "off".into(),
        "DittoSR" => "dittosr".into(),
        n => n.to_ascii_lowercase(),
    }
}

/// The UTC time stamp a tracing line starts with: `2026-12-09T09:11:46.310043Z`.
pub fn line_time(line: &str) -> Option<DateTime<Utc>> {
    let head = line.get(..40).unwrap_or(line);
    let z = head.find('Z')?;
    if z < 19 {
        return None;
    }
    let n = NaiveDateTime::parse_from_str(&head[..z], "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    Some(n.and_utc())
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn median(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    Some(if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 })
}

/// The `k`-th largest value (1-based; `k` clamped to the list).
fn kth_largest(mut v: Vec<f64>, k: usize) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| b.total_cmp(a));
    Some(v[k.clamp(1, v.len()) - 1])
}

/// The session's frame times at its 1% and 0.1% slowest, estimated from the
/// windows (each gives its frame count n, its 99th percentile and its longest).
/// N = the windows' frames summed.
/// - 0.1%: the k-th largest of the windows' longest frames, k = ceil(N / 1000).
/// - 1%: each window's slower half stands in for it (its longest once, the
///   rest of its slowest ceil(n / 100) at its 99th percentile, the others down
///   to half of its frames at its median); the k-th largest of all of them,
///   k = ceil(N / 100).
///
/// Every stand-in is a real frame of its window or a lower bound of one, so
/// both are lower bounds of the true times (the lows read a little high), and
/// one long frame weighs as one frame, not as a whole window. A slow window
/// weighs with all its slow frames: with only its two slowest standing in,
/// k reached into the ordinary windows and the 1% low read almost the average.
pub fn tail_frame_ms(samples: &[Sample]) -> (Option<f64>, Option<f64>) {
    let wins: Vec<(u64, f64, f64, Option<f64>)> = samples
        .iter()
        .filter_map(|s| Some((s.present_frames.filter(|&n| n > 0)? as u64, s.present_p99_ms?, s.present_longest_ms?, s.present_median_ms)))
        .collect();
    let total: u64 = wins.iter().map(|w| w.0).sum();
    if total == 0 {
        return (None, None);
    }
    // (frame time, how many frames it stands in for)
    let mut slowest: Vec<(f64, u64)> = Vec::new();
    for &(n, p99, longest, med) in &wins {
        let tail = n.div_ceil(100);
        slowest.push((longest, 1));
        slowest.push((p99, tail - 1));
        if let Some(m) = med.filter(|m| *m > 0.0) {
            slowest.push((m.min(p99), (n / 2).saturating_sub(tail)));
        }
    }
    let longest: Vec<f64> = wins.iter().map(|w| w.2).collect();
    (kth_largest_weighted(slowest, total.div_ceil(100)), kth_largest(longest, total.div_ceil(1000) as usize))
}

/// The `k`-th largest of values each counted `n` times (1-based; `k` clamped to the count).
fn kth_largest_weighted(mut v: Vec<(f64, u64)>, k: u64) -> Option<f64> {
    v.retain(|w| w.1 > 0);
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen = 0;
    for &(x, n) in &v {
        seen += n;
        if seen >= k.max(1) {
            return Some(x);
        }
    }
    v.last().map(|w| w.0)
}

// ------------------------------------------------------------------ the parser

#[derive(Clone, Debug)]
struct Raw {
    ts: Option<DateTime<Utc>>,
    s: Sample,
}

/// Seconds one window covers: its frames over its frame rate, or 5 s.
pub fn window_secs(s: &Sample) -> f64 {
    match s.present_frames {
        Some(f) if f > 0 && s.fps > 0.0 => f as f64 / s.fps,
        _ => 5.0,
    }
}

/// Fed line by line (whole file, or the new tail of a live one).
#[derive(Clone, Debug)]
pub struct LogParser {
    offset: FixedOffset,
    raws: Vec<Raw>,
    pending_present: Option<(u32, f64, f64, f64)>,
    pending_xell_sleep: Option<f64>,
    first_ts: Option<DateTime<Utc>>,
    lines: usize,
    stutter_lines: Vec<Option<DateTime<Utc>>>,
    build: Option<String>,
    set_upscaler: Option<String>,
    set_frame_generation: Option<String>,
    set_frame_generator: Option<String>,
    xess_context: bool,
    xess_seen: bool,
    xess_executed: u64,
    xess_failed: u64,
    dstorage: Option<String>,
    dstorage_entries: Option<u64>,
    dstorage_emptied_mb: Option<u64>,
    recording_threads: Option<u32>,
    unlocker_loaded: bool,
    xefg_seen: bool,
    xefg_swap_chain: bool,
    xefg_reason: Option<String>,
    xefg_per_present_now: Option<f64>,
    xefg_per_present: Vec<f64>,
    xefg_failed: u64,
    xell_seen: bool,
    xell_sleeps: f64,
    xell_slept_ms: f64,
    xell_reports: Option<bool>,
    /// The "options set" line's settings (None: no such line).
    start_settings: Option<QualitySettings>,
    /// The menu's changes (key, from, to), in the order written; no time stamp.
    menu_changes: Vec<(String, String, String)>,
    /// What each frame reset took (stamped): upscaler and mode.
    resets: Vec<ResetTaken>,
    /// The first "launch" line's start variables (None: no such line).
    start_vars: Option<Vec<String>>,
}

/// A frame reset's stamped line: when, the upscaler and the mode it took.
type ResetTaken = (Option<DateTime<Utc>>, Option<String>, Option<String>);

impl LogParser {
    pub fn new(offset: FixedOffset) -> Self {
        LogParser {
            offset,
            raws: Vec::new(),
            pending_present: None,
            pending_xell_sleep: None,
            first_ts: None,
            lines: 0,
            stutter_lines: Vec::new(),
            build: None,
            set_upscaler: None,
            set_frame_generation: None,
            set_frame_generator: None,
            xess_context: false,
            xess_seen: false,
            xess_executed: 0,
            xess_failed: 0,
            dstorage: None,
            dstorage_entries: None,
            dstorage_emptied_mb: None,
            recording_threads: None,
            unlocker_loaded: false,
            xefg_seen: false,
            xefg_swap_chain: false,
            xefg_reason: None,
            xefg_per_present_now: None,
            xefg_per_present: Vec::new(),
            xefg_failed: 0,
            xell_seen: false,
            xell_sleeps: 0.0,
            xell_slept_ms: 0.0,
            xell_reports: None,
            start_settings: None,
            menu_changes: Vec::new(),
            resets: Vec::new(),
            start_vars: None,
        }
    }

    pub fn feed_text(&mut self, text: &str) {
        for line in text.lines() {
            self.feed_line(line);
        }
    }

    pub fn feed_line(&mut self, raw_line: &str) {
        let line = strip_ansi(raw_line);
        let line = line.trim_end_matches('\r');
        self.lines += 1;
        let ts = line_time(line);
        if self.first_ts.is_none() {
            self.first_ts = ts;
        }
        if self.lines == 1 || (self.build.is_none() && !line.starts_with(|c: char| c.is_ascii_digit())) {
            // First line: "larp           build v1.3.0-duke (release line ...), commit ..."
            // the ShieldSix build (lot U) also writes "ShieldSix game build <name>"; the header above stays
            let rest = line.strip_prefix("larp").or_else(|| line.strip_prefix("ShieldSix game"));
            if let Some(rest) = rest {
                if let Some(b) = rest.trim_start().strip_prefix("build ") {
                    let v = b.split([' ', ',']).next().unwrap_or("").trim();
                    if !v.is_empty() {
                        self.build = Some(v.to_string());
                    }
                }
            }
        }
        if self.start_vars.is_none() {
            if let Some(v) = launch_vars(line) {
                self.start_vars = Some(v);
                return;
            }
        }
        if line.contains("times between presents over ") {
            let frames = num_after(line, "times between presents over ").map(|f| f as u32);
            let tail = line.find("frames:").map(|i| &line[i..]).unwrap_or(line);
            let median = num_after(tail, "median ");
            let p99 = num_after(tail, "99th ");
            let longest = num_after(tail, "longest ");
            if let (Some(f), Some(m), Some(p), Some(l)) = (frames, median, p99, longest) {
                self.pending_present = Some((f, m, p, l));
            }
            return;
        }
        if line.contains(" fps, ") && line.contains(" ms/frame") {
            self.fps_line(line, ts);
            return;
        }
        if line.contains("card's own in use ") {
            if let (Some(v), Some(last)) = (num_after(line, "card's own in use "), self.raws.last_mut()) {
                if last.s.vram_mb.is_none() {
                    last.s.vram_mb = Some(v as u32);
                }
            }
            return;
        }
        if line.contains("Reflex: ") && line.contains(" sleeps before a game tick") {
            if let (Some(v), Some(last)) = (num_before(line, " ms on average"), self.raws.last_mut()) {
                if last.s.sleep_ms.is_none() {
                    last.s.sleep_ms = Some(v);
                }
            }
            return;
        }
        if line.contains("Frame rate over 100.00ms") {
            self.stutter_lines.push(ts);
            return;
        }
        if line.contains("options set:") && line.contains("settings.ini") {
            self.set_upscaler = kv(line, "upscaler");
            self.set_frame_generation = kv(line, "frame_generation");
            self.set_frame_generator = kv(line, "frame_generator");
            self.start_settings = Some(options_set(line));
            return;
        }
        if let Some(c) = menu_change(line) {
            if QUALITY_KEYS.contains(&c.0.as_str()) {
                self.menu_changes.push(c);
            }
            return;
        }
        if line.contains("upscaler: the settings' choice taken at the title's frame reset") {
            // upscaler="the title's own": quoted, with spaces; the whole key only
            let up = kv_quoted(line, "upscaler").map(|v| upscaler_key(&v));
            let mode = kv(line, "scale").and_then(|v| v.parse::<f64>().ok()).and_then(mode_of_scale).map(str::to_string);
            self.resets.push((ts, up, mode));
            return;
        }
        if line.contains("XeSS: context made") {
            self.xess_context = true;
            return;
        }
        if line.contains("XeSS over ") && line.contains(" executed, ") {
            self.xess_seen = true;
            self.xess_executed += num_before(line, " executed,").unwrap_or(0.0) as u64;
            self.xess_failed += num_before(line, " failed").unwrap_or(0.0) as u64;
            return;
        }
        if line.contains("dstorage store: read") {
            self.dstorage = Some("read".into());
            self.dstorage_entries = kv(line, "entries").and_then(|v| v.parse().ok());
            return;
        }
        if line.contains("dstorage store: new") {
            self.dstorage = Some("emptied".into());
            self.dstorage_emptied_mb = kv(line, "emptied_mb").and_then(|v| v.parse().ok());
            return;
        }
        if line.contains("recording threads: ") {
            self.recording_threads = num_after(line, "recording threads: ").map(|v| v as u32);
            return;
        }
        if line.contains("MFG Unlocker loaded") {
            self.unlocker_loaded = true;
            return;
        }
        // Stage C: XeSS frame generation and XeLL, straight in the layer.
        if line.contains("XeSS frame generation over ") {
            self.xefg_seen = true;
            let enabled = num_before(line, " presents with generation on").unwrap_or(0.0);
            let per = num_before(line, " to each)");
            match per {
                Some(p) if enabled > 0.0 && p > 0.0 => {
                    self.xefg_per_present_now = Some(p);
                    self.xefg_per_present.push(p);
                }
                _ => self.xefg_per_present_now = None,
            }
            if let Some(i) = line.find("to each); ") {
                self.xefg_failed += num_before(&line[i..], " failed").unwrap_or(0.0) as u64;
            }
            return;
        }
        if line.contains("XeSS frame generation: not in this run: ") {
            self.xefg_seen = true;
            let i = line.find("not in this run: ").map(|i| i + "not in this run: ".len()).unwrap_or(0);
            let rest = &line[i..];
            let end = rest.rfind("; the window's own swap chain").unwrap_or(rest.len());
            self.xefg_reason.get_or_insert_with(|| rest[..end].trim().to_string());
            return;
        }
        if line.contains("XeSS frame generation: Intel's swap chain made") {
            self.xefg_seen = true;
            self.xefg_swap_chain = true;
            return;
        }
        if line.contains("XeSS frame generation: ") && line.contains("generation is off for the rest of the run") {
            self.xefg_seen = true;
            let i = line.find("XeSS frame generation: ").map(|i| i + "XeSS frame generation: ".len()).unwrap_or(0);
            let rest = &line[i..];
            let end = rest.find("; generation is off").unwrap_or(rest.len());
            self.xefg_reason.get_or_insert_with(|| rest[..end].trim().to_string());
            self.xefg_per_present_now = None;
            return;
        }
        if line.contains("XeLL over ") && line.contains(" sleeps") {
            self.xell_seen = true;
            let n = num_before(line, " sleeps").unwrap_or(0.0);
            let avg = num_before(line, " ms on average");
            if let Some(a) = avg {
                self.xell_sleeps += n;
                self.xell_slept_ms += a * n;
                match self.raws.last_mut() {
                    Some(last) if last.s.sleep_ms.is_none() => last.s.sleep_ms = Some(a),
                    _ => self.pending_xell_sleep = Some(a),
                }
            }
            return;
        }
        if line.contains("XeLL frame reports: ") {
            self.xell_seen = true;
            let none = line.contains("XeLL frame reports: none of") || num_after(line, "XeLL frame reports: ").unwrap_or(0.0) <= 0.0;
            self.xell_reports = Some(self.xell_reports.unwrap_or(false) || !none);
            return;
        }
        if line.contains("XeLL: context made") {
            self.xell_seen = true;
        }
    }

    fn fps_line(&mut self, line: &str, ts: Option<DateTime<Utc>>) {
        let Some(fps) = num_before(line, " fps, ") else { return };
        let ms_frame = num_before(line, " ms/frame").unwrap_or(0.0);
        let prep_ms = line.find("ms/frame (").and_then(|i| lead_num(&line[i + "ms/frame (".len()..])).unwrap_or(0.0);
        let draws = num_before(line, " draws/frame").unwrap_or(0.0) as u32;
        let busy_pct = num_after(line, "about ").filter(|_| line.contains("% busy")).unwrap_or(0.0);
        let present = self.pending_present.take();
        let out_fps = self.xefg_per_present_now.map(|p| fps * p);
        self.raws.push(Raw {
            ts,
            s: Sample {
                t: 0.0,
                clock: String::new(),
                fps,
                ms_frame,
                prep_ms,
                draws,
                busy_pct,
                present_median_ms: present.map(|p| p.1),
                present_p99_ms: present.map(|p| p.2),
                present_longest_ms: present.map(|p| p.3),
                present_frames: present.map(|p| p.0),
                sleep_ms: self.pending_xell_sleep.take(),
                vram_mb: None,
                out_fps,
            },
        });
    }

    /// Indices of the windows in the world, in log order.
    fn world_indices(&self) -> Vec<usize> {
        self.raws.iter().enumerate().filter(|(_, r)| r.s.draws >= WORLD_DRAWS).map(|(i, _)| i).collect()
    }

    fn world_t0(&self) -> Option<DateTime<Utc>> {
        self.raws.iter().find(|r| r.s.draws >= WORLD_DRAWS).and_then(|r| r.ts)
    }

    /// The world's windows with `t` (seconds from the first one) and `clock` set.
    pub fn world_samples(&self) -> Vec<Sample> {
        let t0 = self.world_t0();
        let mut acc = 0.0;
        let mut out = Vec::new();
        for i in self.world_indices() {
            let r = &self.raws[i];
            let mut s = r.s.clone();
            s.t = match (r.ts, t0) {
                (Some(ts), Some(t0)) => round2((ts - t0).num_milliseconds() as f64 / 1000.0),
                _ => round2(acc),
            };
            acc += window_secs(&r.s);
            s.clock = r.ts.map(|ts| ts.with_timezone(&self.offset).format("%H:%M:%S").to_string()).unwrap_or_default();
            out.push(s);
        }
        out
    }

    /// How many windows were seen in the world so far.
    #[cfg(test)]
    pub fn world_count(&self) -> usize {
        self.raws.iter().filter(|r| r.s.draws >= WORLD_DRAWS).count()
    }

    /// The world's windows written at or after `since` (live tail of a run).
    pub fn world_samples_since(&self, since: DateTime<Utc>) -> Vec<Sample> {
        let all = self.world_samples();
        let idx = self.world_indices();
        all.into_iter().zip(idx).filter(|(_, i)| self.raws[*i].ts.is_none_or(|ts| ts >= since)).map(|(s, _)| s).collect()
    }
}

// ------------------------------------------------------------------ the summary

/// The whole log read into a session (id and label left for the caller).
pub fn analyze(text: &str, offset: FixedOffset, unlocker: Option<&UnlockerStatus>) -> Session {
    let mut p = LogParser::new(offset);
    p.feed_text(text);
    summarize(&p, unlocker)
}

pub fn summarize(p: &LogParser, unlocker: Option<&UnlockerStatus>) -> Session {
    let mut samples = p.world_samples();
    let mut notes: Vec<String> = Vec::new();

    let native_fg = p.xefg_swap_chain;
    let fg_on = p.set_frame_generation.as_deref().is_some_and(|v| v != "off");
    // The unlocker's figure only when this run had it loaded and generation on.
    let unlock_mult = if p.unlocker_loaded && fg_on && !native_fg { unlocker.and_then(|u| u.multiplier()) } else { None };
    if let Some(m) = unlock_mult {
        for s in samples.iter_mut().filter(|s| s.out_fps.is_none()) {
            s.out_fps = Some(round2(s.fps * m));
        }
        notes.push(format!("FPS na tela pelo MFG Unlocker: {m:.2} quadros por quadro do jogo (status do fim da sessao)"));
    }
    for s in samples.iter_mut() {
        s.out_fps = s.out_fps.map(round2);
    }

    let secs: Vec<f64> = samples.iter().map(window_secs).collect();
    let duration: f64 = secs.iter().sum();
    let fps: Vec<f64> = samples.iter().map(|s| s.fps).collect();
    let fps_avg = if !samples.is_empty() && samples.iter().all(|s| s.present_frames.is_some_and(|f| f > 0)) {
        let frames: f64 = samples.iter().map(|s| s.present_frames.unwrap_or(0) as f64).sum();
        frames / duration
    } else if fps.is_empty() {
        0.0
    } else {
        fps.iter().sum::<f64>() / fps.len() as f64
    };
    let (p99, p999) = tail_frame_ms(&samples);
    let low = |p: Option<f64>| p.filter(|v| *v > 0.0).map(|v| round2(1000.0 / v)).unwrap_or(0.0);

    let with_out: Vec<(f64, f64)> = samples.iter().zip(&secs).filter_map(|(s, w)| Some((s.out_fps?, *w))).collect();
    let out_fps_avg = if with_out.is_empty() {
        None
    } else {
        let w: f64 = with_out.iter().map(|x| x.1).sum();
        Some(round2(with_out.iter().map(|x| x.0 * x.1).sum::<f64>() / w))
    };

    // Stutters: Streamline's lines inside the world's time, or the windows
    // whose longest frame passed 100 ms, whichever is more.
    let t0 = p.world_t0();
    let world_start = t0.zip(samples.first()).map(|(t, s)| t - chrono::Duration::milliseconds(((window_secs(s) + 1.0) * 1000.0) as i64));
    let world_end = p.world_indices().last().and_then(|&i| p.raws[i].ts).map(|t| t + chrono::Duration::seconds(1));
    let line_times: Vec<f64> = if samples.is_empty() {
        Vec::new()
    } else {
        p.stutter_lines
            .iter()
            .filter(|ts| match (ts, world_start, world_end) {
                (Some(ts), Some(a), Some(b)) => *ts >= a && *ts <= b,
                _ => true,
            })
            .map(|ts| match (ts, t0) {
                (Some(ts), Some(t0)) => round2(((*ts - t0).num_milliseconds() as f64 / 1000.0).max(0.0)),
                _ => 0.0,
            })
            .collect()
    };
    let window_times: Vec<f64> = samples.iter().filter(|s| s.present_longest_ms.is_some_and(|l| l > STUTTER_MS)).map(|s| s.t).collect();
    let stutter_times = if line_times.len() >= window_times.len() { line_times } else { window_times };

    let longest = samples.iter().filter_map(|s| s.present_longest_ms).fold(0.0, f64::max);
    let prep = median(&samples.iter().map(|s| s.prep_ms).collect::<Vec<_>>()).unwrap_or(0.0);
    let draws = median(&samples.iter().map(|s| s.draws as f64).collect::<Vec<_>>()).unwrap_or(0.0);
    let vram_max = samples.iter().filter_map(|s| s.vram_mb).max();
    let sleep_med = median(&samples.iter().filter_map(|s| s.sleep_ms).collect::<Vec<_>>());

    let xess_sr = p.xess_seen.then_some(XessSr { executed: p.xess_executed, failed: p.xess_failed });
    if let Some(x) = &xess_sr {
        if x.failed > 0 {
            notes.push(format!("XeSS-SR falhou {} vezes", x.failed));
        }
    }
    let xefg = p.xefg_seen.then(|| Xefg {
        ok: p.xefg_swap_chain && p.xefg_reason.is_none(),
        reason: p.xefg_reason.clone(),
        per_present: (!p.xefg_per_present.is_empty())
            .then(|| round2(p.xefg_per_present.iter().sum::<f64>() / p.xefg_per_present.len() as f64)),
        failed: p.xefg_failed,
    });
    if let Some(x) = &xefg {
        if !x.ok {
            notes.push(format!("XeSS-FG nativo nao gerou quadros: {}", x.reason.as_deref().unwrap_or("a cadeia de troca da Intel nao foi feita")));
        }
    }
    let xell = p.xell_seen.then(|| Xell {
        active: p.xell_sleeps > 0.0,
        sleep_avg_ms: (p.xell_sleeps > 0.0).then(|| round2(p.xell_slept_ms / p.xell_sleeps)),
        reports_ok: p.xell_reports,
    });
    if xell.as_ref().is_some_and(|x| x.reports_ok == Some(false)) {
        notes.push("XeLL sem relatorio de quadros completo".into());
    }
    match p.dstorage.as_deref() {
        Some("emptied") => notes.push(match p.dstorage_emptied_mb {
            Some(mb) => format!("cache de texturas apagado nesta sessao ({mb} MB)"),
            None => "cache de texturas apagado nesta sessao".into(),
        }),
        Some("read") if p.dstorage_entries == Some(0) => notes.push("cache de texturas vazio no inicio da sessao".into()),
        _ => {}
    }
    if samples.is_empty() {
        notes.push("nenhuma amostra no mundo (o jogo nao passou do carregamento)".into());
    }

    let upscaler = p.set_upscaler.clone().or_else(|| p.xess_context.then(|| "xess".to_string()));
    let frame_generator = if native_fg {
        Some("xess".to_string())
    } else if fg_on {
        p.set_frame_generator.clone()
    } else {
        None
    };
    let started_at = p.first_ts.map(|t| t.with_timezone(&p.offset).format("%Y-%m-%dT%H:%M:%S").to_string()).unwrap_or_default();
    let (settings_changes, settings_effective) = settings_timeline(p, &samples);

    let summary = SessionSummary {
        id: String::new(),
        label: String::new(),
        started_at,
        duration_s: round2(duration),
        build: p.build.clone(),
        tech: Tech { upscaler, frame_generator, recording_threads: p.recording_threads },
        fps_avg: round2(fps_avg),
        fps_median: round2(median(&fps).unwrap_or(0.0)),
        low1_fps: low(p99),
        low01_fps: low(p999),
        out_fps_avg,
        stutters: stutter_times.len() as u32,
        longest_ms: round2(longest),
        prep_ms_median: round2(prep),
        draws_median: round2(draws),
        vram_max_mb: vram_max,
        sleep_ms_median: sleep_med.map(round2),
        xess_sr,
        xefg,
        xell,
        dstorage: p.dstorage.clone(),
        notes,
        exe_build: None,
        settings: p.start_settings.clone(),
        settings_changes,
        settings_effective,
        played_s: None,
        start_vars: p.start_vars.clone(),
    };
    Session { summary, samples, stutter_times }
}

/// The menu's changes of the run, and each setting as it stood for most of the world's time.
/// upscaler and upscaler_mode are timed by the frame resets' stamped lines (what was taken, and
/// when; a mode passed through in the menu between two resets never rendered and is left out).
/// The other keys come from the menu's header lines, which carry no time stamp.
fn settings_timeline(p: &LogParser, samples: &[Sample]) -> (Vec<SettingChange>, Option<QualitySettings>) {
    let start = p.start_settings.clone().unwrap_or_default();
    let t0 = p.world_t0();
    let at = |ts: Option<DateTime<Utc>>| -> (Option<f64>, Option<String>) {
        let t = ts.zip(t0).map(|(ts, t0)| round2((ts - t0).num_milliseconds() as f64 / 1000.0));
        (t, ts.map(|ts| ts.with_timezone(&p.offset).format("%H:%M:%S").to_string()))
    };
    let timed_by_reset = !p.resets.is_empty();
    let mut timed: Vec<SettingChange> = Vec::new();
    if timed_by_reset {
        let mut up = start.upscaler.clone();
        let mut mode = start.upscaler_mode.clone();
        for (ts, r_up, r_mode) in &p.resets {
            let (t, clock) = at(*ts);
            for (key, cur, new) in [("upscaler", &mut up, r_up), ("upscaler_mode", &mut mode, r_mode)] {
                if let Some(n) = new {
                    if cur.as_deref() != Some(n.as_str()) {
                        timed.push(SettingChange {
                            key: key.into(),
                            from: cur.clone().unwrap_or_else(|| "default".into()),
                            to: n.clone(),
                            t,
                            clock: clock.clone(),
                        });
                        *cur = Some(n.clone());
                    }
                }
            }
        }
    }
    let untimed = p
        .menu_changes
        .iter()
        .filter(|(k, _, _)| !(timed_by_reset && (k == "upscaler" || k == "upscaler_mode")))
        .map(|(k, f, to)| SettingChange { key: k.clone(), from: f.clone(), to: to.clone(), t: None, clock: None });
    let mut changes = timed;
    changes.extend(untimed);

    if samples.is_empty() || (p.start_settings.is_none() && changes.is_empty()) {
        return (changes, None);
    }
    let mut eff = QualitySettings::default();
    for key in QUALITY_KEYS {
        let mine: Vec<&SettingChange> = changes.iter().filter(|c| c.key == key).collect();
        let start_v = start.get(key).map(str::to_string);
        if mine.is_empty() {
            eff.set(key, start_v);
            continue;
        }
        if mine.iter().any(|c| c.t.is_none()) {
            continue; // changed, but when is not in the log
        }
        let mut weights: Vec<(Option<String>, f64)> = Vec::new();
        for s in samples {
            let w = window_secs(s);
            let mid = s.t - w / 2.0;
            let mut v = start_v.clone();
            for c in mine.iter().filter(|c| c.t.is_some_and(|t| t <= mid)) {
                v = Some(c.to.clone());
            }
            match weights.iter_mut().find(|x| x.0 == v) {
                Some(x) => x.1 += w,
                None => weights.push((v, w)),
            }
        }
        let best = weights.iter().fold(None::<&(Option<String>, f64)>, |b, x| match b {
            Some(b) if b.1 >= x.1 => Some(b),
            _ => Some(x),
        });
        eff.set(key, best.and_then(|b| b.0.clone()));
    }
    (changes, (!eff.is_empty()).then_some(eff))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A31: &str = include_str!("../tests/fixtures/a3-1-filtered.log");
    const A31_UNLOCKER: &str = include_str!("../tests/fixtures/a3-1-unlocker.status.json");

    fn brt() -> FixedOffset {
        FixedOffset::west_opt(3 * 3600).unwrap()
    }

    #[test]
    fn strips_ansi() {
        let s = "\u{1b}[2m2026-12-09T09:11:33.967525Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m x \u{1b}[3mentries\u{1b}[0m\u{1b}[2m=\u{1b}[0m0";
        assert_eq!(strip_ansi(s), "2026-12-09T09:11:33.967525Z  INFO x entries=0");
    }

    #[test]
    fn number_helpers() {
        let l = "21.7 fps, 46.1 ms/frame (6.4 ms preparing: copies 0.1 ms 0.2 MB), 6450 draws/frame; the card about 97% busy";
        assert_eq!(num_before(l, " fps, "), Some(21.7));
        assert_eq!(num_before(l, " ms/frame"), Some(46.1));
        assert_eq!(num_before(l, " draws/frame"), Some(6450.0));
        assert_eq!(num_after(l, "about "), Some(97.0));
        assert_eq!(kv("a upscaler_mode=balanced, upscaler=xess, x", "upscaler"), Some("xess".into()));
        assert_eq!(kv("frame_generation=2x, frame_generator=dlss", "frame_generation"), Some("2x".into()));
    }

    #[test]
    fn time_stamp() {
        let t = line_time("2026-12-09T09:12:38.523126Z  INFO larp_gpu::host: x").unwrap();
        assert_eq!(t.format("%H:%M:%S%.3f").to_string(), "09:12:38.523");
        assert!(line_time("larp           build v1.3.0-duke").is_none());
    }

    fn win(n: u32, p99: f64, longest: f64) -> Sample {
        Sample {
            t: 0.0,
            clock: String::new(),
            fps: 30.0,
            ms_frame: 33.3,
            prep_ms: 0.0,
            draws: 1000,
            busy_pct: 0.0,
            present_median_ms: Some(33.0),
            present_p99_ms: Some(p99),
            present_longest_ms: Some(longest),
            present_frames: Some(n),
            sleep_ms: None,
            vram_mb: None,
            out_fps: None,
        }
    }

    #[test]
    fn tail_estimate_by_hand() {
        // 20 windows of 150 frames (N = 3000): k(1%) = 30, k(0.1%) = 3.
        // Each window stands in with 2 frames: its longest and its p99.
        let mut w: Vec<Sample> = (0..20).map(|_| win(150, 40.0, 50.0)).collect();
        // One 1.3 s frame weighs as one frame.
        w[0] = win(150, 40.0, 1300.0);
        assert_eq!(tail_frame_ms(&w), (Some(40.0), Some(50.0)));
        // Three long ones reach the 0.1% (k = 3).
        w[1] = win(150, 40.0, 300.0);
        w[2] = win(150, 40.0, 200.0);
        assert_eq!(tail_frame_ms(&w).1, Some(200.0));
        assert_eq!(tail_frame_ms(&[]), (None, None));
        assert_eq!(kth_largest(vec![1.0, 3.0, 2.0], 9), Some(1.0));
    }

    #[test]
    fn slow_windows_decide_the_one_percent_low() {
        // 90 steady windows at 20 ms and 10 slow ones at 50 ms, 100 frames each (N = 10000, k = 100).
        // The two slowest of each window alone were 100 stand-ins: k reached the steady windows'
        // longest (23 ms, about the average). Each slow window's slower half is 50 frames at 50 ms.
        let at = |med: f64, p99: f64, longest: f64| Sample { present_median_ms: Some(med), ..win(100, p99, longest) };
        let mut w: Vec<Sample> = (0..90).map(|_| at(20.0, 22.0, 23.0)).collect();
        w.extend((0..10).map(|_| at(50.0, 55.0, 56.0)));
        assert_eq!(tail_frame_ms(&w).0, Some(50.0));
        // with no median in the log: the old stand-ins only
        let bare: Vec<Sample> = w.iter().map(|s| Sample { present_median_ms: None, ..s.clone() }).collect();
        assert_eq!(tail_frame_ms(&bare).0, Some(23.0));
        assert_eq!(kth_largest_weighted(vec![(1.0, 2), (3.0, 1), (2.0, 0)], 2), Some(1.0));
        assert_eq!(kth_largest_weighted(vec![(1.0, 1)], 9), Some(1.0));
    }

    #[test]
    fn one_window_assembles() {
        let log = "\
2026-12-09T09:15:06.540528Z  INFO larp_gpu::host: times between presents over 143 frames: shortest 3.8 ms, median 35.5, 95th percentile 40.5, 99th 44.8, longest 65.6; change from one to the next: median 2.3 ms, 95th percentile 12.5, largest 61.8
2026-12-09T09:15:06.540741Z  INFO larp_gpu::host: 28.3 fps, 35.4 ms/frame (3.2 ms preparing: copies 0.0 ms 0.3 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 2163 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; the card about 99% busy
2026-12-09T09:15:06.540841Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 6415 MB of a budget of 11340 MB, the PC's shared with the card in use 1108 MB of 15561 MB
2026-12-09T09:15:06.540950Z  INFO larp_gpu::reflex:   Reflex: 143 sleeps before a game tick since the last line, 24.8 ms on average, the longest 26.9 ms
";
        let mut p = LogParser::new(brt());
        p.feed_text(log);
        let s = p.world_samples();
        assert_eq!(s.len(), 1);
        let s = &s[0];
        assert_eq!((s.fps, s.ms_frame, s.prep_ms, s.draws, s.busy_pct), (28.3, 35.4, 3.2, 2163, 99.0));
        assert_eq!((s.present_frames, s.present_median_ms, s.present_p99_ms, s.present_longest_ms), (Some(143), Some(35.5), Some(44.8), Some(65.6)));
        assert_eq!((s.vram_mb, s.sleep_ms, s.out_fps), (Some(6415), Some(24.8), None));
        assert_eq!((s.t, s.clock.as_str()), (0.0, "06:15:06"));
    }

    /// The A3-1 session (11 min, XeSS-SR native, unlocker frame generation),
    /// against what was counted by hand from the full log.
    #[test]
    fn shieldsix_build_line_names_the_build() {
        let s = analyze("ShieldSix game build v1.3.1-duke-u\n", brt(), None);
        assert_eq!(s.summary.build.as_deref(), Some("v1.3.1-duke-u"));
        let s = analyze("larp           build v1.3.1-duke-u (release line duke), commit abc\n", brt(), None);
        assert_eq!(s.summary.build.as_deref(), Some("v1.3.1-duke-u"));
    }

    #[test]
    fn launch_line_gives_the_start_variables_really_passed() {
        let log = "ShieldSix game build v0.5.0-u050\n\
launch         no --console (the settings menu's choice, else Series X) --execute 1 arguments for the title; LARP_CACHE_DIR=<path> LARP_DEFER_LISTS=1 LARP_FG_BACKEND=ngx LARP_FRAME_RATE=120\n\
launch         no --console --execute 1 arguments for the title; LARP_OTHER=1\n";
        let s = analyze(log, brt(), None);
        assert_eq!(s.summary.start_vars, Some(vec!["LARP_DEFER_LISTS=1".into(), "LARP_FG_BACKEND=ngx".into(), "LARP_FRAME_RATE=120".into()]));
        assert_eq!(analyze("larp           build v1.3.0-duke\n", brt(), None).summary.start_vars, None);
        assert_eq!(launch_vars("launch         x arguments for the title; ").as_deref(), Some(&[][..]));
        // the engine's own lines (header.rs): no title arguments, and nothing set
        assert_eq!(
            launch_vars("launch         --console series-s --execute; LARP_CONTROLS=mnk LARP_DATA_DIR=<path> LARP_PROMPTS=keys"),
            Some(vec!["LARP_CONTROLS=mnk".into(), "LARP_PROMPTS=keys".into()])
        );
        assert_eq!(launch_vars("launch         no option; no LARP_* variable set").as_deref(), Some(&[][..]));
        assert_eq!(launch_vars("launch         no option"), None);
    }

    #[test]
    fn a3_1_summary_matches_hand_count() {
        let unlocker = parse_unlocker_status(A31_UNLOCKER).unwrap();
        let s = analyze(A31, brt(), Some(&unlocker));
        let m = &s.summary;
        assert_eq!(s.samples.len(), 130);
        assert_eq!(m.build.as_deref(), Some("v1.3.0-duke"));
        assert_eq!(m.started_at, "2026-12-09T06:11:33");
        // 665.7 s of windows (frames / fps), 660.5 s between the first and last stamp.
        assert!((m.duration_s - 665.71).abs() < 0.05, "{}", m.duration_s);
        assert!((s.samples.last().unwrap().t - 660.54).abs() < 0.01);
        assert_eq!(m.fps_median, 22.55);
        assert!((m.fps_avg - 22.69).abs() < 0.01, "{}", m.fps_avg);
        // N = 15106 frames: with each window's slower half counted (parser 4) the 152nd slowest
        // stand-in is 60.6 ms, the longest frame of the slow windows of 110 and 101 frames (99th 59.1
        // and 60.3; parser 3 stopped at 57.8 ms, 17.3 fps, too near the average); the 16th longest
        // window frame is 84.5 ms (the single 1312.2 ms frame no longer decides).
        assert_eq!(tail_frame_ms(&s.samples).0, Some(60.6));
        assert_eq!(m.low1_fps, round2(1000.0 / 60.6));
        assert_eq!(m.low01_fps, round2(1000.0 / 84.5));
        assert_eq!(m.stutters, 13);
        assert_eq!(s.stutter_times.len(), 13);
        assert_eq!(s.stutter_times[0], 0.0);
        assert_eq!(m.vram_max_mb, Some(7374));
        assert_eq!(m.prep_ms_median, 6.35);
        assert_eq!(m.draws_median, 4180.0);
        assert_eq!(m.xess_sr, Some(XessSr { executed: 15069, failed: 0 }));
        assert_eq!(m.dstorage.as_deref(), Some("read"));
        assert!(m.notes.iter().any(|n| n.contains("cache de texturas vazio")));
        assert_eq!(m.tech, Tech { upscaler: Some("xess".into()), frame_generator: Some("dlss".into()), recording_threads: Some(8) });
        assert!(m.xefg.is_none() && m.xell.is_none());
        // Unlocker: 46556 / 23278 = 2x on screen.
        assert_eq!(unlocker.multiplier(), Some(2.0));
        assert!((m.out_fps_avg.unwrap() - 2.0 * m.fps_avg).abs() < 0.02);
        assert_eq!(s.samples[0].out_fps, Some(round2(s.samples[0].fps * 2.0)));
        assert!(m.longest_ms >= 1312.2);
    }

    #[test]
    fn a3_1_without_unlocker_status_has_no_out_fps() {
        let s = analyze(A31, brt(), None);
        assert_eq!(s.summary.out_fps_avg, None);
        assert!(s.samples.iter().all(|x| x.out_fps.is_none()));
    }

    #[test]
    fn emptied_texture_cache_is_noted() {
        let line = "\u{1b}[2m2026-12-09T08:50:25.955483Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_hle::modules::dstorage::store\u{1b}[0m\u{1b}[2m:\u{1b}[0m dstorage store: new (another decoder, format or none before) \u{1b}[3mdir\u{1b}[0m\u{1b}[2m=\u{1b}[0mC:\\Larp\\cache\\dstorage \u{1b}[3memptied_mb\u{1b}[0m\u{1b}[2m=\u{1b}[0m2804";
        let s = analyze(line, brt(), None);
        assert_eq!(s.summary.dstorage.as_deref(), Some("emptied"));
        assert!(s.summary.notes.iter().any(|n| n == "cache de texturas apagado nesta sessao (2804 MB)"));
    }

    /// Stage C lines, as xefg.rs and xell.rs format them.
    const STAGE_C: &str = "\
2026-12-09T10:00:00.000000Z  INFO larp_gpu::xell: XeLL: context made on the host device (low latency off until asked; it replaces Reflex while XeSS frame generation owns the swap chain) version=1.3.2 logging=SUCCESS frame_reports=true
2026-12-09T10:00:01.000000Z  INFO larp_gpu::xefg: XeSS frame generation: Intel's swap chain made for the window, joined to XeLL; generation starts with the first frame whose depth and motion vectors are tagged version=1.3.1 xell=1.3.2 size=1920x1080
2026-12-09T10:00:04.000000Z  INFO larp_gpu::xefg: XeSS frame generation over 5.0 s: 150 presents of the title's frames (30.0/s), 150 tagged and 0 not; 150 presents with generation on, which showed 300 frames (60.0/s, 2.00 to each); 1 failed, 0 with a warning and 0 warming up after a switch on, in the library; last status: SUCCESS, generation on in the library; 0 history resets, 0 switches on or off, 0 calls refused
2026-12-09T10:00:05.000000Z  INFO larp_gpu::host: times between presents over 150 frames: shortest 30.0 ms, median 33.3, 95th percentile 36.0, 99th 40.0, longest 120.0; change from one to the next: median 1.0 ms, 95th percentile 3.0, largest 9.0
2026-12-09T10:00:05.000100Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (4.0 ms preparing: copies 0.0 ms 0.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 3000 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; the card about 95% busy
2026-12-09T10:00:05.000200Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 6000 MB of a budget of 11340 MB
2026-12-09T10:00:06.000000Z  INFO larp_gpu::xell: XeLL over 5.0 s: 150 sleeps, 0 of them on the submit thread for frames no tick made, 2.50 ms on average, the longest 4.00 ms; markers: simulation 150/150, submission 150/150, present 150/150 (start/end); 0 calls refused
2026-12-09T10:00:06.000100Z  INFO larp_gpu::xell: XeLL frame reports: 60 of 64 frames with every time stamp set; the newest, frame 900: simulation 3.00 ms, submission 2.00 ms, present 1.00 ms
2026-12-09T10:00:10.000000Z  INFO larp_gpu::host: times between presents over 160 frames: shortest 30.0 ms, median 31.3, 95th percentile 33.0, 99th 35.0, longest 50.0; change from one to the next: median 1.0 ms, 95th percentile 3.0, largest 9.0
2026-12-09T10:00:10.000100Z  INFO larp_gpu::host: 32.0 fps, 31.3 ms/frame (4.0 ms preparing: copies 0.0 ms 0.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 3200 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; the card about 96% busy
";

    #[test]
    fn stage_c_native_frame_generation_and_xell() {
        let s = analyze(STAGE_C, brt(), None);
        let m = &s.summary;
        assert_eq!(s.samples.len(), 2);
        assert_eq!(s.samples[0].out_fps, Some(60.0));
        assert_eq!(s.samples[1].out_fps, Some(64.0));
        // XeLL's average lands on the window before it (no Reflex line there).
        assert_eq!(s.samples[0].sleep_ms, Some(2.5));
        assert_eq!(m.xefg, Some(Xefg { ok: true, reason: None, per_present: Some(2.0), failed: 1 }));
        assert_eq!(m.xell, Some(Xell { active: true, sleep_avg_ms: Some(2.5), reports_ok: Some(true) }));
        assert_eq!(m.tech.frame_generator.as_deref(), Some("xess"));
        // 150 frames / 5 s and 160 frames / 5 s: 310 / 10 = 31 fps.
        assert_eq!(m.fps_avg, 31.0);
        assert_eq!(m.out_fps_avg, Some(62.0));
        // One window with its longest frame past 100 ms, no Streamline line.
        assert_eq!(m.stutters, 1);
        assert_eq!(s.stutter_times, vec![0.0]);
        // N = 310: k(1%) = 4 of [120, 50, 40, 35]; k(0.1%) = 1 of [120, 50].
        assert_eq!(m.low1_fps, round2(1000.0 / 35.0));
        assert_eq!(m.low01_fps, round2(1000.0 / 120.0));
    }

    #[test]
    fn stage_c_refused() {
        let log = "2026-12-09T10:00:00.000000Z  WARN larp_gpu::xefg: XeSS frame generation: not in this run: Streamline's frame generation backend is asked for (LARP_FG_BACKEND=streamline), which owns the swap chain; the window's own swap chain presents the title's frames as they are (another generator is taken at the next start)\n\
2026-12-09T10:00:01.000000Z  WARN larp_gpu::xell: XeLL frame reports: none of 64 frames has every time stamp set (a marker is missing each frame)\n";
        let m = analyze(log, brt(), None).summary;
        let x = m.xefg.unwrap();
        assert!(!x.ok);
        assert_eq!(x.reason.as_deref(), Some("Streamline's frame generation backend is asked for (LARP_FG_BACKEND=streamline), which owns the swap chain"));
        assert_eq!(m.xell.unwrap().reports_ok, Some(false));
        assert!(m.notes.iter().any(|n| n.starts_with("XeSS-FG nativo nao gerou quadros")));
    }

    /// A header with the settings line and the menu's (unstamped) changes, then ten 5 s windows
    /// from 10:00:05 on, with one stamped frame reset at 10:00:12 that took quality.
    fn settings_log(reset: bool) -> String {
        let mut s = String::from("\
larp           build v1.3.0-duke (release line duke), commit abc
settings       C:\\x\\settings.ini: 9 of 103 options set: language=pt-BR, resolution=1920x1080, upscaler=xess, upscaler_mode=balanced, frame_generation=2x, frame_generator=xess, reflex=boost, first_person=off, object_detail_distance=0.5; fixed by the environment: frame_rate=60 (LARP_FRAME_RATE)
settings       menu: LARP_MFG_UNLOCKER=1
settings       menu: upscaler_mode balanced -> quality, at the title's frame reset, which the layer asks for; written to C:\\x\\settings.ini
settings       menu: upscaler_mode quality -> ultra quality, at the title's frame reset, which the layer asks for; written to C:\\x\\settings.ini
settings       menu: upscaler_mode ultra quality -> quality, at the title's frame reset, which the layer asks for; written to C:\\x\\settings.ini
settings       menu: frame_generator dlss -> default (DLSS where the card has it, else FSR), at once, by the layer; written to C:\\x\\settings.ini
settings       menu: frame_generation 2x -> off, at once, by the layer; written to C:\\x\\settings.ini
settings       menu: texture_detail full -> 1 level down, at the next start (made once); written to C:\\x\\settings.ini
");
        for i in 0..10 {
            let sec = 5 + 5 * i;
            if reset && sec == 15 {
                s.push_str("\u{1b}[2m2026-12-09T10:00:12.000000Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::dlss\u{1b}[0m\u{1b}[2m:\u{1b}[0m upscaler: the settings' choice taken at the title's frame reset \u{1b}[3mupscaler\u{1b}[0m\u{1b}[2m=\u{1b}[0m\"XeSS\" \u{1b}[3mscale\u{1b}[0m\u{1b}[2m=\u{1b}[0m0.6666666865348816\n");
            }
            s.push_str(&format!("2026-12-09T10:00:{sec:02}.000000Z  INFO larp_gpu::host: times between presents over 150 frames: shortest 30.0 ms, median 33.3, 95th percentile 36.0, 99th 40.0, longest 50.0; change from one to the next: median 1.0 ms\n"));
            s.push_str(&format!("2026-12-09T10:00:{sec:02}.000100Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (4.0 ms preparing: copies 0.0 ms 0.0 MB), 3000 draws/frame; the card about 95% busy\n"));
        }
        s
    }

    #[test]
    fn settings_line_and_list_helpers() {
        let q = options_set("settings       C:\\x\\settings.ini: 3 of 103 options set: upscaler_mode=ultra quality, texture_detail=1 level down, resolution=2560x1440; fixed by the environment: frame_rate=60 (LARP_FRAME_RATE), reflex=off (LARP_REFLEX)");
        assert_eq!(q.upscaler_mode.as_deref(), Some("ultra quality"));
        assert_eq!(q.texture_detail.as_deref(), Some("1 level down"));
        assert_eq!(q.resolution.as_deref(), Some("2560x1440"));
        assert_eq!(q.frame_rate.as_deref(), Some("60"));
        assert_eq!(q.reflex.as_deref(), Some("off"));
        assert_eq!(q.upscaler, None);
        assert_eq!(
            menu_change("settings       menu: frame_generator default (DLSS where the card has it, else FSR) -> ditto, at once, by the layer; written to x"),
            Some(("frame_generator".into(), "default (DLSS where the card has it, else FSR)".into(), "ditto".into()))
        );
        assert_eq!(menu_change("settings       menu: LARP_FG_BACKEND=streamline"), None);
        assert_eq!(menu_change("settings       menu: nvapi_cvv off -> on, at the next start (host); written to x"), None);
        assert_eq!(mode_of_scale(0.5799999833106995), Some("balanced"));
        assert_eq!(mode_of_scale(0.7699999809265137), Some("ultra quality"));
        assert_eq!(mode_of_scale(0.9), None);
        assert_eq!(upscaler_key("the title's own"), "off");
        assert_eq!(upscaler_key("XeSS"), "xess");
    }

    /// The frame reset's upscaler is its own `upscaler=` key, never the tail of a longer one.
    #[test]
    fn reset_upscaler_is_the_whole_key() {
        let line = "2026-12-09T10:00:12.000000Z  INFO larp_gpu::dlss: upscaler: the settings' choice taken at the title's frame reset previous_upscaler=\"DLSS\" upscaler=\"the title's own\" scale=1.0";
        assert_eq!(kv_quoted(line, "upscaler").as_deref(), Some("the title's own"));
        assert_eq!(kv_quoted("x previous_upscaler=dlss", "upscaler"), None);
        assert_eq!(kv_quoted("upscaler=\"\" y", "upscaler"), None);
        let mut p = LogParser::new(FixedOffset::east_opt(0).unwrap());
        p.feed_line(line);
        assert_eq!(p.resets.len(), 1);
        assert_eq!(p.resets[0].1.as_deref(), Some("off"));
        assert_eq!(p.resets[0].2.as_deref(), Some("native"));
    }

    #[test]
    fn settings_start_changes_and_effective() {
        let m = analyze(&settings_log(true), brt(), None).summary;
        let st = m.settings.clone().unwrap();
        assert_eq!(st.upscaler_mode.as_deref(), Some("balanced"));
        assert_eq!(st.upscaler.as_deref(), Some("xess"));
        assert_eq!(st.frame_generation.as_deref(), Some("2x"));
        assert_eq!(st.reflex.as_deref(), Some("boost"));
        assert_eq!(st.object_detail_distance.as_deref(), Some("0.5"));
        assert_eq!(st.resolution.as_deref(), Some("1920x1080"));
        assert_eq!(st.frame_rate.as_deref(), Some("60"));
        assert_eq!(st.texture_detail, None);
        // The mode by the stamped reset (ultra quality never rendered); frame_generation untimed;
        // frame_generator is no quality key; the next start's change is not this run's.
        assert_eq!(
            m.settings_changes,
            vec![
                SettingChange { key: "upscaler_mode".into(), from: "balanced".into(), to: "quality".into(), t: Some(7.0), clock: Some("07:00:12".into()) },
                SettingChange { key: "frame_generation".into(), from: "2x".into(), to: "off".into(), t: None, clock: None },
            ]
        );
        let e = m.settings_effective.unwrap();
        // 2 windows of 10 at balanced, 8 at quality.
        assert_eq!(e.upscaler_mode.as_deref(), Some("quality"));
        assert_eq!(e.frame_generation, None);
        assert_eq!(e.reflex.as_deref(), Some("boost"));
        assert_eq!(e.frame_rate.as_deref(), Some("60"));
    }

    #[test]
    fn settings_without_reset_lines_stay_untimed() {
        let m = analyze(&settings_log(false), brt(), None).summary;
        let modes: Vec<_> = m.settings_changes.iter().filter(|c| c.key == "upscaler_mode").map(|c| (c.to.as_str(), c.t)).collect();
        assert_eq!(modes, vec![("quality", None), ("ultra quality", None), ("quality", None)]);
        let e = m.settings_effective.unwrap();
        assert_eq!(e.upscaler_mode, None);
        assert_eq!(e.resolution.as_deref(), Some("1920x1080"));
    }

    #[test]
    fn old_summary_without_settings_loads() {
        let s = analyze(&settings_log(true), brt(), None);
        let mut v = serde_json::to_value(&s).unwrap();
        let o = v["summary"].as_object_mut().unwrap();
        o.remove("settings");
        o.remove("settings_changes");
        o.remove("settings_effective");
        let back: Session = serde_json::from_value(v).unwrap();
        assert_eq!(back.summary.settings, None);
        assert!(back.summary.settings_changes.is_empty());
        assert_eq!(back.summary.settings_effective, None);
        // The A3-1 log (no menu changes): start settings only, effective = start.
        let a = analyze(A31, brt(), None).summary;
        assert!(a.settings_changes.is_empty());
        assert_eq!(a.settings_effective, a.settings.clone());
        assert_eq!(a.settings.and_then(|q| q.upscaler_mode).as_deref(), Some("balanced"));
    }

    /// Prints the summary of a real log: `SHIELDSIX_LOG=<path> cargo test -- --ignored real_log --nocapture`.
    #[test]
    #[ignore]
    fn real_log() {
        let path = std::env::var("SHIELDSIX_LOG").unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).to_string();
        let st = std::path::Path::new(&path).with_file_name("RTXMFG-Universal.status.json");
        let unlocker = std::fs::read_to_string(st).ok().and_then(|t| parse_unlocker_status(&t));
        let s = analyze(&text, brt(), unlocker.as_ref());
        println!("{}", serde_json::to_string_pretty(&s.summary).unwrap());
        println!("samples={} first={:?}", s.samples.len(), s.samples.first());
    }

    #[test]
    fn empty_log_is_harmless() {
        let s = analyze("", brt(), None);
        assert_eq!(s.samples.len(), 0);
        assert_eq!(s.summary.fps_avg, 0.0);
        assert_eq!(s.summary.stutters, 0);
    }

    #[test]
    fn live_feed_in_pieces_matches_whole() {
        let mut p = LogParser::new(brt());
        for chunk in A31.split_inclusive('\n').collect::<Vec<_>>().chunks(37) {
            for l in chunk {
                p.feed_line(l);
            }
        }
        assert_eq!(p.world_count(), 130);
        assert_eq!(p.world_samples(), analyze(A31, brt(), None).samples);
        let since = line_time("2026-12-09T09:23:30.000000Z x").unwrap();
        assert_eq!(p.world_samples_since(since).len(), 2);
    }
}
