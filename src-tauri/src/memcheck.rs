//! Memory check on Jogar: free RAM, the pagefile (PC Setup's rule) and the card's memory, read
//! right before the start. Advice only: it never blocks the game. The screen gets codes and
//! numbers; the PT/EN text is in the frontend (memcheck.* keys).

use serde::Serialize;

use crate::pcsetup::{self, Pagefile};
use crate::sys;

/// Less free RAM than this (MiB) at the start gets a warning.
pub const LOW_FREE_RAM_MB: u64 = 4 * 1024;
/// Less free RAM than this (MiB) at Jogar is severe: the one case (with the pagefile off) Home shows.
pub const SEVERE_FREE_RAM_MB: u64 = 2 * 1024;
/// A DXGI budget under this share of the card's dedicated memory: other programs hold VRAM.
pub const VRAM_BUSY_SHARE: f64 = 0.6;

#[derive(Debug, Default, PartialEq)]
pub struct Facts {
    pub ram_total_mb: u64,
    pub ram_free_mb: u64,
    /// None when the registry was not read.
    pub pagefile: Option<Pagefile>,
    /// Dedicated video memory (MiB), None without a card.
    pub vram_mb: Option<u64>,
    /// DXGI's local memory budget for a process now (MiB), None when not read.
    pub vram_budget_mb: Option<u64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Warning {
    /// ram_free_low, pagefile_off, pagefile_small, vram_low, vram_busy
    pub code: &'static str,
    /// Values for the text (GB with one decimal). Never a path.
    pub data: std::collections::BTreeMap<&'static str, String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MemCheck {
    pub warnings: Vec<Warning>,
    /// The one severe warning for Home (pagefile off, or free RAM under 2 GB); the rest only goes
    /// to the log (and PC Setup).
    pub home: Option<Warning>,
    pub ram_free_gb: String,
    pub ram_total_gb: String,
}

/// What Home shows: the severe warning of the last Jogar in this run of the launcher.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HomeMem {
    /// A Jogar was checked in this run (false: nothing to show or clear yet).
    pub played: bool,
    pub home: Option<Warning>,
}

static LAST: std::sync::Mutex<Option<Option<Warning>>> = std::sync::Mutex::new(None);

/// The severe one of a check: pagefile off first, then free RAM under [`SEVERE_FREE_RAM_MB`].
fn severe(w: &[Warning], ram_free_mb: u64) -> Option<Warning> {
    w.iter()
        .find(|x| x.code == "pagefile_off")
        .or_else(|| w.iter().find(|x| x.code == "ram_free_low" && ram_free_mb < SEVERE_FREE_RAM_MB))
        .cloned()
}

fn gb(mb: u64) -> String {
    format!("{:.1}", mb as f64 / 1024.0)
}

fn warn(code: &'static str, data: &[(&'static str, String)]) -> Warning {
    Warning { code, data: data.iter().cloned().collect() }
}

pub fn evaluate(f: &Facts) -> MemCheck {
    let mut w = Vec::new();
    if f.ram_total_mb > 0 && f.ram_free_mb < LOW_FREE_RAM_MB {
        w.push(warn("ram_free_low", &[("free_gb", gb(f.ram_free_mb)), ("total_gb", gb(f.ram_total_mb))]));
    }
    match &f.pagefile {
        Some(Pagefile::Off) => w.push(warn("pagefile_off", &[])),
        Some(Pagefile::Custom(mb)) if *mb < pcsetup::SMALL_PAGEFILE_MB => {
            w.push(warn("pagefile_small", &[("max_gb", gb(*mb)), ("min_gb", gb(pcsetup::SMALL_PAGEFILE_MB))]))
        }
        _ => {}
    }
    if let Some(v) = f.vram_mb.filter(|&v| v > 0) {
        if v < pcsetup::LOW_VRAM_MB {
            w.push(warn("vram_low", &[("vram_gb", gb(v))]));
        } else if let Some(b) = f.vram_budget_mb.filter(|&b| (b as f64) < v as f64 * VRAM_BUSY_SHARE) {
            w.push(warn("vram_busy", &[("budget_gb", gb(b)), ("vram_gb", gb(v))]));
        }
    }
    let home = severe(&w, f.ram_free_mb);
    MemCheck { warnings: w, home, ram_free_gb: gb(f.ram_free_mb), ram_total_gb: gb(f.ram_total_mb) }
}

