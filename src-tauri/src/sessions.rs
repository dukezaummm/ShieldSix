//! Sessions kept in %LOCALAPPDATA%\ShieldSix\sessions\<AAAAMMDD-HHMMSS>[-label]\:
//! play.log (as the game wrote it), the unlocker's status/log when present,
//! and summary.json (the parsed session, a cache redone when the parser changes).

use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use crate::build_id::BuildIdentity;
use crate::larp::{self, Larp};
use crate::perf::{self, Session, SessionSummary};

const LOG: &str = "play.log";
const SUMMARY: &str = "summary.json";
const UNLOCKER_STATUS: &str = "RTXMFG-Universal.status.json";

#[derive(Serialize, Deserialize)]
struct Cache {
    parser_version: u32,
    log_sha256: String,
    #[serde(default)]
    label: Option<String>,
    /// The larp.exe the launcher started for this run (by hash). Kept when the log is parsed again.
    #[serde(default)]
    build: Option<BuildIdentity>,
    /// The real time played (seconds, game opened to game closed), recorded when the run is saved.
    /// Kept when the log is parsed again; None in older sessions and imported logs.
    #[serde(default)]
    played_s: Option<f64>,
    session: Session,
}

pub fn root() -> PathBuf {
    let d = crate::prefs::data_dir().join("sessions");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn local_offset() -> FixedOffset {
    *Local::now().offset()
}

/// A session id is one folder name under the root: no separators, no dots-only names.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !id.starts_with('.')
}

fn dir_of(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err(format!("sessao invalida: {id}"));
    }
    let d = root.join(id);
    if d.join(LOG).is_file() {
        Ok(d)
    } else {
        Err(format!("sessao nao encontrada: {id}"))
    }
}

/// Folder-safe form of a label: letters, digits and hyphens, at most 60.
pub fn slug(label: &str) -> String {
    let mut s = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-');
    s.chars().take(60).collect::<String>().trim_end_matches('-').to_string()
}

/// "20261209-061133" from a folder name, as local time.
fn folder_time(id: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(id.get(..15)?, "%Y%m%d-%H%M%S").ok()
}

fn default_label(id: &str) -> String {
    if let Some(rest) = id.get(16..).filter(|r| !r.is_empty() && id.as_bytes().get(15) == Some(&b'-')) {
        return rest.to_string();
    }
    folder_time(id).map(|t| t.format("%d/%m/%Y %H:%M").to_string()).unwrap_or_else(|| id.to_string())
}

fn read_unlocker(dir: &Path) -> Option<perf::UnlockerStatus> {
    std::fs::read_to_string(dir.join(UNLOCKER_STATUS)).ok().and_then(|t| perf::parse_unlocker_status(&t))
}

/// The unlocker's status file kept with a session, as written.
pub fn unlocker_raw_in(root: &Path, id: &str) -> Option<String> {
    std::fs::read_to_string(dir_of(root, id).ok()?.join(UNLOCKER_STATUS)).ok()
}

/// The first lines of a play.log, before its first stamped line (build, exe, os, settings...).
pub fn header_of(log: &Path) -> Vec<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    if let Ok(f) = std::fs::File::open(log) {
        let _ = f.take(256 * 1024).read_to_end(&mut buf);
    }
    crate::export::log_header(&String::from_utf8_lossy(&buf))
}

/// The header of a kept session's play.log.
pub fn header_in(root: &Path, id: &str) -> Vec<String> {
    dir_of(root, id).map(|d| header_of(&d.join(LOG))).unwrap_or_default()
}

