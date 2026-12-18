//! PC Setup: read-only checks of this PC that the usual LARP crashes and slowdowns come from
//! (card and VRAM, driver, pagefile, NVIDIA shader heap, GPU choice for larp.exe, hardware
//! scheduling, overlays, RAM and disk, the LARP and game folders).
//!
//! Reading changes nothing. A row carries the action that fixes it when one exists, only run on
//! the user's click: `heap` (the kit's `larp.exe nv-profile --mb N` as administrator) and, here,
//! `gpu_pref` (HKCU, no administrator), `hags` and `pagefile` (HKLM through an elevated reg.exe,
//! after a Windows restart). Each fix keeps the value it replaced ([`Records`]) so `undo` puts
//! back exactly that (or deletes the value when there was none).
//!
//! The facts are read once ([`gather`]) and judged by a pure function ([`evaluate`]), so the
//! tests feed fake facts and never touch the registry, processes or the driver.
//! Rows carry a state code and values, not prose: the screen words them in PT and EN.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::larp;
use crate::{onboard, sys};

/// Oldest NVIDIA driver without a warning. The kit (duke.ps1 `$MinNvidiaDriver`) asks for 572
/// for the DLSS 310 Streamline files LARP 1.3.0 ships; LARP itself names no minimum. Kept equal
/// to the kit so the two never disagree (VODKA uses 572.16).
pub const MIN_NVIDIA_DRIVER: (u32, u32) = (572, 0);
/// Below this much dedicated memory the card gets a warning (MiB; 8 GB cards report ~8 176).
pub const LOW_VRAM_MB: u64 = 7 * 1024 + 512;
/// A custom pagefile smaller than this (largest maximum, MiB) gets a warning.
pub const SMALL_PAGEFILE_MB: u64 = 16 * 1024;
/// Less RAM than this (MiB; a 16 GB PC reports ~15.8 GB) gets a warning.
pub const LOW_RAM_MB: u64 = 15 * 1024;
/// Free space on the LARP drive (where `cache` lives): warning below, error below the second.
pub const LOW_DISK_MB: u64 = 20 * 1024;
pub const CRITICAL_DISK_MB: u64 = 5 * 1024;
/// Overlays known to break frame generation (process image, name shown).
pub const OVERLAYS: &[(&str, &str)] = &[("rtss.exe", "RivaTuner Statistics Server"), ("msiafterburner.exe", "MSI Afterburner")];
/// Programs that remap controllers and can swap or double buttons (VODKA 0.4.14 launcher
/// pcsetup.rs:393-401, GPL-3.0; V18-02). Shown only when one is running.
pub const REMAPPERS: &[(&str, &str)] = &[
    ("ds4windows.exe", "DS4Windows"),
    ("dsx.exe", "DSX"),
    ("rewasd.exe", "reWASD"),
    ("rewasdengine.exe", "reWASD"),
    ("x360ce.exe", "x360ce"),
    ("joytokey.exe", "JoyToKey"),
    ("antimicrox.exe", "AntiMicroX"),
];
// the game folder's files and size floor live with the one deep check (onboard::verify)
#[cfg(test)]
use crate::onboard::GAME_EXE_MIN;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warn,
    Error,
    Info,
}

/// One line of the page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    /// gpu, driver, pagefile, heap, gpu_pref, hags, overlays, memory, folders.
    pub id: &'static str,
    pub status: Status,
    /// The state, for the screen's wording (per id: "ok", "low_vram", "off", ...).
    pub code: &'static str,
    /// Values the wording uses (name, version, sizes). Never an absolute path.
    pub data: BTreeMap<&'static str, String>,
    /// The action that fixes it from the launcher, when there is one ("heap").
    pub fix: Option<&'static str>,
    /// The fix asks for administrator rights.
    pub admin: bool,
    /// The fix needs a Windows restart to apply.
    pub reboot: bool,
    /// What the fix writes, for the confirmation (only with `fix`).
    pub change: Option<Change>,
    /// What "Desfazer" puts back, when the launcher changed this and kept the old value.
    pub undo: Option<Change>,
    /// Changed by the launcher and Windows has not restarted since (HAGS, pagefile).
    pub pending_reboot: bool,
}

/// One registry value before and after, for the screen (None = the value does not exist).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    /// The value's name (larp.exe's path shortened, without the owner's folders).
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

impl Row {
    fn new(id: &'static str, status: Status, code: &'static str) -> Self {
        Row { id, status, code, data: BTreeMap::new(), fix: None, admin: false, reboot: false, change: None, undo: None, pending_reboot: false }
    }
    fn with(mut self, k: &'static str, v: impl Into<String>) -> Self {
        self.data.insert(k, v.into());
        self
    }
    fn fix(mut self, action: &'static str, admin: bool, reboot: bool) -> Self {
        self.fix = Some(action);
        self.admin = admin;
        self.reboot = reboot;
        self
    }
    fn change(mut self, c: Change) -> Self {
        self.change = Some(c);
        self
    }
    fn needs_look(&self) -> bool {
        matches!(self.status, Status::Warn | Status::Error)
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PcSetup {
    pub rows: Vec<Row>,
    /// Rows in warning or error ("N para olhar").
    pub issues: u32,
    /// The heap to offer (1024 or 2048) on an NVIDIA card: 2048 from 12 GB of VRAM.
    pub recommended_heap_mb: Option<u32>,
}

// ------------------------------------------------------------------ facts

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub vendor_id: u32,
    pub vram_mb: u64,
    pub integrated: bool,
}

/// The NVIDIA shader heap for larp.exe, as `larp.exe nv-profile` reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Heap {
    /// Not read (no NVIDIA card, or no larp.exe).
    #[default]
    NotRead,
    /// The driver's default 512 MiB (no profile, or a profile without the setting).
    Default,
    Set(u32),
    /// larp.exe ran but said something else (no nvapi, an error).
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub gpu: Option<Gpu>,
    /// Real hardware adapters (no software or remote ones).
    pub adapters: usize,
    /// The card's user-mode driver version `a.b.c.d`.
    pub umd: Option<[u16; 4]>,
    /// `PagingFiles` entries; None when not read, empty when there is no pagefile.
    pub pagefile: Option<Vec<String>>,
    pub heap: Heap,
    /// The `UserGpuPreferences` value for larp.exe's path, when there is one.
    pub gpu_pref: Option<String>,
    /// `HwSchMode`, when present.
    pub hags: Option<u32>,
    /// Process images running now.
    pub procs: Vec<String>,
    pub ram_total_mb: u64,
    pub ram_free_mb: u64,
    /// Free space on the LARP folder's drive (the cache is `<larp>\cache`, launch.ps1).
    pub disk_free_mb: Option<u64>,
    /// The drive the LARP folder is on ("D:").
    pub drive: Option<String>,
    /// A LARP folder was chosen in the preferences.
    pub larp_chosen: bool,
    /// The chosen one is a LARP folder (bin\larp.exe and bin\launch.ps1).
    pub larp_found: bool,
    pub larp_short: Option<String>,
    /// game-dir.txt names a folder.
    pub game_saved: bool,
    /// That folder has the game's program.
    pub game_valid: bool,
    /// With the program there: what is still wrong with the folder ([`game_problem`]) and the
    /// files missing ("appdata0.rpf, ...").
    pub game_problem: Option<(&'static str, String)>,
    pub game_short: Option<String>,
    /// larp.exe's path shortened, for the GPU preference's value name.
    pub larp_exe_short: Option<String>,
    /// The settings in use have frame generation on (kit status); None when not read.
    pub fg: Option<bool>,
    /// Fixes the launcher made and can undo.
    pub records: Vec<RecordView>,
    /// The card's driver by the registry's display class (version, date, age in days): AMD and Intel
    /// drivers older than [`DRIVER_OLD_DAYS`] get a warning.
    pub driver_age: Option<DriverAge>,
    /// Driver versions whose age warning was dismissed (prefs `driver_quiet`).
    pub driver_quiet: Vec<String>,
    /// The card the game saw at its last start (play.log `gpu` line: name, PCI vendor id).
    pub seen_gpu: Option<(String, u32)>,
    /// One of the PC's real cards is NVIDIA's (a laptop pairs one with AMD/Intel graphics).
    pub nvidia_adapter: bool,
    /// OptiScaler in bin\: its card disguise off or turned off at Jogar (true), set on by the player
    /// (false); none without it (`optiscaler::disguise_handled`).
    pub disguise: Option<bool>,
}

/// A driver's version and date as the registry has them, and its age today.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverAge {
    pub version: String,
    /// (year, month, day).
    pub date: (u32, u32, u32),
    pub days: i64,
}

/// An AMD or Intel driver older than this many days gets a warning, with the maker's page: the game
/// is recent, and crashes with old drivers (device removals, black textures) go away with a current
/// one (Clancy 1.9.0 apps/clancy-launcher/src/system.rs:58-62, DRIVER_OLD_DAYS).
pub const DRIVER_OLD_DAYS: i64 = 180;

/// The maker's driver page (Clancy 1.9.0 system.rs:97-103).
pub fn driver_page(vendor_id: u32) -> Option<&'static str> {
    match vendor_id {
        sys::VENDOR_AMD => Some("https://www.amd.com/en/support/download/drivers.html"),
        sys::VENDOR_INTEL => Some("https://www.intel.com/content/www/us/en/download/785597/intel-arc-iris-xe-graphics-windows.html"),
        _ => None,
    }
}

/// `DriverDate` as the registry writes it (`M-D-YYYY`), as (year, month, day) (Clancy 1.9.0
/// system.rs:64-69).
pub fn driver_date(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().split('-').map(|p| p.parse::<u32>().ok());
    let (m, d, y) = (parts.next()??, parts.next()??, parts.next()??);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && y >= 2000).then_some((y, m, d))
}

/// Days from `date` to `today` (both (year, month, day)); none for an impossible date.
pub fn days_between(date: (u32, u32, u32), today: (u32, u32, u32)) -> Option<i64> {
    let d = |(y, m, dd): (u32, u32, u32)| chrono::NaiveDate::from_ymd_opt(y as i32, m, dd);
    Some((d(today)? - d(date)?).num_days())
}

/// The card the game saw, from play.log's `gpu` line (`gpu   NAME (vendor 0x10de, device ...`).
pub fn seen_gpu_of(log: &str) -> Option<(String, u32)> {
    log.lines().take(400).find_map(|l| {
        let rest = l.trim_start().strip_prefix("gpu ")?.trim_start();
        let (name, tail) = rest.split_once(" (vendor 0x")?;
        let hex: String = tail.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        Some((name.trim().to_string(), u32::from_str_radix(&hex, 16).ok()?))
    })
}

/// A kept old value, as the screen needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordView {
    pub fix: String,
    pub prev: Option<String>,
    pub pending_reboot: bool,
}

// ------------------------------------------------------------------ judging (pure)

/// NVIDIA's version from the user-mode driver version: the last digit of the third part and
/// the fourth (32.0.15.7283 is 572.83).
pub fn nvidia_version(umd: [u16; 4]) -> (u32, u32) {
    let joined = (umd[2] as u32 % 10) * 10000 + umd[3] as u32;
    (joined / 100, joined % 100)
}

/// How the pagefile is set, from the `PagingFiles` entries.
#[derive(Debug, PartialEq)]
pub enum Pagefile {
    Off,
    /// System managed (one drive, or all of them).
    Managed,
    /// Fixed sizes: the largest maximum in MiB.
    Custom(u64),
}

pub fn parse_pagefile(entries: &[String]) -> Pagefile {
    let entries: Vec<&str> = entries.iter().map(|e| e.trim()).filter(|e| !e.is_empty()).collect();
    if entries.is_empty() {
        return Pagefile::Off;
    }
    let mut largest = 0;
    for e in entries {
        let sizes: Vec<u64> = e.split_whitespace().skip(1).filter_map(|p| p.parse().ok()).collect();
        if e.starts_with('?') || sizes.is_empty() || sizes.iter().all(|&s| s == 0) {
            return Pagefile::Managed;
        }
        largest = largest.max(*sizes.last().unwrap_or(&0));
    }
    Pagefile::Custom(largest)
}

