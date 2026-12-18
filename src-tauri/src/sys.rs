//! This PC, through Win32 only: card (DXGI), processor (registry), memory,
//! running processes (Toolhelp snapshot) and an elevated start (ShellExecuteExW).

use std::path::Path;
use std::sync::OnceLock;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};

#[derive(Clone, Debug, Default)]
pub struct Hardware {
    pub gpu: String,
    pub vram_gb: Option<f64>,
    /// The card's maker by its PCI vendor id: "nvidia", "amd", "intel" or "other" ("" when no card was read).
    pub gpu_vendor: &'static str,
    pub gpu_vendor_id: Option<u32>,
    /// Dedicated video memory in MiB (DXGI).
    pub vram_mb: Option<u64>,
    /// An integrated card (shares system memory): no frame generation is recommended on it.
    pub gpu_integrated: bool,
    /// Every real card's name, sorted and without repeats (the pair of a laptop or a desktop with
    /// processor graphics): a warning dismissed on screen comes back when one of them changes.
    pub gpus: Vec<String>,
    /// One of the real cards is NVIDIA's (a laptop with NVIDIA and AMD/Intel graphics): a game that
    /// sees an NVIDIA card may be on it, not passed off as one.
    pub has_nvidia: bool,
    pub cpu: String,
    pub threads: u32,
    /// Physical cores (0 when Windows did not say).
    pub cores: u32,
    pub ram_gb: f64,
}

impl Hardware {
    pub fn is_nvidia(&self) -> bool {
        self.gpu_vendor == "nvidia"
    }
}

/// PCI vendor ids of the three makers the kit knows.
pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_INTEL: u32 = 0x8086;

/// The maker's short name for a PCI vendor id.
pub fn vendor_of(id: u32) -> &'static str {
    match id {
        VENDOR_NVIDIA => "nvidia",
        VENDOR_AMD => "amd",
        VENDOR_INTEL => "intel",
        _ => "other",
    }
}

/// Whether a card is integrated: little dedicated memory, an Intel that is not an Arc, or the
/// generic name AMD gives the Radeon inside its processors.
pub fn is_integrated(vendor_id: u32, name: &str, dedicated_mb: u64) -> bool {
    let n = name.to_ascii_lowercase();
    if dedicated_mb < 1024 {
        return true;
    }
    match vendor_id {
        VENDOR_INTEL => !n.contains(" arc"),
        // "AMD Radeon(TM) Graphics", "AMD Radeon(TM) Vega 8 Graphics", "AMD Radeon(TM) 780M Graphics"
        VENDOR_AMD => amd_integrated_name(&n),
        _ => false,
    }
}

/// AMD's processor graphics by name: "... Graphics" without RX (Radeon Graphics, 780M Graphics,
/// 8060S Graphics), "Radeon RX Vega 11 Graphics" (Ryzen 2400G), or a bare "Radeon 780M"/"610M"
/// (three digits and M; the laptop cards are RX and four digits, such as RX 7600M).
fn amd_integrated_name(n: &str) -> bool {
    let graphics = n.trim_end().ends_with(" graphics");
    if n.contains("vega") && graphics {
        return true;
    }
    if n.contains(" rx ") || n.contains(" pro ") {
        return false;
    }
    graphics
        || n.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t.len() == 4 && t.ends_with('m') && t[..3].bytes().all(|b| b.is_ascii_digit()))
}

/// The adapter order: a dedicated card before an integrated one (a laptop's iGPU with a big UMA
/// carve-out can report more "dedicated" memory than its GeForce/Radeon), then by memory.
fn adapter_rank(vendor_id: u32, name: &str, vram: u64) -> (bool, u64) {
    (!is_integrated(vendor_id, name, vram >> 20), vram)
}

/// Read once: none of it changes while the launcher is open.
pub fn hardware() -> &'static Hardware {
    static HW: OnceLock<Hardware> = OnceLock::new();
    HW.get_or_init(|| {
        let (best, gpus, has_nvidia) = dxgi_gpu();
        let (gpu, vram_gb, gpu_vendor, gpu_vendor_id, vram_mb, gpu_integrated) = match best {
            Some(a) => (
                a.name.clone(),
                Some((a.vram as f64 / (1u64 << 30) as f64 * 10.0).round() / 10.0),
                vendor_of(a.vendor_id),
                Some(a.vendor_id),
                Some(a.vram >> 20),
                is_integrated(a.vendor_id, &a.name, a.vram >> 20),
            ),
            None => ("placa de video nao identificada".to_string(), None, "", None, None, false),
        };
        Hardware {
            gpu,
            vram_gb,
            gpu_vendor,
            gpu_vendor_id,
            vram_mb,
            gpu_integrated,
            gpus,
            has_nvidia,
            cpu: cpu_name().unwrap_or_else(|| "processador nao identificado".into()),
            threads: std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(0),
            cores: physical_cores().unwrap_or(0),
            ram_gb: (ram_bytes() as f64 / (1u64 << 30) as f64 * 10.0).round() / 10.0,
        }
    })
}

