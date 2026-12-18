//! "Meu Setup", the first-run hardware screen: the card, the processor, the memory and what each
//! technology does on this PC with the build ShieldSix ships, said once and for good.
//!
//! The build that comes with ShieldSix is fixed (stage U, made on Z: XeSS-SR, XeSS-FG and XeLL in the layer,
//! DLSS and FSR as LARP has them), so what is left to judge is only the card and its driver. The
//! rules are the kit's own (duke.ps1 `Get-Gpu`, `Test-NoDp4a`, `$MinNvidiaDriver` and the profiles'
//! `requires`), applied to the hardware read here:
//!
//! - XeSS-SR, XeSS-FG and XeLL: the profiles that turn them on in the layer (7, 8) ask for an
//!   NVIDIA card with DP4a (Pascal, GTX 10, and newer); the build is made on the NVIDIA package.
//! - DLSS (super resolution): NVIDIA RTX, with the driver the DLSS files ask for.
//! - DLSS frame generation of its own: RTX 40 and newer (Ada, Blackwell), with HAGS on.
//!
//! Pure judging ([`judge`]) and the reading of this PC ([`gather`]) are apart, so tests give fake
//! hardware and never read the real one.

use serde::Serialize;

use crate::pcsetup;

/// The processor level the build is compiled for when the payload does not say (x86-64-v3).
pub const X86_64_V3: &[&str] = &["sse3", "ssse3", "sse4.1", "sse4.2", "popcnt", "cmpxchg16b", "avx", "avx2", "bmi1", "bmi2", "fma", "f16c", "lzcnt", "movbe", "xsave"];

/// What the screen is judged from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HwFacts {
    /// "nvidia", "amd", "intel", "other" or "" (no card read).
    pub vendor: String,
    pub name: String,
    pub vram_mb: Option<u64>,
    pub integrated: bool,
    /// PCI device id, when DXGI gave it.
    pub device: Option<u32>,
    /// User-mode driver version `a.b.c.d`.
    pub umd: Option<[u16; 4]>,
    /// `HwSchMode` (2 on, 1 off), when set.
    pub hags: Option<u32>,
    pub cpu: String,
    pub threads: u32,
    /// Instruction sets the build needs that this processor lacks.
    pub cpu_lacks: Vec<String>,
    pub ram_gb: f64,
    /// DirectX Raytracing tier of the card ("1.0", "1.1", "1.2"); None when not read or not supported.
    pub dxr: Option<String>,
}

/// One technology: "ok" (works here), "no" (this card cannot: `code` says why) or "need" (works
/// after something the user can change: a driver, HAGS).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Tech {
    /// xess_sr, xess_fg, xell, dlss_sr, dlss_fg.
    pub id: &'static str,
    pub status: &'static str,
    /// Why, for the wording: ok, cpu, no_card, not_nvidia, no_dp4a, not_rtx, unlocker, driver, hags.
    pub code: &'static str,
    /// The driver asked for ("572.00"), with code driver.
    pub min_driver: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MySetup {
    pub gpu: String,
    pub vendor: String,
    pub vram_mb: Option<u64>,
    pub integrated: bool,
    /// NVIDIA's numbering ("572.83"), or the Windows one for other makers.
    pub driver: Option<String>,
    pub cpu: String,
    pub threads: u32,
    /// The processor runs the build (x86-64-v3). False blocks the first-run steps.
    pub cpu_ok: bool,
    pub cpu_lacks: Vec<String>,
    pub ram_gb: f64,
    /// Less RAM than the PC Setup page asks for (16 GB).
    pub ram_low: bool,
    pub techs: Vec<Tech>,
    /// DirectX Raytracing tier ("1.1"), shown beside the card memory on the assistant's card screen.
    pub dxr: Option<String>,
}

/// An NVIDIA card known to have no DP4a (older than Pascal), by device id when there is one, else
/// by name. Conservative like the kit: a card it cannot place has it. (duke.ps1 `Test-NoDp4a`.)
pub fn no_dp4a(name: &str, device: Option<u32>) -> bool {
    if let Some(id) = device.filter(|d| *d > 0) {
        return id < 0x1440 || (0x1600..=0x17FF).contains(&id);
    }
    let n = name.to_ascii_uppercase();
    let words: Vec<&str> = n.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let after = |w: &str| words.iter().position(|x| *x == w).and_then(|i| words.get(i + 1)).copied().unwrap_or("");
    let digits = |s: &str| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>();
    // Pascal and newer, but for Maxwell's MX110 and MX130
    if words.iter().any(|w| *w == "MX110" || *w == "MX130") {
        return true;
    }
    if words.contains(&"RTX") || words.iter().any(|w| w.starts_with("MX")) || words.contains(&"TITAN") && ["XP", "V", "RTX", "X"].contains(&after("TITAN")) && !n.contains("GTX TITAN") {
        return false;
    }
    let gtx = digits(after("GTX"));
    if gtx.len() == 4 && gtx.starts_with('1') {
        return false;
    }
    if n.contains("GTX TITAN") || (gtx.len() == 3 && matches!(gtx.as_bytes()[0], b'4'..=b'9')) {
        return true;
    }
    let gt = digits(after("GT"));
    if gt.len() == 3 && matches!(gt.as_bytes()[0], b'1'..=b'7') {
        return true;
    }
    words.iter().any(|w| {
        let d = digits(w);
        d.len() == 3 && w.len() > 3 && (w.ends_with('M') || w.ends_with("MX")) && (matches!(d.as_str(), "800" | "810" | "820" | "830" | "840" | "850" | "860") || matches!(d.as_str(), "910" | "920" | "930" | "940"))
    }) || ["QUADRO", "TESLA"].iter().any(|k| {
        let a = after(k).as_bytes();
        a.len() > 1 && matches!(a[0], b'K' | b'M') && a[1].is_ascii_digit()
    })
        || words.contains(&"NVS")
}