/// This PC now.
pub fn gather() -> Facts {
    let (ram_total_mb, ram_free_mb) = ram_mb();
    let hw = sys::hardware();
    Facts { ram_total_mb, ram_free_mb, pagefile: pcsetup::pagefile_now(), vram_mb: hw.vram_mb, vram_budget_mb: vram_budget_mb(hw.vram_mb) }
}

pub fn check() -> MemCheck {
    evaluate(&gather())
}

/// On Jogar: check now, keep the severe one for Home, and give the log lines (every warning).
pub fn on_play() -> Vec<String> {
    let m = check();
    if let Ok(mut g) = LAST.lock() {
        *g = Some(m.home.clone());
    }
    log_lines(&m)
}

/// Home's memory line: only what the last Jogar hit (never a fresh check on open).
#[tauri::command]
pub async fn memory_check() -> Result<HomeMem, String> {
    let last = LAST.lock().map(|g| g.clone()).unwrap_or(None);
    Ok(HomeMem { played: last.is_some(), home: last.flatten() })
}

/// One line per warning for the launcher's log (Portuguese, like the other play lines).
pub fn log_lines(m: &MemCheck) -> Vec<String> {
    m.warnings
        .iter()
        .map(|w| {
            let d = |k: &str| w.data.get(k).cloned().unwrap_or_default();
            match w.code {
                "ram_free_low" => format!("Memória: só {} GB de RAM livre (de {} GB). Feche programas antes de jogar.", d("free_gb"), d("total_gb")),
                "pagefile_off" => "Memória: o arquivo de paginação está desligado. Veja PC Setup.".to_string(),
                "pagefile_small" => format!("Memória: arquivo de paginação de {} GB (abaixo de {} GB). Veja PC Setup.", d("max_gb"), d("min_gb")),
                "vram_low" => format!("Memória: placa com {} GB de VRAM. Use texturas e orçamento de streaming menores.", d("vram_gb")),
                "vram_busy" => format!("Memória: outros programas ocupam a placa ({} GB livres de {} GB).", d("budget_gb"), d("vram_gb")),
                other => format!("Memória: {other}"),
            }
        })
        .collect()
}

pub(crate) fn ram_mb() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength is set as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        (m.ullTotalPhys >> 20, m.ullAvailPhys >> 20)
    } else {
        (0, 0)
    }
}

