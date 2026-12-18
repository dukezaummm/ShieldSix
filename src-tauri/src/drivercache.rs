//! The NVIDIA driver's shader cache (`%LOCALAPPDATA%\NVIDIA\DXCache`) kept from growing without end.
//!
//! The driver opens its whole cache file at every start of the game; a file of tens of GB costs
//! memory and a long first minute. A cache file over the cap for this PC's memory (8 GB up to 16 GB
//! of RAM, 16 GB up to 32 GB, 32 GB above) is set aside (renamed `.old`) with the game closed: the
//! driver makes a new one. What was set aside is deleted 7 days later, so a mistake can be undone
//! by renaming it back. Only files named as the driver names them (16 hex digits, `.nvph`) are
//! touched, never the shared memory files or anything else in the folder.
//!
//! The idea and the tiers are Kelvaroq 0.3.1's (launcher/DriverCache.cs:11-110, GPL-3.0-or-later),
//! rewritten here. Kelvaroq touches only the files its engine lists as its own (`Known`, at most 16);
//! the build lists none, so the files the driver wrote while one of our games ran (changed between
//! its start and a few minutes after it closed) stand for that list ([`learn_in`], the 16 newest
//! kept): a cache file of another game or program is never set aside by the tidy.
//! Off switch: the "Limpar o cache de shaders do driver" preference (on by default).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

/// Days a set-aside file waits before it is deleted.
pub const KEEP_DAYS: u64 = 7;
const GIB: u64 = 1 << 30;
/// The record of when each file was set aside (in the launcher's sessions folder).
const ASIDE_FILE: &str = "dxcache-aside.json";
/// Cache files kept as the game's (Kelvaroq's `KnownMost`).
pub const KNOWN_MOST: usize = 16;

pub fn folder() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("NVIDIA").join("DXCache"))
}

/// The cap for a PC with `ram_mb` of memory (0: not read, taken as a small PC).
pub fn cap_bytes(ram_mb: u64) -> u64 {
    let gib = (ram_mb + 512) / 1024;
    let cap = if gib <= 16 { 8 } else if gib <= 32 { 16 } else { 32 };
    cap * GIB
}

/// A driver cache file: 16 lowercase hex digits and `.nvph`.
pub fn is_cache_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".nvph") else { return false };
    stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A file this module set aside: a cache name plus `.old`, `.old2` .. `.old99`.
pub fn is_aside_name(name: &str) -> bool {
    let Some(at) = name.find(".nvph.old") else { return false };
    let tail = &name[at + ".nvph.old".len()..];
    is_cache_name(&name[..at + ".nvph".len()]) && (tail.is_empty() || (tail.len() <= 2 && tail.bytes().all(|b| b.is_ascii_digit()) && !tail.starts_with('0') && tail != "1"))
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
struct Aside {
    /// set-aside name -> unix seconds when it was set aside
    #[serde(default)]
    at: std::collections::BTreeMap<String, u64>,
    /// The cache files the driver wrote while our game ran, newest first (at most [`KNOWN_MOST`]):
    /// the only ones the tidy may set aside.
    #[serde(default)]
    known: Vec<String>,
}

fn write_aside(p: &Path, a: &Aside) {
    if let Ok(b) = serde_json::to_vec_pretty(a) {
        let _ = crate::prefs::write_atomic(p, &b);
    }
}

/// The cache files in `dir` changed between `from` and `to` (unix seconds), by name.
fn written_between(dir: &Path, from: u64, to: u64) -> Vec<(String, u64)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<(String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            let at = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
            (m.is_file() && is_cache_name(&name) && at >= from && at <= to).then_some((name, m.len()))
        })
        .collect();
    names.sort();
    names
}

/// Records as the game's the cache files the driver wrote while it ran (`from` to `to`, unix
/// seconds): newest first, [`KNOWN_MOST`] kept, a file past the cap never pushed out (as Kelvaroq's
/// `Known` keeps the ones it still has to free).
pub fn learn_in(dir: &Path, record: &Path, from: u64, to: u64, cap: u64) {
    let written = written_between(dir, from, to);
    if written.is_empty() {
        return;
    }
    let mut aside = read_aside(record);
    let before = aside.clone();
    let size = |n: &str| std::fs::metadata(dir.join(n)).map(|m| m.len()).unwrap_or(0);
    let mut all: Vec<String> = written.into_iter().map(|(n, _)| n).collect();
    all.extend(aside.known.iter().cloned());
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|n| seen.insert(n.clone()));
    let held = all.iter().filter(|n| size(n) > cap).count();
    let mut room = KNOWN_MOST.saturating_sub(held);
    aside.known = all
        .into_iter()
        .filter(|n| {
            if size(n) > cap {
                return true;
            }
            let keep = room > 0;
            room = room.saturating_sub(1);
            keep
        })
        .collect();
    if aside != before {
        write_aside(record, &aside);
    }
}

