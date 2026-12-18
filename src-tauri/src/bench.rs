//! "Teste de desempenho": the fixed test. Jogar with it on starts the game with `LARP_BENCH=1`
//! (through medir.ps1, as the other tests), the session is kept as "<data>-teste-desempenho", and
//! the player marks each part of the run with F2 (the build's `larp_gpu::bench`). The report reads
//! the session's play.log, as logs-teste\bench.py: with marks, the time of each frame between them
//! (FPS = frames over their time, p99 and worst frame by exact rank, hitches of 50 and 100 ms, VRAM
//! peak and median of the part's memory lines; "p99 in the worst stretches" = the 90th percentile of
//! the p99 of each 5 s window). Without marks (an older build), the 5 s windows with 1000+ draws.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

/// The build's switch for the test.
pub const VAR: &str = "LARP_BENCH";
/// The session folder's label.
pub const LABEL: &str = "teste-desempenho";
/// The key the build marks a part with.
pub const KEY: &str = "F2";

const WINDOW_US: u64 = 5_000_000;

/// Set by Jogar for a test run, taken when the game closes (the session's label).
static RUN: AtomicBool = AtomicBool::new(false);

pub fn arm(on: bool) {
    RUN.store(on, Ordering::SeqCst);
}

pub fn take() -> bool {
    RUN.swap(false, Ordering::SeqCst)
}

