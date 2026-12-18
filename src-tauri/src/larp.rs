//! The LarpCity folder: its paths, how it is recognised, which build is in
//! it, and the fixed command lines that start the game.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Image name of the game's process.
pub const GAME_EXE: &str = "shield.exe";
/// The same program's name up to 0.6.1: an install not yet synced (or a LarpCity folder) has it.
pub const LEGACY_GAME_EXE: &str = "larp.exe";
/// Every name the game's process can have, the current one first.
pub const GAME_EXES: [&str; 2] = [GAME_EXE, LEGACY_GAME_EXE];

/// The image name is the game's (shield.exe, or larp.exe of an older install), any case.
pub fn is_game_exe(name: &str) -> bool {
    GAME_EXES.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// MFG Unlocker's log of a run: the unlocker names it after the exe that loads it
/// (RTXMFG-shield-<hash>.log, RTXMFG-larp-<hash>.log of an older install), never the ".previous" one.
pub fn is_unlocker_log(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    GAME_EXES.iter().any(|exe| {
        let stem = exe.strip_suffix(".exe").unwrap_or(exe);
        low.starts_with(&format!("rtxmfg-{stem}-"))
    }) && low.ends_with(".log")
        && !low.contains(".previous")
}

/// The game in `bin`: bin\shield.exe, or bin\larp.exe when only that one is there (an older
/// install, or a LarpCity folder, whose own launch.ps1 runs larp.exe).
pub fn exe_in(bin: &Path) -> PathBuf {
    let current = bin.join(GAME_EXE);
    let legacy = bin.join(LEGACY_GAME_EXE);
    if !current.is_file() && legacy.is_file() {
        legacy
    } else {
        current
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Larp {
    pub root: PathBuf,
}

impl Larp {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Larp { root: root.into() }
    }
    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }
    pub fn exe(&self) -> PathBuf {
        exe_in(&self.bin())
    }
    /// The file name of [`Larp::exe`] (shield.exe, or larp.exe in an older folder).
    pub fn exe_name(&self) -> String {
        self.exe().file_name().map_or_else(|| GAME_EXE.to_owned(), |n| n.to_string_lossy().into_owned())
    }
    pub fn launch_ps1(&self) -> PathBuf {
        self.bin().join("launch.ps1")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn play_log(&self) -> PathBuf {
        self.logs().join("play.log")
    }
    pub fn kit(&self) -> PathBuf {
        self.root.join("DUKE-LARP-XESS")
    }
    pub fn duke_ps1(&self) -> PathBuf {
        self.kit().join("Installer").join("duke.ps1")
    }
    pub fn medir_ps1(&self) -> PathBuf {
        self.kit().join("Installer").join("medir.ps1")
    }
    pub fn profiles_dir(&self) -> PathBuf {
        self.kit().join("Profiles")
    }
    pub fn diagnostics(&self) -> PathBuf {
        self.kit().join("Diagnostics")
    }
    pub fn docs(&self) -> PathBuf {
        self.kit().join("Docs")
    }
    pub fn kit_found(&self) -> bool {
        self.duke_ps1().is_file()
    }
    /// The unlocker's files the game leaves in bin\ (status and its log).
    pub fn unlocker_files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let status = self.bin().join("RTXMFG-Universal.status.json");
        if status.is_file() {
            out.push(status);
        }
        if let Ok(rd) = std::fs::read_dir(self.bin()) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if is_unlocker_log(&n) {
                    out.push(e.path());
                }
            }
        }
        out
    }
}

/// A game folder has bin\shield.exe (bin\larp.exe up to 0.6.1 and in LarpCity's) and bin\launch.ps1.
pub fn is_larp_dir(p: &Path) -> bool {
    let bin = p.join("bin");
    GAME_EXES.iter().any(|n| bin.join(n).is_file()) && bin.join("launch.ps1").is_file()
}