/// RTX 40 and newer (Ada, Blackwell): DLSS frame generation of its own. Quadro RTX 4000-6000 are
/// older (Turing). (duke.ps1 `rtx40plus`.)
pub fn rtx40plus(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    if !n.contains("RTX") || n.contains("QUADRO") {
        return false;
    }
    if n.contains("ADA") || n.contains("BLACKWELL") {
        return true;
    }
    let words: Vec<&str> = n.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let i = words.iter().position(|w| *w == "RTX");
    let mut rest = i.map(|i| &words[i + 1..]).unwrap_or(&[]);
    if rest.first() == Some(&"PRO") {
        rest = &rest[1..];
    }
    rest.first().is_some_and(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()) && matches!(w.as_bytes()[0], b'4'..=b'9') && w.as_bytes()[1] == b'0' && w.as_bytes()[3] == b'0')
}

/// An Intel card with DP4a: Arc and the Xe graphics (Gen12 and newer). The older UHD/HD graphics
/// (Gen9 and Gen11) have none, and a name that tells neither is taken as none (no false promise).
pub fn intel_has_dp4a(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    let words: Vec<&str> = n.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| matches!(*w, "ARC" | "XE"))
}

fn tech(id: &'static str, status: &'static str, code: &'static str) -> Tech {
    Tech { id, status, code, min_driver: None }
}

/// The verdict for every technology, and the rest of the screen. Pure.
pub fn judge(f: &HwFacts) -> MySetup {
    let nvidia = f.vendor == "nvidia";
    let rtx = nvidia && f.name.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "RTX");
    let driver_ok = match (nvidia, f.umd) {
        (true, Some(u)) => pcsetup::nvidia_version(u) >= pcsetup::MIN_NVIDIA_DRIVER,
        // not read: no claim against it (PC Setup says "unknown")
        _ => true,
    };
    let need_driver = || Tech { min_driver: Some(format!("{}.{:02}", pcsetup::MIN_NVIDIA_DRIVER.0, pcsetup::MIN_NVIDIA_DRIVER.1)), ..tech("", "need", "driver") };
    // XeSS-SR, XeSS-FG and XeLL are Intel's and the build runs them on any card with DP4a (outside
    // Intel with one generated frame): NVIDIA from the GTX 10 series, AMD, Intel Arc and Xe graphics.
    let intel_layer = |id: &'static str| -> Tech {
        if f.vendor.is_empty() {
            tech(id, "no", "no_card")
        } else if (nvidia && no_dp4a(&f.name, f.device)) || (f.vendor == "intel" && !intel_has_dp4a(&f.name)) {
            tech(id, "no", "no_dp4a")
        } else {
            tech(id, "ok", "ok")
        }
    };
    let dlss_sr = if f.vendor.is_empty() {
        tech("dlss_sr", "no", "no_card")
    } else if !nvidia {
        tech("dlss_sr", "no", "not_nvidia")
    } else if !rtx {
        tech("dlss_sr", "no", "not_rtx")
    } else if !driver_ok {
        Tech { id: "dlss_sr", ..need_driver() }
    } else {
        tech("dlss_sr", "ok", "ok")
    };
    let dlss_fg = if f.vendor.is_empty() {
        tech("dlss_fg", "no", "no_card")
    } else if !nvidia {
        tech("dlss_fg", "no", "not_nvidia")
    } else if !rtx {
        tech("dlss_fg", "no", "not_rtx")
    } else if !driver_ok {
        Tech { id: "dlss_fg", ..need_driver() }
    } else if !rtx40plus(&f.name) {
        // RTX 20/30: no DLSS frame generation of its own, but the build runs it through the MFG
        // Unlocker with NVIDIA Streamline (both downloaded by the launcher, profile 2)
        tech("dlss_fg", "need", "unlocker")
    } else if f.hags == Some(1) {
        tech("dlss_fg", "need", "hags")
    } else {
        tech("dlss_fg", "ok", "ok")
    };
    let driver = f.umd.map(|u| {
        if nvidia {
            let (a, b) = pcsetup::nvidia_version(u);
            format!("{a}.{b:02}")
        } else {
            u.iter().map(u16::to_string).collect::<Vec<_>>().join(".")
        }
    });
    MySetup {
        gpu: f.name.clone(),
        vendor: f.vendor.clone(),
        vram_mb: f.vram_mb,
        integrated: f.integrated,
        driver,
        cpu: f.cpu.clone(),
        threads: f.threads,
        cpu_ok: f.cpu_lacks.is_empty(),
        cpu_lacks: f.cpu_lacks.clone(),
        ram_gb: f.ram_gb,
        ram_low: f.ram_gb > 0.0 && f.ram_gb * 1024.0 < pcsetup::LOW_RAM_MB as f64,
        dxr: f.dxr.clone(),
        // the build does not start on a processor without x86-64-v3: nothing runs, whatever the card
        techs: if f.cpu_lacks.is_empty() {
            vec![intel_layer("xess_sr"), intel_layer("xess_fg"), intel_layer("xell"), dlss_sr, dlss_fg]
        } else {
            ["xess_sr", "xess_fg", "xell", "dlss_sr", "dlss_fg"].into_iter().map(|id| tech(id, "no", "cpu")).collect()
        },
    }
}

// ------------------------------------------------------------------ "Aplicar recomendadas"