fn aside_path() -> PathBuf {
    crate::sessions::root().join(ASIDE_FILE)
}

fn read_aside(p: &Path) -> Aside {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What one tidy did, for the log and the screen.
#[derive(Serialize, Debug, Default, Clone, PartialEq)]
pub struct Tidy {
    /// Files set aside now (name, bytes).
    pub set_aside: Vec<(String, u64)>,
    /// Files set aside 7 or more days ago and deleted now.
    pub deleted: usize,
    pub freed_bytes: u64,
}

impl Tidy {
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (n, b) in &self.set_aside {
            out.push(format!("Cache de shaders do driver: {n} ({} MB) separado; o driver faz um novo. Apagado em {KEEP_DAYS} dias.", b >> 20));
        }
        if self.deleted > 0 {
            out.push(format!("Cache de shaders do driver: {} arquivo(s) separados há {KEEP_DAYS} dias apagados, {} MB liberados.", self.deleted, self.freed_bytes >> 20));
        }
        out
    }
}

/// Sets aside every cache file in `dir` over `cap` that the game wrote ([`learn_in`]), and deletes what was set aside `KEEP_DAYS` or
/// more before `now` (a set-aside file with no record gets one now: its 7 days start today).
/// The caller makes sure the game is closed.
pub fn tidy_in(dir: &Path, record: &Path, cap: u64, now: u64) -> Tidy {
    let mut t = Tidy::default();
    let Ok(rd) = std::fs::read_dir(dir) else { return t };
    let mut aside = read_aside(record);
    let before = aside.clone();
    let mut names: Vec<(String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), m.len()))
        })
        .collect();
    names.sort();
    for (name, len) in &names {
        if !is_cache_name(name) || *len <= cap || !aside.known.contains(name) {
            continue;
        }
        let from = dir.join(name);
        let Some(to) = (1..100).map(|n| if n == 1 { format!("{name}.old") } else { format!("{name}.old{n}") }).find(|n| !dir.join(n).exists()) else {
            continue;
        };
        if std::fs::rename(&from, dir.join(&to)).is_ok() {
            aside.at.insert(to, now);
            aside.known.retain(|k| k != name);
            t.set_aside.push((name.clone(), *len));
        }
    }
    let keep = KEEP_DAYS * 24 * 3600;
    for (name, len) in &names {
        if !is_aside_name(name) {
            continue;
        }
        let at = *aside.at.entry(name.clone()).or_insert(now);
        if now.saturating_sub(at) >= keep && std::fs::remove_file(dir.join(name)).is_ok() {
            aside.at.remove(name);
            t.deleted += 1;
            t.freed_bytes += len;
        }
    }
    // records of files no longer there (renamed back or deleted by hand)
    aside.at.retain(|n, _| dir.join(n).is_file());
    if aside != before {
        write_aside(record, &aside);
    }
    t
}

/// [`tidy_in`] on this PC, with the game closed and the preference on; nothing otherwise.
pub fn tidy() -> Tidy {
    let (ram_total_mb, _) = crate::memcheck::ram_mb();
    tidy_with(crate::prefs::load().dxcache_tidy, crate::game::running(), folder().as_deref(), &aside_path(), cap_bytes(ram_total_mb), now_unix())
}

/// [`tidy_in`] only with the preference on (`on`), no game open and a folder: else nothing is read.
fn tidy_with(on: bool, running: bool, dir: Option<&Path>, record: &Path, cap: u64, now: u64) -> Tidy {
    match dir {
        Some(dir) if on && !running => tidy_in(dir, record, cap, now),
        _ => Tidy::default(),
    }
}

/// "Reparar" on the crash card: the cache files the driver wrote while the last game ran (changed
/// between `from` and `to`, unix seconds) set aside whatever their size, so the driver makes them
/// again; the same 7 days before they are deleted. Kelvaroq's repair sets aside its engine's known
/// files (ShellRepair.cs, `DriverCacheTidy(true)`); the files the driver touched during the
/// session stand for that list here.
pub fn repair_in(dir: &Path, record: &Path, from: u64, to: u64, now: u64) -> Tidy {
    let mut t = Tidy::default();
    let names = written_between(dir, from, to);
    if names.is_empty() {
        return t;
    }
    let mut aside = read_aside(record);
    for (name, len) in names {
        let Some(to_name) = (1..100).map(|n| if n == 1 { format!("{name}.old") } else { format!("{name}.old{n}") }).find(|n| !dir.join(n).exists()) else {
            continue;
        };
        if std::fs::rename(dir.join(&name), dir.join(&to_name)).is_ok() {
            aside.at.insert(to_name, now);
            aside.known.retain(|k| *k != name);
            t.set_aside.push((name, len));
        }
    }
    if !t.set_aside.is_empty() {
        write_aside(record, &aside);
    }
    t
}