/// `shield.exe nv-profile` output: "shield.exe: profile \"X\", shader heap 2048 MiB (0x...)" or
/// "... shader heap not set (the driver's 512 MiB)" / "shield.exe: in no profile, ...". The row
/// names the exe that answered: larp.exe in an install of 0.6.1 or before, read the same way.
pub fn parse_heap(output: &str) -> Heap {
    for l in output.lines() {
        let l = l.trim();
        let low = l.to_ascii_lowercase();
        if !larp::GAME_EXES.iter().any(|n| low.strip_prefix(n).is_some_and(|rest| rest.starts_with(':'))) {
            continue;
        }
        if l.contains("not set") {
            return Heap::Default;
        }
        if let Some(rest) = l.split("shader heap ").nth(1) {
            if let Some(mb) = rest.split_whitespace().next().and_then(|n| n.parse::<u32>().ok()) {
                return Heap::Set(mb);
            }
        }
    }
    Heap::Unknown
}

/// 2048 from 12 GB of VRAM (cards report a little under), else 1024 (the LARP launchers' rule).
pub fn heap_for(vram_mb: u64) -> u32 {
    if vram_mb >= 11 * 1024 {
        2048
    } else {
        1024
    }
}

fn gb(mb: u64) -> String {
    format!("{:.0}", mb as f64 / 1024.0)
}

fn is_nvidia(f: &Facts) -> bool {
    f.gpu.as_ref().is_some_and(|g| g.vendor_id == sys::VENDOR_NVIDIA)
}

fn row_gpu(f: &Facts) -> Row {
    let Some(g) = &f.gpu else { return Row::new("gpu", Status::Error, "none") };
    let r = |s, c| Row::new("gpu", s, c).with("name", g.name.clone()).with("vram_gb", gb(g.vram_mb));
    let card = if g.integrated {
        Some("integrated")
    } else if g.vram_mb < LOW_VRAM_MB {
        Some("low_vram")
    } else {
        None
    };
    // the game saw an NVIDIA card on an AMD or Intel PC with no NVIDIA card: something passing the card
    // off as another (Clancy 1.9.0 system.rs:41-44, 417-444). `spoofed` only when the kit's rule turns
    // OptiScaler's disguise off at Jogar (optiscaler::no_spoof); else a neutral `spoofed_other`. The
    // card's own warning (integrated, low VRAM) goes along in `also`.
    if let Some((seen, _)) = f.seen_gpu.as_ref().filter(|(_, v)| *v == sys::VENDOR_NVIDIA && g.vendor_id != sys::VENDOR_NVIDIA && !f.nvidia_adapter) {
        let row = r(Status::Warn, if f.disguise == Some(true) { "spoofed" } else { "spoofed_other" }).with("seen", seen.clone());
        return match card {
            Some(c) => row.with("also", c),
            None => row,
        };
    }
    match card {
        Some(c) => r(Status::Warn, c),
        None => r(Status::Ok, "ok"),
    }
}

fn row_driver(f: &Facts) -> Option<Row> {
    let g = f.gpu.as_ref()?;
    let Some(umd) = f.umd else { return Some(Row::new("driver", Status::Info, "unknown")) };
    if g.vendor_id != sys::VENDOR_NVIDIA {
        let v = umd.iter().map(u16::to_string).collect::<Vec<_>>().join(".");
        // AMD and Intel: older than DRIVER_OLD_DAYS is a warning with the maker's page, until dismissed for this driver
        if let (Some(a), Some(page)) = (f.driver_age.as_ref().filter(|a| a.days > DRIVER_OLD_DAYS), driver_page(g.vendor_id)) {
            let quiet = f.driver_quiet.iter().any(|q| q == &a.version);
            let row = Row::new("driver", if quiet { Status::Info } else { Status::Warn }, if quiet { "old_date_quiet" } else { "old_date" });
            return Some(row.with("version", v).with("key", a.version.clone()).with("date", format!("{:02}/{}", a.date.1, a.date.0)).with("months", (a.days / 30).to_string()).with("page", page.to_string()));
        }
        return Some(Row::new("driver", Status::Info, "other").with("version", v));
    }
    let (maj, min) = nvidia_version(umd);
    let v = format!("{maj}.{min:02}");
    let need = format!("{}.{:02}", MIN_NVIDIA_DRIVER.0, MIN_NVIDIA_DRIVER.1);
    Some(if (maj, min) >= MIN_NVIDIA_DRIVER {
        Row::new("driver", Status::Ok, "ok").with("version", v).with("min", need)
    } else {
        Row::new("driver", Status::Warn, "old").with("version", v).with("min", need)
    })
}

fn row_pagefile(f: &Facts) -> Row {
    match f.pagefile.as_deref().map(parse_pagefile) {
        None => Row::new("pagefile", Status::Info, "unknown"),
        Some(Pagefile::Managed) => Row::new("pagefile", Status::Ok, "managed"),
        Some(Pagefile::Custom(mb)) if mb >= SMALL_PAGEFILE_MB => Row::new("pagefile", Status::Ok, "custom").with("max_gb", gb(mb)),
        Some(Pagefile::Custom(mb)) => Row::new("pagefile", Status::Warn, "small").with("max_gb", gb(mb)).fix("pagefile", true, true).change(pagefile_change(f)),
        Some(Pagefile::Off) => Row::new("pagefile", Status::Warn, "off").fix("pagefile", true, true).change(pagefile_change(f)),
    }
}

fn pagefile_change(f: &Facts) -> Change {
    Change {
        key: format!(r"HKLM\{MEMORY_KEY}"),
        name: "PagingFiles".into(),
        from: f.pagefile.as_ref().map(|v| v.join(" | ")),
        to: Some(PAGEFILE_MANAGED.into()),
    }
}

fn row_heap(f: &Facts) -> Option<Row> {
    if !is_nvidia(f) {
        return None;
    }
    let rec = heap_for(f.gpu.as_ref().map_or(0, |g| g.vram_mb)).to_string();
    Some(match f.heap {
        Heap::Set(mb) if mb >= 1024 => Row::new("heap", Status::Ok, "ok").with("mb", mb.to_string()).with("rec", rec),
        Heap::Set(mb) => Row::new("heap", Status::Warn, "low").with("mb", mb.to_string()).with("rec", rec).fix("heap", true, false),
        Heap::Default => Row::new("heap", Status::Warn, "default").with("rec", rec).fix("heap", true, false),
        Heap::Unknown => Row::new("heap", Status::Info, "unknown").with("rec", rec),
        Heap::NotRead => Row::new("heap", Status::Info, "no_larp").with("rec", rec),
    })
}

fn row_gpu_pref(f: &Facts) -> Option<Row> {
    if f.adapters < 2 || !f.larp_found {
        return None;
    }
    let high = f.gpu_pref.as_deref().is_some_and(|v| v.replace(' ', "").contains("GpuPreference=2;"));
    let r = if high {
        Row::new("gpu_pref", Status::Ok, "ok")
    } else {
        Row::new("gpu_pref", Status::Warn, "not_set").fix("gpu_pref", false, false).change(Change {
            key: format!(r"HKCU\{GPU_PREFS_KEY}"),
            name: f.larp_exe_short.clone().unwrap_or_else(|| larp::GAME_EXE.into()),
            from: f.gpu_pref.clone(),
            to: Some(with_gpu_pref(f.gpu_pref.as_deref())),
        })
    };
    Some(r.with("adapters", f.adapters.to_string()))
}

fn row_hags(f: &Facts) -> Option<Row> {
    f.gpu.as_ref()?;
    Some(match f.hags {
        Some(2) => Row::new("hags", Status::Ok, "on"),
        // only DLSS frame generation needs it
        _ if is_nvidia(f) => Row::new("hags", Status::Warn, "off").fix("hags", true, true).change(Change {
            key: format!(r"HKLM\{GRAPHICS_KEY}"),
            name: "HwSchMode".into(),
            from: f.hags.map(|v| v.to_string()),
            to: Some("2".into()),
        }),
        _ => Row::new("hags", Status::Info, "off_other"),
    })
}

fn row_overlays(f: &Facts) -> Row {
    let found: Vec<&str> = OVERLAYS.iter().filter(|(exe, _)| f.procs.iter().any(|p| p.eq_ignore_ascii_case(exe))).map(|(_, n)| *n).collect();
    // they only get in the way of frame generation: a warning only while the settings use it
    match (found.is_empty(), f.fg) {
        (true, _) => Row::new("overlays", Status::Ok, "none"),
        (false, Some(true)) => Row::new("overlays", Status::Warn, "running"),
        (false, Some(false)) => Row::new("overlays", Status::Info, "running_no_fg"),
        (false, None) => Row::new("overlays", Status::Info, "running_unknown"),
    }
    .with("names", found.join(", "))
}

/// A controller remapper running (only then a row): it can swap triggers and bumpers or send a
/// button twice; the game reads Xbox, PlayStation and most pads itself. Never closed by the launcher.
fn row_remappers(f: &Facts) -> Option<Row> {
    let mut found: Vec<&str> = REMAPPERS.iter().filter(|(exe, _)| f.procs.iter().any(|p| p.eq_ignore_ascii_case(exe))).map(|(_, n)| *n).collect();
    found.dedup();
    (!found.is_empty()).then(|| Row::new("remappers", Status::Warn, "running").with("names", found.join(", ")))
}

/// What is wrong with a game folder that has game_scarlett_master.exe, from [`onboard::verify`]
/// (the same check as the wizard, Sobre and Jogar), as this page's row code: the exe only in the
/// cloud, under 1 MB, unreadable or not a program, a file of
/// [`onboard::GAME_FILES`] missing. None when the exe is missing (`game_bad` says it) or nothing is wrong.
pub fn game_problem(dir: &Path) -> Option<(&'static str, String)> {
    let (code, missing) = onboard::verify(dir);
    let row = match code? {
        "exe_missing" => return None,
        "exe_cloud" => "game_exe_cloud",
        "exe_small" => "game_exe_small",
        "exe_unreadable" => "game_exe_unreadable",
        "files_missing" => "game_files",
        "bracket" => "game_bracket",
        _ => "game_bad",
    };
    Some((row, missing.unwrap_or_default()))
}

fn row_memory(f: &Facts) -> Row {
    let disk = f.disk_free_mb;
    let ram_low = f.ram_total_mb > 0 && f.ram_total_mb < LOW_RAM_MB;
    let (status, code) = match disk {
        Some(d) if d < CRITICAL_DISK_MB => (Status::Error, "disk_critical"),
        Some(d) if d < LOW_DISK_MB => (Status::Warn, "disk_low"),
        _ if ram_low => (Status::Warn, "ram_low"),
        _ => (Status::Ok, "ok"),
    };
    let mut r = Row::new("memory", status, code).with("ram_gb", gb(f.ram_total_mb)).with("ram_free_gb", gb(f.ram_free_mb));
    if ram_low {
        r = r.with("ram_low", "1");
    }
    if let Some(d) = disk {
        r = r.with("disk_free_gb", gb(d));
    }
    if let Some(drv) = &f.drive {
        r = r.with("drive", drv.clone());
    }
    r
}

fn row_folders(f: &Facts) -> Row {
    let mut r = if !f.larp_found {
        Row::new("folders", Status::Error, if f.larp_chosen { "larp_gone" } else { "larp_none" })
    } else if !f.game_saved {
        Row::new("folders", Status::Error, "game_none")
    } else if !f.game_valid {
        Row::new("folders", Status::Error, "game_bad")
    } else if let Some((code, missing)) = &f.game_problem {
        Row::new("folders", Status::Error, *code).with("missing", missing.clone())
    } else {
        Row::new("folders", Status::Ok, "ok")
    };
    if let Some(s) = &f.larp_short {
        r = r.with("larp", s.clone());
    }
    if let Some(s) = &f.game_short {
        r = r.with("game", s.clone());
    }
    r
}