/// A kit profile and what it turns on: its upscaler, its frame generation and the technologies of
/// [`judge`] it needs (FSR runs on every card the build starts on). (Profiles\*.json `settings` and
/// `requires`.)
pub const PROFILE_TECH: &[(&str, &str, Option<&str>, &[&str])] = &[
    ("7-intel-nativo", "xess", Some("xess"), &["xess_sr", "xess_fg", "xell"]),
    ("5-xess-fg", "dlss", Some("xess"), &["dlss_sr", "xess_fg"]),
    ("8-dlss-xefg-nativo", "dlss", Some("xess"), &["dlss_sr", "xess_fg"]),
    ("10-dlss-fg-nativo", "dlss", Some("dlss"), &["dlss_sr", "dlss_fg"]),
    // FSR faz a imagem e o XeSS-FG nativo gera os quadros (com XeLL): o 8 sem a parte da NVIDIA
    ("11-fsr-xefg-nativo", "fsr", Some("xess"), &["xess_fg"]),
    ("2-dlss-fg", "dlss", Some("dlss"), &["dlss_sr", "dlss_fg"]),
    ("1-sem-fg", "dlss", None, &["dlss_sr"]),
    ("4-fsr-fg", "fsr", Some("fsr"), &[]),
    ("0-fsr-sem-fg", "fsr", None, &[]),
];

/// Card memory under which no frame generation is recommended (the kit warns about any frame
/// generation under 8 GB, duke.ps1 Get-ProfileWarnings).
pub const FG_MIN_VRAM_MB: u64 = 8 * 1024 - 512;

/// What "Aplicar recomendadas" proposes for this PC: only what [`judge`] says the card runs.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HwRec {
    /// Kit profiles worth having, best first (the kit's order for this card, Get-RecommendedProfile),
    /// each one using only technologies this card runs; the screen takes the first one installed.
    pub profiles: Vec<&'static str>,
    /// The first profile's upscaler (dlss, xess, fsr) and frame generation (None: off).
    pub upscaler: Option<&'static str>,
    pub frame_gen: Option<&'static str>,
    /// settings.ini upscaler_mode: quality, balanced or performance.
    pub quality: Option<&'static str>,
    /// series-s or series-x (the game's own memory and detail profile).
    pub console: &'static str,
    /// options.ini stream_budget: default or 3000 (duke.ps1 Get-RecommendedStreamBudget; 3000 also on an
    /// AMD card with 12 GB or more).
    pub stream_budget: &'static str,
    /// NVIDIA shader heap (duke.ps1 Get-RecommendedHeap); None on other cards.
    pub heap_mb: Option<u32>,
    /// Resizable BAR seen on (D3D12 GPU upload heaps); None when it cannot be told.
    pub rebar: Option<bool>,
    /// settings.ini crowd_density and traffic_density for a processor under [`WORLD_MIN_THREADS`]
    /// (the build's world density rows, stage U); None leaves the game's own 100%.
    pub world_density: Option<&'static str>,
    /// Picture rows that cost nothing (or give frames back), each only where it applies: settings.ini
    /// `upscaler_sharpening` with an upscaler, `global_illumination_quality` (never low nor ultra),
    /// `rt_local_shadows` (low, never above), `mirror_quality` (medium under [`MIRROR_MEDIUM_UNDER_MB`]) and
    /// `texture_detail` (2 levels down under [`TEX_TWO_DOWN_UNDER_MB`], 1 under [`TEX_ONE_DOWN_UNDER_MB`]).
    /// The screen proposes a row only when the file holds a value these rules leave out.
    pub picture: Vec<PicRec>,
    /// Why, as codes for the wording: rtx, nvidia, amd, intel, igpu, fg_vram, series_x, series_x_rebar,
    /// series_s_vram, series_s_ram, amd_stream, cpu, no_card.
    pub why: Vec<&'static str>,
}

/// One picture row of [`HwRec::picture`]: the option, the value to propose and the values already
/// fine (the screen proposes the row only when the current value is none of them; `None` in `keep`
/// stands for a row not set or at `default`, the game's own).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PicRec {
    pub id: &'static str,
    pub value: &'static str,
    pub keep: Vec<Option<&'static str>>,
}

/// Upscaler sharpening proposed with any upscaler: light enough to give back what the upscaled picture
/// loses without the halo of the higher steps.
pub const SHARPENING_REC: &str = "0.3";
/// Card memory under which mirrors are proposed at medium (high and ultra draw the mirror's view in
/// full and take memory a 6 to 8 GB card misses elsewhere).
pub const MIRROR_MEDIUM_UNDER_MB: u64 = 10 * 1024;

/// Card memory under which textures are proposed 2 levels down (the engine's 6 GB tier ends at 7000 MB).
pub const TEX_TWO_DOWN_UNDER_MB: u64 = 7000;
/// Card memory under which textures are proposed 1 level down (the engine's 8 GB tier ends at 9000 MB).
pub const TEX_ONE_DOWN_UNDER_MB: u64 = 9000;
/// An AMD card from this much memory gets the engine's advice on menus that close by themselves
/// (lane-V recommend.rs: the Gb12 tier starts at 9000 MB).
pub const AMD_MENUS_FROM_MB: u64 = 9000;

/// The picture rows for this PC (see [`HwRec::picture`]). Pure.
fn picture_rows(has_upscaler: bool, vram: u64, integrated: bool) -> Vec<PicRec> {
    let mut out = Vec::new();
    if has_upscaler {
        // the player's own pick stays, off included (turned off on purpose); the screen compares numbers
        // by value, so 1.0 or 0.30 count as 1 and 0.3
        out.push(PicRec { id: "settings:upscaler_sharpening", value: SHARPENING_REC, keep: vec![Some("off"), Some("0"), Some("0.1"), Some("0.2"), Some("0.3"), Some("0.4"), Some("0.5"), Some("0.6"), Some("0.7"), Some("0.8"), Some("0.9"), Some("1")] });
    }
    // global illumination: low breaks the lighting, ultra costs a lot for little; medium on small cards
    let gi = if integrated || (vram > 0 && vram < 8 * 1024) { "medium" } else { "high" };
    out.push(PicRec { id: "settings:global_illumination_quality", value: gi, keep: vec![None, Some("medium"), Some("high")] });
    // ray-traced shadows of local lights: the game's own or low (the higher steps cost frames indoors)
    out.push(PicRec { id: "settings:rt_local_shadows", value: "low", keep: vec![None, Some("low")] });
    // texture detail: the engine's own lever for card memory (lane-V settings/recommend.rs, tiers by
    // memory): 2 levels down under 7000 MB, 1 level down under 9000 MB; a lower step the player chose stays
    if !integrated && vram > 0 && vram < TEX_ONE_DOWN_UNDER_MB {
        if vram < TEX_TWO_DOWN_UNDER_MB {
            out.push(PicRec { id: "settings:texture_detail", value: "2 levels down", keep: vec![Some("2 levels down")] });
        } else {
            out.push(PicRec { id: "settings:texture_detail", value: "1 level down", keep: vec![Some("1 level down"), Some("2 levels down")] });
        }
    }
    if integrated || (vram > 0 && vram < MIRROR_MEDIUM_UNDER_MB) {
        // the game's own step is not known to cost more than medium: only high and ultra set by hand are lowered
        out.push(PicRec { id: "settings:mirror_quality", value: "medium", keep: vec![None, Some("low"), Some("medium")] });
    }
    out
}