/// The session of one folder: from its cache, or parsed again (and cached).
pub fn load_in(root: &Path, id: &str) -> Result<Session, String> {
    let dir = dir_of(root, id)?;
    let cache_path = dir.join(SUMMARY);
    let cached: Option<Cache> = std::fs::read_to_string(&cache_path).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached {
        if c.parser_version == perf::PARSER_VERSION {
            let mut s = c.session.clone();
            finish_summary(&mut s.summary, id, c.label.as_deref(), c.build.as_ref(), c.played_s);
            return Ok(s);
        }
    }
    let bytes = std::fs::read(dir.join(LOG)).map_err(|e| format!("nao consegui ler o play.log da sessao: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut s = perf::analyze(&text, local_offset(), read_unlocker(&dir).as_ref());
    let (label, build, played_s) = cached.map(|c| (c.label, c.build, c.played_s)).unwrap_or_default();
    let cache = Cache { parser_version: perf::PARSER_VERSION, log_sha256: sha_bytes(&bytes), label: label.clone(), build: build.clone(), played_s, session: s.clone() };
    if let Ok(t) = serde_json::to_string(&cache) {
        let _ = crate::prefs::write_atomic(&cache_path, t.as_bytes());
    }
    finish_summary(&mut s.summary, id, label.as_deref(), build.as_ref(), played_s);
    Ok(s)
}

/// Records the larp.exe and the real time played of a run in its session's cache (written once,
/// when the run is saved).
fn record_run(root: &Path, id: &str, build: Option<&BuildIdentity>, played_s: Option<f64>) -> Result<(), String> {
    let cache_path = dir_of(root, id)?.join(SUMMARY);
    let mut cache: Cache = std::fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("o resumo da sessao nao pode ser gravado")?;
    if let Some(b) = build {
        cache.build = Some(b.clone());
    }
    if let Some(p) = played_s {
        cache.played_s = Some(p);
    }
    let t = serde_json::to_string(&cache).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&cache_path, t.as_bytes())
}

fn finish_summary(m: &mut SessionSummary, id: &str, label: Option<&str>, build: Option<&BuildIdentity>, played_s: Option<f64>) {
    m.exe_build = build.cloned();
    m.played_s = played_s;
    m.id = id.to_string();
    m.label = label.map(str::to_string).unwrap_or_else(|| default_label(id));
    if m.started_at.is_empty() {
        m.started_at = folder_time(id).map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string()).unwrap_or_default();
    }
}

fn sha_bytes(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    larp::hex(&Sha256::digest(b))
}

/// A session counts only if the world ran (a menu-only run has no frames and 0 s of play).
fn has_world(m: &SessionSummary) -> bool {
    m.duration_s > 0.0 && m.fps_median > 0.0
}

pub fn list_in(root: &Path) -> Vec<SessionSummary> {
    let mut out: Vec<SessionSummary> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter_map(|id| load_in(root, &id).ok().map(|s| s.summary))
                .filter(has_world)
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
    out
}

pub fn rename_in(root: &Path, id: &str, label: &str) -> Result<SessionSummary, String> {
    let dir = dir_of(root, id)?;
    let clean: String = label.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(80).collect();
    if clean.is_empty() {
        return Err("o nome nao pode ficar vazio".into());
    }
    let s = load_in(root, id)?;
    let cache_path = dir.join(SUMMARY);
    let mut cache: Cache = std::fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("o resumo da sessao nao pode ser gravado")?;
    cache.label = Some(clean.clone());
    let t = serde_json::to_string(&cache).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&cache_path, t.as_bytes())?;
    let mut m = s.summary;
    m.label = clean;
    Ok(m)
}

/// A free folder for a session started at `when`, with an optional label.
fn new_dir(root: &Path, when: NaiveDateTime, label: Option<&str>) -> PathBuf {
    let base = match label.map(slug).filter(|l| !l.is_empty()) {
        Some(l) => format!("{}-{l}", when.format("%Y%m%d-%H%M%S")),
        None => when.format("%Y%m%d-%H%M%S").to_string(),
    };
    let mut d = root.join(&base);
    let mut n = 2;
    while d.exists() {
        d = root.join(format!("{base}-{n}"));
        n += 1;
    }
    d
}

/// Hashes of every kept play.log (from the caches; parsed when a cache is missing).
fn known_hashes(root: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            let cached = std::fs::read_to_string(e.path().join(SUMMARY)).ok().and_then(|t| serde_json::from_str::<Cache>(&t).ok());
            match cached {
                Some(c) => Some(c.log_sha256),
                None => {
                    let _ = load_in(root, &id);
                    std::fs::read(e.path().join(LOG)).ok().map(|b| sha_bytes(&b))
                }
            }
        })
        .collect()
}

/// The local time of a log's first stamped line.
fn log_start(text: &str) -> Option<NaiveDateTime> {
    text.lines().take(400).find_map(|l| perf::line_time(&perf::strip_ansi(l))).map(|t| t.with_timezone(&Local).naive_local())
}