/// Every row, in the page's order, from the facts read.
pub fn evaluate(f: &Facts) -> PcSetup {
    let mut rows = vec![row_gpu(f)];
    rows.extend(row_driver(f));
    rows.push(row_pagefile(f));
    rows.extend(row_heap(f));
    rows.extend(row_gpu_pref(f));
    rows.extend(row_hags(f));
    rows.push(row_overlays(f));
    rows.extend(row_remappers(f));
    rows.push(row_memory(f));
    rows.push(row_folders(f));
    for r in rows.iter_mut() {
        let Some(rec) = f.records.iter().find(|x| x.fix == r.id) else { continue };
        let (key, name, now) = match r.id {
            "gpu_pref" => (format!(r"HKCU\{GPU_PREFS_KEY}"), f.larp_exe_short.clone().unwrap_or_else(|| larp::GAME_EXE.into()), f.gpu_pref.clone()),
            "hags" => (format!(r"HKLM\{GRAPHICS_KEY}"), "HwSchMode".into(), f.hags.map(|v| v.to_string())),
            "pagefile" => (format!(r"HKLM\{MEMORY_KEY}"), "PagingFiles".into(), f.pagefile.as_ref().map(|v| v.join(" | "))),
            _ => continue,
        };
        r.undo = Some(Change { key, name, from: now, to: rec.prev.clone() });
        r.pending_reboot = rec.pending_reboot;
    }
    let issues = rows.iter().filter(|r| r.needs_look()).count() as u32;
    let recommended_heap_mb = is_nvidia(f).then(|| heap_for(f.gpu.as_ref().map_or(0, |g| g.vram_mb)));
    PcSetup { rows, issues, recommended_heap_mb }
}

/// A path for the screen without the owner's folders: drive, ellipsis and the last folder
/// ("D:\...\Larp"), so no user name shows.
pub fn short_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.trim_end_matches(['\\', '/']);
    let last = s.rsplit(['\\', '/']).next().unwrap_or("");
    match s.get(..2).filter(|d| d.ends_with(':')) {
        Some(d) if s.len() > 3 && last != s => format!("{d}\\...\\{last}"),
        Some(d) => format!("{d}\\"),
        None => last.to_string(),
    }
}

// ------------------------------------------------------------------ reading this PC

/// Reads this PC (registry, DXGI, processes, `larp.exe nv-profile` read-only) and judges it.
pub fn status(larp_pref: Option<&str>) -> PcSetup {
    evaluate(&gather(larp_pref))
}

pub fn gather(larp_pref: Option<&str>) -> Facts {
    let hw = sys::hardware();
    let gpu = hw.gpu_vendor_id.map(|id| Gpu { name: hw.gpu.clone(), vendor_id: id, vram_mb: hw.vram_mb.unwrap_or(0), integrated: hw.gpu_integrated });
    let adapters = dxgi_adapters();
    // the driver of the card sys::hardware picked (most dedicated memory, same vendor)
    let umd = adapters
        .iter()
        .filter(|a| gpu.as_ref().is_some_and(|g| g.vendor_id == a.vendor_id))
        .max_by_key(|a| a.vram)
        .and_then(|a| a.umd);
    let larp = larp::resolve(larp_pref);
    let heap = match (&larp, gpu.as_ref().is_some_and(|g| g.vendor_id == sys::VENDOR_NVIDIA)) {
        // never with the game open (a second larp.exe), and from the launcher's copy, not from bin
        // with the game open: the last read (a second larp.exe would start the proxies again)
        (Some(_), true) if crate::game::running() => LAST_HEAP.lock().ok().and_then(|g| g.clone()).unwrap_or(Heap::Unknown),
        (Some(l), true) if l.exe().is_file() => {
            let h = match larp::probe_exe(l) {
                Some(copy) => read_heap(&copy, copy.parent().unwrap_or(&l.bin())),
                None => read_heap(&l.exe(), &l.bin()),
            };
            if let Ok(mut g) = LAST_HEAP.lock() {
                *g = Some(h.clone());
            }
            h
        }
        _ => Heap::NotRead,
    };
    let gpu_pref = larp.as_ref().and_then(|l| reg_sz(HKCU, GPU_PREFS_KEY, &l.exe().to_string_lossy()));
    let (ram_total_mb, ram_free_mb) = ram_mb();
    let game = larp.as_ref().and_then(|l| onboard::read_game_dir(&l.root));
    // game_valid: the program is there; game_problem: what the deep check still finds wrong
    let game_valid = game.as_deref().is_some_and(|g| Path::new(g).join(onboard::TITLE_EXE).is_file());
    let game_problem = game.as_deref().filter(|_| game_valid).and_then(|g| game_problem(Path::new(g)));
    Facts {
        nvidia_adapter: adapters.iter().any(|a| a.vendor_id == sys::VENDOR_NVIDIA),
        disguise: larp.as_ref().and_then(crate::optiscaler::disguise_handled),
        adapters: adapters.len(),
        umd,
        pagefile: reg_multi_sz(HKLM, MEMORY_KEY, "PagingFiles"),
        heap,
        gpu_pref,
        hags: reg_dword(HKLM, GRAPHICS_KEY, "HwSchMode"),
        procs: sys::processes().into_iter().map(|p| p.exe).collect(),
        ram_total_mb,
        ram_free_mb,
        disk_free_mb: larp.as_ref().and_then(|l| disk_free_mb(&l.root)),
        drive: larp.as_ref().and_then(|l| l.root.to_string_lossy().get(..2).filter(|d| d.ends_with(':')).map(str::to_uppercase)),
        larp_chosen: larp_pref.is_some_and(|p| !p.trim().is_empty()),
        larp_found: larp.is_some(),
        larp_short: larp.as_ref().map(|l| short_path(&l.root)),
        game_saved: game.is_some(),
        game_valid,
        game_problem,
        game_short: game.as_deref().map(|g| short_path(Path::new(g))),
        larp_exe_short: larp.as_ref().map(|l| short_path(&l.exe())),
        fg: larp.as_ref().filter(|l| l.kit_found()).and_then(|l| crate::kit::status(l).ok()).map(|(st, _)| fg_on(st.settings.frame_generation.as_deref())),
        records: Records::default_file().views(boot_secs()),
        driver_age: gpu.as_ref().filter(|g| g.vendor_id != sys::VENDOR_NVIDIA).and_then(|g| driver_age_of(&g.name, g.vendor_id)),
        driver_quiet: crate::prefs::load().driver_quiet,
        seen_gpu: larp.as_ref().and_then(log_head).as_deref().and_then(seen_gpu_of),
        gpu,
    }
}

/// The start of play.log (its first 128 KB: the `gpu` line is near the top).
fn log_head(l: &larp::Larp) -> Option<String> {
    use std::io::Read as _;
    let mut buf = Vec::new();
    std::fs::File::open(l.play_log()).ok()?.take(128 * 1024).read_to_end(&mut buf).ok()?;
    Some(crate::perf::strip_ansi(&String::from_utf8_lossy(&buf)))
}

/// The display adapters' class key (one subkey 0000, 0001... per driver installed).
const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The driver of the adapter named `name` (else the first of the same maker), with its age today
/// (after Clancy 1.9.0 system.rs:86-107, driver_of).
fn driver_age_of(name: &str, vendor_id: u32) -> Option<DriverAge> {
    let keys: Vec<String> = (0..32).map(|i| format!(r"{DISPLAY_CLASS}\{i:04}")).filter(|k| reg_sz(HKLM, k, "DriverDesc").is_some()).collect();
    let maker = |k: &String| {
        let n = format!("{} {}", reg_sz(HKLM, k, "DriverDesc").unwrap_or_default(), reg_sz(HKLM, k, "ProviderName").unwrap_or_default()).to_ascii_uppercase();
        match vendor_id {
            sys::VENDOR_AMD => n.contains("AMD") || n.contains("RADEON") || n.contains("ADVANCED MICRO"),
            sys::VENDOR_INTEL => n.contains("INTEL"),
            _ => false,
        }
    };
    let key = keys.iter().find(|k| reg_sz(HKLM, k, "DriverDesc").is_some_and(|d| d.trim().eq_ignore_ascii_case(name.trim()))).or_else(|| keys.iter().find(|k| maker(k)))?;
    let date = driver_date(&reg_sz(HKLM, key, "DriverDate")?)?;
    let now = chrono::Local::now().date_naive();
    use chrono::Datelike;
    let days = days_between(date, (now.year() as u32, now.month(), now.day()))?;
    Some(DriverAge { version: reg_sz(HKLM, key, "DriverVersion").unwrap_or_default(), date, days })
}

/// Frame generation on, from the kit's `settings.frame_generation` ("2x", "off", ...).
pub fn fg_on(v: Option<&str>) -> bool {
    v.map(|s| s.trim().to_ascii_lowercase()).is_some_and(|s| !s.is_empty() && !["off", "0", "false", "none", "no"].iter().any(|o| s.starts_with(o)))
}

const MEMORY_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const GRAPHICS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const GPU_PREFS_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER as HKCU, HKEY_LOCAL_MACHINE as HKLM};

/// Raw bytes of a registry value of the given type flags.
pub(crate) fn reg_raw(root: HKEY, key: &str, name: &str, flags: windows::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::RegGetValueW;
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    let mut size = 0u32;
    // SAFETY: a size query (no buffer).
    let r = unsafe { RegGetValueW(root, &k, &n, flags, None, None, Some(&mut size)) };
    if r.0 != 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize + 4];
    let mut size = buf.len() as u32;
    // SAFETY: the buffer and its size in bytes are given.
    let r = unsafe { RegGetValueW(root, &k, &n, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
    if r.0 != 0 {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn utf16(bytes: &[u8]) -> Vec<u16> {
    (0..bytes.len() / 2).map(|i| u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]])).collect()
}

/// A REG_SZ or REG_EXPAND_SZ value as stored (not expanded).
fn reg_sz(root: HKEY, key: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
    let w = utf16(&reg_raw(root, key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND)?);
    let len = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    Some(String::from_utf16_lossy(&w[..len]))
}

fn reg_multi_sz(root: HKEY, key: &str, name: &str) -> Option<Vec<String>> {
    let w = utf16(&reg_raw(root, key, name, windows::Win32::System::Registry::RRF_RT_REG_MULTI_SZ)?);
    Some(w.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect())
}

/// The pagefile as set in the registry (`PagingFiles`), read alone (memcheck on Jogar).
pub fn pagefile_now() -> Option<Pagefile> {
    reg_multi_sz(HKLM, MEMORY_KEY, "PagingFiles").map(|v| parse_pagefile(&v))
}

fn reg_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let b = reg_raw(root, key, name, windows::Win32::System::Registry::RRF_RT_REG_DWORD)?;
    (b.len() >= 4).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

#[derive(Clone, Debug, PartialEq)]
struct Adapter {
    vendor_id: u32,
    vram: u64,
    umd: Option<[u16; 4]>,
    /// (device id, subsystem id, revision): the same card listed again has the same.
    card: (u32, u32, u32),
}

/// One entry per physical card: DXGI may list the same card more than once (other LUIDs), e.g.
/// with a virtual display (Parsec) attached to it; counted twice it looked like a hybrid PC.
fn distinct_cards(list: Vec<Adapter>) -> Vec<Adapter> {
    let mut out: Vec<Adapter> = Vec::new();
    for a in list {
        if !out.iter().any(|b| b.vendor_id == a.vendor_id && b.card == a.card && b.vram == a.vram) {
            out.push(a);
        }
    }
    out
}

/// Real hardware adapters with their driver versions (skips software, Microsoft's basic
/// driver and virtual displays without memory), each physical card once.
fn dxgi_adapters() -> Vec<Adapter> {
    distinct_cards(dxgi_adapters_raw())
}

fn dxgi_adapters_raw() -> Vec<Adapter> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let mut out = Vec::new();
    // SAFETY: plain COM factory creation; DXGI does not need CoInitialize.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return out };
    for i in 0u32.. {
        // SAFETY: enumeration ends with an error past the last adapter.
        let Ok(a) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        // SAFETY: a live adapter.
        let Ok(d) = (unsafe { a.GetDesc1() }) else { continue };
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414 {
            continue;
        }
        let known = matches!(d.VendorId, sys::VENDOR_NVIDIA | sys::VENDOR_AMD | sys::VENDOR_INTEL);
        if d.DedicatedVideoMemory == 0 && !known {
            continue;
        }
        // SAFETY: the IDXGIDevice query returns the user-mode driver version.
        let umd = unsafe { a.CheckInterfaceSupport(&IDXGIDevice::IID) }.ok().map(|v| {
            let v = v as u64;
            [(v >> 48) as u16, (v >> 32) as u16, (v >> 16) as u16, v as u16]
        });
        out.push(Adapter { vendor_id: d.VendorId, vram: d.DedicatedVideoMemory as u64, umd, card: (d.DeviceId, d.SubSysId, d.Revision) });
    }
    out
}