/// [`repair_in`] on this PC for the game that ran from `run.0` to `run.1` (a minute of margin
/// before, five after: the driver writes the file as the game closes). Game closed only.
pub fn repair(run: Option<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)>) -> Tidy {
    let (Some((from, to)), Some(dir)) = (run, folder()) else { return Tidy::default() };
    if crate::game::running() {
        return Tidy::default();
    }
    let from = (from.timestamp() - 60).max(0) as u64;
    let to = (to.timestamp() + 300).max(0) as u64;
    repair_in(&dir, &aside_path(), from, to, now_unix())
}

/// After a game that ran from `started`: waits a little (the driver may still hold the file right
/// after the game closed), records the cache files it wrote as the game's ([`learn_in`], a minute
/// of margin before the start) and then tidies. With the preference off nothing is read or kept.
pub fn tidy_after_game(started: chrono::DateTime<chrono::Utc>) -> Tidy {
    std::thread::sleep(Duration::from_secs(3));
    if !crate::prefs::load().dxcache_tidy || crate::game::running() {
        return Tidy::default();
    }
    let Some(dir) = folder() else { return Tidy::default() };
    let (ram_total_mb, _) = crate::memcheck::ram_mb();
    let cap = cap_bytes(ram_total_mb);
    let from = (started.timestamp() - 60).max(0) as u64;
    learn_in(&dir, &aside_path(), from, now_unix() + 60, cap);
    tidy_in(&dir, &aside_path(), cap, now_unix())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_follows_the_memory() {
        assert_eq!(cap_bytes(0), 8 * GIB);
        assert_eq!(cap_bytes(16 * 1024 - 200), 8 * GIB);
        assert_eq!(cap_bytes(16 * 1024), 8 * GIB);
        assert_eq!(cap_bytes(24 * 1024), 16 * GIB);
        assert_eq!(cap_bytes(32 * 1024), 16 * GIB);
        assert_eq!(cap_bytes(64 * 1024), 32 * GIB);
    }

    #[test]
    fn only_the_driver_names_are_touched() {
        assert!(is_cache_name("0002a91c415ef499.nvph"));
        assert!(!is_cache_name("0002A91C415EF499.nvph"));
        assert!(!is_cache_name("f4eb0000_ven_10de.dxcache-shm"));
        assert!(!is_cache_name("../0002a91c415ef49.nvph"));
        assert!(is_aside_name("0002a91c415ef499.nvph.old"));
        assert!(is_aside_name("0002a91c415ef499.nvph.old2"));
        assert!(is_aside_name("0002a91c415ef499.nvph.old99"));
        assert!(!is_aside_name("0002a91c415ef499.nvph.old1"));
        assert!(!is_aside_name("0002a91c415ef499.nvph.old100"));
        assert!(!is_aside_name("0002a91c415ef499.nvph"));
        assert!(!is_aside_name("x.nvph.old"));
    }

    #[test]
    fn over_the_cap_set_aside_then_deleted_after_seven_days() {
        let dir = std::env::temp_dir().join(format!("ss-dxcache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("record.json");
        std::fs::write(dir.join("0002a91c415ef499.nvph"), vec![0u8; 300]).unwrap();
        std::fs::write(dir.join("1c68a91c415ef499.nvph"), vec![0u8; 100]).unwrap();
        std::fs::write(dir.join("f4eb0000_ven_10de.dxcache-shm"), vec![0u8; 900]).unwrap();
        // another program's big cache file, written long before the game ran
        std::fs::write(dir.join("aaaaaaaaaaaaaaaa.nvph"), vec![0u8; 900]).unwrap();
        let old = std::fs::File::options().write(true).open(dir.join("aaaaaaaaaaaaaaaa.nvph")).unwrap();
        old.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000)).unwrap();
        drop(old);
        let day = 24 * 3600;
        // nothing learned yet: no file is the game's, nothing set aside
        assert_eq!(tidy_in(&dir, &rec, 200, 1_000_000), Tidy::default());
        // the game wrote two of them; the other big one (another program's) is never touched
        let now = now_unix();
        learn_in(&dir, &rec, now - 120, now + 120, 200);
        let t = tidy_in(&dir, &rec, 200, 1_000_000);
        assert_eq!(t.set_aside, vec![("0002a91c415ef499.nvph".to_string(), 300)]);
        assert!(dir.join("aaaaaaaaaaaaaaaa.nvph").is_file(), "not the game's: kept");
        assert!(dir.join("0002a91c415ef499.nvph.old").is_file());
        assert!(dir.join("1c68a91c415ef499.nvph").is_file(), "under the cap: kept");
        assert!(dir.join("f4eb0000_ven_10de.dxcache-shm").is_file(), "never the shared memory");
        // six days later: still there
        let t = tidy_in(&dir, &rec, 200, 1_000_000 + 6 * day);
        assert_eq!((t.set_aside.len(), t.deleted), (0, 0));
        assert!(dir.join("0002a91c415ef499.nvph.old").is_file());
        // a second big file the same day goes to .old2 (written again by the game: learned again)
        std::fs::write(dir.join("0002a91c415ef499.nvph"), vec![0u8; 300]).unwrap();
        assert_eq!(tidy_in(&dir, &rec, 200, 1_000_000 + 6 * day).set_aside.len(), 0, "set aside once: no longer the game's until written again");
        learn_in(&dir, &rec, now - 120, now + 120, 200);
        tidy_in(&dir, &rec, 200, 1_000_000 + 6 * day);
        assert!(dir.join("0002a91c415ef499.nvph.old2").is_file());
        // seven days after the first: only the first is deleted
        let t = tidy_in(&dir, &rec, 200, 1_000_000 + 7 * day);
        assert_eq!((t.deleted, t.freed_bytes), (1, 300));
        assert!(!dir.join("0002a91c415ef499.nvph.old").exists());
        assert!(dir.join("0002a91c415ef499.nvph.old2").is_file());
        assert!(t.lines().iter().all(|l| !l.contains('\u{2014}')));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_game_files_kept_newest_first_big_ones_never_pushed_out() {
        let dir = std::env::temp_dir().join(format!("ss-dxcache-learn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("record.json");
        let now = now_unix();
        // nothing written in the window: no record made
        learn_in(&dir, &rec, now - 60, now + 60, 50);
        assert!(!rec.exists());
        let name = |i: usize| format!("{i:016x}.nvph");
        std::fs::write(dir.join(name(0)), vec![0u8; 100]).unwrap();
        learn_in(&dir, &rec, now - 60, now + 60, 50);
        for i in 1..=KNOWN_MOST + 3 {
            std::fs::write(dir.join(name(i)), vec![0u8; 10]).unwrap();
        }
        learn_in(&dir, &rec, now - 60, now + 60, 50);
        let a = read_aside(&rec);
        assert_eq!(a.known.len(), KNOWN_MOST);
        assert!(a.known.contains(&name(0)), "past the cap: kept to be set aside");
        // a window before the files: nothing learned, nothing changed
        learn_in(&dir, &rec, 1, 2, 50);
        assert_eq!(read_aside(&rec), a);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repair_sets_aside_what_the_last_game_wrote() {
        let dir = std::env::temp_dir().join(format!("ss-dxcache-rep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("record.json");
        std::fs::write(dir.join("0002a91c415ef499.nvph"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("f4eb0000_ven_10de.dxcache-shm"), vec![0u8; 10]).unwrap();
        let now = now_unix();
        // a window that ended before the file was written: nothing
        assert_eq!(repair_in(&dir, &rec, 1, 2, now), Tidy::default());
        let t = repair_in(&dir, &rec, now - 120, now + 120, now);
        assert_eq!(t.set_aside, vec![("0002a91c415ef499.nvph".to_string(), 10)]);
        assert!(dir.join("0002a91c415ef499.nvph.old").is_file());
        assert!(dir.join("f4eb0000_ven_10de.dxcache-shm").is_file());
        assert!(std::fs::read_to_string(&rec).unwrap().contains("0002a91c415ef499.nvph.old"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preference_off_or_game_open_nothing_done() {
        let dir = std::env::temp_dir().join(format!("ss-dxcache-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("record.json");
        std::fs::write(dir.join("0002a91c415ef499.nvph"), vec![0u8; 300]).unwrap();
        let now = now_unix();
        learn_in(&dir, &rec, now - 120, now + 120, 200);
        assert_eq!(tidy_with(false, false, Some(&dir), &rec, 200, now), Tidy::default());
        assert_eq!(tidy_with(true, true, Some(&dir), &rec, 200, now), Tidy::default());
        assert_eq!(tidy_with(true, false, None, &rec, 200, now), Tidy::default());
        assert!(dir.join("0002a91c415ef499.nvph").is_file());
        assert_eq!(tidy_with(true, false, Some(&dir), &rec, 200, now).set_aside.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_folder_nothing_done() {
        let t = tidy_in(Path::new("Z:\\no-such-folder-ss"), Path::new("Z:\\no-such-folder-ss\\r.json"), 1, 1);
        assert_eq!(t, Tidy::default());
    }
}