/// Copies the play.log files of Diagnostics (any depth) that are not kept yet (by hash).
pub fn import_in(root: &Path, larp: &Larp) -> Result<u32, String> {
    let mut known = known_hashes(root);
    let mut found = Vec::new();
    collect_logs(&larp.diagnostics(), 0, &mut found);
    found.sort();
    let mut imported = 0;
    for log in found {
        let Ok(bytes) = std::fs::read(&log) else { continue };
        if bytes.is_empty() {
            continue;
        }
        let sha = sha_bytes(&bytes);
        if known.contains(&sha) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let src_dir = log.parent().unwrap_or(Path::new("."));
        let when = log_start(&text)
            .or_else(|| {
                let m = std::fs::metadata(&log).ok()?.modified().ok()?;
                Some(DateTime::<Local>::from(m).naive_local())
            })
            .unwrap_or_else(|| Local::now().naive_local());
        let label = src_dir.file_name().and_then(|n| n.to_str()).filter(|n| !n.eq_ignore_ascii_case("Diagnostics"));
        let dir = new_dir(root, when, label);
        std::fs::create_dir_all(&dir).map_err(|e| format!("nao consegui criar {}: {e}", dir.display()))?;
        std::fs::write(dir.join(LOG), &bytes).map_err(|e| format!("nao consegui copiar {}: {e}", log.display()))?;
        if let Ok(rd) = std::fs::read_dir(src_dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n == UNLOCKER_STATUS || (n.starts_with("RTXMFG-larp-") && n.ends_with(".log") && !n.contains(".previous")) {
                    let _ = std::fs::copy(e.path(), dir.join(&n));
                }
            }
        }
        if let Some(id) = dir.file_name().and_then(|n| n.to_str()) {
            let _ = load_in(root, id);
        }
        known.push(sha);
        imported += 1;
    }
    Ok(imported)
}

fn collect_logs(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            collect_logs(&p, depth + 1, out);
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(LOG) {
            out.push(p);
        }
    }
}

/// After a run: copies the LARP's logs\play.log (when written by this run)
/// and the unlocker's files (when touched by it) into a new session. `build`: the larp.exe as it was
/// when the run started (by hash), kept with the session.
/// `played_s`: the real time played (game opened to game closed), kept in the session's cache.
pub fn save_run(root: &Path, larp: &Larp, started: DateTime<Utc>, label: Option<&str>, build: Option<&BuildIdentity>, played_s: Option<f64>) -> Result<Option<String>, String> {
    let log = larp.play_log();
    let fresh = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .map(|m| DateTime::<Utc>::from(m) >= started - chrono::Duration::seconds(5))
            .unwrap_or(false)
    };
    if !fresh(&log) {
        return Ok(None);
    }
    let bytes = std::fs::read(&log).map_err(|e| format!("nao consegui ler {}: {e}", log.display()))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let when = Local.from_utc_datetime(&started.naive_utc()).naive_local();
    let dir = new_dir(root, when, label);
    std::fs::create_dir_all(&dir).map_err(|e| format!("nao consegui criar {}: {e}", dir.display()))?;
    std::fs::write(dir.join(LOG), &bytes).map_err(|e| format!("nao consegui copiar o play.log: {e}"))?;
    for f in larp.unlocker_files() {
        if fresh(&f) {
            if let Some(n) = f.file_name() {
                let _ = std::fs::copy(&f, dir.join(n));
            }
        }
    }
    let id = dir.file_name().and_then(|n| n.to_str()).map(str::to_string).ok_or("nome de sessao invalido")?;
    let s = load_in(root, &id)?;
    // Opened and closed in the menu: no world frames, nothing to measure. Drop the folder we just made.
    if !has_world(&s.summary) {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(None);
    }
    if build.is_some() || played_s.is_some() {
        record_run(root, &id, build, played_s.filter(|p| p.is_finite() && *p > 0.0).map(|p| p.round()))?;
    }
    Ok(Some(id))
}