/// One part's figures (or the whole run's).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Metrics {
    /// Frames counted (None: from the 5 s windows).
    pub frames: Option<u64>,
    pub seconds: f64,
    pub fps: f64,
    pub p99_ms: f64,
    pub p99_worst_ms: f64,
    pub worst_ms: f64,
    pub h50: u64,
    pub h100: u64,
    pub vram_peak_mb: u64,
    pub vram_median_mb: u64,
    /// From the frame times between marks.
    pub exact: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Part {
    /// 1, 2, 3...: the screen names the first three (parado, centro, alta velocidade).
    pub n: u32,
    pub m: Metrics,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Report {
    pub id: String,
    pub parts: Vec<Part>,
    pub overall: Option<Metrics>,
    /// The log had the marks.
    pub marked: bool,
}

/// The exact rank of the `q`-th thousandth (counting from 1).
fn rank(sorted: &[u64], q: u64) -> u64 {
    let n = sorted.len() as u64;
    let at = (q * n).div_ceil(1000).clamp(1, n);
    sorted[(at - 1) as usize]
}

fn q90(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(((s.len() as f64 * 0.9) as usize).min(s.len().saturating_sub(1))).copied().unwrap_or(0.0)
}

fn median_u(v: &[u64]) -> u64 {
    if v.is_empty() {
        return 0;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2 }
}

fn median_f(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// The figures of a part's frame times (us) and memory lines (MB).
pub fn from_frames(us: &[u64], card: &[u64]) -> Option<Metrics> {
    if us.is_empty() {
        return None;
    }
    let mut sorted = us.to_vec();
    sorted.sort_unstable();
    let total: u64 = us.iter().sum();
    let mut windows: Vec<Vec<u64>> = Vec::new();
    let (mut cur, mut acc) = (Vec::new(), 0u64);
    for &t in us {
        cur.push(t);
        acc += t;
        if acc >= WINDOW_US {
            windows.push(std::mem::take(&mut cur));
            acc = 0;
        }
    }
    if !cur.is_empty() && (acc >= 1_000_000 || windows.is_empty()) {
        windows.push(cur);
    }
    let p99w: Vec<f64> = windows
        .into_iter()
        .map(|mut w| {
            w.sort_unstable();
            rank(&w, 990) as f64 / 1e3
        })
        .collect();
    let seconds = total as f64 / 1e6;
    Some(Metrics {
        frames: Some(us.len() as u64),
        seconds,
        fps: if total > 0 { us.len() as f64 / seconds } else { 0.0 },
        p99_ms: rank(&sorted, 990) as f64 / 1e3,
        p99_worst_ms: q90(&p99w),
        worst_ms: *sorted.last().unwrap() as f64 / 1e3,
        h50: us.iter().filter(|&&t| t >= 50_000).count() as u64,
        h100: us.iter().filter(|&&t| t >= 100_000).count() as u64,
        vram_peak_mb: card.iter().copied().max().unwrap_or(0),
        vram_median_mb: median_u(card),
        exact: true,
    })
}

/// The number after `key` in `line` (digits and one dot).
fn num_after(line: &str, key: &str) -> Option<f64> {
    let at = line.find(key)? + key.len();
    let s: String = line[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    s.parse().ok()
}

/// The part's number in "bench: trecho N <rest>", and the rest.
fn bench_line(line: &str) -> Option<(u32, &str)> {
    let at = line.find("bench: trecho ")? + "bench: trecho ".len();
    let rest = &line[at..];
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let n = rest[..digits].parse().ok()?;
    Some((n, rest[digits..].trim_start()))
}

fn card_mb(line: &str) -> Option<u64> {
    if !line.contains("card memory summary") {
        return None;
    }
    num_after(line, " card_mb=").map(|v| v as u64)
}

/// Without marks: the 5 s windows with 1000+ draws (logs-teste\rel.py).
fn from_windows(text: &str) -> Option<Metrics> {
    let (mut fps, mut p99, mut longest, mut hitches, mut card) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut draws = 0u64;
    for line in text.lines() {
        if line.contains(" ms/frame") && line.contains(" draws/frame") {
            let d = line.split(" draws/frame").next().and_then(|h| h.rsplit(", ").next()).and_then(|v| v.trim().parse().ok());
            draws = d.unwrap_or(0);
            if draws >= 1000 {
                let f = line.split(" fps, ").next().and_then(|h| h.rsplit(' ').next()).and_then(|v| v.parse::<f64>().ok());
                if let Some(f) = f {
                    fps.push(f);
                }
            }
            continue;
        }
        if draws < 1000 {
            continue;
        }
        if line.contains("times between presents over") {
            if let (Some(a), Some(b)) = (num_after(line, "99th "), num_after(line, "longest ")) {
                p99.push(a);
                longest.push(b);
            }
        } else if line.contains("hitch: frame interval exceeded threshold") {
            if let Some(v) = num_after(line, "dt_ms=") {
                hitches.push(v);
            }
        } else if let Some(c) = card_mb(line) {
            card.push(c);
        }
    }
    if fps.is_empty() {
        return None;
    }
    Some(Metrics {
        frames: None,
        seconds: 5.0 * fps.len() as f64,
        fps: fps.iter().sum::<f64>() / fps.len() as f64,
        p99_ms: median_f(&p99),
        p99_worst_ms: q90(&p99),
        worst_ms: longest.iter().copied().fold(0.0, f64::max),
        h50: hitches.iter().filter(|&&h| h >= 50.0).count() as u64,
        h100: hitches.iter().filter(|&&h| h >= 100.0).count() as u64,
        vram_peak_mb: card.iter().copied().max().unwrap_or(0),
        vram_median_mb: median_u(&card),
        exact: false,
    })
}

/// The report of a play.log's text.
pub fn report(id: &str, text: &str) -> Report {
    // part -> (frame times, memory lines)
    let mut parts: std::collections::BTreeMap<u32, (Vec<u64>, Vec<u64>)> = Default::default();
    let mut open: Option<u32> = None;
    for line in text.lines() {
        if let Some((n, rest)) = bench_line(line) {
            if let Some(times) = rest.strip_prefix("quadros us:") {
                parts.entry(n).or_default().0.extend(times.split_whitespace().filter_map(|t| t.parse::<u64>().ok()));
            } else if rest.starts_with("inicio") {
                parts.entry(n).or_default();
                open = Some(n);
            } else if rest.starts_with("fim") {
                open = None;
            }
            continue;
        }
        if let (Some(n), Some(c)) = (open, card_mb(line)) {
            parts.entry(n).or_default().1.push(c);
        }
    }
    let (mut all, mut cards) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    for (n, (us, card)) in parts {
        if let Some(m) = from_frames(&us, &card) {
            all.extend(us);
            cards.extend(card);
            out.push(Part { n, m });
        }
    }
    if out.is_empty() {
        return Report { id: id.to_string(), parts: Vec::new(), overall: from_windows(text), marked: false };
    }
    Report { id: id.to_string(), parts: out, overall: from_frames(&all, &cards), marked: true }
}

/// The report of a kept session.
pub fn report_in(root: &Path, id: &str) -> Result<Report, String> {
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return Err("Sessão inválida.".into());
    }
    let log = root.join(id).join("play.log");
    let bytes = std::fs::read(&log).map_err(|_| "Essa sessão não foi encontrada.".to_string())?;
    Ok(report(id, &String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked_log() -> String {
        let mut l = vec!["2026-12-18T00:00:00Z  INFO larp_gpu::host: 30.0 fps, 33 ms/frame (x), 5000 draws/frame; y".to_string()];
        for (n, base) in [(1u32, 16_000u64), (2, 30_000)] {
            l.push(format!("t  INFO larp_gpu::bench: bench: trecho {n} inicio"));
            let mut us: Vec<u64> = (0..1000).map(|i| base + i % 7).collect();
            us[10] = 120_000;
            us[20] = 60_000;
            for c in us.chunks(120) {
                l.push(format!("t  INFO larp_gpu::bench: bench: trecho {n} quadros us: {}", c.iter().map(u64::to_string).collect::<Vec<_>>().join(" ")));
            }
            l.push(format!("t  INFO larp_gpu::cardmem: card memory summary pools=Textures 1 ram_mb=1 card_mb={} budget_mb=1", 6000 + n * 100));
            l.push(format!("t  INFO larp_gpu::bench: bench: trecho {n} fim: 1000 quadros"));
        }
        // outside a part: not counted
        l.push("t  INFO larp_gpu::cardmem: card memory summary card_mb=9999 budget_mb=1".into());
        l.join("\n")
    }

    #[test]
    fn the_rank_is_the_exact_position() {
        let v: Vec<u64> = (1..=1000).collect();
        assert_eq!(rank(&v, 990), 990);
        assert_eq!(rank(&v, 1000), 1000);
        assert_eq!(rank(&[10, 10, 30], 990), 30);
        assert_eq!(rank(&[5], 990), 5);
    }

    #[test]
    fn marked_parts_use_their_own_frames() {
        let r = report("s", &marked_log());
        assert!(r.marked);
        assert_eq!(r.parts.len(), 2);
        let p1 = &r.parts[0].m;
        assert_eq!(p1.frames, Some(1000));
        assert_eq!((p1.h50, p1.h100), (2, 1));
        assert_eq!(p1.worst_ms, 120.0);
        assert_eq!((p1.vram_peak_mb, p1.vram_median_mb), (6100, 6100));
        assert!(p1.exact);
        assert!((p1.fps - 1000.0 / p1.seconds).abs() < 1e-9);
        let all = r.overall.unwrap();
        assert_eq!(all.frames, Some(2000));
        assert_eq!((all.h50, all.h100), (4, 2));
        assert_eq!((all.vram_peak_mb, all.vram_median_mb), (6200, 6150));
    }

    #[test]
    fn without_marks_the_windows_are_used() {
        let log = "\
a INFO larp_gpu::host: times between presents over 249 frames: shortest 6.5 ms, median 16.7, 95th percentile 17.3, 99th 149.7, longest 379.6; change
a INFO larp_gpu::host: 34.8 fps, 28.7 ms/frame (0.4 ms preparing), 1 draws/frame; dropped
a INFO larp_gpu::host: times between presents over 249 frames: shortest 6.5 ms, median 16.7, 95th percentile 17.3, 99th 40.0, longest 80.0; change
a INFO larp_gpu::host: 25.0 fps, 40.0 ms/frame (0.4 ms preparing), 5000 draws/frame; dropped
a INFO larp_gpu::host: times between presents over 125 frames: shortest 6.5 ms, median 16.7, 95th percentile 17.3, 99th 50.0, longest 90.0; change
a WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=120.5 present_ms=0.7
a INFO larp_gpu::cardmem: card memory summary pools=Textures 1 card_mb=7000 budget_mb=1
a INFO larp_gpu::host: 27.0 fps, 37.0 ms/frame (0.4 ms preparing), 6000 draws/frame; dropped
a INFO larp_gpu::host: times between presents over 125 frames: shortest 6.5 ms, median 16.7, 95th percentile 17.3, 99th 60.0, longest 70.0; change
";
        let r = report("s", log);
        assert!(!r.marked && r.parts.is_empty());
        let m = r.overall.unwrap();
        assert_eq!(m.frames, None);
        assert!(!m.exact);
        assert_eq!(m.fps, 26.0);
        assert_eq!(m.p99_ms, 55.0);
        assert_eq!(m.p99_worst_ms, 60.0);
        assert_eq!(m.worst_ms, 90.0);
        assert_eq!((m.h50, m.h100), (1, 1));
        assert_eq!(m.vram_peak_mb, 7000);
    }

    #[test]
    fn an_empty_log_has_no_figures() {
        let r = report("s", "nothing here\n");
        assert!(!r.marked && r.overall.is_none());
    }

    #[test]
    fn the_session_id_cannot_leave_the_folder() {
        let root = std::env::temp_dir();
        for bad in ["", "..", "a/../b", "a\\b"] {
            assert!(report_in(&root, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_run_flag_is_taken_once() {
        arm(true);
        assert!(take());
        assert!(!take());
    }
}