struct Adapter {
    name: String,
    vram: u64,
    vendor_id: u32,
}

/// The hardware adapter with the most dedicated memory (skips software adapters), and every real
/// adapter's name (sorted, no repeats), and whether one of them is NVIDIA's.
fn dxgi_gpu() -> (Option<Adapter>, Vec<String>, bool) {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    // SAFETY: plain COM factory creation; DXGI does not need CoInitialize.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return (None, Vec::new(), false) };
    let mut best: Option<Adapter> = None;
    let mut names: Vec<String> = Vec::new();
    let mut has_nvidia = false;
    for i in 0u32.. {
        // SAFETY: enumeration ends with an error past the last adapter.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        // SAFETY: a live adapter.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        // Microsoft Basic Render Driver also reports as hardware on some PCs.
        if desc.VendorId == 0x1414 {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        let vram = desc.DedicatedVideoMemory as u64;
        names.push(name.clone());
        has_nvidia |= desc.VendorId == VENDOR_NVIDIA;
        if best.as_ref().is_none_or(|b| adapter_rank(desc.VendorId, &name, vram) > adapter_rank(b.vendor_id, &b.name, b.vram)) {
            best = Some(Adapter { name, vram, vendor_id: desc.VendorId });
        }
    }
    names.sort();
    names.dedup();
    (best, names, has_nvidia)
}

fn cpu_name() -> Option<String> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the buffer and its size in bytes are given.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            &HSTRING::from("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if r.0 != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Physical cores: one RelationProcessorCore record per core (GetLogicalProcessorInformationEx).
fn physical_cores() -> Option<u32> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut len = 0u32;
    // SAFETY: a size query (no buffer); it fails with ERROR_INSUFFICIENT_BUFFER and sets len.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
    if len == 0 {
        return None;
    }
    // u64 words keep the records 8-byte aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: the buffer holds at least len bytes.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, Some(buf.as_mut_ptr().cast()), &mut len) }.ok()?;
    let base = buf.as_ptr().cast::<u8>();
    let (mut off, mut n) = (0usize, 0u32);
    while off + std::mem::size_of::<u32>() * 2 <= len as usize {
        // SAFETY: off stays inside the len bytes Windows filled; each record starts with Relationship and Size.
        let rec = unsafe { &*(base.add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) };
        if rec.Size == 0 {
            break;
        }
        if rec.Relationship == RelationProcessorCore {
            n += 1;
        }
        off += rec.Size as usize;
    }
    (n > 0).then_some(n)
}

fn ram_bytes() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength is set as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        m.ullTotalPhys
    } else {
        0
    }
}

// ------------------------------------------------------------------ processes

#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
}

/// Every process now, by Toolhelp snapshot.
pub fn processes() -> Vec<Proc> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: a process snapshot, closed below.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return out };
    let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    // SAFETY: dwSize set; the snapshot is live.
    let mut ok = unsafe { Process32FirstW(snap, &mut e) }.is_ok();
    while ok {
        let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
        out.push(Proc { pid: e.th32ProcessID, parent: e.th32ParentProcessID, exe: String::from_utf16_lossy(&e.szExeFile[..len]) });
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &mut e) }.is_ok();
    }
    // SAFETY: the snapshot handle from above.
    unsafe {
        let _ = CloseHandle(snap);
    }
    out
}

/// The game's processes, by either of its names (shield.exe, larp.exe of an older install).
pub fn game_pids() -> Vec<u32> {
    processes().into_iter().filter(|p| crate::larp::is_game_exe(&p.exe)).map(|p| p.pid).collect()
}

/// The processes `root` started, at any depth (by parent pid, in one snapshot). A pid Windows gave
/// again to a newer process is never followed back to `root` itself.
pub fn descendants(root: u32, all: &[Proc]) -> Vec<Proc> {
    let mut out: Vec<Proc> = Vec::new();
    let mut seen = vec![root];
    let mut i = 0;
    while i < seen.len() {
        let parent = seen[i];
        for p in all {
            if p.parent == parent && p.pid != root && !seen.contains(&p.pid) {
                seen.push(p.pid);
                out.push(p.clone());
            }
        }
        i += 1;
    }
    out
}