fn ram_mb() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength is set as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        (m.ullTotalPhys >> 20, m.ullAvailPhys >> 20)
    } else {
        (0, 0)
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
}

pub(crate) fn disk_free_mb(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut avail = 0u64;
    // SAFETY: a NUL-terminated path; the other outputs are optional (null).
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(avail >> 20)
}

/// The last heap read, shown while the game is open.
static LAST_HEAP: std::sync::Mutex<Option<Heap>> = std::sync::Mutex::new(None);

/// `larp.exe nv-profile` with no arguments: read-only, no elevation. Up to 10 s.
fn read_heap(exe: &Path, dir: &Path) -> Heap {
    read_heap_why(exe, dir).0
}

/// [`read_heap`] with why it could not read ("spawn": the game's exe did not start, "timeout": no answer
/// in 10 s, "output": it answered something else, such as no NVIDIA driver API).
fn read_heap_why(exe: &Path, dir: &Path) -> (Heap, Option<&'static str>) {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    // a shield.exe of our own: while it answers, the Play button does not take it for the game
    let Ok(mut own) = crate::game::spawn_own(
        std::process::Command::new(exe)
            .arg("nv-profile")
            .current_dir(dir)
            .creation_flags(larp::CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    ) else {
        return (Heap::Unknown, Some("spawn"));
    };
    let child = &mut own.child;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return (Heap::Unknown, Some("timeout"));
            }
        }
    }
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        let mut b = Vec::new();
        let _ = s.read_to_end(&mut b);
        out = crate::perf::strip_ansi(&String::from_utf8_lossy(&b));
    }
    let h = parse_heap(&out);
    let why = (h == Heap::Unknown).then_some("output");
    (h, why)
}

/// The NVIDIA shader heap as the first-run step shows it: read from the build's own larp.exe
/// (`nv-profile`, query only, through the probe copy), with the recommendation for the card's VRAM.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HeapRead {
    /// The card is NVIDIA (otherwise the step is not shown and nothing is read).
    pub nvidia: bool,
    /// "set" (mb), "default" (the driver's 512 MiB), "failed" (why), "game_running", "no_build".
    pub state: &'static str,
    /// What the driver uses now, in MiB (512 for the driver's default).
    pub mb: Option<u32>,
    /// The recommendation for this card's VRAM ([`heap_for`]).
    pub rec: u32,
    /// Why the read failed ("spawn", "timeout", "output").
    pub why: Option<&'static str>,
}

/// The driver's own shader heap when no profile sets it.
pub const DRIVER_DEFAULT_HEAP_MB: u32 = 512;

/// [`HeapRead`] from what was read. Pure.
pub fn heap_view(nvidia: bool, vram_mb: u64, read: Option<(Heap, Option<&'static str>)>, running: bool) -> HeapRead {
    let rec = heap_for(vram_mb);
    let base = HeapRead { nvidia, state: "no_build", mb: None, rec, why: None };
    if !nvidia {
        return base;
    }
    if running {
        return HeapRead { state: "game_running", ..base };
    }
    match read {
        None => base,
        Some((Heap::Set(mb), _)) => HeapRead { state: "set", mb: Some(mb), ..base },
        Some((Heap::Default, _)) => HeapRead { state: "default", mb: Some(DRIVER_DEFAULT_HEAP_MB), ..base },
        Some((_, why)) => HeapRead { state: "failed", why: why.or(Some("output")), ..base },
    }
}

/// Reads the heap now (first-run step): never with the game open, never written.
pub fn heap_read(larp_pref: Option<&str>) -> HeapRead {
    let hw = sys::hardware();
    let nvidia = hw.gpu_vendor_id == Some(sys::VENDOR_NVIDIA);
    let vram = hw.vram_mb.unwrap_or(0);
    if !nvidia || crate::game::running() {
        return heap_view(nvidia, vram, None, crate::game::running());
    }
    let read = larp::resolve(larp_pref).filter(|l| l.exe().is_file()).map(|l| match larp::probe_exe(&l) {
        Some(copy) => read_heap_why(&copy, copy.parent().unwrap_or(&l.bin())),
        None => read_heap_why(&l.exe(), &l.bin()),
    });
    if let Some((h, _)) = &read {
        if let Ok(mut g) = LAST_HEAP.lock() {
            *g = Some(h.clone());
        }
    }
    heap_view(nvidia, vram, read, false)
}

/// Drops the last heap read (the profile was just written): the next check reads it again.
pub fn forget_heap() {
    if let Ok(mut g) = LAST_HEAP.lock() {
        *g = None;
    }
}

/// The line Jogar shows when the NVIDIA profile gives larp.exe a smaller driver heap than this card's
/// recommendation ([`heap_for`]); None when it is at it or above, or not read. Pure.
pub fn heap_warning(h: &Heap, vram_mb: u64) -> Option<String> {
    let rec = heap_for(vram_mb);
    let now = match h {
        Heap::Set(mb) => *mb,
        Heap::Default => DRIVER_DEFAULT_HEAP_MB,
        Heap::NotRead | Heap::Unknown => return None,
    };
    (now < rec).then(|| format!("Perfil NVIDIA do jogo: heap do driver em {now} MB, o recomendado para esta placa é {rec} MB. Dá para mudar em PC Setup."))
}

/// The NVIDIA profile checked before Jogar (the idea of Kelvaroq 0.3.1 NvProfile.cs:11, which checks
/// its profile before each start; rewritten on our read-only `nv-profile`): the last read of this run
/// of the launcher and the warning of [`heap_warning`]. With `read_now` and no read yet, one now (a few
/// hundred ms, up to 10 s): the launcher's start reads it in the background ([`warm_heap`]) and the
/// crash card's Reparar on the click, so Jogar itself never waits for it (none yet: no line). Nothing
/// is written; NVIDIA only; the caller makes sure the game is closed.
pub fn heap_before_play(larp: &larp::Larp, read_now: bool) -> Option<String> {
    let hw = sys::hardware();
    if hw.gpu_vendor_id != Some(sys::VENDOR_NVIDIA) {
        return None;
    }
    let known = LAST_HEAP.lock().ok().and_then(|g| g.clone());
    let h = match known {
        Some(h) => h,
        None if !read_now => return None,
        None => {
            if !larp.exe().is_file() {
                return None;
            }
            let (h, _) = match larp::probe_exe(larp) {
                Some(copy) => read_heap_why(&copy, copy.parent().unwrap_or(&larp.bin())),
                None => read_heap_why(&larp.exe(), &larp.bin()),
            };
            if let Ok(mut g) = LAST_HEAP.lock() {
                *g = Some(h.clone());
            }
            h
        }
    };
    heap_warning(&h, hw.vram_mb.unwrap_or(0))
}

/// The NVIDIA profile read once in the background at the launcher's start (game closed), so the
/// check before Jogar has it without making the start wait.
pub fn warm_heap(larp: &larp::Larp) {
    if !crate::game::running() {
        let _ = heap_before_play(larp, true);
    }
}

/// The driver version and PCI device id of the card `sys::hardware` picked (most dedicated memory
/// of that maker), as DXGI lists it.
pub fn primary_adapter(vendor_id: u32) -> (Option<[u16; 4]>, Option<u32>) {
    dxgi_adapters().into_iter().filter(|a| a.vendor_id == vendor_id).max_by_key(|a| a.vram).map_or((None, None), |a| (a.umd, Some(a.card.0)))
}

/// Windows' hardware-accelerated GPU scheduling value (`HwSchMode`: 2 on, 1 off), when set.
pub fn hags_mode() -> Option<u32> {
    reg_dword(HKLM, GRAPHICS_KEY, "HwSchMode")
}

// ------------------------------------------------------------------ fixes (only on the user's click)

/// "Automatically manage paging file size for all drives": the value Windows itself writes for
/// it (the checkbox in System Properties; Win32_ComputerSystem.AutomaticManagedPagefile reads this
/// same value). Windows' default on a new install.
pub const PAGEFILE_MANAGED: &str = r"?:\pagefile.sys";

/// A registry value as read, kept to be put back exactly.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum RegValue {
    Absent,
    Sz(String),
    ExpandSz(String),
    Dword(u32),
    MultiSz(Vec<String>),
    /// Another type (by number): never changed by the launcher.
    Other(u32),
}

impl RegValue {
    pub fn display(&self) -> Option<String> {
        match self {
            RegValue::Absent => None,
            RegValue::Sz(s) | RegValue::ExpandSz(s) => Some(s.clone()),
            RegValue::Dword(n) => Some(n.to_string()),
            RegValue::MultiSz(v) => Some(v.join(" | ")),
            RegValue::Other(t) => Some(format!("(tipo {t})")),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Root {
    Hkcu,
    Hklm,
}

impl Root {
    fn name(self) -> &'static str {
        match self {
            Root::Hkcu => "HKCU",
            Root::Hklm => "HKLM",
        }
    }
}

/// Where a fix writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub root: Root,
    pub key: String,
    pub name: String,
}

/// The fixes this module makes: what they write to, whether that needs a restart.
pub const FIXES: &[&str] = &["gpu_pref", "hags", "pagefile"];

pub fn needs_reboot(fix: &str) -> bool {
    matches!(fix, "hags" | "pagefile")
}

/// The value a fix writes over `current`.
pub fn desired(fix: &str, current: &RegValue) -> Option<RegValue> {
    match fix {
        // the value's own type and its other settings kept; a type no GPU preference has is left alone
        "gpu_pref" => match current {
            RegValue::Absent => Some(RegValue::Sz(with_gpu_pref(None))),
            RegValue::Sz(s) => Some(RegValue::Sz(with_gpu_pref(Some(s)))),
            RegValue::ExpandSz(s) => Some(RegValue::ExpandSz(with_gpu_pref(Some(s)))),
            _ => None,
        },
        "hags" => Some(RegValue::Dword(2)),
        "pagefile" => Some(RegValue::MultiSz(vec![PAGEFILE_MANAGED.into()])),
        _ => None,
    }
}

/// The fix's registry value: larp.exe's full path names the GPU preference.
pub fn target_of(fix: &str, larp_exe: Option<&Path>) -> Option<Target> {
    match fix {
        "gpu_pref" => Some(Target { root: Root::Hkcu, key: GPU_PREFS_KEY.into(), name: larp_exe?.to_string_lossy().into_owned() }),
        "hags" => Some(Target { root: Root::Hklm, key: GRAPHICS_KEY.into(), name: "HwSchMode".into() }),
        "pagefile" => Some(Target { root: Root::Hklm, key: MEMORY_KEY.into(), name: "PagingFiles".into() }),
        _ => None,
    }
}

/// `GpuPreference=2;` set in a UserGpuPreferences value, the other settings kept in their order.
pub fn with_gpu_pref(prev: Option<&str>) -> String {
    let mut out = String::new();
    for part in prev.unwrap_or("").split(';').map(str::trim).filter(|p| !p.is_empty()) {
        if !part.to_ascii_lowercase().starts_with("gpupreference=") {
            out.push_str(part);
            out.push(';');
        }
    }
    out.push_str("GpuPreference=2;");
    out
}

/// reg.exe arguments that write `v` (or delete the value for `Absent`). Multi-strings use `|`
/// as the separator (`/s |`), which no pagefile entry has.
pub fn reg_args(t: &Target, v: &RegValue) -> Option<Vec<String>> {
    let key = format!(r"{}\{}", t.root.name(), t.key);
    let a = |kind: &str, data: String| {
        let mut x = vec!["add".to_string(), key.clone(), "/v".into(), t.name.clone(), "/t".into(), kind.into()];
        if kind == "REG_MULTI_SZ" {
            x.extend(["/s".into(), "|".into()]);
        }
        // an empty one goes as `""` (sys::win_arg quotes every argument for the command line)
        x.extend(["/d".into(), data, "/f".into()]);
        x
    };
    Some(match v {
        RegValue::Absent => vec!["delete".into(), key.clone(), "/v".into(), t.name.clone(), "/f".into()],
        RegValue::Sz(s) => a("REG_SZ", s.clone()),
        RegValue::ExpandSz(s) => a("REG_EXPAND_SZ", s.clone()),
        RegValue::Dword(n) => a("REG_DWORD", n.to_string()),
        RegValue::MultiSz(list) => {
            if list.iter().any(|e| e.contains('|') || e.contains('"')) {
                return None;
            }
            a("REG_MULTI_SZ", list.join("|"))
        }
        RegValue::Other(_) => return None,
    })
}

/// How a registry write went.
#[derive(Debug, PartialEq)]
pub enum Wrote {
    Ok,
    Cancelled,
    Failed(String),
}

/// The registry, behind a trait so the tests use a fake.
pub trait Reg {
    fn read(&self, t: &Target) -> RegValue;
    /// HKCU straight; HKLM through an elevated reg.exe (UAC).
    fn write(&self, t: &Target, v: &RegValue) -> Wrote;
}

/// A fix the launcher made: the value it replaced, to put back.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Record {
    pub root: Root,
    pub key: String,
    pub name: String,
    pub prev: RegValue,
    /// Unix seconds.
    pub at: u64,
}