/// Logical processors under which crowd and traffic are lowered to [`WORLD_DENSITY_LOW`]: the game was
/// made for the consoles' 8-core processor, and the streets' people and cars are
/// what loads the CPU most (AI, animation and draw calls, live hooks of stage U). A PC with fewer
/// hardware threads than that has less CPU than the game's own target; 8 or more keeps the game's 100%.
pub const WORLD_MIN_THREADS: u32 = 8;
/// What [`WORLD_MIN_THREADS`] lowers crowd and traffic to: a quarter fewer, one of the build's choices.
pub const WORLD_DENSITY_LOW: &str = "75%";

/// The recommendation for `f` (and Resizable BAR as read). Pure.
pub fn recommend(f: &HwFacts, rebar: Option<bool>) -> HwRec {
    let s = judge(f);
    let ok = |id: &str| s.techs.iter().any(|t| t.id == id && t.status == "ok");
    let vram = f.vram_mb.unwrap_or(0);
    let mut why = Vec::new();
    let nothing = f.vendor.is_empty() || !s.cpu_ok;
    if f.vendor.is_empty() {
        why.push("no_card");
    }
    if !s.cpu_ok {
        why.push("cpu");
    }
    let rtx = ok("dlss_sr") || (f.vendor == "nvidia" && f.name.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "RTX"));
    // the kit's order for this card (duke.ps1 Get-RecommendedProfile)
    let order: &[&str] = if rtx {
        why.push("rtx");
        &["7-intel-nativo", "5-xess-fg", "8-dlss-xefg-nativo", "2-dlss-fg", "1-sem-fg", "4-fsr-fg", "0-fsr-sem-fg"]
    } else if f.integrated {
        why.push("igpu");
        &["0-fsr-sem-fg", "4-fsr-fg"]
    } else if f.vendor == "intel" {
        // Intel Arc: XeSS-SR + XeSS-FG + XeLL are its own (duke.ps1 Get-RecommendedProfile)
        why.push("intel");
        &["7-intel-nativo", "4-fsr-fg", "0-fsr-sem-fg"]
    } else {
        why.push(match f.vendor.as_str() {
            "nvidia" => "nvidia",
            "amd" => "amd",
            _ => "intel",
        });
        // the kit's own pick stays first (4-fsr-fg); FSR with the native XeSS-FG next, where the card runs it
        &["4-fsr-fg", "11-fsr-xefg-nativo", "0-fsr-sem-fg"]
    };
    let fg_room = !f.integrated && vram >= FG_MIN_VRAM_MB;
    if !fg_room && !nothing {
        why.push("fg_vram");
    }
    let profiles: Vec<&'static str> = if nothing {
        Vec::new()
    } else {
        order
            .iter()
            .filter_map(|id| PROFILE_TECH.iter().find(|p| p.0 == *id))
            .filter(|(_, _, fg, needs)| needs.iter().all(|n| ok(n)) && (fg.is_none() || fg_room))
            .map(|p| p.0)
            .collect()
    };
    let first = profiles.first().and_then(|id| PROFILE_TECH.iter().find(|p| p.0 == *id));
    let quality = (!nothing).then(|| if f.integrated || vram < 6 * 1024 { "performance" } else if vram < 10 * 1024 { "balanced" } else { "quality" });
    // Series X: the kit's rule (15 GB of card memory, not an integrated card) and enough RAM;
    // between 11 and 15 GB only with Resizable BAR seen on and 32 GB of RAM
    let ram_ok = f.ram_gb >= 15.0;
    let console = if nothing || f.integrated {
        "series-s"
    } else if vram >= 15000 && ram_ok {
        why.push("series_x");
        "series-x"
    } else if vram >= 11000 && rebar == Some(true) && f.ram_gb >= 30.0 {
        why.push("series_x_rebar");
        "series-x"
    } else {
        why.push(if vram >= 15000 { "series_s_ram" } else { "series_s_vram" });
        "series-s"
    };
    // stream_budget: the engine's own (lane-V settings/recommend.rs) on every card. Under 9 GiB it takes
    // a third of the smaller of the card and the process budget by itself; from there up it cuts
    // nothing, and any number written here would only lower the texture and geometry categories (a
    // blurred picture on a card that has room). An AMD card of 9000 MB or more keeps the default too:
    // 3000 is only the remedy when the pause menu, map or phone close by themselves on those Radeons
    // (the engine's Advice::AmdMenus), said in the wording and never written by itself.
    if f.vendor == "amd" && !f.integrated && vram >= AMD_MENUS_FROM_MB {
        why.push("amd_stream");
    }
    let stream_budget = "default";
    let heap_mb = (f.vendor == "nvidia").then(|| if vram > 0 && vram < 11000 { 1024 } else { 2048 });
    // only a processor read and found under the game's own target (0 = not read: no claim)
    let world_density = (!nothing && f.threads > 0 && f.threads < WORLD_MIN_THREADS).then(|| {
        why.push("cpu_threads");
        WORLD_DENSITY_LOW
    });
    let picture = if nothing { Vec::new() } else { picture_rows(first.is_some(), vram, f.integrated) };
    HwRec { profiles: profiles.clone(), upscaler: first.map(|p| p.1), frame_gen: first.and_then(|p| p.2), quality, console, stream_budget, heap_mb, rebar, world_density, picture, why }
}