/// Puts a process below normal priority (the PC's other work goes first). Whether it took.
pub fn set_below_normal(pid: u32) -> bool {
    set_priority(pid, windows::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS)
}

/// Raises the process to the above normal class (the game, when the player asked for it).
pub fn set_above_normal(pid: u32) -> bool {
    set_priority(pid, windows::Win32::System::Threading::ABOVE_NORMAL_PRIORITY_CLASS)
}

fn set_priority(pid: u32, class: windows::Win32::System::Threading::PROCESS_CREATION_FLAGS) -> bool {
    use windows::Win32::System::Threading::{OpenProcess, SetPriorityClass, PROCESS_SET_INFORMATION};
    // SAFETY: a set-information handle, closed below.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }) else { return false };
    // SAFETY: a live handle.
    let ok = unsafe { SetPriorityClass(h, class) }.is_ok();
    // SAFETY: the handle from above.
    unsafe {
        let _ = CloseHandle(h);
    }
    ok
}

/// Whether the process is still running.
pub fn pid_alive(pid: u32) -> bool {
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: a query-only handle, closed below.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return false };
    let mut code = 0u32;
    // SAFETY: a live handle.
    let ok = unsafe { GetExitCodeProcess(h, &mut code) }.is_ok();
    // SAFETY: the handle from above.
    unsafe {
        let _ = CloseHandle(h);
    }
    ok && code == STILL_ACTIVE
}

// ------------------------------------------------------------------ elevation

/// Outcome of an elevated start.
#[derive(Debug, PartialEq)]
pub enum Elevated {
    Exited(u32),
    Cancelled,
    Failed(String),
}

/// One argument as `CommandLineToArgvW` (and the C runtime) reads it back: as is when it has no
/// blank or quote; else in quotes, with the backslashes before a quote (or the closing one)
/// doubled and each quote escaped. An empty one is `""`.
pub fn win_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return a.to_string();
    }
    let mut out = String::with_capacity(a.len() + 2);
    out.push('"');
    let mut slashes = 0usize;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Starts `exe` with `args` as administrator (UAC prompt), hidden, and waits for it.
/// `args` is a fixed list chosen by the caller; each is quoted by [`win_arg`].
pub fn run_elevated(exe: &Path, args: &[&str], dir: &Path) -> Elevated {
    run_elevated_with(exe, args, dir, |_| ())
}