/// Tests only: a real LARP folder to read from, when this machine has one: `SHIELDSIX_TEST_LARP`
/// names it (no folder of any one PC is assumed). The app itself has no default folder:
/// with nothing in the preferences it opens the first-run wizard (onboard::detect_larp).
#[cfg(test)]
pub fn default_dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var_os("SHIELDSIX_TEST_LARP")?);
    is_larp_dir(&d).then_some(d)
}

/// The folder in the preferences, when it still is a LarpCity folder. No fallback to any
/// fixed folder: the wizard finds or asks for it on a PC that has none saved.
pub fn resolve(pref: Option<&str>) -> Option<Larp> {
    let p = PathBuf::from(pref?.trim());
    (!p.as_os_str().is_empty() && is_larp_dir(&p)).then(|| Larp::new(p))
}

// ------------------------------------------------------------------ installed build

/// First line of BUILD.txt: "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)".
pub fn build_line(larp: &Larp) -> Option<String> {
    let text = std::fs::read_to_string(larp.root.join("BUILD.txt")).ok()?;
    let l = text.lines().next()?.trim().trim_start_matches('\u{feff}').to_string();
    (!l.is_empty()).then_some(l)
}

/// The version token ("v1.3.0", "v1.3.1-rc.2") of a build line.
pub fn version_of(line: &str) -> Option<String> {
    line.split_whitespace()
        .find(|w| w.starts_with('v') && w[1..].starts_with(|c: char| c.is_ascii_digit()))
        .map(|w| w.trim_end_matches([',', ';']).to_string())
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NativeBuild {
    pub stage: String,
    #[serde(rename = "forBuild")]
    pub for_build: String,
    pub sha256: String,
    /// The official larp.exe this build takes the place of.
    #[serde(rename = "replacesSha256", default)]
    pub replaces_sha256: String,
    /// Earlier builds of the same source (same stage, same official exe) still taken as this
    /// build when found in bin\larp.exe, e.g. the one built before the paths were remapped.
    #[serde(rename = "acceptedSha256", default)]
    pub accepted_sha256: Vec<String>,
    /// What the build adds, for its label ("XeSS-FG + XeLL + HUD-less"): a manifest may say it itself
    /// (`features`), so a new stage needs no launcher release; else builds.json `stages` names it.
    #[serde(default)]
    pub features: Option<String>,
}

impl NativeBuild {
    /// Whether an exe of hash `sha` is this build: its `sha256` or one of its `acceptedSha256`.
    pub fn is_exe(&self, sha: &str) -> bool {
        !sha.is_empty() && (self.sha256.eq_ignore_ascii_case(sha) || self.accepted_sha256.iter().any(|a| a.eq_ignore_ascii_case(sha)))
    }
}

/// The instruction sets a native build was compiled for (`requiresCpu` of its BUILD-NATIVA.json;
/// stage D: x86-64-v3). The kit refuses such a build on a processor without them (duke.ps1
/// `Get-NativeCpuGap`); the launcher does not offer it there.
#[derive(Default, Deserialize)]
struct CpuNeeds {
    #[serde(rename = "requiresCpu", default)]
    requires_cpu: Vec<String>,
}

/// Whether this processor (and the OS, for the AVX family) has `feature`, by the names
/// BUILD-NATIVA.json `requiresCpu` uses. A name not known here counts as missing.
pub fn cpu_has(feature: &str) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        match feature {
            "sse2" => std::arch::is_x86_feature_detected!("sse2"),
            "sse3" => std::arch::is_x86_feature_detected!("sse3"),
            "ssse3" => std::arch::is_x86_feature_detected!("ssse3"),
            "sse4.1" => std::arch::is_x86_feature_detected!("sse4.1"),
            "sse4.2" => std::arch::is_x86_feature_detected!("sse4.2"),
            "popcnt" => std::arch::is_x86_feature_detected!("popcnt"),
            "cmpxchg16b" => std::arch::is_x86_feature_detected!("cmpxchg16b"),
            "avx" => std::arch::is_x86_feature_detected!("avx"),
            "avx2" => std::arch::is_x86_feature_detected!("avx2"),
            "bmi1" => std::arch::is_x86_feature_detected!("bmi1"),
            "bmi2" => std::arch::is_x86_feature_detected!("bmi2"),
            "fma" => std::arch::is_x86_feature_detected!("fma"),
            "f16c" => std::arch::is_x86_feature_detected!("f16c"),
            "lzcnt" => std::arch::is_x86_feature_detected!("lzcnt"),
            "movbe" => std::arch::is_x86_feature_detected!("movbe"),
            "xsave" => std::arch::is_x86_feature_detected!("xsave"),
            _ => false,
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = feature;
        false
    }
}