/// Resizable BAR as Windows shows it to D3D12: GPU upload heaps on the card (Windows 11 24H2 and
/// a driver that has them). Only a yes is told: without the feature it cannot be known, never "off".
#[cfg(windows)]
pub fn rebar_seen(vendor_id: Option<u32>) -> Option<bool> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_FEATURE_D3D12_OPTIONS16, D3D12_FEATURE_DATA_D3D12_OPTIONS16};
    let dev = card_device(vendor_id?)?;
    let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
    // SAFETY: the struct and its size, as the feature asks.
    unsafe { dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, &mut o as *mut _ as *mut _, std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>() as u32) }.ok()?;
    o.GPUUploadHeapSupported.as_bool().then_some(true)
}

/// A D3D12 device on the card of this maker with the most memory of its own.
#[cfg(windows)]
fn card_device(vid: u32) -> Option<windows::Win32::Graphics::Direct3D12::ID3D12Device> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // SAFETY: plain COM factory creation; DXGI does not need CoInitialize.
    let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok()?;
    let mut best: Option<(u64, windows::Win32::Graphics::Dxgi::IDXGIAdapter1)> = None;
    for i in 0u32.. {
        // SAFETY: enumeration ends with an error past the last adapter.
        let Ok(a) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        // SAFETY: a live adapter.
        let Ok(d) = (unsafe { a.GetDesc1() }) else { continue };
        if d.VendorId == vid && best.as_ref().is_none_or(|(v, _)| d.DedicatedVideoMemory as u64 > *v) {
            best = Some((d.DedicatedVideoMemory as u64, a));
        }
    }
    let (_, adapter) = best?;
    let mut dev: Option<ID3D12Device> = None;
    // SAFETY: a device on a live adapter, released when `dev` drops.
    unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut dev) }.ok()?;
    dev
}

/// D3D12_RAYTRACING_TIER as the screen writes it: 10 "1.0", 11 "1.1", 12 "1.2"; 0 (none) None.
pub fn dxr_text(tier: i32) -> Option<String> {
    match tier {
        t if t >= 12 => Some("1.2".into()),
        11 => Some("1.1".into()),
        10 => Some("1.0".into()),
        _ => None,
    }
}

/// The card's DirectX Raytracing tier (D3D12 OPTIONS5), None when unread or not supported.
#[cfg(windows)]
pub fn dxr_tier(vendor_id: Option<u32>) -> Option<String> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_FEATURE_D3D12_OPTIONS5, D3D12_FEATURE_DATA_D3D12_OPTIONS5};
    let dev = card_device(vendor_id?)?;
    let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    // SAFETY: the struct and its size, as the feature asks.
    unsafe { dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &mut o as *mut _ as *mut _, std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS5>() as u32) }.ok()?;
    dxr_text(o.RaytracingTier.0)
}

#[cfg(not(windows))]
pub fn dxr_tier(_: Option<u32>) -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn rebar_seen(_: Option<u32>) -> Option<bool> {
    None
}