/// As [`run_elevated`]; `started` gets the pid once the process exists and what it returns lives
/// until the process ended (dropped before its handle closes, so the pid is not reused meanwhile).
pub fn run_elevated_with<G>(exe: &Path, args: &[&str], dir: &Path, started: impl FnOnce(u32) -> G) -> Elevated {
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Threading::{GetExitCodeProcess, GetProcessId, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let params = args.iter().map(|a| win_arg(a)).collect::<Vec<_>>().join(" ");
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(params);
    let dir = HSTRING::from(dir.as_os_str());
    let verb = HSTRING::from("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: every string outlives the call; cbSize is set.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            return Elevated::Cancelled;
        }
        return Elevated::Failed(e.message());
    }
    let h: HANDLE = info.hProcess;
    if h.is_invalid() {
        return Elevated::Failed("o Windows nao devolveu o processo iniciado".into());
    }
    let mut code = 0u32;
    // SAFETY: the process handle SEE_MASK_NOCLOSEPROCESS gave; closed below, after the guard.
    unsafe {
        let guard = started(GetProcessId(h));
        WaitForSingleObject(h, INFINITE);
        let _ = GetExitCodeProcess(h, &mut code);
        drop(guard);
        let _ = CloseHandle(h);
    }
    Elevated::Exited(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descendants_follow_parents_at_any_depth_and_never_loop() {
        let p = |pid, parent, exe: &str| Proc { pid, parent, exe: exe.into() };
        let all = vec![p(10, 1, "powershell.exe"), p(11, 10, "conhost.exe"), p(12, 10, "larp.exe"), p(13, 12, "werfault.exe"), p(20, 1, "larp.exe"), p(10, 13, "x.exe")];
        let d: Vec<u32> = descendants(10, &all).into_iter().map(|p| p.pid).collect();
        assert_eq!(d, vec![11, 12, 13]);
        assert!(descendants(99, &all).is_empty());
    }

    /// A child of the test lowers; a pid with no process does not.
    #[test]
    fn below_normal_takes_on_a_live_process_and_not_on_a_dead_pid() {
        let mut child = std::process::Command::new("cmd").args(["/C", "ping -n 3 127.0.0.1 >NUL"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(set_below_normal(child.id()));
        let _ = child.kill();
        let _ = child.wait();
        assert!(!set_below_normal(0x7fff_fff0));
    }

    /// Each argument comes back whole from Windows' own parser (the elevated reg.exe reads its line so).
    #[test]
    fn elevated_args_round_trip_through_command_line_to_argv() {
        use windows::Win32::UI::Shell::CommandLineToArgvW;
        let args = [
            "add",
            r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
            "",
            "a\tb",
            r"C:\My Dir\",
            r"C:\dir\\",
            r#"say "hi""#,
            r#"a\"b"#,
            r"C:\pagefile.sys 0 0|D:\pagefile.sys 16 32",
            "|",
            r"plain\path\",
        ];
        let line = std::iter::once("x.exe".to_string()).chain(args.iter().map(|a| win_arg(a))).collect::<Vec<_>>().join(" ");
        let wide = HSTRING::from(line.as_str());
        let mut n = 0i32;
        // SAFETY: a NUL-terminated string; the returned block is read before the test ends (leaked).
        let got: Vec<String> = unsafe {
            let p = CommandLineToArgvW(&wide, &mut n);
            assert!(!p.is_null());
            (1..n as usize).map(|i| (*p.add(i)).to_string().unwrap()).collect()
        };
        assert_eq!(got, args);
    }

    #[test]
    fn vendor_ids_map_to_makers() {
        assert_eq!(vendor_of(0x10DE), "nvidia");
        assert_eq!(vendor_of(0x1002), "amd");
        assert_eq!(vendor_of(0x8086), "intel");
        assert_eq!(vendor_of(0x1414), "other");
        assert_eq!(vendor_of(0), "other");
    }

    #[test]
    fn integrated_cards_are_told_apart() {
        assert!(!is_integrated(VENDOR_NVIDIA, "NVIDIA GeForce RTX 3060", 12288));
        assert!(is_integrated(VENDOR_NVIDIA, "NVIDIA GeForce MX110", 512));
        assert!(is_integrated(VENDOR_INTEL, "Intel(R) UHD Graphics 770", 128));
        assert!(is_integrated(VENDOR_INTEL, "Intel(R) Iris(R) Xe Graphics", 2048));
        assert!(!is_integrated(VENDOR_INTEL, "Intel(R) Arc(TM) A770 Graphics", 16224));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon(TM) Graphics", 2048));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon(TM) Vega 8 Graphics", 2048));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon(TM) 780M Graphics", 2048));
        assert!(!is_integrated(VENDOR_AMD, "AMD Radeon RX 6700 XT", 12272));
        assert!(!is_integrated(VENDOR_AMD, "AMD Radeon RX 7600", 8176));
        // current Adrenalin names, without (TM), with a big UMA carve-out
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon 780M Graphics", 4096));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon 890M Graphics", 2048));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon 760M", 2048));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon 8060S Graphics", 16384));
        assert!(is_integrated(VENDOR_AMD, "AMD Radeon RX Vega 11 Graphics", 2048));
        assert!(!is_integrated(VENDOR_AMD, "AMD Radeon RX 7600M XT", 8176));
        assert!(!is_integrated(VENDOR_AMD, "Radeon RX Vega", 8176));
        assert!(!is_integrated(VENDOR_AMD, "AMD Radeon Pro W7600", 8176));
    }

    #[test]
    fn dedicated_card_beats_big_uma_igpu() {
        let igpu = adapter_rank(VENDOR_AMD, "AMD Radeon 780M Graphics", 8 << 30);
        let dgpu = adapter_rank(VENDOR_NVIDIA, "NVIDIA GeForce RTX 4060 Laptop GPU", 8 << 30);
        assert!(dgpu > igpu);
        let intel = adapter_rank(VENDOR_INTEL, "Intel(R) Iris(R) Xe Graphics", 2 << 30);
        let mx = adapter_rank(VENDOR_NVIDIA, "NVIDIA GeForce GTX 1650", 4 << 30);
        assert!(mx > intel);
        // two dedicated cards: the bigger one
        assert!(adapter_rank(VENDOR_NVIDIA, "RTX 3060", 12 << 30) > adapter_rank(VENDOR_NVIDIA, "GTX 1650", 4 << 30));
    }

    #[test]
    fn this_pc_reads() {
        let hw = hardware();
        if let Some(id) = hw.gpu_vendor_id {
            assert_eq!(hw.gpu_vendor, vendor_of(id));
            assert!(hw.vram_mb.is_some());
        }
        // available_parallelism can be capped by affinity, so no cores <= threads check
        assert!((1..=1024).contains(&hw.cores), "physical cores: {}", hw.cores);    }
}