/// What of `required` a processor lacks, by `has`. Pure: [`cpu_has`] is this PC's.
pub fn cpu_lacks(required: &[String], has: impl Fn(&str) -> bool) -> Vec<String> {
    required.iter().map(|f| f.trim().to_ascii_lowercase()).filter(|f| !f.is_empty() && !has(f)).collect()
}

/// Every Fonte\<folder>\BUILD-NATIVA.json of a kit folder, with its folder name. A build compiled
/// for instructions this processor lacks (`requiresCpu`, stage D) is left out: it would not start
/// here, and the kit refuses it anyway; the stage before it (C) is picked instead.
pub fn native_manifests_in(kit: &Path) -> Vec<(String, NativeBuild)> {
    native_manifests_with(kit, cpu_has)
}

/// [`native_manifests_in`] with the processor's features given by `has`.
pub fn native_manifests_with(kit: &Path, has: impl Fn(&str) -> bool) -> Vec<(String, NativeBuild)> {
    let Ok(rd) = std::fs::read_dir(kit.join("Fonte")) else { return Vec::new() };
    let mut v: Vec<(String, NativeBuild)> = rd
        .flatten()
        .filter_map(|e| {
            let t = std::fs::read_to_string(e.path().join("BUILD-NATIVA.json")).ok()?;
            let t = t.trim_start_matches('\u{feff}');
            let m = serde_json::from_str::<NativeBuild>(t).ok()?;
            let needs = serde_json::from_str::<CpuNeeds>(t).unwrap_or_default();
            if !cpu_lacks(&needs.requires_cpu, &has).is_empty() {
                return None;
            }
            Some((e.file_name().to_string_lossy().into_owned(), m))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// The files of the LarpCity package the native larp.exe runs with (the Agility SDK it was built
/// against, DLSS and FSR). The kit checks the same list (duke.ps1 `$NativeFolderFiles`).
pub const NATIVE_FOLDER_FILES: [&str; 3] = ["bin\\D3D12\\D3D12Core.dll", "bin\\dlss\\nvngx_dlss.dll", "bin\\fsr\\amd_fidelityfx_loader_dx12.dll"];

/// The release a BUILD.txt line names, without the FULL / UPDATE tag (both packages of one release
/// carry the same files).
pub fn build_family(line: &str) -> String {
    let t = line.trim();
    for tag in ["(FULL)", "(UPDATE)"] {
        if let Some(head) = t.strip_suffix(tag) {
            return head.trim_end().to_string();
        }
    }
    t.to_string()
}

/// Whether a LARP folder is the package a native build was made for: by the folder's version
/// (BUILD.txt's first line `line` against `for_build`) and its key files present (`present`), never
/// by the hash of bin\larp.exe. Pure: the caller reads the folder.
pub fn native_folder_ok(line: Option<&str>, for_build: &str, missing: &[String]) -> bool {
    let want = build_family(for_build);
    !want.is_empty() && line.is_some_and(|l| build_family(l) == want) && missing.is_empty()
}

/// The key files of [`NATIVE_FOLDER_FILES`] this LARP folder lacks.
pub fn native_folder_missing(larp: &Larp) -> Vec<String> {
    NATIVE_FOLDER_FILES.iter().filter(|f| !larp.root.join(f).is_file()).map(|f| f.to_string()).collect()
}

/// The kit's native build now in bin\larp.exe (by hash against Fonte\*\BUILD-NATIVA.json), if any.
pub fn native_build(larp: &Larp) -> Option<NativeBuild> {
    let manifests = native_manifests_for(larp);
    if manifests.is_empty() {
        return None;
    }
    let sha = crate::build_id::exe_sha(larp)?;
    manifests.into_iter().map(|(_, m)| m).find(|m| m.is_exe(&sha))
}

// ------------------------------------------------------------------ the ShieldSix build ("dist própria")

/// First words of BUILD.txt in a ShieldSix root (scripts\build-larp-payload.ps1 writes it; the kit's
/// duke.ps1 Test-NativeFolder knows it too). Never "LarpCity": the build is not an official one.
pub const DIST_LINE_PREFIX: &str = "ShieldSix LARP ";

/// Whether a BUILD.txt first line is the ShieldSix build's.
pub fn is_dist_line(line: &str) -> bool {
    line.trim().trim_start_matches('\u{feff}').starts_with(DIST_LINE_PREFIX)
}

/// The native gate in the ShieldSix root ("dist própria" mode): the folder is the one the build was
/// made for when bin\larp.exe IS that build (its sha256 or an acceptedSha256) and BUILD.txt has our
/// line. In this mode every profile runs on our build; no official exe is ever needed. Pure.
pub fn dist_gate(line: Option<&str>, exe_sha: &str, m: &NativeBuild) -> bool {
    line.is_some_and(is_dist_line) && m.is_exe(exe_sha)
}

/// The kit's manifests plus, in a ShieldSix root, the payload's own build (its BUILD-NATIVA.json may
/// not be in the kit), each one a processor here can run. One entry per build hash.
pub fn native_manifests_for(l: &Larp) -> Vec<(String, NativeBuild)> {
    let mut v = native_manifests_in(&l.kit());
    if let Some(i) = crate::dist::read_installed(&l.root) {
        let m = i.build.as_native();
        let runs = cpu_lacks(&i.build.requires_cpu, cpu_has).is_empty();
        if runs && !v.iter().any(|(_, k)| k.sha256.eq_ignore_ascii_case(&m.sha256)) {
            // named as its Fonte\ folder (etapa-Z-v1.3.1), so the kit's records and the screens match
            let name = if i.build.folder.trim().is_empty() { format!("dist-{}", m.stage) } else { i.build.folder.clone() };
            v.push((name, m));
        }
    }
    v
}

/// The installed release: the native build's `forBuild` when one is in place, else BUILD.txt.
pub fn installed(larp: &Larp) -> (Option<String>, Option<NativeBuild>) {
    let native = native_build(larp);
    let line = native.as_ref().map(|n| n.for_build.clone()).or_else(|| build_line(larp));
    (line.as_deref().and_then(version_of), native)
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------------ starting the game

/// The three recording-thread options of the Tests tab, for any CPU: A = 8 threads (LARP default,
/// async compute off), B = 6 threads (async compute off), C = 5 threads (the game as built, async
/// compute on). The ids and the `-Keep` names keep their old "ryzen" spelling so earlier sessions and
/// the kit's TESTE-RYZEN-N.bat still match; the UI never shows them. The variable is set for that run
/// only (medir.ps1 -Extra); nothing is written to LARP's files.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestId {
    #[serde(rename = "ryzen-1")]
    Ryzen1,
    #[serde(rename = "ryzen-2")]
    Ryzen2,
    #[serde(rename = "ryzen-3")]
    Ryzen3,
}

impl TestId {
    /// The `-Keep` name (the session label) and the `-Extra` switch, as in the kit's TESTE-RYZEN-N.bat.
    pub fn keep_and_extra(self) -> (&'static str, Option<&'static str>) {
        match self {
            TestId::Ryzen1 => ("teste-ryzen-1-8threads", None),
            TestId::Ryzen2 => ("teste-ryzen-2-6threads", Some("LARP_SUBRENDER_WORKERS=6")),
            TestId::Ryzen3 => ("teste-ryzen-3-5threads", Some("LARP_SUBRENDER_WORKERS=5")),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PlayMode {
    Normal,
    Test { test: TestId },
}

impl PlayMode {
    /// The session folder's label for this mode.
    pub fn label(self) -> Option<&'static str> {
        match self {
            PlayMode::Normal => None,
            PlayMode::Test { test } => Some(test.keep_and_extra().0),
        }
    }
}

/// Windows PowerShell by its full path (not looked up on PATH).
pub fn powershell() -> PathBuf {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe")
}

/// `s` for the inside of a PowerShell single-quoted string: every quote doubled, the typographic
/// ones too (PowerShell also takes ‘ ’ ‚ ‛ as a single quote, so a folder named "D’Ávila" would
/// otherwise close the string).
pub fn ps_single(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out
}

/// Arguments after `powershell.exe` for a mode: fixed lists, no text from the user. A normal start
/// is a Series S (`-SeriesS`, LARP `--console series-s`) unless `series_x` (the kit's console
/// choice, `kit::chosen_series_x`): then launch.ps1 without -SeriesS, as the package's series-x.cmd.
/// When bin\launch.ps1 does not declare `-SeriesS` (another package version), the package's own
/// series-s.cmd / series-x.cmd starts it instead (else launch.ps1 alone, which never gets an unknown switch).
pub fn play_args(larp: &Larp, mode: PlayMode, series_x: bool) -> Vec<String> {
    let text = matches!(mode, PlayMode::Normal).then(|| std::fs::read_to_string(larp.launch_ps1()).ok()).flatten();
    play_args_with(larp, mode, series_x, text.as_deref(), |p| p.is_file())
}

/// Whether a PowerShell script's `param(...)` block declares `$SeriesS` (comments skipped).
pub fn declares_series_s(script: &str) -> bool {
    declares_switch(script, "seriess")
}

/// Whether a PowerShell script's `param(...)` block declares `$<name>` (`name` in lower case,
/// comments skipped).
pub fn declares_switch(script: &str, name: &str) -> bool {
    // comments out: <# ... #> blocks, then # to the end of each line
    let mut s = String::with_capacity(script.len());
    let mut rest = script.trim_start_matches('\u{feff}');
    while let Some(i) = rest.find("<#") {
        s.push_str(&rest[..i]);
        rest = rest[i + 2..].find("#>").map(|j| &rest[i + 2 + j + 2..]).unwrap_or("");
    }
    s.push_str(rest);
    let code: String = s.lines().map(|l| l.split('#').next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let low = code.to_ascii_lowercase();
    // the script's param block: the first statement (after [CmdletBinding()] and attributes)
    let mut from = 0;
    let block = loop {
        let Some(i) = low[from..].find("param").map(|i| i + from) else { return false };
        let before_ok = i == 0 || !low.as_bytes()[i - 1].is_ascii_alphanumeric() && low.as_bytes()[i - 1] != b'$' && low.as_bytes()[i - 1] != b'-';
        let after = low[i + 5..].trim_start();
        if before_ok && after.starts_with('(') {
            let open = low.len() - after.len();
            let mut depth = 0usize;
            let mut end = None;
            for (k, c) in low[open..].char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(open + k);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            break &low[open..end.unwrap_or(low.len())];
        }
        from = i + 5;
    };
    let var = format!("${}", name.to_ascii_lowercase());
    let mut at = 0;
    while let Some(i) = block[at..].find(&var).map(|i| i + at) {
        let next = block.as_bytes().get(i + var.len()).copied();
        if !next.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return true;
        }
        at = i + var.len();
    }
    false
}

/// [`play_args`] with launch.ps1's text (`launch`, None: unreadable) and a file test given.
pub fn play_args_with(larp: &Larp, mode: PlayMode, series_x: bool, launch: Option<&str>, exists: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut a: Vec<String> = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"].iter().map(|s| s.to_string()).collect();
    match mode {
        PlayMode::Normal => {
            if launch.is_some_and(declares_series_s) {
                a.push(larp.launch_ps1().to_string_lossy().into_owned());
                if !series_x {
                    a.push("-SeriesS".into());
                }
            } else {
                let cmd = larp.root.join(if series_x { "series-x.cmd" } else { "series-s.cmd" });
                if exists(&cmd) {
                    // the package's own start script; its closing `pause` reads no input (stdin is null)
                    let p = ps_single(&cmd.to_string_lossy());
                    a.truncate(3);
                    a.extend(["-Command".to_string(), format!("& '{p}'; exit $LASTEXITCODE")]);
                } else {
                    a.push(larp.launch_ps1().to_string_lossy().into_owned());
                }
            }
        }
        PlayMode::Test { test } => {
            let (keep, extra) = test.keep_and_extra();
            a.push(larp.medir_ps1().to_string_lossy().into_owned());
            a.extend(["-NoCardTimes".to_string(), "-Keep".to_string(), keep.to_string()]);
            if let Some(x) = extra {
                a.extend(["-Extra".to_string(), x.to_string()]);
            }
            // the same Xbox as Jogar (medir.ps1 starts Series S without the switch)
            if series_x {
                a.push("-SeriesX".into());
            }
        }
    }
    a
}

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A hidden PowerShell started in the LARP folder with `args`.
pub fn ps_command(larp: &Larp, args: &[String]) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(powershell());
    c.args(args).current_dir(&larp.root).creation_flags(CREATE_NO_WINDOW);
    // launch.ps1 (line 41) and medir.ps1 clear inherited LARP_* variables themselves; removed here
    // too, as belt and braces, so duke.ps1 and any other script never see one from the launcher's environment.
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_ascii_uppercase().starts_with("LARP_")) {
        c.env_remove(k);
    }
    c
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_unlocker_log_is_found_under_either_exe_name() {
        use super::is_unlocker_log;
        assert!(is_unlocker_log("RTXMFG-shield-8DAD8802A7373104.log"));
        assert!(is_unlocker_log("RTXMFG-larp-8DAD8802A7373104.log"));
        assert!(!is_unlocker_log("RTXMFG-shield-8DAD8802A7373104.previous.log"));
        assert!(!is_unlocker_log("RTXMFG-vodka-8DAD8802A7373104.log"));
        assert!(!is_unlocker_log("RTXMFG-Universal.status.json"));
    }

    #[test]
    fn a_build_for_instructions_the_processor_lacks_is_not_offered() {
        use super::*;
        let req = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let only = |list: &'static [&'static str]| move |f: &str| list.contains(&f);
        assert!(cpu_lacks(&[], only(&[])).is_empty());
        assert_eq!(cpu_lacks(&req(&["AVX2", " bmi2 ", "fma"]), only(&["avx2", "fma"])), vec!["bmi2".to_string()]);
        // A name not known is missing, so such a build is never offered by mistake.
        assert!(!cpu_has("not-a-feature"));
        let dir = std::env::temp_dir().join(format!("shieldsix-cpu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (folder, stage, needs) in [("etapa-C-x", "C", ""), ("etapa-D-x", "D", r#", "requiresCpu": ["avx2", "bmi2", "movbe"]"#)] {
            let d = dir.join("Fonte").join(folder);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                d.join("BUILD-NATIVA.json"),
                format!(r#"{{"stage": "{stage}", "forBuild": "LarpCity v1.3.0 - x", "sha256": "{stage}{stage}", "replacesSha256": "OFF"{needs}}}"#),
            )
            .unwrap();
        }
        let stages = |v: Vec<(String, NativeBuild)>| v.into_iter().map(|(_, m)| m.stage).collect::<Vec<_>>();
        assert_eq!(stages(native_manifests_with(&dir, only(&["avx2", "bmi2", "movbe"]))), vec!["C", "D"]);
        assert_eq!(stages(native_manifests_with(&dir, only(&["avx2", "movbe"]))), vec!["C"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn version_from_build_line() {
        assert_eq!(version_of("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)").as_deref(), Some("v1.3.0"));
        assert_eq!(version_of("LarpCity v1.3.1-rc.2 - Windows NVIDIA").as_deref(), Some("v1.3.1-rc.2"));
        assert_eq!(version_of("LarpCity dev"), None);
    }

    #[test]
    fn play_modes_parse_and_map_to_fixed_args() {
        let m: PlayMode = serde_json::from_str(r#"{"kind":"normal"}"#).unwrap();
        assert_eq!(m, PlayMode::Normal);
        let t: PlayMode = serde_json::from_str(r#"{"kind":"test","test":"ryzen-2"}"#).unwrap();
        assert_eq!(t, PlayMode::Test { test: TestId::Ryzen2 });
        assert!(serde_json::from_str::<PlayMode>(r#"{"kind":"test","test":"ryzen-9"}"#).is_err());
        let l = Larp::new(r"C:\L");
        let ps = "# starts the game\nparam([switch]$Intro, [switch]$SeriesS)\n$x = 1\n";
        let none = |_: &Path| false;
        assert_eq!(play_args_with(&l, m, false, Some(ps), none), ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"C:\L\bin\launch.ps1", "-SeriesS"]);
        assert_eq!(play_args_with(&l, m, true, Some(ps), none), ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"C:\L\bin\launch.ps1"]);
        assert_eq!(
            play_args(&l, t, true),
            [
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                r"C:\L\DUKE-LARP-XESS\Installer\medir.ps1",
                "-NoCardTimes",
                "-Keep",
                "teste-ryzen-2-6threads",
                "-Extra",
                "LARP_SUBRENDER_WORKERS=6",
                "-SeriesX"
            ]
        );
        let one = play_args(&l, PlayMode::Test { test: TestId::Ryzen1 }, false);
        assert!(!one.iter().any(|a| a == "-Extra"));
        // Series S chosen (or no record): no switch, medir.ps1 starts Series S
        assert!(!one.iter().any(|a| a == "-SeriesX"));
        assert!(!play_args(&l, t, false).iter().any(|a| a == "-SeriesX"));
    }

    #[test]
    fn series_s_switch_only_when_launch_ps1_declares_it() {
        assert!(declares_series_s("param([switch]$Intro, [switch]$SeriesS)"));
        assert!(declares_series_s("<# help\nparam($SeriesX) #>\n[CmdletBinding()]\nPARAM(\n  [switch] $seriess # S\n)\n"));
        assert!(declares_series_s("\u{feff}# x\nparam ( [switch]$Intro,\n [switch]$SeriesS )"));
        assert!(!declares_series_s("param([switch]$Intro)\n$SeriesS = $true"), "outside the param block");
        assert!(!declares_series_s("param([switch]$Intro, [switch]$SeriesSX)"));
        assert!(!declares_series_s("# param([switch]$SeriesS)\nparam([switch]$Intro)"));
        assert!(!declares_series_s("$x = 1"));
        assert!(!declares_series_s(""));

        let l = Larp::new(r"C:\L");
        let old = "param([switch]$Intro)\n";
        let both = |p: &Path| p.ends_with("series-s.cmd") || p.ends_with("series-x.cmd");
        let s = play_args_with(&l, PlayMode::Normal, false, Some(old), both);
        assert_eq!(s, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", r"& 'C:\L\series-s.cmd'; exit $LASTEXITCODE"]);
        let x = play_args_with(&l, PlayMode::Normal, true, Some(old), both);
        assert_eq!(x[4], r"& 'C:\L\series-x.cmd'; exit $LASTEXITCODE");
        // unreadable launch.ps1: the cmd too
        assert_eq!(play_args_with(&l, PlayMode::Normal, false, None, both)[3], "-Command");
        // no cmd: launch.ps1 alone, never the unknown switch
        let plain = play_args_with(&l, PlayMode::Normal, false, Some(old), |_| false);
        assert_eq!(plain, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"C:\L\bin\launch.ps1"]);
        // a quote in the folder is doubled inside the single-quoted path
        let q = Larp::new(r"C:\Jogos d'O\L");
        assert_eq!(play_args_with(&q, PlayMode::Normal, false, Some(old), both)[4], r"& 'C:\Jogos d''O\L\series-s.cmd'; exit $LASTEXITCODE");

        // on disk: the real file decides
        let d = std::env::temp_dir().join(format!("shieldsix-playargs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("bin").join("launch.ps1"), "param([switch]$Intro, [switch]$SeriesS)").unwrap();
        let ld = Larp::new(&d);
        assert_eq!(play_args(&ld, PlayMode::Normal, false).last().map(String::as_str), Some("-SeriesS"));
        std::fs::write(d.join("bin").join("launch.ps1"), "param([switch]$Intro)").unwrap();
        std::fs::write(d.join("series-s.cmd"), "@echo off").unwrap();
        assert_eq!(play_args(&ld, PlayMode::Normal, false)[3], "-Command");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_saved_folder_resolves_to_none() {
        assert_eq!(resolve(None), None);
        assert_eq!(resolve(Some("")), None);
        assert_eq!(resolve(Some("   ")), None);
        let d = std::env::temp_dir().join(format!("shieldsix-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        assert_eq!(resolve(d.to_str()), None);
        std::fs::write(d.join("bin").join(GAME_EXE), b"x").unwrap();
        std::fs::write(d.join("bin").join("launch.ps1"), b"x").unwrap();
        assert_eq!(resolve(d.to_str()), Some(Larp::new(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn shield_exe_first_and_an_older_larp_exe_still_counts() {
        let d = std::env::temp_dir().join(format!("shieldsix-exe-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("bin").join("launch.ps1"), b"x").unwrap();
        let l = Larp::new(&d);
        assert!(!is_larp_dir(&d));
        assert_eq!(l.exe(), d.join("bin").join("shield.exe"), "nothing there: the current name");
        std::fs::write(d.join("bin").join(LEGACY_GAME_EXE), b"old").unwrap();
        assert!(is_larp_dir(&d), "an install of 0.6.1 or before");
        assert_eq!(l.exe(), d.join("bin").join("larp.exe"));
        assert_eq!(l.exe_name(), "larp.exe");
        std::fs::write(d.join("bin").join(GAME_EXE), b"new").unwrap();
        assert!(is_larp_dir(&d));
        assert_eq!(l.exe(), d.join("bin").join("shield.exe"), "both: shield.exe wins");
        assert_eq!(l.exe_name(), "shield.exe");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn real_install_is_recognised_when_present() {
        if let Some(d) = default_dir() {
            let l = Larp::new(d);
            assert!(is_larp_dir(&l.root));
            let (v, _) = installed(&l);
            assert!(v.is_some_and(|v| v.starts_with('v')));
        }
    }
}

/// A copy of the game's exe (bin\shield.exe) in the launcher's own folder (`%LOCALAPPDATA%\ShieldSix\probe\<sha16>`), for its
/// short command-line runs (`nv-profile`). Run from bin, Windows would load the proxies beside it
/// (OptiScaler's dxgi.dll, a winmm.dll), which write their own logs over the game's session and, with
/// the game open, start a second copy of themselves. The driver profile is keyed by the file name
/// (`nvprofile::own_name`), so the copy reads and writes the same profile. None: no exe, or the copy
/// could not be made (the caller then runs the exe in bin as before).
pub fn probe_exe(l: &Larp) -> Option<PathBuf> {
    let exe = l.exe();
    let sha = crate::build_id::sha_cached(&exe).ok()?;
    let dir = crate::prefs::data_dir().join("probe").join(sha.get(..16)?.to_ascii_uppercase());
    // the same file name as the game's: the driver profile is keyed by it
    let name = exe.file_name()?.to_owned();
    let copy = dir.join(&name);
    let same = std::fs::metadata(&copy).ok().zip(std::fs::metadata(&exe).ok()).is_some_and(|(a, b)| a.len() == b.len());
    if !same {
        // only one probe copy at a time: older ones are removed
        if let Some(parent) = dir.parent() {
            if let Ok(rd) = std::fs::read_dir(parent) {
                for e in rd.flatten() {
                    if e.path() != dir {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
        }
        std::fs::create_dir_all(&dir).ok()?;
        let mut part = name.clone();
        part.push(".part");
        let tmp = dir.join(part);
        std::fs::copy(&exe, &tmp).ok()?;
        std::fs::rename(&tmp, &copy).ok()?;
    }
    Some(copy)
}