/// The kept old values, by fix, in a JSON file of the launcher's data folder.
pub struct Records {
    pub path: PathBuf,
}

impl Records {
    pub fn default_file() -> Records {
        Records { path: crate::prefs::data_dir().join("pcsetup-desfazer.json") }
    }
    pub fn load(&self) -> BTreeMap<String, Record> {
        self.load_checked().unwrap_or_default()
    }
    /// The records, or an error when the file is there but could not be read nor moved aside (a
    /// write then would lose the old values it holds). A file that does not parse is moved to
    /// `pcsetup-desfazer.bad-<yyyymmdd-hhmmss>.json` (a line in pcsetup.log says so) and the
    /// records start empty: never overwritten in place.
    pub fn load_checked(&self) -> Result<BTreeMap<String, Record>, String> {
        let bytes = match std::fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(_) => return Err("nao consegui ler pcsetup-desfazer.json".into()),
        };
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(m) = serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            return Ok(m);
        }
        let dir = self.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let base = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut name = format!("pcsetup-desfazer.bad-{base}.json");
        let mut n = 2;
        while dir.join(&name).exists() {
            name = format!("pcsetup-desfazer.bad-{base}-{n}.json");
            n += 1;
        }
        if std::fs::rename(&self.path, dir.join(&name)).is_err() {
            return Err("pcsetup-desfazer.json esta corrompido e nao pode ser posto de lado".into());
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("pcsetup.log")) {
            use std::io::Write;
            let _ = writeln!(f, "{} pcsetup-desfazer.json ilegivel: guardado como {name}; os valores antigos de antes ficam nele.", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
        }
        Ok(BTreeMap::new())
    }
    fn save(&self, m: &BTreeMap<String, Record>) -> Result<(), String> {
        let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
        // the screen shows this: the file's name, not the owner's folders
        crate::prefs::write_atomic(&self.path, text.as_bytes()).map_err(|_| "nao consegui gravar pcsetup-desfazer.json".to_string())
    }
    /// For the screen: the old value and whether Windows still has to restart for the change.
    pub fn views(&self, boot: u64) -> Vec<RecordView> {
        self.load()
            .into_iter()
            .map(|(fix, r)| RecordView { pending_reboot: needs_reboot(&fix) && r.at > boot, prev: r.prev.display(), fix })
            .collect()
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FixResult {
    pub ok: bool,
    /// done, already, cancelled, failed, nothing (no old value kept), unsupported, no_larp.
    pub code: &'static str,
    pub detail: Option<String>,
    /// Applies after Windows restarts.
    pub reboot: bool,
}

impl FixResult {
    fn of(ok: bool, code: &'static str, detail: Option<String>, reboot: bool) -> Self {
        FixResult { ok, code, detail, reboot }
    }
}

static FIXING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Writes the fix, keeping the value it replaces (the first one, when it runs again).
pub fn apply_with(fix: &str, target: Option<Target>, reg: &dyn Reg, records: &Records, now: u64) -> FixResult {
    let reboot = needs_reboot(fix);
    let Some(t) = target else {
        return FixResult::of(false, if FIXES.contains(&fix) { "no_larp" } else { "unsupported" }, None, false);
    };
    let cur = reg.read(&t);
    if matches!(cur, RegValue::Other(_)) {
        return FixResult::of(false, "unsupported", cur.display(), false);
    }
    let Some(want) = desired(fix, &cur) else { return FixResult::of(false, "unsupported", None, false) };
    if want == cur {
        return FixResult::of(true, "already", None, false);
    }
    // the old value is kept before the change: a change "Desfazer" could not take back is never made
    let old = match records.load_checked() {
        Ok(m) => m,
        Err(e) => return FixResult::of(false, "failed", Some(format!("nada foi mudado: {e}")), false),
    };
    let mut m = old.clone();
    m.entry(fix.to_string()).or_insert(Record { root: t.root, key: t.key.clone(), name: t.name.clone(), prev: cur, at: now });
    if let Some(r) = m.get_mut(fix) {
        r.at = now;
    }
    if let Err(e) = records.save(&m) {
        return FixResult::of(false, "failed", Some(format!("nada foi mudado: o valor antigo nao pode ser guardado ({e})")), false);
    }
    let r = match reg.write(&t, &want) {
        Wrote::Ok => return FixResult::of(true, "done", None, reboot),
        Wrote::Cancelled => FixResult::of(false, "cancelled", None, false),
        Wrote::Failed(e) => FixResult::of(false, "failed", Some(e), false),
    };
    // nothing changed: the records as they were
    let _ = records.save(&old);
    r
}

/// Puts back the value the fix replaced (deletes it when there was none).
pub fn undo_with(fix: &str, reg: &dyn Reg, records: &Records) -> FixResult {
    let mut m = records.load();
    let Some(r) = m.get(fix).cloned() else { return FixResult::of(false, "nothing", None, false) };
    let t = Target { root: r.root, key: r.key, name: r.name };
    if reg.read(&t) == r.prev {
        m.remove(fix);
        let _ = records.save(&m);
        return FixResult::of(true, "already", None, false);
    }
    match reg.write(&t, &r.prev) {
        Wrote::Ok => {
            m.remove(fix);
            let detail = records.save(&m).err();
            FixResult::of(true, "done", detail, needs_reboot(fix))
        }
        Wrote::Cancelled => FixResult::of(false, "cancelled", None, false),
        Wrote::Failed(e) => FixResult::of(false, "failed", Some(e), false),
    }
}

/// The game's exe was bin\larp.exe up to 0.6.1: Windows keeps the GPU preference by the exe's full
/// path, so the one of bin\larp.exe is copied to bin\shield.exe when that has none (HKCU, no
/// administrator), and the kept old value of the gpu_pref fix follows to the new path (Desfazer then
/// takes back the copy too). Nothing when bin\larp.exe had no preference. True when it copied.
pub fn carry_gpu_pref_with(bin: &Path, reg: &dyn Reg, records: &Records) -> bool {
    let old = target_of("gpu_pref", Some(&bin.join(larp::LEGACY_GAME_EXE)));
    let new = target_of("gpu_pref", Some(&bin.join(larp::GAME_EXE)));
    let (Some(old), Some(new)) = (old, new) else { return false };
    let mut copied = false;
    let was = reg.read(&old);
    if matches!(was, RegValue::Sz(_) | RegValue::ExpandSz(_)) && reg.read(&new) == RegValue::Absent {
        copied = matches!(reg.write(&new, &was), Wrote::Ok);
    }
    if copied {
        if let Ok(mut m) = records.load_checked() {
            if let Some(r) = m.get_mut("gpu_pref").filter(|r| r.root == old.root && r.name.eq_ignore_ascii_case(&old.name)) {
                r.name = new.name.clone();
                let _ = records.save(&m);
            }
        }
    }
    copied
}

/// [`carry_gpu_pref_with`] on this PC, after the build went in.
pub fn carry_gpu_pref(bin: &Path) -> bool {
    let Ok(_g) = FIXING.try_lock() else { return false };
    carry_gpu_pref_with(bin, &WinReg, &Records::default_file())
}

/// The fix on this PC (registry and records for real).
pub fn apply(fix: &str, larp_pref: Option<&str>) -> FixResult {
    let Ok(_g) = FIXING.try_lock() else { return FixResult::of(false, "failed", Some("outra correcao ainda esta rodando".into()), false) };
    let exe = larp::resolve(larp_pref).map(|l| l.exe());
    apply_with(fix, target_of(fix, exe.as_deref()), &WinReg, &Records::default_file(), now_secs())
}

pub fn undo(fix: &str) -> FixResult {
    let Ok(_g) = FIXING.try_lock() else { return FixResult::of(false, "failed", Some("outra correcao ainda esta rodando".into()), false) };
    if !FIXES.contains(&fix) {
        return FixResult::of(false, "unsupported", None, false);
    }
    undo_with(fix, &WinReg, &Records::default_file())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// When Windows started (Unix seconds).
fn boot_secs() -> u64 {
    // SAFETY: no arguments.
    let up = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    now_secs().saturating_sub(up)
}

/// The real registry.
struct WinReg;

impl Reg for WinReg {
    fn read(&self, t: &Target) -> RegValue {
        reg_value(if t.root == Root::Hkcu { HKCU } else { HKLM }, &t.key, &t.name)
    }
    fn write(&self, t: &Target, v: &RegValue) -> Wrote {
        match t.root {
            Root::Hkcu => write_hkcu(t, v),
            Root::Hklm => {
                let Some(args) = reg_args(t, v) else { return Wrote::Failed("valor que o reg.exe nao grava".into()) };
                let sysroot = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
                let dir = sysroot.join("System32");
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                match sys::run_elevated(&dir.join("reg.exe"), &args, &dir) {
                    sys::Elevated::Exited(0) => Wrote::Ok,
                    sys::Elevated::Exited(c) => Wrote::Failed(format!("reg.exe terminou com codigo {c}")),
                    sys::Elevated::Cancelled => Wrote::Cancelled,
                    sys::Elevated::Failed(e) => Wrote::Failed(e),
                }
            }
        }
    }
}

fn write_hkcu(t: &Target, v: &RegValue) -> Wrote {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ};
    let (k, n) = (HSTRING::from(t.key.as_str()), HSTRING::from(t.name.as_str()));
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (kind, data): (u32, Vec<u8>) = match v {
        RegValue::Absent => {
            // SAFETY: key and name are NUL-terminated HSTRINGs.
            let r = unsafe { RegDeleteKeyValueW(HKCU, &k, &n) };
            return if r.0 == 0 || r.0 == 2 { Wrote::Ok } else { Wrote::Failed(format!("erro {} ao apagar o valor", r.0)) };
        }
        RegValue::Sz(s) => (REG_SZ.0, wide(s).iter().flat_map(|c| c.to_le_bytes()).collect()),
        RegValue::ExpandSz(s) => (REG_EXPAND_SZ.0, wide(s).iter().flat_map(|c| c.to_le_bytes()).collect()),
        RegValue::Dword(d) => (REG_DWORD.0, d.to_le_bytes().to_vec()),
        RegValue::MultiSz(list) => {
            let mut w: Vec<u16> = list.iter().flat_map(|e| wide(e)).collect();
            w.push(0);
            (REG_MULTI_SZ.0, w.iter().flat_map(|c| c.to_le_bytes()).collect())
        }
        RegValue::Other(_) => return Wrote::Failed("tipo de valor nao suportado".into()),
    };
    // SAFETY: data holds cbData bytes; the key is created when missing.
    let r = unsafe { RegSetKeyValueW(HKCU, &k, &n, kind, Some(data.as_ptr().cast()), data.len() as u32) };
    if r.0 == 0 {
        Wrote::Ok
    } else {
        Wrote::Failed(format!("erro {} ao gravar o valor", r.0))
    }
}

/// A value with its type (Absent when missing).
fn reg_value(root: HKEY, key: &str, name: &str) -> RegValue {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_ANY};
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    let mut size = 0u32;
    let mut kind = REG_VALUE_TYPE(0);
    // SAFETY: a size query (no buffer).
    let r = unsafe { RegGetValueW(root, &k, &n, RRF_RT_ANY | RRF_NOEXPAND, Some(&mut kind), None, Some(&mut size)) };
    if r.0 != 0 {
        return RegValue::Absent;
    }
    let mut buf = vec![0u8; size as usize + 4];
    let mut size = buf.len() as u32;
    // SAFETY: the buffer and its size in bytes are given.
    let r = unsafe { RegGetValueW(root, &k, &n, RRF_RT_ANY | RRF_NOEXPAND, Some(&mut kind), Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
    if r.0 != 0 {
        return RegValue::Absent;
    }
    buf.truncate(size as usize);
    let w = utf16(&buf);
    let sz = || {
        let len = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..len])
    };
    match kind.0 {
        1 => RegValue::Sz(sz()),
        2 => RegValue::ExpandSz(sz()),
        4 if buf.len() >= 4 => RegValue::Dword(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])),
        7 => RegValue::MultiSz(w.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()),
        t => RegValue::Other(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_view_for_the_first_run_step() {
        // not NVIDIA: nothing read, the step is not shown
        assert_eq!(heap_view(false, 8192, None, false).state, "no_build");
        // set, default (the driver's 512) and failures with the reason
        let v = heap_view(true, 12 * 1024, Some((Heap::Set(1024), None)), false);
        assert_eq!((v.state, v.mb, v.rec), ("set", Some(1024), 2048));
        let d = heap_view(true, 8 * 1024, Some((Heap::Default, None)), false);
        assert_eq!((d.state, d.mb, d.rec), ("default", Some(DRIVER_DEFAULT_HEAP_MB), 1024));
        let f = heap_view(true, 8 * 1024, Some((Heap::Unknown, Some("timeout"))), false);
        assert_eq!((f.state, f.why, f.mb), ("failed", Some("timeout"), None));
        assert_eq!(heap_view(true, 8 * 1024, Some((Heap::Unknown, None)), false).why, Some("output"));
        // with the game open nothing is started
        assert_eq!(heap_view(true, 8 * 1024, None, true).state, "game_running");
        // no build to ask
        assert_eq!(heap_view(true, 8 * 1024, None, false).state, "no_build");
    }

    fn nv(vram_mb: u64) -> Option<Gpu> {
        Some(Gpu { name: "NVIDIA GeForce RTX 3060".into(), vendor_id: sys::VENDOR_NVIDIA, vram_mb, integrated: false })
    }

    /// A healthy NVIDIA PC: everything OK.
    fn good() -> Facts {
        Facts {
            gpu: nv(12288),
            adapters: 1,
            umd: Some([32, 0, 15, 7283]),
            pagefile: Some(vec![r"?:\pagefile.sys".into()]),
            heap: Heap::Set(2048),
            gpu_pref: None,
            hags: Some(2),
            procs: vec!["explorer.exe".into()],
            ram_total_mb: 32 * 1024,
            ram_free_mb: 20 * 1024,
            disk_free_mb: Some(200 * 1024),
            drive: Some("D:".into()),
            larp_chosen: true,
            larp_found: true,
            larp_short: Some(r"D:\...\Larp".into()),
            game_saved: true,
            game_valid: true,
            game_problem: None,
            game_short: Some(r"D:\...\Game".into()),
            larp_exe_short: Some(r"D:\...\larp.exe".into()),
            fg: Some(true),
            records: vec![],
            driver_age: None,
            driver_quiet: vec![],
            seen_gpu: None,
            nvidia_adapter: false,
            disguise: None,
        }
    }

    fn radeon(vram_mb: u64) -> Option<Gpu> {
        Some(Gpu { name: "AMD Radeon RX 7800 XT".into(), vendor_id: sys::VENDOR_AMD, vram_mb, integrated: false })
    }

    /// AMD and Intel drivers older than 180 days: a warning with the maker's page, quiet once
    /// dismissed for that driver (an update brings it back); NVIDIA keeps its version rule.
    #[test]
    fn old_amd_or_intel_driver_warns_until_dismissed() {
        assert_eq!(driver_date("8-15-2024"), Some((2024, 8, 15)));
        assert_eq!(driver_date("13-1-2024"), None);
        assert_eq!(driver_date("1-1-1999"), None);
        assert_eq!(driver_date("x"), None);
        assert_eq!(days_between((2026, 6, 1), (2026, 12, 14)), Some(196));
        assert_eq!(days_between((2026, 2, 30), (2026, 12, 14)), None);
        let age = |days| Some(DriverAge { version: "32.0.21001.9024".into(), date: (2026, 1, 20), days });
        let f = Facts { gpu: radeon(16368), umd: Some([32, 0, 21001, 9024]), driver_age: age(328), ..good() };
        let s = evaluate(&f);
        let r = row(&s, "driver").unwrap();
        assert_eq!((r.status, r.code), (Status::Warn, "old_date"));
        assert_eq!((r.data["date"].as_str(), r.data["months"].as_str(), r.data["key"].as_str()), ("01/2026", "10", "32.0.21001.9024"));
        assert!(r.data["page"].starts_with("https://www.amd.com/"));
        assert!(r.needs_look());
        // dismissed for this driver: info only
        let q = Facts { driver_quiet: vec!["32.0.21001.9024".into()], ..f.clone() };
        let r = evaluate(&q).rows.into_iter().find(|r| r.id == "driver").unwrap();
        assert_eq!((r.status, r.code), (Status::Info, "old_date_quiet"));
        // a newer driver: as before
        let n = Facts { driver_age: age(40), ..f.clone() };
        assert_eq!(row(&evaluate(&n), "driver").unwrap().code, "other");
        // Intel: its own page
        let i = Facts { gpu: Some(Gpu { name: "Intel(R) Arc(TM) B580 Graphics".into(), vendor_id: sys::VENDOR_INTEL, vram_mb: 12000, integrated: false }), ..f.clone() };
        assert!(row(&evaluate(&i), "driver").unwrap().data["page"].starts_with("https://www.intel.com/"));
        // NVIDIA: the age is not read nor judged
        let nv = Facts { driver_age: age(900), ..good() };
        assert_eq!(row(&evaluate(&nv), "driver").unwrap().code, "ok");
    }

    /// The game saw an NVIDIA card on a Radeon (OptiScaler passing the card off): the card row says so.
    #[test]
    fn card_passed_off_as_nvidia_is_named() {
        let log = "build ShieldSix\ngpu            NVIDIA GeForce RTX 4090 (vendor 0x10de, device 0x2684), driver 32.0.21001.9024, 16368 MB\n";
        assert_eq!(seen_gpu_of(log), Some(("NVIDIA GeForce RTX 4090".to_string(), 0x10de)));
        assert_eq!(seen_gpu_of("x INFO larp_gpu::host: host device: selected adapter=NVIDIA\n"), None);
        let f = Facts { gpu: radeon(16368), seen_gpu: seen_gpu_of(log), disguise: Some(true), ..good() };
        let r = row(&evaluate(&f), "gpu").unwrap().clone();
        assert_eq!((r.status, r.code, r.data["seen"].as_str()), (Status::Warn, "spoofed", "NVIDIA GeForce RTX 4090"));
        assert!(!r.data.contains_key("also"));
        // no OptiScaler the start can fix, or its disguise set on by the player: the neutral text
        for d in [None, Some(false)] {
            assert_eq!(row(&evaluate(&Facts { disguise: d, ..f.clone() }), "gpu").unwrap().code, "spoofed_other", "{d:?}");
        }
        // the card's own warning goes along
        let low = row(&evaluate(&Facts { gpu: radeon(6144), ..f.clone() }), "gpu").unwrap().clone();
        assert_eq!((low.code, low.data["also"].as_str()), ("spoofed", "low_vram"));
        // a laptop with an NVIDIA card too: the game may be on it, no warning
        assert_eq!(row(&evaluate(&Facts { nvidia_adapter: true, ..f.clone() }), "gpu").unwrap().code, "ok");
        // the same card seen: as before
        let ok = Facts { seen_gpu: Some(("AMD Radeon RX 7800 XT".into(), sys::VENDOR_AMD)), ..f.clone() };
        assert_eq!(row(&evaluate(&ok), "gpu").unwrap().code, "ok");
        // an NVIDIA PC seeing NVIDIA: nothing
        assert_eq!(row(&evaluate(&Facts { seen_gpu: seen_gpu_of(log), ..good() }), "gpu").unwrap().code, "ok");
    }

    fn row<'a>(s: &'a PcSetup, id: &str) -> Option<&'a Row> {
        s.rows.iter().find(|r| r.id == id)
    }

    #[test]
    fn healthy_pc_has_nothing_to_look_at() {
        let s = evaluate(&good());
        assert_eq!(s.issues, 0, "{:#?}", s.rows);
        let ids: Vec<_> = s.rows.iter().map(|r| r.id).collect();
        assert_eq!(ids, ["gpu", "driver", "pagefile", "heap", "hags", "overlays", "memory", "folders"]);
        assert_eq!(row(&s, "driver").unwrap().data["version"], "572.83");
        assert_eq!(s.recommended_heap_mb, Some(2048));
        assert!(s.rows.iter().all(|r| r.fix.is_none()));
    }

    #[test]
    fn card_low_vram_and_integrated_warn() {
        let mut f = good();
        f.gpu = nv(6144);
        assert_eq!(row(&evaluate(&f), "gpu").unwrap().code, "low_vram");
        f.gpu = nv(8176);
        assert_eq!(row(&evaluate(&f), "gpu").unwrap().code, "ok");
        f.gpu = Some(Gpu { name: "Intel(R) UHD Graphics 770".into(), vendor_id: sys::VENDOR_INTEL, vram_mb: 128, integrated: true });
        let s = evaluate(&f);
        assert_eq!(row(&s, "gpu").unwrap().code, "integrated");
        // not NVIDIA: driver is the version only, no heap row, HAGS only informs
        assert_eq!(row(&s, "driver").unwrap().status, Status::Info);
        assert_eq!(row(&s, "driver").unwrap().data["version"], "32.0.15.7283");
        assert!(row(&s, "heap").is_none());
        f.hags = None;
        assert_eq!(row(&evaluate(&f), "hags").unwrap().status, Status::Info);
        f.gpu = None;
        assert_eq!(row(&evaluate(&f), "gpu").unwrap().status, Status::Error);
    }

    #[test]
    fn nvidia_driver_versions() {
        assert_eq!(nvidia_version([32, 0, 15, 7216]), (572, 16));
        assert_eq!(nvidia_version([32, 0, 15, 6636]), (566, 36));
        assert_eq!(nvidia_version([32, 0, 15, 7200]), (572, 0));
        let mut f = good();
        f.umd = Some([32, 0, 15, 6636]);
        let r = evaluate(&f);
        let d = row(&r, "driver").unwrap();
        assert_eq!((d.status, d.code, d.data["min"].as_str()), (Status::Warn, "old", "572.00"));
        f.umd = Some([32, 0, 15, 7200]);
        assert_eq!(row(&evaluate(&f), "driver").unwrap().status, Status::Ok);
        f.umd = None;
        assert_eq!(row(&evaluate(&f), "driver").unwrap().code, "unknown");
    }

    #[test]
    fn pagefile_states() {
        let p = |v: &[&str]| parse_pagefile(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(p(&[r"?:\pagefile.sys"]), Pagefile::Managed);
        assert_eq!(p(&[r"C:\pagefile.sys 0 0"]), Pagefile::Managed);
        assert_eq!(p(&[r"C:\pagefile.sys"]), Pagefile::Managed);
        assert_eq!(p(&[r"C:\pagefile.sys 2048 4096"]), Pagefile::Custom(4096));
        assert_eq!(p(&[r"C:\pagefile.sys 2048 4096", r"D:\pagefile.sys 16384 32768"]), Pagefile::Custom(32768));
        assert_eq!(p(&[]), Pagefile::Off);
        assert_eq!(p(&["", " "]), Pagefile::Off);
        let mut f = good();
        f.pagefile = Some(vec![]);
        assert_eq!(row(&evaluate(&f), "pagefile").unwrap().code, "off");
        f.pagefile = Some(vec![r"C:\pagefile.sys 1024 4096".into()]);
        let s = evaluate(&f);
        let r = row(&s, "pagefile").unwrap();
        assert_eq!((r.status, r.code, r.data["max_gb"].as_str()), (Status::Warn, "small", "4"));
        f.pagefile = None;
        assert_eq!(row(&evaluate(&f), "pagefile").unwrap().status, Status::Info);
    }

    #[test]
    fn heap_reads_and_offers_the_fix() {
        assert_eq!(parse_heap("larp.exe: profile \"Larp (shader heap)\", shader heap 2048 MiB (0x80000000)\n"), Heap::Set(2048));
        assert_eq!(parse_heap("larp.exe: profile \"Other\", shader heap not set (the driver's 512 MiB)"), Heap::Default);
        assert_eq!(parse_heap("larp.exe: in no profile, shader heap not set (the driver's 512 MiB)"), Heap::Default);
        assert_eq!(parse_heap("shield.exe: profile \"Larp (shader heap)\", shader heap 1024 MiB (0x40000000)\n"), Heap::Set(1024));
        assert_eq!(parse_heap("SHIELD.EXE: in no profile, shader heap not set (the driver's 512 MiB)"), Heap::Default);
        assert_eq!(parse_heap("other.exe: profile \"X\", shader heap 1024 MiB (0x40000000)"), Heap::Unknown);
        assert_eq!(parse_heap("Error: nvapi64.dll is not on this PC"), Heap::Unknown);
        assert_eq!(parse_heap(""), Heap::Unknown);
        let mut f = good();
        f.heap = Heap::Default;
        f.gpu = nv(8176);
        let s = evaluate(&f);
        let r = row(&s, "heap").unwrap();
        assert_eq!((r.status, r.fix, r.admin, r.data["rec"].as_str()), (Status::Warn, Some("heap"), true, "1024"));
        assert_eq!(s.recommended_heap_mb, Some(1024));
        f.heap = Heap::Set(512);
        assert_eq!(row(&evaluate(&f), "heap").unwrap().fix, Some("heap"));
        f.heap = Heap::Unknown;
        assert_eq!(row(&evaluate(&f), "heap").unwrap().fix, None);
        assert_eq!(heap_for(12282), 2048);
        assert_eq!(heap_for(10240), 1024);
    }

    #[test]
    fn the_check_before_jogar_warns_only_under_the_recommendation() {
        assert!(heap_warning(&Heap::Default, 8192).unwrap().contains("512 MB"));
        assert!(heap_warning(&Heap::Set(1024), 12282).unwrap().contains("2048 MB"));
        assert_eq!(heap_warning(&Heap::Set(1024), 8192), None);
        assert_eq!(heap_warning(&Heap::Set(2048), 12282), None);
        assert_eq!(heap_warning(&Heap::Unknown, 12282), None);
        assert_eq!(heap_warning(&Heap::NotRead, 12282), None);
        assert!(!heap_warning(&Heap::Default, 8192).unwrap().contains('\u{2014}'));
    }

    #[test]
    fn same_card_listed_twice_counts_once() {
        // the owner's PC: one RTX 3060 listed twice by DXGI (two LUIDs, Parsec virtual display)
        let rtx = Adapter { vendor_id: 0x10de, vram: 12_696_158_208, umd: Some([32, 0, 16, 2147]), card: (0x2487, 0x1530_10de, 161) };
        assert_eq!(distinct_cards(vec![rtx.clone(), rtx.clone()]), vec![rtx.clone()]);
        // a real hybrid PC keeps both
        let igpu = Adapter { vendor_id: 0x8086, vram: 128 << 20, umd: None, card: (0x9a49, 0, 1) };
        assert_eq!(distinct_cards(vec![igpu.clone(), rtx.clone()]).len(), 2);
    }

    #[test]
    fn gpu_preference_only_with_two_adapters() {
        let mut f = good();
        assert!(row(&evaluate(&f), "gpu_pref").is_none());
        f.adapters = 2;
        assert_eq!(row(&evaluate(&f), "gpu_pref").unwrap().code, "not_set");
        f.gpu_pref = Some("GpuPreference=1;".into());
        assert_eq!(row(&evaluate(&f), "gpu_pref").unwrap().status, Status::Warn);
        f.gpu_pref = Some("SwapEffectUpgradeEnable=1;GpuPreference=2;".into());
        assert_eq!(row(&evaluate(&f), "gpu_pref").unwrap().status, Status::Ok);
        f.larp_found = false;
        assert!(row(&evaluate(&f), "gpu_pref").is_none());
    }

    #[test]
    fn hags_off_warns_on_nvidia() {
        let mut f = good();
        f.hags = Some(1);
        assert_eq!(row(&evaluate(&f), "hags").unwrap().status, Status::Warn);
        f.hags = None;
        assert_eq!(row(&evaluate(&f), "hags").unwrap().code, "off");
    }

    #[test]
    fn overlays_are_named() {
        let mut f = good();
        f.procs = vec!["RTSS.exe".into(), "MSIAfterburner.exe".into(), "Discord.exe".into()];
        let s = evaluate(&f);
        let r = row(&s, "overlays").unwrap();
        assert_eq!((r.status, r.data["names"].as_str()), (Status::Warn, "RivaTuner Statistics Server, MSI Afterburner"));
    }

    #[test]
    fn memory_and_disk() {
        let mut f = good();
        f.disk_free_mb = Some(10 * 1024);
        assert_eq!(row(&evaluate(&f), "memory").unwrap().code, "disk_low");
        f.disk_free_mb = Some(1024);
        assert_eq!(row(&evaluate(&f), "memory").unwrap().status, Status::Error);
        f.disk_free_mb = None;
        f.ram_total_mb = 8 * 1024;
        let s = evaluate(&f);
        let r = row(&s, "memory").unwrap();
        assert_eq!((r.code, r.data["ram_gb"].as_str()), ("ram_low", "8"));
        f.ram_total_mb = 16 * 1024 - 200;
        assert_eq!(row(&evaluate(&f), "memory").unwrap().status, Status::Ok);
    }

    #[test]
    fn remappers_only_when_running() {
        let mut f = good();
        assert!(row(&evaluate(&f), "remappers").is_none());
        f.procs = vec!["DS4Windows.exe".into(), "rewasd.exe".into(), "rewasdengine.exe".into(), "explorer.exe".into()];
        let s = evaluate(&f);
        let r = row(&s, "remappers").unwrap();
        assert_eq!((r.status, r.code, r.data["names"].as_str()), (Status::Warn, "running", "DS4Windows, reWASD"));
        assert!(r.fix.is_none(), "never closed by the launcher");
        assert_eq!(s.issues, 1);
    }

    #[test]
    fn game_folder_problems_read_without_opening_the_exe() {
        let d = std::env::temp_dir().join(format!("shieldsix-gamedir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("ttdb").join("graphics")).unwrap();
        assert_eq!(game_problem(&d), None, "no exe: game_bad says it");
        std::fs::write(d.join(onboard::TITLE_EXE), b"MZ tiny").unwrap();
        assert_eq!(game_problem(&d).map(|p| p.0), Some("game_exe_small"));
        // 1 MB of zeros: big enough, but not a program (an encrypted or renamed file)
        std::fs::write(d.join(onboard::TITLE_EXE), vec![0u8; GAME_EXE_MIN as usize]).unwrap();
        assert_eq!(game_problem(&d).map(|p| p.0), Some("game_exe_unreadable"));
        std::fs::write(d.join(onboard::TITLE_EXE), onboard::fake_pe64(GAME_EXE_MIN as usize)).unwrap();
        assert_eq!(game_problem(&d), Some(("game_files", r"appdata0.rpf, data\ttdb\graphics\ttdb_graphics.ttpf".to_string())));
        std::fs::write(d.join("appdata0.rpf"), b"x").unwrap();
        std::fs::write(d.join("data").join("ttdb").join("graphics").join("ttdb_graphics.ttpf"), b"x").unwrap();
        assert_eq!(game_problem(&d), None);
        let _ = std::fs::remove_dir_all(&d);
        let mut f = good();
        f.game_problem = Some(("game_files", "appdata0.rpf".into()));
        let s = evaluate(&f);
        let r = row(&s, "folders").unwrap();
        assert_eq!((r.status, r.code, r.data["missing"].as_str()), (Status::Error, "game_files", "appdata0.rpf"));
    }

    #[test]
    fn folders() {
        let mut f = good();
        f.game_valid = false;
        assert_eq!(row(&evaluate(&f), "folders").unwrap().code, "game_bad");
        f.game_saved = false;
        assert_eq!(row(&evaluate(&f), "folders").unwrap().code, "game_none");
        f.larp_found = false;
        assert_eq!(row(&evaluate(&f), "folders").unwrap().code, "larp_gone");
        f.larp_chosen = false;
        let s = evaluate(&f);
        assert_eq!(row(&s, "folders").unwrap().code, "larp_none");
        // every problem counts
        f.pagefile = Some(vec![]);
        assert_eq!(evaluate(&f).issues, 2);
    }

    #[test]
    fn paths_hide_the_owners_folders() {
        assert_eq!(short_path(Path::new(r"C:\Users\someone\OneDrive\Desktop\Larp")), r"C:\...\Larp");
        assert_eq!(short_path(Path::new(r"D:\Games\Larp\")), r"D:\...\Larp");
        assert_eq!(short_path(Path::new(r"E:\")), r"E:\");
        assert!(!short_path(Path::new(r"C:\Users\someone\x")).contains("someone"));
    }

    #[test]
    fn overlays_warn_only_with_frame_generation() {
        let mut f = good();
        f.procs = vec!["rtss.exe".into()];
        f.fg = Some(false);
        let s = evaluate(&f);
        let r = row(&s, "overlays").unwrap();
        assert_eq!((r.status, r.code, r.data["names"].as_str(), r.fix), (Status::Info, "running_no_fg", "RivaTuner Statistics Server", None));
        f.fg = None;
        assert_eq!(row(&evaluate(&f), "overlays").unwrap().code, "running_unknown");
        f.fg = Some(true);
        assert_eq!(row(&evaluate(&f), "overlays").unwrap().status, Status::Warn);
        assert!(fg_on(Some("2x")) && fg_on(Some("4x")) && !fg_on(Some("off")) && !fg_on(None) && !fg_on(Some("")));
    }

    #[test]
    fn fix_rows_say_exactly_what_changes() {
        let mut f = good();
        f.adapters = 2;
        f.gpu_pref = Some("SwapEffectUpgradeEnable=1;".into());
        f.hags = Some(1);
        f.pagefile = Some(vec![r"C:\pagefile.sys 1024 4096".into()]);
        let s = evaluate(&f);
        let g = row(&s, "gpu_pref").unwrap();
        assert_eq!((g.fix, g.admin, g.reboot), (Some("gpu_pref"), false, false));
        let c = g.change.as_ref().unwrap();
        assert_eq!(c.key, r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences");
        assert_eq!(c.name, r"D:\...\larp.exe");
        assert_eq!((c.from.as_deref(), c.to.as_deref()), (Some("SwapEffectUpgradeEnable=1;"), Some("SwapEffectUpgradeEnable=1;GpuPreference=2;")));
        let h = row(&s, "hags").unwrap();
        assert_eq!((h.fix, h.admin, h.reboot), (Some("hags"), true, true));
        assert_eq!(h.change.as_ref().unwrap().to.as_deref(), Some("2"));
        let p = row(&s, "pagefile").unwrap();
        assert_eq!(p.change.as_ref().unwrap().from.as_deref(), Some(r"C:\pagefile.sys 1024 4096"));
        assert_eq!(p.change.as_ref().unwrap().to.as_deref(), Some(r"?:\pagefile.sys"));
        // already right: no fix offered
        let s = evaluate(&good());
        assert!(row(&s, "hags").unwrap().fix.is_none() && row(&s, "pagefile").unwrap().fix.is_none());
    }

    #[test]
    fn undo_shows_on_the_row_with_the_kept_value() {
        let mut f = good();
        f.records = vec![RecordView { fix: "hags".into(), prev: Some("1".into()), pending_reboot: true }];
        let s = evaluate(&f);
        let h = row(&s, "hags").unwrap();
        assert_eq!(h.status, Status::Ok);
        let u = h.undo.as_ref().unwrap();
        assert_eq!((u.from.as_deref(), u.to.as_deref(), h.pending_reboot), (Some("2"), Some("1"), true));
        assert!(row(&s, "pagefile").unwrap().undo.is_none());
    }

    #[test]
    fn gpu_pref_value_keeps_other_settings() {
        assert_eq!(with_gpu_pref(None), "GpuPreference=2;");
        assert_eq!(with_gpu_pref(Some("GpuPreference=1;")), "GpuPreference=2;");
        assert_eq!(with_gpu_pref(Some("SwapEffectUpgradeEnable=1;GpuPreference=0;AutoHDREnable=1;")), "SwapEffectUpgradeEnable=1;AutoHDREnable=1;GpuPreference=2;");
    }

    #[test]
    fn reg_exe_arguments_are_fixed() {
        let t = target_of("hags", None).unwrap();
        assert_eq!(reg_args(&t, &RegValue::Dword(2)).unwrap(), [
            "add", r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "/v", "HwSchMode", "/t", "REG_DWORD", "/d", "2", "/f",
        ]);
        assert_eq!(reg_args(&t, &RegValue::Absent).unwrap(), ["delete", r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "/v", "HwSchMode", "/f"]);
        let p = target_of("pagefile", None).unwrap();
        let a = reg_args(&p, &RegValue::MultiSz(vec![r"C:\pagefile.sys 1024 4096".into(), r"D:\pagefile.sys 0 0".into()])).unwrap();
        assert_eq!(&a[4..], ["/t", "REG_MULTI_SZ", "/s", "|", "/d", r"C:\pagefile.sys 1024 4096|D:\pagefile.sys 0 0", "/f"]);
        // pagefile off is an empty multi-string, kept as an argument
        assert_eq!(reg_args(&p, &RegValue::MultiSz(vec![])).unwrap()[9], "");
        assert_eq!(sys::win_arg(""), "\"\"");
        assert!(reg_args(&p, &RegValue::MultiSz(vec!["a|b".into()])).is_none());
        assert!(reg_args(&p, &RegValue::Other(3)).is_none());
        assert!(target_of("gpu_pref", None).is_none());
        assert!(target_of("x", None).is_none());
    }

    /// The registry in memory: what was written, and whether the UAC prompt is refused.
    struct FakeReg {
        vals: std::cell::RefCell<BTreeMap<String, RegValue>>,
        refuse: bool,
        writes: std::cell::Cell<u32>,
    }
    impl FakeReg {
        fn new(v: &[(&str, RegValue)]) -> Self {
            FakeReg { vals: std::cell::RefCell::new(v.iter().map(|(k, x)| (k.to_string(), x.clone())).collect()), refuse: false, writes: std::cell::Cell::new(0) }
        }
        fn get(&self, name: &str) -> RegValue {
            self.vals.borrow().get(name).cloned().unwrap_or(RegValue::Absent)
        }
    }
    impl Reg for FakeReg {
        fn read(&self, t: &Target) -> RegValue {
            self.get(&t.name)
        }
        fn write(&self, t: &Target, v: &RegValue) -> Wrote {
            if self.refuse && t.root == Root::Hklm {
                return Wrote::Cancelled;
            }
            self.writes.set(self.writes.get() + 1);
            if *v == RegValue::Absent {
                self.vals.borrow_mut().remove(&t.name);
            } else {
                self.vals.borrow_mut().insert(t.name.clone(), v.clone());
            }
            Wrote::Ok
        }
    }

    fn records(tag: &str) -> Records {
        let d = std::env::temp_dir().join(format!("shieldsix-pcsetup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Records { path: d.join("pcsetup-desfazer.json") }
    }

    #[test]
    fn gpu_pref_of_the_old_exe_goes_to_shield_exe() {
        let bin = Path::new(r"D:\Games\ShieldSix\game\bin");
        let old = bin.join("larp.exe").to_string_lossy().into_owned();
        let new = bin.join("shield.exe").to_string_lossy().into_owned();
        // the fix was made on larp.exe (nothing there before): the value and Desfazer follow
        let reg = FakeReg::new(&[]);
        let rec = records("carry");
        apply_with("gpu_pref", target_of("gpu_pref", Some(&bin.join("larp.exe"))), &reg, &rec, 100);
        assert!(carry_gpu_pref_with(bin, &reg, &rec));
        assert_eq!(reg.get(&new), reg.get(&old));
        assert_eq!(rec.load()["gpu_pref"].name, new);
        assert_eq!(undo_with("gpu_pref", &reg, &rec).code, "done");
        assert_eq!(reg.get(&new), RegValue::Absent);
        // shield.exe already has its own: left alone; larp.exe had none: nothing
        let reg = FakeReg::new(&[(old.as_str(), RegValue::Sz("GpuPreference=2;".into())), (new.as_str(), RegValue::Sz("GpuPreference=1;".into()))]);
        assert!(!carry_gpu_pref_with(bin, &reg, &records("carry2")));
        assert_eq!(reg.get(&new), RegValue::Sz("GpuPreference=1;".into()));
        let reg = FakeReg::new(&[]);
        assert!(!carry_gpu_pref_with(bin, &reg, &records("carry3")));
        assert_eq!(reg.writes.get(), 0);
    }

    #[test]
    fn pagefile_fix_and_undo_restore_the_exact_multi_string() {
        let old = RegValue::MultiSz(vec![r"C:\pagefile.sys 1024 4096".into(), r"D:\pagefile.sys 2048 2048".into()]);
        let reg = FakeReg::new(&[("PagingFiles", old.clone())]);
        let rec = records("pf");
        let r = apply_with("pagefile", target_of("pagefile", None), &reg, &rec, 100);
        assert_eq!((r.ok, r.code, r.reboot), (true, "done", true));
        assert_eq!(reg.get("PagingFiles"), RegValue::MultiSz(vec![PAGEFILE_MANAGED.into()]));
        // applying again changes nothing and keeps the first old value
        assert_eq!(apply_with("pagefile", target_of("pagefile", None), &reg, &rec, 200).code, "already");
        let v = rec.views(150);
        assert_eq!((v[0].fix.as_str(), v[0].prev.as_deref(), v[0].pending_reboot), ("pagefile", Some(r"C:\pagefile.sys 1024 4096 | D:\pagefile.sys 2048 2048"), false));
        assert!(rec.views(50)[0].pending_reboot);
        let u = undo_with("pagefile", &reg, &rec);
        assert_eq!((u.ok, u.code, u.reboot), (true, "done", true));
        assert_eq!(reg.get("PagingFiles"), old);
        assert!(rec.load().is_empty());
        assert_eq!(undo_with("pagefile", &reg, &rec).code, "nothing");
    }

    #[test]
    fn gpu_pref_undo_deletes_a_value_that_was_not_there() {
        let reg = FakeReg::new(&[]);
        let rec = records("gp");
        let exe = Path::new(r"D:\Larp\bin\larp.exe");
        let r = apply_with("gpu_pref", target_of("gpu_pref", Some(exe)), &reg, &rec, 1);
        assert_eq!((r.ok, r.reboot), (true, false));
        assert_eq!(reg.get(r"D:\Larp\bin\larp.exe"), RegValue::Sz("GpuPreference=2;".into()));
        assert_eq!(rec.load()["gpu_pref"].prev, RegValue::Absent);
        assert!(undo_with("gpu_pref", &reg, &rec).ok);
        assert_eq!(reg.get(r"D:\Larp\bin\larp.exe"), RegValue::Absent);
        assert_eq!(apply_with("gpu_pref", None, &reg, &rec, 1).code, "no_larp");
    }

    #[test]
    fn refused_uac_changes_nothing_and_keeps_nothing() {
        let mut reg = FakeReg::new(&[("HwSchMode", RegValue::Dword(1))]);
        reg.refuse = true;
        let rec = records("uac");
        let r = apply_with("hags", target_of("hags", None), &reg, &rec, 1);
        assert_eq!((r.ok, r.code), (false, "cancelled"));
        assert_eq!(reg.get("HwSchMode"), RegValue::Dword(1));
        assert!(rec.load().is_empty());
        // an odd value type is never touched
        let reg = FakeReg::new(&[("HwSchMode", RegValue::Other(3))]);
        assert_eq!(apply_with("hags", target_of("hags", None), &reg, &rec, 1).code, "unsupported");
        assert_eq!(reg.writes.get(), 0);
        assert_eq!(apply_with("other", None, &reg, &rec, 1).code, "unsupported");
    }

    /// The old value cannot be kept (the data folder unwritable): the registry is not touched, so
    /// no change is ever left without its "Desfazer".
    #[test]
    fn no_change_without_a_kept_old_value() {
        let d = records("nosave").path.parent().unwrap().to_path_buf();
        let blocker = d.join("not-a-folder");
        std::fs::write(&blocker, b"x").unwrap();
        let rec = Records { path: blocker.join("pcsetup-desfazer.json") };
        let reg = FakeReg::new(&[("HwSchMode", RegValue::Dword(1))]);
        let r = apply_with("hags", target_of("hags", None), &reg, &rec, 1);
        assert_eq!((r.ok, r.code), (false, "failed"));
        assert_eq!(reg.writes.get(), 0);
        assert_eq!(reg.get("HwSchMode"), RegValue::Dword(1));
        assert!(!r.detail.unwrap_or_default().contains(&d.to_string_lossy().to_string()), "no owner folder in the message");
        // a cancelled prompt after the record was kept leaves the records as they were
        let rec = records("cancel-keep");
        let mut reg = FakeReg::new(&[("HwSchMode", RegValue::Dword(1)), ("PagingFiles", RegValue::MultiSz(vec![]))]);
        assert_eq!(apply_with("pagefile", target_of("pagefile", None), &reg, &rec, 5).code, "done");
        reg.refuse = true;
        assert_eq!(apply_with("hags", target_of("hags", None), &reg, &rec, 6).code, "cancelled");
        let m = rec.load();
        assert_eq!(m.keys().collect::<Vec<_>>(), ["pagefile"]);
        assert_eq!(m["pagefile"].at, 5);
    }

    /// A corrupt records file is moved aside (bad-<ts>.json, a line in pcsetup.log), never
    /// overwritten in place; the fix then goes on with empty records.
    #[test]
    fn corrupt_records_are_moved_aside_not_overwritten() {
        let rec = records("corrupt");
        let dir = rec.path.parent().unwrap().to_path_buf();
        let junk = b"{\"pagefile\": {\"root\":\"hklm\", trunc";
        std::fs::write(&rec.path, junk).unwrap();
        let reg = FakeReg::new(&[("HwSchMode", RegValue::Dword(1))]);
        assert_eq!(apply_with("hags", target_of("hags", None), &reg, &rec, 7).code, "done");
        let bad: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("pcsetup-desfazer.bad-") && n.ends_with(".json"))
            .collect();
        assert_eq!(bad.len(), 1, "{bad:?}");
        assert_eq!(std::fs::read(dir.join(&bad[0])).unwrap(), junk);
        assert!(std::fs::read_to_string(dir.join("pcsetup.log")).unwrap().contains(&bad[0]));
        // the new records hold the fix just made, so it can be undone
        assert_eq!(rec.load().keys().collect::<Vec<_>>(), ["hags"]);
        // a second corrupt file in the same second gets its own name
        std::fs::write(&rec.path, b"nope").unwrap();
        assert!(rec.load_checked().unwrap().is_empty());
        let n = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("pcsetup-desfazer.bad-")).count();
        assert_eq!(n, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A GPU preference kept as REG_EXPAND_SZ stays that type with its other settings, and comes
    /// back exactly; a type no preference has is refused untouched.
    #[test]
    fn gpu_pref_keeps_an_expand_sz_value() {
        let exe = Path::new(r"D:\Larp\bin\larp.exe");
        let name = r"D:\Larp\bin\larp.exe";
        let old = RegValue::ExpandSz("SwapEffectUpgradeEnable=1;GpuPreference=1;".into());
        let reg = FakeReg::new(&[(name, old.clone())]);
        let rec = records("gp-expand");
        assert_eq!(apply_with("gpu_pref", target_of("gpu_pref", Some(exe)), &reg, &rec, 1).code, "done");
        assert_eq!(reg.get(name), RegValue::ExpandSz("SwapEffectUpgradeEnable=1;GpuPreference=2;".into()));
        assert!(undo_with("gpu_pref", &reg, &rec).ok);
        assert_eq!(reg.get(name), old);
        let reg = FakeReg::new(&[(name, RegValue::Dword(2))]);
        let r = apply_with("gpu_pref", target_of("gpu_pref", Some(exe)), &reg, &records("gp-dword"), 1);
        assert_eq!((r.ok, r.code, reg.writes.get()), (false, "unsupported", 0));
        assert_eq!(reg.get(name), RegValue::Dword(2));
    }

    #[test]
    fn rows_serialize_for_the_screen() {
        let s = evaluate(&good());
        let j = serde_json::to_value(&s).unwrap();
        assert_eq!(j["rows"][0]["status"], "ok");
        assert_eq!(j["rows"][0]["data"]["vram_gb"], "12");
        assert_eq!(j["issues"], 0);
    }
}