/// This PC, with the instruction sets the shipped build needs (`required`; empty = x86-64-v3).
pub fn gather(required: &[String]) -> HwFacts {
    let hw = crate::sys::hardware();
    let (umd, device) = hw.gpu_vendor_id.map(pcsetup::primary_adapter).unwrap_or((None, None));
    let req: Vec<String> = if required.is_empty() { X86_64_V3.iter().map(|s| s.to_string()).collect() } else { required.to_vec() };
    HwFacts {
        vendor: hw.gpu_vendor.to_string(),
        name: hw.gpu.clone(),
        vram_mb: hw.vram_mb,
        integrated: hw.gpu_integrated,
        device,
        umd,
        hags: pcsetup::hags_mode(),
        cpu: hw.cpu.clone(),
        threads: hw.threads,
        cpu_lacks: crate::larp::cpu_lacks(&req, crate::larp::cpu_has),
        ram_gb: hw.ram_gb,
        dxr: dxr_tier(hw.gpu_vendor_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(vendor: &str, name: &str) -> HwFacts {
        HwFacts { vendor: vendor.into(), name: name.into(), vram_mb: Some(12 * 1024), cpu: "CPU".into(), threads: 12, ram_gb: 32.0, umd: Some([32, 0, 15, 7283]), hags: Some(2), ..HwFacts::default() }
    }
    fn st(s: &MySetup, id: &str) -> (&'static str, &'static str) {
        let t = s.techs.iter().find(|t| t.id == id).unwrap();
        (t.status, t.code)
    }

    #[test]
    fn dxr_tier_text() {
        assert_eq!(dxr_text(0), None);
        assert_eq!(dxr_text(10).as_deref(), Some("1.0"));
        assert_eq!(dxr_text(11).as_deref(), Some("1.1"));
        assert_eq!(dxr_text(12).as_deref(), Some("1.2"));
        let s = judge(&HwFacts { dxr: Some("1.1".into()), ..card("nvidia", "NVIDIA GeForce RTX 3060") });
        assert_eq!(s.dxr.as_deref(), Some("1.1"));
    }

    #[test]
    fn rtx30_has_dlss_sr_but_not_dlss_fg_of_its_own() {
        let s = judge(&card("nvidia", "NVIDIA GeForce RTX 3060"));
        for id in ["xess_sr", "xess_fg", "xell", "dlss_sr"] {
            assert_eq!(st(&s, id), ("ok", "ok"), "{id}");
        }
        // through the MFG Unlocker with Streamline (profile 2), never "of its own"
        assert_eq!(st(&s, "dlss_fg"), ("need", "unlocker"));
        assert!(s.cpu_ok && !s.ram_low);
        assert_eq!(s.driver.as_deref(), Some("572.83"));
    }

    #[test]
    fn rtx40_and_50_get_dlss_fg_and_hags_off_asks_for_it() {
        assert_eq!(st(&judge(&card("nvidia", "NVIDIA GeForce RTX 4070 SUPER")), "dlss_fg"), ("ok", "ok"));
        assert_eq!(st(&judge(&card("nvidia", "NVIDIA GeForce RTX 5090")), "dlss_fg"), ("ok", "ok"));
        assert_eq!(st(&judge(&card("nvidia", "NVIDIA RTX PRO 6000 Blackwell")), "dlss_fg"), ("ok", "ok"));
        assert_eq!(st(&judge(&HwFacts { hags: Some(1), ..card("nvidia", "NVIDIA GeForce RTX 4080") }), "dlss_fg"), ("need", "hags"));
        // HAGS not set (Windows default on some PCs): no claim against it, like the kit
        assert_eq!(st(&judge(&HwFacts { hags: None, ..card("nvidia", "NVIDIA GeForce RTX 4080") }), "dlss_fg"), ("ok", "ok"));
        // Quadro RTX 4000 is Turing
        assert_eq!(st(&judge(&card("nvidia", "Quadro RTX 4000")), "dlss_fg"), ("need", "unlocker"));
    }

    #[test]
    fn old_driver_asks_for_the_kit_minimum() {
        let s = judge(&HwFacts { umd: Some([31, 0, 15, 5222]), ..card("nvidia", "NVIDIA GeForce RTX 4070") });
        let t = s.techs.iter().find(|t| t.id == "dlss_sr").unwrap();
        assert_eq!((t.status, t.code, t.min_driver.as_deref()), ("need", "driver", Some("572.00")));
        assert_eq!(st(&s, "dlss_fg"), ("need", "driver"));
        // XeSS does not use the DLSS files
        assert_eq!(st(&s, "xess_fg"), ("ok", "ok"));
    }

    #[test]
    fn gtx_cards_split_on_dp4a() {
        let p = judge(&card("nvidia", "NVIDIA GeForce GTX 1660 SUPER"));
        assert_eq!(st(&p, "xess_fg"), ("ok", "ok"));
        assert_eq!(st(&p, "dlss_sr"), ("no", "not_rtx"));
        let m = judge(&card("nvidia", "NVIDIA GeForce GTX 970"));
        assert_eq!(st(&m, "xess_sr"), ("no", "no_dp4a"));
        // by device id: GM204 (0x13C2) has none, GP104 (0x1B81) has it
        assert!(no_dp4a("whatever", Some(0x13C2)));
        assert!(!no_dp4a("whatever", Some(0x1B81)));
        assert!(no_dp4a("NVIDIA GeForce MX130", None));
        assert!(!no_dp4a("NVIDIA GeForce MX450", None));
        assert!(!no_dp4a("NVIDIA TITAN Xp", None));
        assert!(no_dp4a("NVIDIA GeForce GTX TITAN X", None));
        assert!(no_dp4a("NVIDIA GeForce GT 730", None));
        assert!(no_dp4a("Quadro M4000", None));
        assert!(!no_dp4a("NVIDIA GeForce RTX 2060", None));
    }

    #[test]
    fn other_makers_get_intel_tech_by_dp4a_and_no_nvidia_only_claims() {
        for (v, n) in [("amd", "AMD Radeon RX 7800 XT"), ("intel", "Intel(R) Arc(TM) A770 Graphics"), ("intel", "Intel(R) Iris(R) Xe Graphics")] {
            let s = judge(&card(v, n));
            for id in ["xess_sr", "xess_fg", "xell"] {
                assert_eq!(st(&s, id), ("ok", "ok"), "{n} {id}");
            }
            for id in ["dlss_sr", "dlss_fg"] {
                assert_eq!(st(&s, id), ("no", "not_nvidia"), "{n} {id}");
            }
            assert_ne!(s.driver.as_deref(), Some("572.83"), "Windows numbering for {n}");
        }
        // Intel UHD 630/770 class (no Arc, no Xe in the name): no DP4a claimed
        let u = judge(&card("intel", "Intel(R) UHD Graphics 630"));
        assert_eq!(st(&u, "xess_fg"), ("no", "no_dp4a"));
        assert!(!intel_has_dp4a("Intel(R) HD Graphics 520") && intel_has_dp4a("Intel(R) Arc(TM) B580 Graphics"));
        let none = judge(&HwFacts::default());
        assert!(none.techs.iter().all(|t| t.code == "no_card"));
    }

    #[test]
    fn processor_without_avx2_is_said_plainly() {
        let s = judge(&HwFacts { cpu_lacks: vec!["avx2".into(), "fma".into()], ..card("nvidia", "NVIDIA GeForce RTX 3060") });
        assert!(!s.cpu_ok);
        assert_eq!(s.cpu_lacks, ["avx2", "fma"]);
        assert!(s.techs.iter().all(|t| (t.status, t.code) == ("no", "cpu")), "nothing runs when the build does not start");
        assert!(judge(&HwFacts { ram_gb: 8.0, ..card("amd", "AMD Radeon RX 6600") }).ram_low);
    }

    fn gpu(vendor: &str, name: &str, vram_gb: u64, integrated: bool) -> HwFacts {
        HwFacts { vram_mb: Some(vram_gb * 1024), integrated, ..card(vendor, name) }
    }

    /// Every profile proposed uses only what judge says the card runs; frame generation only
    /// where the card has the memory for it; nothing NVIDIA-only on other makers.
    fn sound(f: &HwFacts, r: &HwRec) {
        let s = judge(f);
        let ok = |id: &str| s.techs.iter().any(|t| t.id == id && t.status == "ok");
        for id in &r.profiles {
            let (_, up, fg, needs) = PROFILE_TECH.iter().find(|p| p.0 == *id).unwrap();
            for n in needs.iter() {
                assert!(ok(n), "{}: {id} needs {n}", f.name);
            }
            if up == &"dlss" {
                assert!(ok("dlss_sr"), "{}: {id}", f.name);
            }
            match fg {
                Some("dlss") => assert!(ok("dlss_fg"), "{}: {id}", f.name),
                Some("xess") => assert!(ok("xess_fg"), "{}: {id}", f.name),
                Some(_) => assert!(f.vram_mb.unwrap_or(0) >= FG_MIN_VRAM_MB, "{}: {id}", f.name),
                None => {}
            }
        }
        if f.vendor != "nvidia" {
            assert!(r.heap_mb.is_none());
            assert!(!matches!(r.upscaler, Some("dlss")) && !matches!(r.frame_gen, Some("dlss")), "{}", f.name);
        }
    }

    #[test]
    fn picture_rows_cost_nothing_and_follow_the_card() {
        let pic = |r: &HwRec, id: &str| r.picture.iter().find(|p| p.id == id).cloned();
        // 12 GB RTX: sharpening 0.3 with the upscaler, GI high, local RT shadows low, mirrors untouched
        let big = recommend(&gpu("nvidia", "NVIDIA GeForce RTX 3060", 12, false), None);
        assert_eq!(pic(&big, "settings:upscaler_sharpening").map(|p| p.value), Some("0.3"));
        assert_eq!(pic(&big, "settings:global_illumination_quality").map(|p| p.value), Some("high"));
        assert_eq!(pic(&big, "settings:rt_local_shadows").map(|p| p.value), Some("low"));
        assert!(pic(&big, "settings:mirror_quality").is_none());
        // 8 GB: mirrors at medium; 6 GB: GI medium too
        let mid = recommend(&gpu("nvidia", "NVIDIA GeForce RTX 3060 Ti", 8, false), None);
        assert_eq!(pic(&mid, "settings:mirror_quality").map(|p| p.value), Some("medium"));
        let mirror = pic(&mid, "settings:mirror_quality").unwrap();
        assert!(mirror.keep.contains(&None) && !mirror.keep.contains(&Some("high")), "the game's own step stays, high is lowered");
        let sharp = pic(&big, "settings:upscaler_sharpening").unwrap();
        assert!(sharp.keep.contains(&Some("off")) && sharp.keep.contains(&Some("0")) && !sharp.keep.contains(&None), "off on purpose stays, the game's own gets 0.3");
        assert_eq!(pic(&mid, "settings:global_illumination_quality").map(|p| p.value), Some("high"));
        let small = recommend(&gpu("amd", "AMD Radeon RX 5600 XT", 6, false), None);
        assert_eq!(pic(&small, "settings:global_illumination_quality").map(|p| p.value), Some("medium"));
        // never GI low nor ultra, never local RT shadows above low, never a value a rule leaves out
        for r in [&big, &mid, &small] {
            for p in &r.picture {
                assert!(!matches!(p.value, "ultra") && !(p.id.contains("global_illumination") && p.value == "low"), "{p:?}");
                assert!(p.keep.contains(&Some(p.value)), "the value proposed is one it keeps: {p:?}");
                let o = crate::options::find(p.id).unwrap_or_else(|| panic!("{} in the catalog", p.id));
                assert!(crate::options::validate(o, p.value).is_ok(), "{p:?}");
            }
            let gi = pic(r, "settings:global_illumination_quality").unwrap();
            assert!(!gi.keep.contains(&Some("low")) && !gi.keep.contains(&Some("ultra")));
            let rt = pic(r, "settings:rt_local_shadows").unwrap();
            assert!(rt.keep.iter().all(|k| matches!(k, None | Some("low"))));
        }
        // texture detail: 2 levels down on 6 GB, 1 level down on 8 GB, untouched from 9000 MB up
        assert_eq!(pic(&small, "settings:texture_detail").map(|p| p.value), Some("2 levels down"));
        assert_eq!(pic(&mid, "settings:texture_detail").map(|p| p.value), Some("1 level down"));
        assert!(pic(&mid, "settings:texture_detail").unwrap().keep.contains(&Some("2 levels down")), "a lower step chosen stays");
        assert!(pic(&big, "settings:texture_detail").is_none());
        // no card or a processor the build does not run on: nothing
        assert!(recommend(&HwFacts::default(), None).picture.is_empty());
    }

    #[test]
    fn crowd_and_traffic_are_lowered_only_under_eight_threads() {
        let f = gpu("nvidia", "NVIDIA GeForce RTX 4070", 12, false);
        for (threads, want) in [(4, Some("75%")), (6, Some("75%")), (7, Some("75%")), (8, None), (12, None), (32, None)] {
            let r = recommend(&HwFacts { threads, ..f.clone() }, None);
            assert_eq!(r.world_density, want, "{threads} threads");
            assert_eq!(r.why.contains(&"cpu_threads"), want.is_some(), "{threads} threads");
        }
        // a processor not read (0) is no claim against it, nor is a PC the build does not run on
        assert_eq!(recommend(&HwFacts { threads: 0, ..f.clone() }, None).world_density, None);
        assert_eq!(recommend(&HwFacts { threads: 4, cpu_lacks: vec!["avx2".into()], ..f }, None).world_density, None);
    }

    #[test]
    fn recommendations_never_ask_for_what_the_card_cannot_run() {
        // RTX 3060 12 GB: the kit's RTX order, no DLSS frame generation of its own (RTX 30)
        let f = gpu("nvidia", "NVIDIA GeForce RTX 3060", 12, false);
        let r = recommend(&f, None);
        sound(&f, &r);
        assert_eq!(r.profiles.first(), Some(&"7-intel-nativo"));
        assert!(!r.profiles.contains(&"2-dlss-fg"));
        assert_eq!((r.upscaler, r.frame_gen, r.quality, r.console, r.stream_budget, r.heap_mb), (Some("xess"), Some("xess"), Some("quality"), "series-s", "default", Some(2048)));
        // RTX 4070 12 GB: DLSS frame generation of its own is allowed
        let f = gpu("nvidia", "NVIDIA GeForce RTX 4070", 12, false);
        let r = recommend(&f, None);
        sound(&f, &r);
        assert!(r.profiles.contains(&"2-dlss-fg") && r.profiles.contains(&"1-sem-fg"));
        assert!(judge(&f).techs.iter().any(|t| t.id == "dlss_fg" && t.status == "ok"));
        // with HAGS off it is not
        let f2 = HwFacts { hags: Some(1), ..f.clone() };
        let r2 = recommend(&f2, None);
        sound(&f2, &r2);
        assert!(!r2.profiles.contains(&"2-dlss-fg"));
        // Series X between 11 and 15 GB only with Resizable BAR seen on and 32 GB
        assert_eq!(recommend(&HwFacts { ram_gb: 32.0, ..f.clone() }, Some(true)).console, "series-x");
        assert_eq!(recommend(&HwFacts { ram_gb: 32.0, ..f.clone() }, None).console, "series-s");
        // RX 6600 8 GB: FSR (the kit's pick first, then FSR with the native XeSS-FG), no NVIDIA heap
        let f = gpu("amd", "AMD Radeon RX 6600", 8, false);
        let r = recommend(&f, None);
        sound(&f, &r);
        assert_eq!(r.profiles, ["4-fsr-fg", "11-fsr-xefg-nativo", "0-fsr-sem-fg"]);
        assert_eq!((r.upscaler, r.frame_gen, r.quality, r.stream_budget, r.heap_mb), (Some("fsr"), Some("fsr"), Some("balanced"), "default", None));
        assert!(!r.why.contains(&"amd_stream"));
        // AMD from 9000 MB: the default stays (3000 only as the remedy the wording tells); the same
        // memory on NVIDIA or Intel keeps the default with no warning; nothing ever writes a number
        for (name, gb) in [("AMD Radeon RX 6700 XT", 12), ("AMD Radeon RX 7800 XT", 16), ("AMD Radeon RX 7900 XTX", 24), ("AMD Radeon RX 6700", 10)] {
            let r = recommend(&gpu("amd", name, gb, false), None);
            assert_eq!(r.stream_budget, "default", "{name}");
            assert!(r.why.contains(&"amd_stream"), "{name}");
        }
        for (v, name, gb) in [("nvidia", "NVIDIA GeForce RTX 4070", 12), ("nvidia", "NVIDIA GeForce RTX 3080", 10), ("intel", "Intel(R) Arc(TM) B580 Graphics", 12), ("nvidia", "NVIDIA GeForce RTX 3060", 6), ("nvidia", "NVIDIA GeForce RTX 4060", 8)] {
            let r = recommend(&gpu(v, name, gb, false), None);
            assert_eq!(r.stream_budget, "default", "{name}");
            assert!(!r.why.contains(&"amd_stream"), "{name}");
        }
        // Arc A750 8 GB: Intel native first (XeSS-SR + XeSS-FG + XeLL), FSR behind it
        let f = gpu("intel", "Intel(R) Arc(TM) A750 Graphics", 8, false);
        let r = recommend(&f, None);
        sound(&f, &r);
        assert_eq!(r.profiles, ["7-intel-nativo", "4-fsr-fg", "0-fsr-sem-fg"]);
        assert_eq!((r.upscaler, r.frame_gen, r.heap_mb), (Some("xess"), Some("xess"), None));
        // GTX 1660 6 GB: no DLSS, and no frame generation under 8 GB
        let f = gpu("nvidia", "NVIDIA GeForce GTX 1660 SUPER", 6, false);
        let r = recommend(&f, None);
        sound(&f, &r);
        assert_eq!(r.profiles, ["0-fsr-sem-fg"]);
        assert_eq!((r.frame_gen, r.quality, r.stream_budget, r.heap_mb), (None, Some("balanced"), "default", Some(1024)));
        assert!(r.why.contains(&"fg_vram"));
    }

    #[test]
    fn integrated_no_card_and_old_processor() {
        let f = gpu("intel", "Intel(R) UHD Graphics 770", 2, true);
        let r = recommend(&f, Some(true));
        sound(&f, &r);
        assert_eq!((r.profiles.as_slice(), r.frame_gen, r.quality, r.console), (&["0-fsr-sem-fg"][..], None, Some("performance"), "series-s"));
        let r = recommend(&HwFacts::default(), None);
        assert!(r.profiles.is_empty() && r.quality.is_none() && r.why.contains(&"no_card"));
        let r = recommend(&HwFacts { cpu_lacks: vec!["avx2".into()], ..gpu("nvidia", "NVIDIA GeForce RTX 4090", 24, false) }, None);
        assert!(r.profiles.is_empty() && r.upscaler.is_none() && r.console == "series-s" && r.why.contains(&"cpu"));
        // a 24 GB card with 32 GB of RAM: Series X by the kit's own rule
        let f = HwFacts { ram_gb: 32.0, ..gpu("nvidia", "NVIDIA GeForce RTX 4090", 24, false) };
        let r = recommend(&f, None);
        sound(&f, &r);
        assert_eq!(r.console, "series-x");
    }

    #[test]
    fn rtx40plus_by_name() {
        assert!(rtx40plus("NVIDIA GeForce RTX 4060 Laptop GPU"));
        assert!(rtx40plus("NVIDIA RTX 2000 Ada Generation Laptop GPU"));
        assert!(!rtx40plus("NVIDIA GeForce RTX 3090 Ti"));
        assert!(!rtx40plus("NVIDIA GeForce RTX 2080"));
        assert!(!rtx40plus("NVIDIA GeForce GTX 1080"));
    }
}