/// The local memory budget DXGI gives a process on the card sys::hardware picked (same dedicated
/// size), in MiB. None when it was not read.
fn vram_budget_mb(dedicated_mb: Option<u64>) -> Option<u64> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO};
    let want = dedicated_mb?;
    // SAFETY: plain COM factory creation; DXGI does not need CoInitialize.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    for i in 0u32.. {
        // SAFETY: enumeration ends with an error past the last adapter.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        // SAFETY: a live adapter.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if (desc.DedicatedVideoMemory as u64) >> 20 != want {
            continue;
        }
        let a3: IDXGIAdapter3 = adapter.cast().ok()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: node 0, local segment, a valid out struct.
        unsafe { a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.ok()?;
        return (info.Budget > 0).then_some(info.Budget >> 20);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Facts {
        Facts { ram_total_mb: 32 * 1024, ram_free_mb: 20 * 1024, pagefile: Some(Pagefile::Managed), vram_mb: Some(12 * 1024), vram_budget_mb: Some(11 * 1024) }
    }

    fn codes(m: &MemCheck) -> Vec<&'static str> {
        m.warnings.iter().map(|w| w.code).collect()
    }

    #[test]
    fn healthy_pc_has_no_warning() {
        let m = evaluate(&healthy());
        assert!(m.warnings.is_empty());
        assert_eq!(m.ram_free_gb, "20.0");
    }

    #[test]
    fn low_free_ram_warns() {
        let m = evaluate(&Facts { ram_free_mb: 3 * 1024, ..healthy() });
        assert_eq!(codes(&m), ["ram_free_low"]);
        assert_eq!(m.warnings[0].data["free_gb"], "3.0");
        // exactly 4 GB free is fine
        assert!(evaluate(&Facts { ram_free_mb: 4 * 1024, ..healthy() }).warnings.is_empty());
        // RAM not read (0): no false warning
        assert!(evaluate(&Facts { ram_total_mb: 0, ram_free_mb: 0, ..healthy() }).warnings.is_empty());
    }

    #[test]
    fn pagefile_follows_pc_setup_rule() {
        assert_eq!(codes(&evaluate(&Facts { pagefile: Some(Pagefile::Off), ..healthy() })), ["pagefile_off"]);
        let m = evaluate(&Facts { pagefile: Some(Pagefile::Custom(4096)), ..healthy() });
        assert_eq!(codes(&m), ["pagefile_small"]);
        assert_eq!(m.warnings[0].data["max_gb"], "4.0");
        assert!(evaluate(&Facts { pagefile: Some(Pagefile::Custom(pcsetup::SMALL_PAGEFILE_MB)), ..healthy() }).warnings.is_empty());
        assert!(evaluate(&Facts { pagefile: None, ..healthy() }).warnings.is_empty());
    }

    #[test]
    fn vram_small_card_and_busy_card() {
        assert_eq!(codes(&evaluate(&Facts { vram_mb: Some(6 * 1024), vram_budget_mb: Some(1024), ..healthy() })), ["vram_low"]);
        let m = evaluate(&Facts { vram_budget_mb: Some(5 * 1024), ..healthy() });
        assert_eq!(codes(&m), ["vram_busy"]);
        assert!(evaluate(&Facts { vram_budget_mb: None, ..healthy() }).warnings.is_empty());
        assert!(evaluate(&Facts { vram_mb: None, vram_budget_mb: None, ..healthy() }).warnings.is_empty());
    }

    #[test]
    fn several_warnings_and_log_lines() {
        let m = evaluate(&Facts { ram_free_mb: 2048, pagefile: Some(Pagefile::Off), vram_mb: Some(4096), ..healthy() });
        assert_eq!(codes(&m), ["ram_free_low", "pagefile_off", "vram_low"]);
        let lines = log_lines(&m);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("2.0 GB de RAM livre"));
        assert!(lines.iter().all(|l| !l.contains('\u{2014}')));
    }

    #[test]
    fn home_gets_only_the_severe_one() {
        assert_eq!(evaluate(&healthy()).home, None);
        // 3 GB free: in the log, not on Home
        let m = evaluate(&Facts { ram_free_mb: 3 * 1024, ..healthy() });
        assert_eq!(codes(&m), ["ram_free_low"]);
        assert_eq!(m.home, None);
        assert_eq!(evaluate(&Facts { ram_free_mb: 1500, ..healthy() }).home.map(|w| w.code), Some("ram_free_low"));
        // VRAM and a small pagefile never reach Home
        assert_eq!(evaluate(&Facts { vram_mb: Some(4096), pagefile: Some(Pagefile::Custom(2048)), vram_budget_mb: Some(1024), ..healthy() }).home, None);
        // pagefile off wins over low RAM: one line only
        let m = evaluate(&Facts { ram_free_mb: 1000, pagefile: Some(Pagefile::Off), ..healthy() });
        assert_eq!(m.home.map(|w| w.code), Some("pagefile_off"));
    }

    #[test]
    fn this_pc_reads() {
        let f = gather();
        assert!(f.ram_total_mb > 0 && f.ram_free_mb <= f.ram_total_mb);
    }
}