/// The last `lines` lines of the current logs\play.log, without ANSI codes.
pub fn tail_log(larp: &Larp, lines: usize) -> Result<String, String> {
    use std::io::{Read, Seek, SeekFrom};
    let lines = lines.clamp(1, 5000);
    let path = larp.play_log();
    // No play.log yet is the normal state before the first game: empty, not an error.
    let mut f = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e.to_string()),
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let want = (lines as u64 * 600).min(len);
    f.seek(SeekFrom::Start(len - want)).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(want as usize);
    f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let all: Vec<&str> = text.lines().collect();
    // The first line of a cut read is partial.
    let skip = usize::from(want < len && !all.is_empty());
    let from = all.len().saturating_sub(lines).max(skip);
    Ok(all[from..].iter().map(|l| perf::strip_ansi(l)).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-sessions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn slugs_and_labels() {
        assert_eq!(slug("teste-ryzen-2-6threads"), "teste-ryzen-2-6threads");
        assert_eq!(slug("Sessao nativa A3 #1 "), "sessao-nativa-a3-1");
        assert_eq!(default_label("20261209-061133-teste-ryzen-1-8threads"), "teste-ryzen-1-8threads");
        assert_eq!(default_label("20261209-061133"), "09/12/2026 06:11");
        assert!(!valid_id("..\\x") && !valid_id("a/b") && !valid_id(".."));
        assert!(valid_id("20261209-061133-x"));
    }

    #[test]
    fn import_then_dedupe_and_rename() {
        let root = temp_root("import");
        let larp_root = temp_root("import-larp");
        let larp = Larp::new(&larp_root);
        let diag = larp.diagnostics().join("sessao-nativa-A3-1-20261209");
        std::fs::create_dir_all(&diag).unwrap();
        std::fs::write(diag.join("play.log"), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        std::fs::write(diag.join(UNLOCKER_STATUS), include_str!("../tests/fixtures/a3-1-unlocker.status.json")).unwrap();
        assert_eq!(import_in(&root, &larp).unwrap(), 1);
        assert_eq!(import_in(&root, &larp).unwrap(), 0);
        let list = list_in(&root);
        assert_eq!(list.len(), 1);
        let m = &list[0];
        assert!(m.id.ends_with("-sessao-nativa-a3-1-20261209"), "{}", m.id);
        assert_eq!(m.label, "sessao-nativa-a3-1-20261209");
        assert_eq!(m.stutters, 13);
        assert!(m.out_fps_avg.is_some());
        let s = load_in(&root, &m.id).unwrap();
        assert_eq!(s.samples.len(), 130);
        let r = rename_in(&root, &m.id, "  A3-1 nativa  ").unwrap();
        assert_eq!(r.label, "A3-1 nativa");
        assert_eq!(list_in(&root)[0].label, "A3-1 nativa");
        assert!(load_in(&root, "nope").is_err());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&larp_root);
    }

    #[test]
    fn save_run_ignores_an_old_log() {
        let root = temp_root("save");
        let larp_root = temp_root("save-larp");
        let larp = Larp::new(&larp_root);
        std::fs::create_dir_all(larp.logs()).unwrap();
        std::fs::write(larp.play_log(), "2026-12-09T10:00:00.000000Z  INFO x: hello\n").unwrap();
        let future = Utc::now() + chrono::Duration::hours(1);
        assert_eq!(save_run(&root, &larp, future, None, None, None).unwrap(), None);
        let past = Utc::now() - chrono::Duration::minutes(1);
        // A run that never left the menu: no world frames, nothing is kept.
        assert_eq!(save_run(&root, &larp, past, Some("menu"), None, None).unwrap(), None);
        assert!(std::fs::read_dir(&root).map(|d| d.count()).unwrap_or(0) == 0);
        assert_eq!(tail_log(&larp, 5).unwrap(), "2026-12-09T10:00:00.000000Z  INFO x: hello");
        // A missing play.log (before the first game) is an empty log, never an error.
        std::fs::remove_file(larp.play_log()).unwrap();
        assert_eq!(tail_log(&larp, 5).unwrap(), "");
        std::fs::write(larp.play_log(), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let id = save_run(&root, &larp, past, Some("teste-ryzen-1-8threads"), None, None).unwrap().unwrap();
        assert!(id.ends_with("-teste-ryzen-1-8threads"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&larp_root);
    }

    #[test]
    fn build_of_the_run_is_kept_and_old_sessions_have_none() {
        use crate::build_id::{classify, known, BuildKind};
        let root = temp_root("build");
        let larp_root = temp_root("build-larp");
        let larp = Larp::new(&larp_root);
        std::fs::create_dir_all(larp.logs()).unwrap();
        std::fs::write(larp.play_log(), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let past = Utc::now() - chrono::Duration::minutes(1);
        let b = classify(Some(&"cd".repeat(32)), &[], known(), Some("LarpCity v1.3.0 - Windows NVIDIA"));
        assert_eq!(b.kind, BuildKind::Unknown);
        let id = save_run(&root, &larp, past, Some("custom"), Some(&b), None).unwrap().unwrap();
        let m = load_in(&root, &id).unwrap().summary;
        assert_eq!(m.exe_build.as_ref(), Some(&b));
        assert_eq!(m.exe_build.as_ref().and_then(|x| x.short.as_deref()), Some("CDCDCDCD"));
        assert_eq!(m.exe_build.as_ref().and_then(|x| x.sha256.clone()), Some("CD".repeat(32)));
        // survives a rename, a parser change (the session parsed again) and the list
        rename_in(&root, &id, "outra").unwrap();
        let p = root.join(&id).join(SUMMARY);
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v["parser_version"] = serde_json::json!(0);
        std::fs::write(&p, v.to_string()).unwrap();
        let again = list_in(&root);
        assert_eq!(again[0].exe_build.as_ref(), Some(&b));
        assert_eq!(again[0].label, "outra");
        // an old cache without the field: no build, nothing breaks
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("build");
        v["session"]["summary"].as_object_mut().unwrap().remove("exe_build");
        std::fs::write(&p, v.to_string()).unwrap();
        assert_eq!(load_in(&root, &id).unwrap().summary.exe_build, None);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&larp_root);
    }

    #[test]
    fn played_time_is_kept_and_old_sessions_fall_back() {
        let root = temp_root("played");
        let larp_root = temp_root("played-larp");
        let larp = Larp::new(&larp_root);
        std::fs::create_dir_all(larp.logs()).unwrap();
        std::fs::write(larp.play_log(), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let past = Utc::now() - chrono::Duration::minutes(1);
        // 47 min 12.4 s of real play, without a build identity: recorded, rounded to the second
        let id = save_run(&root, &larp, past, Some("tempo"), None, Some(2832.4)).unwrap().unwrap();
        let m = load_in(&root, &id).unwrap().summary;
        assert_eq!(m.played_s, Some(2832.0));
        assert!(m.duration_s > 0.0);
        // survives a rename and a parser change (the log parsed again)
        rename_in(&root, &id, "outra").unwrap();
        let p = root.join(&id).join(SUMMARY);
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v["parser_version"] = serde_json::json!(0);
        std::fs::write(&p, v.to_string()).unwrap();
        assert_eq!(list_in(&root)[0].played_s, Some(2832.0));
        // an old cache without the field: None (the screens fall back to the measured duration)
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("played_s");
        v["session"]["summary"].as_object_mut().unwrap().remove("played_s");
        std::fs::write(&p, v.to_string()).unwrap();
        assert_eq!(load_in(&root, &id).unwrap().summary.played_s, None);
        // a zero or broken time is never recorded
        std::fs::write(larp.play_log(), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let id2 = save_run(&root, &larp, past, Some("zero"), None, Some(0.0)).unwrap().unwrap();
        assert_eq!(load_in(&root, &id2).unwrap().summary.played_s, None);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&larp_root);
    }

    #[test]
    fn v2_cache_without_settings_is_parsed_again_keeping_label_and_build() {
        use crate::build_id::{classify, known};
        let root = temp_root("settings");
        let larp_root = temp_root("settings-larp");
        let larp = Larp::new(&larp_root);
        std::fs::create_dir_all(larp.logs()).unwrap();
        std::fs::write(larp.play_log(), include_str!("../tests/fixtures/a3-1-filtered.log")).unwrap();
        let past = Utc::now() - chrono::Duration::minutes(1);
        let b = classify(Some(&"ab".repeat(32)), &[], known(), None);
        let id = save_run(&root, &larp, past, Some("v2"), Some(&b), None).unwrap().unwrap();
        rename_in(&root, &id, "rotulo").unwrap();
        // Make it an old (v2) cache: no settings fields in the summary.
        let p = root.join(&id).join(SUMMARY);
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v["parser_version"] = serde_json::json!(2);
        for k in ["settings", "settings_changes", "settings_effective"] {
            v["session"]["summary"].as_object_mut().unwrap().remove(k);
        }
        std::fs::write(&p, v.to_string()).unwrap();
        let m = load_in(&root, &id).unwrap().summary;
        assert_eq!(m.label, "rotulo");
        assert_eq!(m.exe_build.as_ref(), Some(&b));
        assert_eq!(m.settings.as_ref().and_then(|q| q.upscaler_mode.as_deref()), Some("balanced"));
        assert_eq!(m.settings_effective.as_ref().and_then(|q| q.frame_rate.as_deref()), Some("60"));
        // Rewritten at the current version.
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["parser_version"], serde_json::json!(perf::PARSER_VERSION));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&larp_root);
    }
}
