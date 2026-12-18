//! Componentes: the runtimes inside a LARP folder (D3D12 Agility, DLSS, Streamline, FSR, XeSS/XeLL,
//! MFG Unlocker, OptiScaler, mod DLLs, larp.exe), each checked by SHA-256 against what is known of it:
//! the official LarpCity release (built-in table below), the kit's own records (`Backups\state.json`,
//! `XeSS\MANIFEST.json`, `Fonte\*\BUILD-NATIVA.json`, `Mods\*\manifest.json`) and the install records
//! of the mods (`<LARP>\Backups\mods\<id>\installed.json`).
//!
//! Reading never writes. A restore runs only on the owner's click, with the game closed: every file it
//! touches is copied first to `<LARP>\Backups\components\<id>\files\`, the new file is written beside the
//! target and renamed over it only after its SHA-256 matches, and checked again after; `undo.json` there
//! lets the owner put the previous files back. A file comes back from a byte-identical copy already on
//! this PC (the kit, its backups, the launcher's update cache, the vault), never from the network; with no
//! such copy, from the existing flows (profile, native build, mod install), else the screen says how.
//! Every path shown is relative to the LARP folder; origins are codes the screen translates.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::build_id::{self, BuildKind};
use crate::larp::{self, Larp};

// ------------------------------------------------------------------ the official release

/// One runtime file of an official LarpCity release, as it is in the release zip.
#[derive(Clone, Copy, Debug)]
pub struct OfficialFile {
    pub path: &'static str,
    pub sha256: &'static str,
    pub version: &'static str,
    pub bytes: u64,
}

const fn of(path: &'static str, sha256: &'static str, version: &'static str, bytes: u64) -> OfficialFile {
    OfficialFile { path, sha256, version, bytes }
}

/// The runtimes of LarpCity v1.3.0 (Windows NVIDIA zip). Recorded by the kit's first audit of a fresh
/// install of that zip (signatures valid: Microsoft, NVIDIA, AMD). larp.exe is not here: it is told
/// apart by `build_id` (official, the kit's native build, or unknown).
pub const OFFICIAL_V130: &[OfficialFile] = &[
    of("bin/D3D12/D3D12Core.dll", "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0", "1.620.2.0", 4874024),
    of("bin/D3D12/d3d12SDKLayers.dll", "3140822F550003D322B0A0681E0C40AF7364C561296A1D7EEB96B3258C9CD32D", "1.620.2.0", 5832504),
    of("bin/dlss/nvngx_dlss.dll", "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E", "310.9.16.0", 58956912),
    of("bin/dlss/nvngx_dlssd.dll", "B49435AE346F227FEAFE7BBE937D88277EA0EE7323975EC06488F377FDB46CEE", "310.9.16.0", 48343664),
    of("bin/dlss/nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7", "310.9.16.0", 7506544),
    of("bin/fsr/amd_fidelityfx_framegeneration_dx12.dll", "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6", "4.0.2.4555", 29679376),
    of("bin/fsr/amd_fidelityfx_loader_dx12.dll", "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB", "2.3.0.4555", 39184),
    of("bin/fsr/amd_fidelityfx_upscaler_dx12.dll", "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE", "4.1.2.4555", 57664272),
    of("bin/msvcp140.dll", "DEF46AA6A8F72F27BAFAC0C43334419486A4D1DCDB6C479A8EF7034B3E1FA4CB", "14.50.35719.0", 553552),
    of("bin/vcruntime140.dll", "184146852727A9DB4EEA06178716BEC3CDBB1015C911F6B0F915B184AD7775B2", "14.50.35719.0", 123472),
    of("bin/vcruntime140_1.dll", "E6BFB3662AB4B1969A73441DBE35C96D51441B6BFF8CF1FE7430BD5B246CA605", "14.50.35719.0", 47264),
    of("bin/streamline/nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7", "310.9.16.0", 7506544),
    of("bin/streamline/sl.common.dll", "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75", "2.14.16.0", 843904),
    of("bin/streamline/sl.dlss_g.dll", "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F", "2.14.16.0", 637056),
    of("bin/streamline/sl.interposer.dll", "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF", "2.14.16.0", 652928),
    of("bin/streamline/sl.pcl.dll", "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770", "2.14.16.0", 360064),
    of("bin/streamline/sl.reflex.dll", "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122", "2.14.16.0", 388736),
];

/// The official table for a release line ("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"): only for a
/// version and variant it was recorded from. Another release has no reference (files stay unverified).
pub fn official_for(line: Option<&str>) -> Option<(&'static str, &'static [OfficialFile])> {
    let line = line?;
    let v = larp::version_of(line)?;
    let variant = crate::update::variant_of(line);
    if !matches!(variant, Some("nvidia") | None) {
        return None;
    }
    match v.as_str() {
        "v1.3.0" => Some(("LarpCity v1.3.0 (NVIDIA)", OFFICIAL_V130)),
        // The rc.4 UPDATE zip carries no runtime (only larp.exe, scripts and docs; its INSTALL-UPDATE.txt:
        // bin\dlss, bin\fsr and bin\D3D12 are only in the FULL zip): over v1.3.0 they stay v1.3.0's. The
        // FULL rc.4 zip was never recorded, so a FULL line has no table (files stay unverified).
        "v1.3.1-rc.4" if line.to_ascii_uppercase().contains("(UPDATE)") => Some(("LarpCity v1.3.1-rc.4 UPDATE + v1.3.0 (NVIDIA)", OFFICIAL_V130)),
        _ => None,
    }
}

/// Third-party files known by hash that neither LARP nor the kit install (the owner put them there):
/// path, SHA-256, version, product.
const THIRD_PARTY: &[(&str, &str, &str, &str)] =
    &[("bin/mfg/MFGUnlocker.dll", "AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C", "1.7.3.5", "MFG Unlocker")];

// ------------------------------------------------------------------ model

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The official LarpCity release.
    Official,
    /// The kit's native larp.exe build.
    Native,
    /// The kit (state.json, XeSS manifest, profile 9 OptiScaler).
    Kit,
    /// A known third-party file the owner put there.
    ThirdParty,
    /// An installed mod.
    Mod,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum CompState {
    /// Same SHA-256 as its reference.
    Verified,
    /// Put there by a mod (the file names the mod in `owner`).
    Extra,
    /// A kit config the program itself rewrites (bin\OptiScaler.ini, saved by OptiScaler's own menu):
    /// its bytes moved and a key the kit sets differs now. Quiet (not a problem); restorable on click.
    Tuned,
    /// No reference for it (unknown origin, or a release without a recorded table).
    Unverified,
    /// Present, but not the file of its reference.
    Different,
    /// Its reference says it should be there; it is not.
    Missing,
}

/// The flow that puts a file back when no byte-identical copy is on this PC.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RestoreVia {
    /// Reinstall the official release (Atualizações): never done from here (it downloads).
    OfficialRelease,
    /// Apply the recorded profile again (the kit copies its files back).
    KitProfile,
    /// Install the native build again (Kit), with the recorded profile.
    NativeBuild,
    /// Install the mod again (Mods).
    Mod,
    /// Nothing the launcher can put back (third party, unknown).
    None,
}

/// Where a file comes from, as codes and values the screen translates (never a sentence).
/// `code`: official | native | kit | kit_xess | kit_managed | third_party | mod | unknown |
/// exe_official | exe_unknown | exe_missing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Origin {
    pub code: String,
    /// The release ("LarpCity v1.3.0 (NVIDIA)", "v1.3.0").
    #[serde(default)]
    pub release: Option<String>,
    /// Native build stage ("C").
    #[serde(default)]
    pub stage: Option<String>,
    /// Kit folder of the native build ("etapa-C-xefg-xell") or package tag ("v3.0.2").
    #[serde(default)]
    pub folder: Option<String>,
    /// A product, mod or package title ("MFG Unlocker", "Menu").
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    /// Free text as a record wrote it (the kit's `origin`), shown as is.
    #[serde(default)]
    pub detail: Option<String>,
}

impl Origin {
    fn code(c: &str) -> Self {
        Origin { code: c.into(), ..Default::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CompFile {
    /// Relative to the LARP folder, forward slashes ("bin/dlss/nvngx_dlss.dll").
    pub path: String,
    pub name: String,
    pub state: CompState,
    #[serde(default)]
    pub bytes: Option<u64>,
    /// SHA-256 of the file on disk, upper case.
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    /// Size of the reference, when known (narrows the search for a local copy).
    #[serde(default)]
    pub expected_bytes: Option<u64>,
    /// From the PE version resource (FILEVERSION).
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub expected_version: Option<String>,
    #[serde(default)]
    pub source: Option<Source>,
    pub origin: Origin,
    /// The mod (or component) that put it there (title).
    #[serde(default)]
    pub owner: Option<String>,
    /// Its id (mod id), for the reinstall.
    #[serde(default)]
    pub owner_id: Option<String>,
    pub restore: RestoreVia,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CompPackage {
    /// "larp", "vcrt", "d3d12", "dlss", "streamline", "fsr", "xess", "mfg", "xemfg", "optiscaler", "mods".
    pub id: String,
    pub name: String,
    /// The folder to open, relative ("bin/dlss").
    pub folder: String,
    pub state: CompState,
    #[serde(default)]
    pub version: Option<String>,
    pub files: Vec<CompFile>,
    /// The upstream packages its files come from (the kit's validated catalog), with their status.
    #[serde(default)]
    pub releases: Vec<crate::compcat::Release>,
}

/// The last restore that can be undone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct UndoInfo {
    pub id: String,
    pub at: String,
    pub files: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ComponentsStatus {
    /// The release the official files are checked against ("LarpCity v1.3.0 (NVIDIA)"); None: no table.
    #[serde(default)]
    pub reference: Option<String>,
    /// BUILD.txt's first line.
    #[serde(default)]
    pub build_line: Option<String>,
    /// larp.exe: kind ("official", "native", "unknown", "missing"), version, stage, short hash.
    #[serde(default)]
    pub exe: Option<ExeInfo>,
    pub verified: usize,
    pub total: usize,
    pub missing: usize,
    pub different: usize,
    pub packages: Vec<CompPackage>,
    pub checked_at: String,
    /// The kit's profile on record ("7-intel-nativo").
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub undo: Option<UndoInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ExeInfo {
    pub kind: BuildKind,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub features: Option<String>,
    #[serde(default)]
    pub short: Option<String>,
}

// ------------------------------------------------------------------ references

/// What a file should be.
#[derive(Clone, Debug, PartialEq)]
pub struct Expect {
    pub sha256: String,
    pub version: Option<String>,
    pub bytes: Option<u64>,
    pub source: Source,
    pub origin: Origin,
    pub owner: Option<String>,
    pub owner_id: Option<String>,
    /// Missing counts as a problem (the release or a record says it is there). False: only checked when present.
    pub required: bool,
}

/// Every reference known for a LARP folder, by lower-case relative path ("bin/dlss/nvngx_dlss.dll").
#[derive(Clone, Debug, Default)]
pub struct Refs {
    pub reference: Option<String>,
    pub by_path: BTreeMap<String, Expect>,
    /// Known files by name, for a file in no record (XeSS manifest).
    pub by_name: HashMap<String, Vec<Expect>>,
    /// The path as its record spells it, by key (a missing file is shown with its own case).
    pub spelled: BTreeMap<String, String>,
    /// Configs compared by meaning, not bytes (the program rewrites them): key -> the kit's values
    /// of the keys that matter ((section, key, value), lower case).
    pub ini_keys: BTreeMap<String, Vec<(String, String, String)>>,
}

impl Refs {
    /// Adds `e` for `path` unless a stronger reference is already there (official first, then the order of calls).
    pub fn add(&mut self, path: &str, e: Expect) {
        let k = key(path);
        if k.is_empty() || !inside(path) {
            return;
        }
        match self.by_path.get(&k) {
            Some(old) if old.source == Source::Official || (old.required && !e.required) => {}
            _ => {
                self.spelled.insert(k.clone(), path.trim().replace('\\', "/"));
                self.by_path.insert(k, e);
            }
        }
    }
}

/// A manifest path as a map key: forward slashes, lower case, no leading "./" or slash.
pub fn key(p: &str) -> String {
    p.trim().replace('\\', "/").trim_start_matches("./").trim_start_matches('/').to_ascii_lowercase()
}

/// A record's path stays inside the LARP folder: relative, no `..`, no drive or stream (`:`).
/// A record (the kit's, a mod's, undo.json) is a file anyone can edit: nothing it names outside
/// the folder is ever written, deleted or shown as missing.
pub fn inside(p: &str) -> bool {
    let p = p.trim().replace('\\', "/");
    crate::update::safe_entry(p.trim_start_matches("./")).is_some()
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_json(p: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string)
}

fn expect(sha: &str, source: Source, origin: Origin, required: bool) -> Expect {
    Expect { sha256: sha.to_uppercase(), version: None, bytes: None, source, origin, owner: None, owner_id: None, required }
}

/// The official table, the third-party list, the kit's records and the mods' install records.
pub fn gather(root: &Path, kit: &Path, build_line: Option<&str>) -> Refs {
    let mut r = Refs::default();
    if let Some((name, table)) = official_for(build_line) {
        r.reference = Some(name.to_string());
        for f in table {
            r.add(
                f.path,
                Expect {
                    version: Some(f.version.into()),
                    bytes: Some(f.bytes),
                    ..expect(f.sha256, Source::Official, Origin { release: Some(name.into()), ..Origin::code("official") }, true)
                },
            );
        }
    }
    for (p, sha, v, product) in THIRD_PARTY {
        let o = Origin { name: Some((*product).into()), version: Some((*v).into()), ..Origin::code("third_party") };
        r.add(p, Expect { version: Some((*v).into()), ..expect(sha, Source::ThirdParty, o, false) });
    }
    // the kit's record of what it put in the LARP folder
    if let Some(st) = read_json(&kit.join("Backups").join("state.json")) {
        let mut items: Vec<(Value, bool)> = Vec::new();
        for v in st.get("added").and_then(Value::as_array).into_iter().flatten() {
            items.push((v.clone(), false));
        }
        // PlayStation controller support (duke.ps1 sdl3): bin\SDL3.dll from Runtimes\SDL3
        if let Some(x) = st.get("sdl3").filter(|x| x.is_object()) {
            items.push((x.clone(), false));
        }
        if let Some(o) = st.get("optiscaler") {
            for k in ["files", "active"] {
                for v in o.get(k).and_then(Value::as_array).into_iter().flatten() {
                    items.push((v.clone(), true));
                }
            }
        }
        for (v, opti) in items {
            let (Some(p), Some(sha)) = (s(&v, "path"), s(&v, "sha256")) else { continue };
            if !is_sha(&sha) {
                continue;
            }
            let o = Origin { detail: s(&v, "origin"), ..Origin::code("kit") };
            r.add(
                &p,
                Expect {
                    version: s(&v, "version"),
                    owner: opti.then(|| "OptiScaler".to_string()),
                    owner_id: opti.then(|| "optiscaler".to_string()),
                    ..expect(&sha, Source::Kit, o, true)
                },
            );
        }
    }
    // the kit's XeSS package: known files by name (a copy in bin\xess or bin\mfg\RTXMFG-XeSS)
    if let Some(m) = read_json(&kit.join("XeSS").join("MANIFEST.json")) {
        let tag = s(&m, "tag");
        for f in m.get("files").and_then(Value::as_array).into_iter().flatten() {
            let (Some(n), Some(sha)) = (s(f, "name"), s(f, "sha256")) else { continue };
            if is_sha(&sha) {
                let o = Origin { folder: tag.clone(), version: s(f, "version"), ..Origin::code("kit_xess") };
                let bytes = f.get("bytes").and_then(Value::as_u64);
                r.by_name.entry(n.to_ascii_lowercase()).or_default().push(Expect { version: s(f, "version"), bytes, ..expect(&sha, Source::Kit, o, false) });
            }
        }
    }
    // the kit's runtimes (Runtimes\<name>\manifest.json, SDL3 for PlayStation pads): their files by
    // path and hash, checked when present (the kit installs them on demand: never missing)
    if let Ok(rd) = std::fs::read_dir(kit.join("Runtimes")) {
        for e in rd.flatten() {
            let Some(m) = read_json(&e.path().join("manifest.json")) else { continue };
            let folder = format!("Runtimes\\{}", e.file_name().to_string_lossy());
            let title = s(&m, "title");
            let version = s(&m, "version");
            for f in m.get("files").and_then(Value::as_array).into_iter().flatten() {
                let (Some(p), Some(sha)) = (s(f, "path"), s(f, "sha256")) else { continue };
                if !is_sha(&sha) || f.get("install").and_then(Value::as_bool) == Some(false) {
                    continue;
                }
                let o = Origin { name: title.clone(), version: version.clone(), detail: Some(folder.clone()), ..Origin::code("kit") };
                r.add(&p, Expect { version: version.clone(), bytes: f.get("bytes").and_then(Value::as_u64), ..expect(&sha, Source::Kit, o, false) });
            }
        }
    }
    // kit-managed packages (OptiScaler of profile 9): their hashes, checked when present
    if let Ok(rd) = std::fs::read_dir(kit.join("Mods")) {
        for e in rd.flatten() {
            let Some(m) = read_json(&e.path().join("manifest.json")) else { continue };
            let Some(managed) = s(&m, "managedBy") else { continue };
            let id = e.file_name().to_string_lossy().into_owned();
            let title = s(&m, "title").unwrap_or_else(|| id.clone());
            let version = s(&m, "version");
            for f in m.get("files").and_then(Value::as_array).into_iter().flatten() {
                let (Some(p), Some(sha)) = (s(f, "path"), s(f, "sha256")) else { continue };
                if !is_sha(&sha) || f.get("install").and_then(Value::as_bool) == Some(false) {
                    continue;
                }
                let o = Origin { name: Some(title.clone()), detail: Some(managed.clone()), version: version.clone(), ..Origin::code("kit_managed") };
                r.add(
                    &p,
                    Expect {
                        version: s(f, "version").or_else(|| version.clone()),
                        bytes: f.get("bytes").and_then(Value::as_u64),
                        owner: Some(title.clone()),
                        owner_id: Some(id.clone()),
                        ..expect(&sha, Source::Kit, o, false)
                    },
                );
            }
        }
    }
    // installed mods (live records)
    if let Ok(rd) = std::fs::read_dir(root.join("Backups").join("mods")) {
        for e in rd.flatten() {
            let Some(rec) = read_json(&e.path().join("installed.json")) else { continue };
            if s(&rec, "status").as_deref() == Some("removed") {
                continue;
            }
            let id = s(&rec, "id").unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
            let title = s(&rec, "title").unwrap_or_else(|| id.clone());
            let version = s(&rec, "version");
            for f in rec.get("files").and_then(Value::as_array).into_iter().flatten() {
                if s(f, "action").as_deref() == Some("kept") {
                    continue;
                }
                let (Some(p), Some(sha)) = (s(f, "path"), s(f, "sha256")) else { continue };
                if !is_sha(&sha) || !is_runtime(&key(&p)) {
                    continue;
                }
                let o = Origin { name: Some(title.clone()), version: version.clone(), ..Origin::code("mod") };
                r.add(
                    &p,
                    Expect {
                        version: version.clone(),
                        bytes: f.get("bytes").and_then(Value::as_u64),
                        owner: Some(title.clone()),
                        owner_id: Some(id.clone()),
                        ..expect(&sha, Source::Mod, o, true)
                    },
                );
            }
        }
    }
    opti_ini_ref(&mut r, root, kit);
    r
}

// ------------------------------------------------------------------ configs by meaning

/// bin\OptiScaler.ini: OptiScaler rewrites it ("Key=value" becomes "Key = value", blank lines,
/// and its menu's Save settings), so its bytes drift while it still does what the kit set.
pub const OPTI_INI: &str = "bin/optiscaler.ini";

/// The keys of OptiScaler.ini that make profile 9 what it is (OptiScaler 0.9.5 source: Config.cpp
/// reads them; the menu's "Active" checkbox of Frame Generation (XeFG) is [FrameGen] Enabled itself,
/// menu_common.cpp, so Enabled=true is what makes frame generation start on).
pub const OPTI_KEYS: &[(&str, &str)] = &[
    ("upscalers", "dx12upscaler"),
    ("framegen", "enabled"),
    ("framegen", "fginput"),
    ("framegen", "fgoutput"),
    ("dlss", "enabled"),
    ("libraries", "optidllpath"),
];

/// An ini as (section, key) -> value, lower case and trimmed; comments (`;`, `#`) and blank lines out.
/// The first value of a key in a section wins (as CSimpleIni without multi-key reads it).
pub fn ini_values(text: &str) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    let mut sec = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with(';') || l.starts_with('#') {
            continue;
        }
        if let Some(rest) = l.strip_prefix('[') {
            sec = rest.trim_end_matches(']').trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        out.entry((sec.clone(), k.trim().to_ascii_lowercase())).or_insert_with(|| v.trim().to_ascii_lowercase());
    }
    out
}

/// The kit's values of `OPTI_KEYS` in its own ini text.
pub fn opti_keys_of(text: &str) -> Vec<(String, String, String)> {
    let v = ini_values(text);
    OPTI_KEYS
        .iter()
        .filter_map(|(s, k)| v.get(&(s.to_string(), k.to_string())).map(|x| (s.to_string(), k.to_string(), x.clone())))
        .collect()
}

/// Does `text` still say what the kit's ini says for every key that matters?
pub fn ini_means_same(text: &str, want: &[(String, String, String)]) -> bool {
    let v = ini_values(text);
    !want.is_empty() && want.iter().all(|(s, k, x)| v.get(&(s.clone(), k.clone())) == Some(x))
}

/// The kit's reference for bin\OptiScaler.ini: its source in the kit (or the copy in bin\optiscaler),
/// read only when its SHA-256 is the one the record names.
fn opti_ini_ref(r: &mut Refs, root: &Path, kit: &Path) {
    let Some(e) = r.by_path.get(OPTI_INI) else { return };
    if e.source != Source::Kit {
        return;
    }
    let want = e.sha256.clone();
    let cands = [kit.join("Mods").join("optiscaler").join("bin").join("optiscaler").join("OptiScaler.ini"), root.join("bin").join("optiscaler").join("OptiScaler.ini")];
    for c in cands {
        let Ok(b) = std::fs::read(&c) else { continue };
        if !sha_of(&b).eq_ignore_ascii_case(&want) {
            continue;
        }
        let keys = opti_keys_of(&String::from_utf8_lossy(&b));
        if !keys.is_empty() {
            r.ini_keys.insert(OPTI_INI.to_string(), keys);
            return;
        }
    }
}

// ------------------------------------------------------------------ which files

/// A file this screen looks at: a DLL, ASI or EXE (configs and logs are not runtimes).
fn is_runtime(k: &str) -> bool {
    k.ends_with(".dll") || k.ends_with(".asi") || k.ends_with(".exe")
}

/// The folders scanned for runtimes (relative), and whether below them too.
const SCAN: &[(&str, bool)] = &[
    ("bin", false),
    ("bin/D3D12", false),
    ("bin/dlss", false),
    ("bin/streamline", false),
    ("bin/fsr", false),
    ("bin/xess", false),
    ("bin/mfg", true),
    ("bin/optiscaler", false),
    ("bin/plugins", false),
    ("mods", false),
];

fn scan_dir(root: &Path, rel: &str, deep: bool, out: &mut BTreeMap<String, String>) {
    let Ok(rd) = std::fs::read_dir(root.join(rel)) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let child = format!("{rel}/{name}");
        if ft.is_dir() {
            if deep {
                scan_dir(root, &child, true, out);
            }
        } else if ft.is_file() && is_runtime(&name.to_ascii_lowercase()) {
            out.insert(key(&child), child);
        }
    }
}

/// Runtimes present in the LARP folder: lower-case key -> relative path as on disk.
pub fn present(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (rel, deep) in SCAN {
        scan_dir(root, rel, *deep, &mut out);
    }
    out
}

/// The game's exe by its lower-case key: bin/shield.exe, or bin/larp.exe of an older folder.
fn is_exe_key(k: &str) -> bool {
    k.strip_prefix("bin/").is_some_and(larp::is_game_exe)
}

/// The package a file belongs to (by its lower-case key and owner id).
pub fn package_of(k: &str, owner_id: Option<&str>) -> &'static str {
    if owner_id == Some("optiscaler") || k.starts_with("bin/optiscaler/") {
        return "optiscaler";
    }
    if is_exe_key(k) {
        return "larp";
    }
    match k {
        "bin/sdl3.dll" => return "sdl3",
        "bin/msvcp140.dll" | "bin/vcruntime140.dll" | "bin/vcruntime140_1.dll" => return "vcrt",
        _ => {}
    }
    let pre: &[(&str, &str)] = &[
        ("bin/d3d12/", "d3d12"),
        ("bin/dlss/", "dlss"),
        ("bin/streamline/", "streamline"),
        ("bin/fsr/", "fsr"),
        ("bin/xess/", "xess"),
        ("bin/mfg/rtxmfg-xess/", "xemfg"),
        ("bin/mfg/", "mfg"),
    ];
    pre.iter().find(|(p, _)| k.starts_with(p)).map(|(_, id)| *id).unwrap_or("mods")
}

/// Package ids in screen order, with name and folder.
pub const PACKAGES: &[(&str, &str, &str)] = &[
    ("larp", "shield.exe", "bin"),
    ("d3d12", "D3D12 Agility SDK", "bin/D3D12"),
    ("vcrt", "Visual C++ Runtime", "bin"),
    ("dlss", "NVIDIA DLSS", "bin/dlss"),
    ("streamline", "NVIDIA Streamline", "bin/streamline"),
    ("fsr", "AMD FidelityFX (FSR)", "bin/fsr"),
    ("xess", "Intel XeSS / XeLL", "bin/xess"),
    ("mfg", "MFG Unlocker", "bin/mfg"),
    ("xemfg", "XeMFG (XeSS-FG + XeLL)", "bin/mfg/RTXMFG-XeSS"),
    ("optiscaler", "OptiScaler", "bin/optiscaler"),
    ("sdl3", "SDL3 (controle PlayStation)", "bin"),
    ("mods", "Mods", "mods"),
];

/// The flow for a file without a local copy: the kit's bin\xess files come with the native build,
/// the rest of the kit's with the profile.
fn restore_of(src: Option<Source>, k: &str) -> RestoreVia {
    match src {
        Some(Source::Official) => RestoreVia::OfficialRelease,
        Some(Source::Native) => RestoreVia::NativeBuild,
        Some(Source::Kit) if k.starts_with("bin/xess/") => RestoreVia::NativeBuild,
        Some(Source::Kit) => RestoreVia::KitProfile,
        Some(Source::Mod) => RestoreVia::Mod,
        Some(Source::ThirdParty) => RestoreVia::None,
        None if is_exe_key(k) => RestoreVia::OfficialRelease,
        None => RestoreVia::None,
    }
}

// ------------------------------------------------------------------ classification

/// What is on disk for one file.
#[derive(Clone, Debug, PartialEq)]
pub struct OnDisk {
    pub bytes: u64,
    pub sha256: String,
    pub version: Option<String>,
}

/// The state of one file from what is on disk and its reference.
pub fn classify(disk: Option<&OnDisk>, exp: Option<&Expect>) -> Option<CompState> {
    match (disk, exp) {
        (None, Some(e)) if e.required => Some(CompState::Missing),
        (None, _) => None,
        (Some(d), Some(e)) if d.sha256.eq_ignore_ascii_case(&e.sha256) => {
            Some(if e.source == Source::Mod { CompState::Extra } else { CompState::Verified })
        }
        (Some(_), Some(_)) => Some(CompState::Different),
        (Some(_), None) => Some(CompState::Unverified),
    }
}

/// The inventory of `root` from `refs` and a reader of each present file (path -> on disk; tests give fakes).
/// `exe` is the game exe's own line (from `build_id`), which replaces the table lookup for that file.
pub fn inventory(root: &Path, refs: &Refs, exe: Option<CompFile>, read: &dyn Fn(&Path) -> Option<OnDisk>) -> ComponentsStatus {
    let on_disk = present(root);
    let mut keys: Vec<String> = on_disk.keys().cloned().collect();
    for (k, e) in &refs.by_path {
        if e.required && !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    let mut groups: BTreeMap<&'static str, Vec<CompFile>> = BTreeMap::new();
    if let Some(f) = exe {
        groups.entry("larp").or_default().push(f);
    }
    for k in keys {
        if is_exe_key(&k) {
            continue;
        }
        let shown = on_disk.get(&k).cloned().or_else(|| refs.spelled.get(&k).cloned()).unwrap_or_else(|| shown_of(&k));
        // the scan lists runtimes only (.dll/.asi/.exe): a recorded file of another kind (OptiScaler.ini,
        // fakenvapi.ini) is looked up by its own path, or it would show as missing while it is there
        let here = on_disk.contains_key(&k) || root.join(&shown).is_file();
        let disk = here.then(|| read(&root.join(&shown))).flatten();
        let mut exp = refs.by_path.get(&k).cloned();
        // no record: a known XeSS/XeLL file by name and hash
        if exp.is_none() {
            if let Some(d) = &disk {
                let name = k.rsplit('/').next().unwrap_or(&k);
                exp = refs.by_name.get(name).and_then(|l| l.iter().find(|e| e.sha256.eq_ignore_ascii_case(&d.sha256))).cloned();
            }
        }
        let Some(mut state) = classify(disk.as_ref(), exp.as_ref()) else { continue };
        // a config the program rewrites: by meaning (the keys the kit sets), never "different"
        if state == CompState::Different && exp.as_ref().is_some_and(|e| e.source == Source::Kit) && k == OPTI_INI {
            let same = refs.ini_keys.get(&k).is_some_and(|want| std::fs::read(root.join(&shown)).is_ok_and(|b| ini_means_same(&String::from_utf8_lossy(&b), want)));
            state = if same { CompState::Verified } else { CompState::Tuned };
        }
        let pkg = package_of(&k, exp.as_ref().and_then(|e| e.owner_id.as_deref()));
        let name = shown.rsplit('/').next().unwrap_or(&shown).to_string();
        groups.entry(pkg).or_default().push(CompFile {
            path: shown.clone(),
            name,
            state,
            bytes: disk.as_ref().map(|d| d.bytes),
            sha256: disk.as_ref().map(|d| d.sha256.to_uppercase()),
            expected_sha256: exp.as_ref().map(|e| e.sha256.to_uppercase()),
            expected_bytes: exp.as_ref().and_then(|e| e.bytes),
            version: disk.as_ref().and_then(|d| d.version.clone()),
            expected_version: exp.as_ref().and_then(|e| e.version.clone()),
            source: exp.as_ref().map(|e| e.source),
            origin: exp.as_ref().map(|e| e.origin.clone()).unwrap_or_else(|| Origin::code("unknown")),
            owner: exp.as_ref().and_then(|e| e.owner.clone()),
            owner_id: exp.as_ref().and_then(|e| e.owner_id.clone()),
            restore: restore_of(exp.as_ref().map(|e| e.source), &k),
        });
    }
    let mut packages = Vec::new();
    for (id, name, folder) in PACKAGES {
        let Some(mut files) = groups.remove(id) else { continue };
        files.sort_by_key(|f| f.path.to_ascii_lowercase());
        let state = files.iter().map(|f| f.state).max().unwrap_or(CompState::Verified);
        let version = files.iter().find_map(|f| f.version.clone().or_else(|| f.expected_version.clone()));
        packages.push(CompPackage { id: (*id).into(), name: (*name).into(), folder: (*folder).into(), state, version, files, releases: Vec::new() });
    }
    let (mut verified, mut total, mut missing, mut different) = (0, 0, 0, 0);
    for f in packages.iter().flat_map(|p| p.files.iter()) {
        total += 1;
        match f.state {
            CompState::Verified | CompState::Extra => verified += 1,
            CompState::Missing => missing += 1,
            CompState::Different => different += 1,
            CompState::Unverified | CompState::Tuned => {}
        }
    }
    ComponentsStatus {
        reference: refs.reference.clone(),
        verified,
        total,
        missing,
        different,
        packages,
        checked_at: now_iso(),
        ..Default::default()
    }
}

pub(crate) fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// The relative path of a missing file as its reference spells it (the official table keeps the case).
fn shown_of(k: &str) -> String {
    OFFICIAL_V130
        .iter()
        .map(|f| f.path)
        .chain(THIRD_PARTY.iter().map(|t| t.0))
        .find(|p| key(p) == k)
        .map(str::to_string)
        .unwrap_or_else(|| k.to_string())
}

/// larp.exe's line: official, the kit's native build, unknown or missing. `official_sha`: the
/// official exe of this release (BUILD.txt's declared hash or the known table), what an unknown or
/// missing exe is put back to.
pub fn exe_file(id: &build_id::BuildIdentity, disk: Option<&OnDisk>, manifests: &[(String, larp::NativeBuild)], official_sha: Option<&str>) -> CompFile {
    let official = official_sha.map(str::to_uppercase);
    let (state, source, origin, expected) = match id.kind {
        BuildKind::Official => (CompState::Verified, Some(Source::Official), Origin { release: id.version.clone(), ..Origin::code("exe_official") }, id.sha256.clone()),
        BuildKind::Native => {
            let m = manifests.iter().find(|(_, m)| id.sha256.as_deref().is_some_and(|s| m.is_exe(s)));
            let o = Origin { stage: id.stage.clone(), folder: m.map(|(f, _)| f.clone()), release: id.version.clone(), ..Origin::code("native") };
            (CompState::Verified, Some(Source::Native), o, id.sha256.clone())
        }
        BuildKind::Unknown => (CompState::Different, official.as_ref().map(|_| Source::Official), Origin { release: id.build_txt.clone(), ..Origin::code("exe_unknown") }, official.clone()),
        BuildKind::Missing => (CompState::Missing, Some(Source::Official), Origin::code("exe_missing"), official.clone()),
    };
    CompFile {
        path: format!("bin/{}", larp::GAME_EXE),
        name: larp::GAME_EXE.into(),
        state,
        bytes: disk.map(|d| d.bytes),
        sha256: id.sha256.clone().or_else(|| disk.map(|d| d.sha256.to_uppercase())),
        expected_sha256: expected,
        expected_bytes: None,
        version: id.version.clone(),
        expected_version: None,
        source,
        origin,
        owner: None,
        owner_id: None,
        restore: if id.kind == BuildKind::Native { RestoreVia::NativeBuild } else { RestoreVia::OfficialRelease },
    }
}

// ------------------------------------------------------------------ reading files

/// The FILEVERSION of a PE file's VS_VERSIONINFO ("310.9.16.0"), read from its resource section only.
pub fn pe_version(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let mut head = vec![0u8; 4096.min(len as usize)];
    f.read_exact(&mut head).ok()?;
    let u16_at = |b: &[u8], o: usize| b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |b: &[u8], o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if head.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(&head, 0x3C)? as usize;
    if head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let nsec = u16_at(&head, pe + 6)? as usize;
    let opt_size = u16_at(&head, pe + 20)? as usize;
    let opt = pe + 24;
    let dd = match u16_at(&head, opt)? {
        0x10b => opt + 96,
        0x20b => opt + 112,
        _ => return None,
    };
    let need = opt + opt_size + nsec * 40;
    if need > head.len() {
        if need as u64 > len || need > 1 << 20 {
            return None;
        }
        head.resize(need, 0);
        f.seek(SeekFrom::Start(0)).ok()?;
        f.read_exact(&mut head).ok()?;
    }
    let res_rva = u32_at(&head, dd + 16)?;
    let res_size = u32_at(&head, dd + 20)?;
    if res_rva == 0 || res_size == 0 {
        return None;
    }
    let sec = (0..nsec).map(|i| opt + opt_size + i * 40).find(|&s| {
        let (va, vs, raw) = (u32_at(&head, s + 12).unwrap_or(0), u32_at(&head, s + 8).unwrap_or(0), u32_at(&head, s + 16).unwrap_or(0));
        res_rva >= va && (res_rva as u64) < va as u64 + vs.max(raw) as u64
    })?;
    let (va, raw_ptr, raw_size) = (u32_at(&head, sec + 12)?, u32_at(&head, sec + 20)?, u32_at(&head, sec + 16)?);
    let start = raw_ptr as u64 + (res_rva - va) as u64;
    let size = (res_size.min(raw_size.saturating_sub(res_rva - va)) as u64).min(32 << 20).min(len.saturating_sub(start));
    let mut res = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(start)).ok()?;
    f.read_exact(&mut res).ok()?;
    version_in_resources(&res, res_rva)
}

/// The VS_FIXEDFILEINFO under RT_VERSION in a resource section (`res`, which starts at RVA `base`).
pub fn version_in_resources(res: &[u8], base: u32) -> Option<String> {
    let u16_at = |o: usize| res.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |o: usize| res.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    // the entries of the directory at `dir`: (id or name, offset, is a subdirectory)
    let entries = |dir: usize| -> Vec<(u32, u32, bool)> {
        let n = u16_at(dir + 12).unwrap_or(0) as usize + u16_at(dir + 14).unwrap_or(0) as usize;
        (0..n.min(4096))
            .filter_map(|i| {
                let e = dir + 16 + i * 8;
                let (id, off) = (u32_at(e)?, u32_at(e + 4)?);
                Some((id, off & 0x7FFF_FFFF, off & 0x8000_0000 != 0))
            })
            .collect()
    };
    let (_, l2, sub) = entries(0).into_iter().find(|(id, _, _)| *id == 16)?;
    if !sub {
        return None;
    }
    let (_, l3, sub) = *entries(l2 as usize).first()?;
    if !sub {
        return None;
    }
    let (_, data, sub) = *entries(l3 as usize).first()?;
    if sub {
        return None;
    }
    let rva = u32_at(data as usize)?;
    let size = u32_at(data as usize + 4)? as usize;
    let at = rva.checked_sub(base)? as usize;
    let blob = res.get(at..at + size.min(res.len().saturating_sub(at)))?;
    let sig = 0xFEEF_04BDu32.to_le_bytes();
    let pos = blob.windows(4).position(|w| w == sig)?;
    let r = |o: usize| blob.get(pos + o..pos + o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let (ms, ls) = (r(8)?, r(12)?);
    Some(format!("{}.{}.{}.{}", ms >> 16, ms & 0xFFFF, ls >> 16, ls & 0xFFFF))
}

type VerKey = (u64, Option<SystemTime>);
type VerMap = HashMap<PathBuf, (VerKey, Option<String>)>;
static VERSIONS: Mutex<Option<VerMap>> = Mutex::new(None);

/// The PE version of `p`, kept by size and modification time (like the hashes).
fn version_cached(p: &Path) -> Option<String> {
    let md = std::fs::metadata(p).ok()?;
    let k: VerKey = (md.len(), md.modified().ok());
    if let Some((kk, v)) = VERSIONS.lock().ok()?.get_or_insert_with(HashMap::new).get(p) {
        if *kk == k && k.1.is_some() {
            return v.clone();
        }
    }
    let v = pe_version(p);
    if let Ok(mut g) = VERSIONS.lock() {
        g.get_or_insert_with(HashMap::new).insert(p.to_path_buf(), (k, v.clone()));
    }
    v
}

/// What is on disk at `p`: size, SHA-256 (cached by size and time) and version.
pub fn read_disk(p: &Path) -> Option<OnDisk> {
    let md = std::fs::metadata(p).ok()?;
    let sha = build_id::sha_cached(p).ok()?;
    Some(OnDisk { bytes: md.len(), sha256: sha.to_uppercase(), version: version_cached(p) })
}

/// The official larp.exe hash of this folder's release: BUILD.txt's declared hash, else the known table.
fn official_exe_sha(l: &Larp, line: Option<&str>) -> Option<String> {
    let txt = std::fs::read_to_string(l.root.join("BUILD.txt")).ok();
    if let Some(d) = txt.as_deref().and_then(build_id::declared_sha) {
        return Some(d);
    }
    let v = line.and_then(larp::version_of)?;
    build_id::known_all().official.into_iter().find(|o| o.version.as_deref() == Some(v.as_str())).map(|o| o.sha256.to_uppercase())
}

/// The whole inventory of a LARP folder. Read only.
pub fn status(l: &Larp) -> ComponentsStatus {
    let line = larp::build_line(l);
    let refs = gather(&l.root, &l.kit(), line.as_deref());
    let id = build_id::identify(l);
    let manifests = larp::native_manifests_for(l);
    let exe_disk = read_disk(&l.exe());
    let mut exe = exe_file(&id, exe_disk.as_ref(), &manifests, official_exe_sha(l, line.as_deref()).as_deref());
    // the name on disk: larp.exe in a folder of 0.6.1 or before
    exe.name = l.exe_name();
    exe.path = format!("bin/{}", exe.name);
    let mut st = inventory(&l.root, &refs, Some(exe), &read_disk);
    st.exe = Some(ExeInfo { kind: id.kind, version: id.version.clone(), stage: id.stage.clone(), features: id.features.clone(), short: id.short.clone() });
    st.build_line = line;
    st.profile = read_json(&l.kit().join("Backups").join("state.json")).and_then(|v| s(&v, "profile"));
    st.undo = last_undo(&l.root);
    crate::compcat::attach(&mut st, &l.kit());
    st
}

/// A package folder the screen may open: one of [`PACKAGES`], inside the LARP folder.
pub fn folder_path(l: &Larp, folder: &str) -> Result<PathBuf, String> {
    let ok = PACKAGES.iter().any(|(_, _, f)| *f == folder);
    if !ok {
        return Err("Pasta de componente inválida.".into());
    }
    let p = l.root.join(folder.replace('/', "\\"));
    if !p.is_dir() {
        return Err(format!("A pasta {folder} não existe na pasta do jogo."));
    }
    Ok(p)
}

// ------------------------------------------------------------------ local copies

/// Where a byte-identical copy was found; `kind` is what the screen names ("kit", "larp_backup",
/// "update_cache", "vault"), never the absolute path.
#[derive(Clone, Debug, PartialEq)]
pub enum LocalCopy {
    File(PathBuf),
    /// A file inside a zip (a release kept by the launcher): zip path, entry name.
    Zip(PathBuf, String),
}

/// The folders searched for a copy, with their kind: the kit (packages and its backups), the LARP's
/// backups, the launcher's update cache, the vault. Never the LARP's own runtime folders.
pub fn local_roots(l: &Larp) -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![("kit", l.kit()), ("larp_backup", l.root.join("Backups")), ("update_cache", crate::update::updates_dir())];
    let (vault, _) = crate::vault::locate(&crate::prefs::load());
    v.push(("vault", vault));
    v
}

const SKIP_DIRS: &[&str] = &["target", ".git", "node_modules", "$recycle.bin"];
const MAX_VISIT: usize = 200_000;

/// The first copy of `name` (size `bytes` when known) whose SHA-256 is `sha`, in `roots`.
pub fn find_local(roots: &[(&'static str, PathBuf)], name: &str, bytes: Option<u64>, sha: &str) -> Option<(&'static str, LocalCopy)> {
    let name = name.to_ascii_lowercase();
    let mut visited = 0usize;
    for (kind, root) in roots {
        let mut stack = vec![(root.clone(), 0u32)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                visited += 1;
                if visited > MAX_VISIT {
                    return None;
                }
                let Ok(ft) = e.file_type() else { continue };
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                let p = e.path();
                if ft.is_dir() {
                    if depth < 10 && !SKIP_DIRS.contains(&n.as_str()) {
                        stack.push((p, depth + 1));
                    }
                } else if ft.is_file() && n == name {
                    let size_ok = bytes.is_none_or(|b| e.metadata().is_ok_and(|m| m.len() == b));
                    if size_ok && larp::sha256_file(&p).is_ok_and(|h| h.eq_ignore_ascii_case(sha)) {
                        return Some((kind, LocalCopy::File(p)));
                    }
                } else if ft.is_file() && n.ends_with(".zip") {
                    if let Some(entry) = zip_entry(&p, &name, bytes, sha) {
                        return Some((kind, LocalCopy::Zip(p, entry)));
                    }
                }
            }
        }
    }
    None
}

fn zip_entry(zip: &Path, name: &str, bytes: Option<u64>, sha: &str) -> Option<String> {
    let mut a = zip::ZipArchive::new(std::fs::File::open(zip).ok()?).ok()?;
    let names: Vec<String> = a.file_names().map(str::to_string).collect();
    for n in names {
        let base = n.rsplit(['/', '\\']).next().unwrap_or(&n).to_ascii_lowercase();
        if base != name {
            continue;
        }
        let Ok(mut f) = a.by_name(&n) else { continue };
        if bytes.is_some_and(|b| f.size() != b) || f.size() > 512 << 20 {
            continue;
        }
        let mut buf = Vec::with_capacity(f.size() as usize);
        if f.read_to_end(&mut buf).is_ok() && sha_of(&buf).eq_ignore_ascii_case(sha) {
            return Some(n);
        }
    }
    None
}

fn sha_of(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    larp::hex(&Sha256::digest(b))
}

fn copy_bytes(c: &LocalCopy) -> Result<Vec<u8>, String> {
    match c {
        LocalCopy::File(p) => std::fs::read(p).map_err(|e| format!("não consegui ler a cópia: {e}")),
        LocalCopy::Zip(z, n) => {
            let mut a = zip::ZipArchive::new(std::fs::File::open(z).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let mut f = a.by_name(n).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            Ok(buf)
        }
    }
}

/// Writes `bytes` over `target` only when they hash to `sha`: beside it first, then renamed over it,
/// then read back and checked again.
pub fn put_verified(target: &Path, bytes: &[u8], sha: &str) -> Result<(), String> {
    if !sha_of(bytes).eq_ignore_ascii_case(sha) {
        return Err("a cópia não confere com o SHA-256 esperado".into());
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("não consegui criar a pasta: {e}"))?;
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = target.with_file_name(format!("{name}.shieldsix-restore.tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("não consegui gravar: {e}")
    })?;
    if !larp::sha256_file(&tmp).is_ok_and(|h| h.eq_ignore_ascii_case(sha)) {
        let _ = std::fs::remove_file(&tmp);
        return Err("o arquivo gravado não confere com o SHA-256 esperado".into());
    }
    std::fs::rename(&tmp, target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("não consegui trocar o arquivo (em uso?): {e}")
    })?;
    if !larp::sha256_file(target).is_ok_and(|h| h.eq_ignore_ascii_case(sha)) {
        return Err("depois de trocar, o arquivo não confere com o SHA-256 esperado".into());
    }
    Ok(())
}

// ------------------------------------------------------------------ restore plan

/// What a restore of one file would do.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Copy a byte-identical file already on this PC.
    LocalCopy,
    /// Apply the recorded profile again.
    Profile,
    /// Install the native build again with the recorded profile.
    Native,
    /// Install the mod again.
    Mod,
    /// Nothing here can do it (`restore` says where).
    None,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlanItem {
    pub path: String,
    pub state: CompState,
    pub action: Action,
    /// Local copy: where it was found ("kit", "larp_backup", "update_cache", "vault").
    #[serde(default)]
    pub from: Option<String>,
    /// Profile id, or mod id.
    #[serde(default)]
    pub target: Option<String>,
    pub restore: RestoreVia,
    #[serde(default)]
    pub expected_sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    /// The game is open: nothing can be written now.
    pub game_running: bool,
    /// Another kit action holds the lock.
    pub busy: bool,
}

/// The files of `st` named in `paths` (or every bad one when empty) that need a restore.
fn targets<'a>(st: &'a ComponentsStatus, paths: &[String]) -> Vec<&'a CompFile> {
    let want: Vec<String> = paths.iter().map(|p| key(p)).collect();
    st.packages
        .iter()
        .flat_map(|p| p.files.iter())
        .filter(|f| matches!(f.state, CompState::Missing | CompState::Different) || (f.state == CompState::Tuned && !paths.is_empty()))
        .filter(|f| inside(&f.path))
        .filter(|f| want.is_empty() || want.contains(&key(&f.path)))
        .collect()
}

/// For each file: a local copy first, else the flow its source has, else nothing.
pub fn plan_in(st: &ComponentsStatus, paths: &[String], roots: &[(&'static str, PathBuf)]) -> Vec<PlanItem> {
    targets(st, paths)
        .into_iter()
        .map(|f| {
            let mut it = PlanItem { path: f.path.clone(), state: f.state, action: Action::None, from: None, target: None, restore: f.restore, expected_sha256: f.expected_sha256.clone() };
            if let Some(sha) = &f.expected_sha256 {
                if let Some((kind, _)) = find_local(roots, &f.name, f.expected_bytes, sha) {
                    it.action = Action::LocalCopy;
                    it.from = Some(kind.into());
                    return it;
                }
            }
            match f.restore {
                RestoreVia::KitProfile if st.profile.is_some() => {
                    it.action = Action::Profile;
                    it.target = st.profile.clone();
                }
                RestoreVia::NativeBuild if st.profile.is_some() => {
                    it.action = Action::Native;
                    it.target = st.profile.clone();
                }
                RestoreVia::Mod if f.owner_id.is_some() => {
                    it.action = Action::Mod;
                    it.target = f.owner_id.clone();
                }
                _ => {}
            }
            it
        })
        .collect()
}

// ------------------------------------------------------------------ restore and undo

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UndoEntry {
    pub path: String,
    /// The file existed before the restore (its copy is in `files\`).
    pub had: bool,
    #[serde(default)]
    pub before_sha256: Option<String>,
    #[serde(default)]
    pub after_sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct UndoRecord {
    pub id: String,
    pub at: String,
    pub entries: Vec<UndoEntry>,
    #[serde(default)]
    pub undone: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RestoreItem {
    pub path: String,
    pub ok: bool,
    pub action: Action,
    /// "restored", "still_different", "failed", "no_source", "changed_since", "undone".
    pub code: String,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct RestoreReport {
    pub ok: bool,
    pub items: Vec<RestoreItem>,
    /// The restore that can be undone (None: nothing was written).
    #[serde(default)]
    pub undo_id: Option<String>,
    /// Refused before touching anything: "game_running", "busy", "nothing".
    #[serde(default)]
    pub refused: Option<String>,
    /// Output of the flows run (profile, native build, mod).
    #[serde(default)]
    pub output: String,
}

pub(crate) fn comp_backups(root: &Path) -> PathBuf {
    root.join("Backups").join("components")
}

fn valid_undo_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The latest restore not undone yet.
pub fn last_undo(root: &Path) -> Option<UndoInfo> {
    let rd = std::fs::read_dir(comp_backups(root)).ok()?;
    let mut ids: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| valid_undo_id(n)).collect();
    ids.sort();
    let id = ids.pop()?;
    let rec: UndoRecord = serde_json::from_value(read_json(&comp_backups(root).join(&id).join("undo.json"))?).ok()?;
    (!rec.undone && !rec.entries.is_empty()).then(|| UndoInfo { id: rec.id, at: rec.at, files: rec.entries.into_iter().map(|e| e.path).collect() })
}

pub(crate) fn write_undo(dir: &Path, rec: &UndoRecord) -> Result<(), String> {
    let t = serde_json::to_string_pretty(rec).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&dir.join("undo.json"), t.as_bytes())
}

/// Copies each of `rels` that exists into `dir\files\<rel>` (hash checked) and returns the entries.
pub(crate) fn backup_first(root: &Path, dir: &Path, rels: &[String]) -> Result<Vec<UndoEntry>, String> {
    let mut out = Vec::new();
    for rel in rels {
        let src = root.join(rel);
        let had = src.is_file();
        let mut before = None;
        if had {
            let sha = larp::sha256_file(&src).map_err(|e| format!("não consegui ler {rel}: {e}"))?;
            let dst = dir.join("files").join(rel);
            std::fs::create_dir_all(dst.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
            std::fs::copy(&src, &dst).map_err(|e| format!("não consegui guardar a cópia de {rel}: {e}"))?;
            if !larp::sha256_file(&dst).is_ok_and(|h| h.eq_ignore_ascii_case(&sha)) {
                return Err(format!("a cópia de segurança de {rel} não confere"));
            }
            before = Some(sha.to_uppercase());
        }
        out.push(UndoEntry { path: rel.clone(), had, before_sha256: before, after_sha256: None });
    }
    Ok(out)
}

/// Runs a flow for a restore (profile, native build, mod): (action, target id) -> output, or the error.
pub type Delegate<'a> = dyn Fn(Action, &str) -> Result<String, String> + 'a;

/// The game and the kit's lock, as a restore sees them (the tests give fakes).
pub trait Gate {
    fn running(&self) -> bool;
    /// The kit's lock, held while the value lives; None: another action holds it.
    fn hold(&self) -> Option<Box<dyn std::any::Any>>;
}

/// The real game state and kit lock.
pub struct RealGate;

impl Gate for RealGate {
    fn running(&self) -> bool {
        crate::kit::game_running()
    }
    fn hold(&self) -> Option<Box<dyn std::any::Any>> {
        crate::kit::hold_patient().map(|h| Box::new(h) as Box<dyn std::any::Any>)
    }
}

/// The restore of `paths` (every bad file when empty) in `root`, from `st`. The game open: refused,
/// nothing touched. The backups and the local copies are written under the kit's lock, with the game
/// checked again once it is held (as the options' writes); the lock is let go before the other flows,
/// which run through `delegate` (each takes it itself), once per target. `id` names the backup
/// folder. Each file is checked by hash after.
pub fn restore_in(root: &Path, st: &ComponentsStatus, paths: &[String], roots: &[(&'static str, PathBuf)], gate: &dyn Gate, id: &str, delegate: &Delegate) -> RestoreReport {
    let mut rep = RestoreReport::default();
    if gate.running() {
        rep.refused = Some("game_running".into());
        return rep;
    }
    let files: Vec<&CompFile> = targets(st, paths);
    let plan = plan_in(st, paths, roots);
    let todo: Vec<&PlanItem> = plan.iter().filter(|p| p.action != Action::None).collect();
    for p in plan.iter().filter(|p| p.action == Action::None) {
        rep.items.push(RestoreItem { path: p.path.clone(), ok: false, action: Action::None, code: "no_source".into(), detail: None });
    }
    if todo.is_empty() {
        rep.refused = Some("nothing".into());
        return rep;
    }
    let Some(held) = gate.hold() else {
        rep.items.clear();
        rep.refused = Some("busy".into());
        return rep;
    };
    // a start that took the lock first has the game running by the time it lets go
    if gate.running() {
        rep.items.clear();
        rep.refused = Some("game_running".into());
        return rep;
    }
    let dir = comp_backups(root).join(id);
    let rels: Vec<String> = todo.iter().map(|p| p.path.clone()).collect();
    let mut entries = match backup_first(root, &dir, &rels) {
        Ok(e) => e,
        Err(e) => {
            rep.items.extend(todo.iter().map(|p| RestoreItem { path: p.path.clone(), ok: false, action: p.action, code: "failed".into(), detail: Some(e.clone()) }));
            return rep;
        }
    };
    let mut rec = UndoRecord { id: id.into(), at: now_iso(), entries: entries.clone(), undone: false };
    if let Err(e) = write_undo(&dir, &rec) {
        rep.items.extend(todo.iter().map(|p| RestoreItem { path: p.path.clone(), ok: false, action: p.action, code: "failed".into(), detail: Some(e.clone()) }));
        return rep;
    }
    let mut errs: HashMap<String, String> = HashMap::new();
    // 1. byte-identical copies
    for p in todo.iter().filter(|p| p.action == Action::LocalCopy) {
        let f = files.iter().find(|f| f.path == p.path);
        let sha = p.expected_sha256.clone().unwrap_or_default();
        let r = f
            .and_then(|f| find_local(roots, &f.name, f.expected_bytes, &sha))
            .ok_or_else(|| "a cópia sumiu".to_string())
            .and_then(|(_, c)| copy_bytes(&c))
            .and_then(|b| put_verified(&root.join(&p.path), &b, &sha));
        if let Err(e) = r {
            errs.insert(p.path.clone(), e);
        }
    }
    // the flows take the kit's lock themselves
    drop(held);
    // 2. the flows, once per (action, target)
    let mut ran: Vec<(Action, String)> = Vec::new();
    for p in todo.iter().filter(|p| p.action != Action::LocalCopy) {
        let t = p.target.clone().unwrap_or_default();
        if ran.contains(&(p.action, t.clone())) {
            continue;
        }
        ran.push((p.action, t.clone()));
        match delegate(p.action, &t) {
            Ok(out) => rep.output.push_str(&out),
            Err(e) => {
                for q in todo.iter().filter(|q| q.action == p.action && q.target.as_deref() == Some(t.as_str())) {
                    errs.insert(q.path.clone(), e.clone());
                }
            }
        }
    }
    // 3. every file checked by hash
    for (p, e) in todo.iter().zip(entries.iter_mut()) {
        let now = larp::sha256_file(&root.join(&p.path)).ok().map(|h| h.to_uppercase());
        e.after_sha256 = now.clone();
        let ok = now.is_some() && now == p.expected_sha256.as_ref().map(|s| s.to_uppercase());
        let code = if ok { "restored" } else if errs.contains_key(&p.path) { "failed" } else { "still_different" };
        rep.items.push(RestoreItem { path: p.path.clone(), ok, action: p.action, code: code.into(), detail: errs.get(&p.path).cloned() });
    }
    rec.entries = entries;
    let _ = write_undo(&dir, &rec);
    rep.undo_id = Some(id.into());
    rep.ok = rep.items.iter().all(|i| i.ok);
    rep
}

/// Puts back the files of restore `id`: each one only while it is still what the restore left
/// (a file changed since stays). The current files are kept first in `files-undo\`. Written under
/// the kit's lock, with the game checked again once it is held (as [`restore_in`]).
pub fn undo_in(root: &Path, id: &str, gate: &dyn Gate) -> RestoreReport {
    let mut rep = RestoreReport::default();
    if gate.running() {
        rep.refused = Some("game_running".into());
        return rep;
    }
    let Some(_held) = gate.hold() else {
        rep.refused = Some("busy".into());
        return rep;
    };
    if gate.running() {
        rep.refused = Some("game_running".into());
        return rep;
    }
    if !valid_undo_id(id) {
        rep.refused = Some("nothing".into());
        return rep;
    }
    let dir = comp_backups(root).join(id);
    let Some(mut rec) = read_json(&dir.join("undo.json")).and_then(|v| serde_json::from_value::<UndoRecord>(v).ok()) else {
        rep.refused = Some("nothing".into());
        return rep;
    };
    if rec.undone {
        rep.refused = Some("nothing".into());
        return rep;
    }
    for e in &rec.entries {
        let item = |ok: bool, code: &str, detail: Option<String>| RestoreItem { path: e.path.clone(), ok, action: Action::LocalCopy, code: code.into(), detail };
        if !inside(&e.path) {
            rep.items.push(item(false, "changed_since", Some("caminho fora da pasta do jogo".into())));
            continue;
        }
        let target = root.join(&e.path);
        let now = larp::sha256_file(&target).ok().map(|h| h.to_uppercase());
        // already as before the restore (an earlier undo that stopped half way, or a file the
        // restore could not change): nothing to put back
        let back = if e.had { now.is_some() && now == e.before_sha256.as_ref().map(|s| s.to_uppercase()) } else { now.is_none() };
        if back {
            rep.items.push(item(true, "undone", None));
            continue;
        }
        if now != e.after_sha256 {
            rep.items.push(item(false, "changed_since", None));
            continue;
        }
        if now.is_some() {
            let keep = dir.join("files-undo").join(&e.path);
            let _ = std::fs::create_dir_all(keep.parent().unwrap_or(&dir));
            if let Err(err) = std::fs::copy(&target, &keep) {
                rep.items.push(item(false, "failed", Some(err.to_string())));
                continue;
            }
        }
        let r = if e.had {
            let before = e.before_sha256.clone().unwrap_or_default();
            std::fs::read(dir.join("files").join(&e.path)).map_err(|x| x.to_string()).and_then(|b| put_verified(&target, &b, &before))
        } else {
            std::fs::remove_file(&target).map_err(|x| x.to_string())
        };
        match r {
            Ok(()) => rep.items.push(item(true, "undone", None)),
            Err(x) => rep.items.push(item(false, "failed", Some(x))),
        }
    }
    // a file that could not go back (in use, its copy unreadable) keeps the undo for another try
    rec.undone = !rep.items.iter().any(|i| i.code == "failed");
    let _ = write_undo(&dir, &rec);
    rep.ok = !rep.items.is_empty() && rep.items.iter().all(|i| i.ok);
    rep
}

// ------------------------------------------------------------------ commands

pub(crate) fn current() -> Result<Larp, String> {
    larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo em Sobre.".to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

/// The inventory of the runtimes in the LARP folder (hashes kept by size and time: a recheck is quick).
#[tauri::command]
pub async fn components_status() -> Result<ComponentsStatus, String> {
    blocking(|| current().map(|l| status(&l))).await
}

/// Opens a component's folder (relative, one of the packages') in the Explorer.
#[tauri::command]
pub async fn components_open(app: tauri::AppHandle, folder: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = folder_path(&current()?, &folder)?;
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// What a restore of `paths` (every bad file when empty) would do. Reads only.
#[tauri::command]
pub async fn components_restore_plan(paths: Vec<String>) -> Result<Plan, String> {
    blocking(move || {
        let l = current()?;
        let st = status(&l);
        Ok(Plan { items: plan_in(&st, &paths, &local_roots(&l)), game_running: crate::kit::game_running(), busy: crate::kit::busy() || crate::vault::busy() })
    })
    .await
}

/// Restores `paths` (the owner confirmed the plan). Game closed; backups first; hash checked after.
#[tauri::command]
pub async fn components_restore(app: tauri::AppHandle, paths: Vec<String>) -> Result<RestoreReport, String> {
    blocking(move || {
        let l = current()?;
        if crate::kit::busy() || crate::vault::busy() {
            return Ok(RestoreReport { refused: Some("busy".into()), ..Default::default() });
        }
        let st = status(&l);
        let emit = move |line: String| {
            use tauri::Emitter;
            let _ = app.emit("kit-output", serde_json::json!({ "action": "components", "line": line }));
        };
        let delegate = |a: Action, target: &str| -> Result<String, String> {
            match a {
                // a repair puts the profile's files back; the player's frame generation stays
                Action::Profile => {
                    let ctx = crate::options::Ctx::real(l.clone());
                    let keep = crate::options::fg_keep(&ctx);
                    let r = done(crate::kit::apply_profile_with(&l, target, false, &emit));
                    crate::options::fg_put_back(&ctx, &keep)?;
                    r
                }
                Action::Native => {
                    let ctx = crate::options::Ctx::real(l.clone());
                    let keep = crate::options::fg_keep(&ctx);
                    let r = done(crate::kit::native_install_apply(&l, target, &emit, &emit));
                    crate::options::fg_put_back(&ctx, &keep)?;
                    r
                }
                Action::Mod => crate::mods::install(&l, target).map(|r| r.result.output),
                _ => Ok(String::new()),
            }
        };
        let id = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let rep = restore_in(&l.root, &st, &paths, &local_roots(&l), &RealGate, &id, &delegate);
        // files in the folder may have changed: the kit's status is read again
        crate::kit::invalidate_status();
        if rep.undo_id.is_some() {
            crate::vault::sync_soon();
        }
        Ok(rep)
    })
    .await
}

pub(crate) fn done(r: crate::kit::ActionResult) -> Result<String, String> {
    if r.outcome == crate::kit::Outcome::Fail {
        Err(r.note.unwrap_or_else(|| r.output.lines().next_back().unwrap_or("falhou").to_string()))
    } else {
        Ok(r.output)
    }
}

/// Puts back what restore `id` replaced (only files unchanged since).
#[tauri::command]
pub async fn components_undo(id: String) -> Result<RestoreReport, String> {
    blocking(move || {
        let l = current()?;
        // as the restore: not while a kit action, the LARP update or the vault writes the same folder
        if crate::kit::busy() || crate::vault::busy() {
            return Ok(RestoreReport { refused: Some("busy".into()), ..Default::default() });
        }
        let rep = undo_in(&l.root, id.trim(), &RealGate);
        crate::kit::invalidate_status();
        Ok(rep)
    })
    .await
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-comp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    fn sha(b: &[u8]) -> String {
        sha_of(b).to_uppercase()
    }

    /// The game's answers in order (the last one repeats) and whether the kit's lock is free.
    struct FakeGate {
        running: Vec<bool>,
        calls: std::cell::Cell<usize>,
        free: bool,
        /// The lock is held now (a guard clears it when dropped).
        locked: std::rc::Rc<std::cell::Cell<bool>>,
        asked: std::cell::Cell<bool>,
    }

    struct Guard(std::rc::Rc<std::cell::Cell<bool>>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }

    impl FakeGate {
        fn new(running: &[bool], free: bool) -> Self {
            FakeGate { running: running.to_vec(), calls: std::cell::Cell::new(0), free, locked: Default::default(), asked: std::cell::Cell::new(false) }
        }
        fn free() -> Self {
            Self::new(&[false], true)
        }
    }

    impl Gate for FakeGate {
        fn running(&self) -> bool {
            let i = self.calls.get();
            self.calls.set(i + 1);
            self.running.get(i).or(self.running.last()).copied().unwrap_or(false)
        }
        fn hold(&self) -> Option<Box<dyn std::any::Any>> {
            self.asked.set(true);
            if !self.free {
                return None;
            }
            self.locked.set(true);
            Some(Box::new(Guard(self.locked.clone())))
        }
    }

    /// Reads fakes: hash of the bytes, no version.
    fn fake_read(p: &Path) -> Option<OnDisk> {
        let b = std::fs::read(p).ok()?;
        Some(OnDisk { bytes: b.len() as u64, sha256: sha(&b), version: None })
    }

    fn exp(sha: &str, source: Source, required: bool) -> Expect {
        expect(sha, source, Origin::code("t"), required)
    }

    fn file<'a>(st: &'a ComponentsStatus, path: &str) -> &'a CompFile {
        st.packages.iter().flat_map(|p| p.files.iter()).find(|f| f.path.eq_ignore_ascii_case(path)).unwrap_or_else(|| panic!("{path} ausente"))
    }

    #[test]
    fn classify_states() {
        let d = OnDisk { bytes: 1, sha256: "AB".into(), version: None };
        assert_eq!(classify(Some(&d), Some(&exp("ab", Source::Official, true))), Some(CompState::Verified));
        assert_eq!(classify(Some(&d), Some(&exp("cd", Source::Official, true))), Some(CompState::Different));
        assert_eq!(classify(None, Some(&exp("cd", Source::Official, true))), Some(CompState::Missing));
        assert_eq!(classify(None, Some(&exp("cd", Source::ThirdParty, false))), None);
        assert_eq!(classify(Some(&d), None), Some(CompState::Unverified));
        assert_eq!(classify(Some(&d), Some(&exp("AB", Source::Mod, true))), Some(CompState::Extra));
    }

    #[test]
    fn recorded_ini_present_is_not_missing() {
        // OptiScaler's .ini files are in the kit's record: there on disk, they are checked, never "missing"
        let root = tmp("inv-ini");
        put(&root, "bin/optiscaler/fakenvapi.ini", b"fake");
        put(&root, "bin/OptiScaler.ini", b"mudado pelo menu");
        let mut refs = Refs::default();
        refs.add("bin/optiscaler/fakenvapi.ini", exp(&sha(b"fake"), Source::Kit, true));
        refs.add("bin/OptiScaler.ini", exp(&sha(b"do kit"), Source::Kit, true));
        refs.add("bin/optiscaler/OptiScaler.ini", exp(&sha(b"ini"), Source::Kit, true));
        let st = inventory(&root, &refs, None, &fake_read);
        assert_eq!(file(&st, "bin/optiscaler/fakenvapi.ini").state, CompState::Verified);
        // OptiScaler's own ini, rewritten and without a kit reference to compare by meaning: quiet, not "different"
        assert_eq!(file(&st, "bin/OptiScaler.ini").state, CompState::Tuned);
        assert_eq!(file(&st, "bin/optiscaler/OptiScaler.ini").state, CompState::Missing);
        assert_eq!(st.different, 0);
    }

    const KIT_INI: &str = "; kit\r\n[Upscalers]\r\nDx11Upscaler=auto\r\nDx12Upscaler=dlss\r\n\r\n[FrameGen]\r\n; Enables Frame Generation\r\nEnabled=true\r\nFGInput=upscaler\r\nFGOutput=xefg\r\n[DLSS]\r\nEnabled=true\r\n[Libraries]\r\nOptiDllPath=optiscaler\r\n[Menu]\r\nShortcutKey=0x24\r\n";

    #[test]
    fn ini_by_meaning_ignores_format_and_comments() {
        let want = opti_keys_of(KIT_INI);
        assert_eq!(want.len(), OPTI_KEYS.len());
        assert!(want.contains(&("framegen".into(), "enabled".into(), "true".into())));
        // OptiScaler's own save: "Key = value", blank lines, other keys changed, same meaning
        let saved = "\u{feff}[Upscalers]\n\nDx12Upscaler = dlss\n\n[FrameGen]\n\nEnabled = true\nFGInput = upscaler\nFGOutput = XeFG\n\n[DLSS]\nEnabled = true\n[Libraries]\nOptiDllPath = optiscaler\n[Menu]\nShortcutKey = 0x2D\n";
        assert!(ini_means_same(saved, &want));
        // [DLSS] Enabled and [FrameGen] Enabled are told apart by section
        assert!(!ini_means_same(&saved.replace("[FrameGen]\n\nEnabled = true", "[FrameGen]\n\nEnabled = false"), &want));
        assert!(!ini_means_same(&saved.replace("Dx12Upscaler = dlss", "Dx12Upscaler = xess"), &want));
        assert!(!ini_means_same(&saved.replace("FGOutput = XeFG", ";FGOutput = xefg"), &want), "comentado = ausente");
        assert!(!ini_means_same(saved, &[]), "sem referencia nunca confere");
    }

    #[test]
    fn opti_ini_rewritten_by_its_menu_is_verified_or_tuned_never_different() {
        let root = tmp("inv-opti-ini");
        let kit = root.join("DUKE-LARP-XESS");
        let ks = sha(KIT_INI.as_bytes());
        put(&kit, "Mods/optiscaler/bin/optiscaler/OptiScaler.ini", KIT_INI.as_bytes());
        put(&kit, "Backups/state.json", format!(r#"{{"optiscaler":{{"files":[{{"path":"bin\\optiscaler\\OptiScaler.ini","sha256":"{ks}"}}],"active":[{{"path":"bin\\OptiScaler.ini","sha256":"{ks}"}}]}}}}"#).as_bytes());
        let refs = gather(&root, &kit, None);
        assert_eq!(refs.ini_keys.get(OPTI_INI).map(Vec::len), Some(OPTI_KEYS.len()));
        // byte for byte the kit's
        put(&root, "bin/OptiScaler.ini", KIT_INI.as_bytes());
        put(&root, "bin/optiscaler/OptiScaler.ini", KIT_INI.as_bytes());
        assert_eq!(file(&inventory(&root, &refs, None, &fake_read), "bin/OptiScaler.ini").state, CompState::Verified);
        // reformatted by OptiScaler, same meaning: verified
        put(&root, "bin/OptiScaler.ini", KIT_INI.replace('=', " = ").replace("\r\n", "\n\n").as_bytes());
        let st = inventory(&root, &refs, None, &fake_read);
        assert_eq!(file(&st, "bin/OptiScaler.ini").state, CompState::Verified);
        assert_eq!(st.different, 0);
        // a kit key changed in the menu (frame generation off): quiet "tuned", restorable when asked
        put(&root, "bin/OptiScaler.ini", KIT_INI.replace("[FrameGen]\r\n; Enables Frame Generation\r\nEnabled=true", "[FrameGen]\r\nEnabled = false").as_bytes());
        let st = inventory(&root, &refs, None, &fake_read);
        let f = file(&st, "bin/OptiScaler.ini");
        assert_eq!((f.state, st.different, st.missing), (CompState::Tuned, 0, 0));
        assert_eq!(f.expected_sha256.as_deref(), Some(ks.as_str()));
        assert!(plan_in(&st, &[], &[]).is_empty(), "fora do Restaurar tudo");
        let one = plan_in(&st, &["bin/OptiScaler.ini".into()], &[("kit", kit.clone())]);
        assert_eq!((one.len(), one[0].action, one[0].from.as_deref()), (1, Action::LocalCopy, Some("kit")));
        // a reference whose bytes are not the recorded hash is not used
        put(&kit, "Mods/optiscaler/bin/optiscaler/OptiScaler.ini", b"[FrameGen]\r\nEnabled=false\r\n");
        put(&root, "bin/optiscaler/OptiScaler.ini", b"outro");
        assert!(gather(&root, &kit, None).ini_keys.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inventory_official_kit_mod_and_unknown() {
        let root = tmp("inv");
        put(&root, "bin/dlss/nvngx_dlss.dll", b"dlss");
        put(&root, "bin/dlss/nvngx_dlssd.dll", b"mexido");
        put(&root, "bin/xess/libxess.dll", b"xess");
        put(&root, "bin/xinput1_4.dll", b"proxy");
        put(&root, "bin/estranha.dll", b"?");
        put(&root, "bin/RTXMFG-UI.ini", b"config, nao e runtime");
        let mut refs = Refs::default();
        refs.add("bin\\dlss\\nvngx_dlss.dll", exp(&sha(b"dlss"), Source::Official, true));
        refs.add("bin/dlss/nvngx_dlssd.dll", exp(&sha(b"dlssd"), Source::Official, true));
        refs.add("bin/dlss/nvngx_dlssg.dll", exp(&sha(b"dlssg"), Source::Official, true));
        refs.add("bin/xess/libxess.dll", exp(&sha(b"xess"), Source::Kit, true));
        refs.add("bin/xess/libxell.dll", exp(&sha(b"xell"), Source::Kit, true));
        refs.add("bin/xinput1_4.dll", Expect { owner: Some("Proxy (teste)".into()), owner_id: Some("proxy-teste".into()), ..exp(&sha(b"proxy"), Source::Mod, true) });
        let st = inventory(&root, &refs, None, &fake_read);

        assert_eq!(file(&st, "bin/dlss/nvngx_dlss.dll").state, CompState::Verified);
        assert_eq!(file(&st, "bin/dlss/nvngx_dlssd.dll").state, CompState::Different);
        assert_eq!(file(&st, "bin/dlss/nvngx_dlssg.dll").state, CompState::Missing);
        assert_eq!(file(&st, "bin/xess/libxess.dll").state, CompState::Verified);
        assert_eq!(file(&st, "bin/xess/libxell.dll").state, CompState::Missing);
        assert_eq!(file(&st, "bin/xess/libxell.dll").restore, RestoreVia::NativeBuild);
        let proxy = file(&st, "bin/xinput1_4.dll");
        assert_eq!((proxy.state, proxy.owner.as_deref()), (CompState::Extra, Some("Proxy (teste)")));
        let odd = file(&st, "bin/estranha.dll");
        assert_eq!((odd.state, odd.origin.code.as_str()), (CompState::Unverified, "unknown"));
        assert!(st.packages.iter().flat_map(|p| p.files.iter()).all(|f| !f.path.ends_with(".ini")), "configs ficam de fora");
        let dlss = st.packages.iter().find(|p| p.id == "dlss").unwrap();
        assert_eq!(dlss.state, CompState::Missing, "o pior estado do pacote");
        assert_eq!(dlss.folder, "bin/dlss");
        assert_eq!((st.total, st.verified, st.missing, st.different), (7, 3, 2, 1));
        // nenhum caminho absoluto sai para a tela
        let root_s = root.to_string_lossy().to_ascii_lowercase();
        assert!(!serde_json::to_string(&st).unwrap().to_ascii_lowercase().contains(&root_s.replace('\\', "\\\\")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn gather_reads_kit_state_xess_manifest_and_mod_records() {
        let root = tmp("gather");
        let kit = root.join("DUKE-LARP-XESS");
        put(&kit, "Backups/state.json", "\u{feff}{\"added\":[{\"path\":\"bin\\\\xess\\\\libxess.dll\",\"sha256\":\"251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7\",\"version\":\"2.0.2.68\",\"origin\":\"kit XeSS\"}],\"profile\":\"7-intel-nativo\"}".as_bytes());
        put(&kit, "XeSS/MANIFEST.json", br#"{"tag":"v3.0.2","files":[{"name":"libxell.dll","sha256":"D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7","version":"1.3.2.10","bytes":415368}]}"#);
        put(&kit, "Mods/optiscaler/manifest.json", br#"{"id":"optiscaler","title":"OptiScaler","version":"0.9.5.5","managedBy":"profile:9","files":[{"path":"bin/optiscaler/OptiScaler.dll","sha256":"E2300905B2B7E6E14C8C4B02C0C555C4582FAFC92A2E36E117CE027B7E259D59","bytes":1}]}"#);
        let x = sha(b"proxy");
        put(&root, "Backups/mods/proxy-teste/installed.json", format!(r#"{{"id":"proxy-teste","title":"Proxy (teste)","version":"1","status":"installed","files":[{{"path":"bin/xinput1_4.dll","sha256":"{x}","action":"added"}},{{"path":"mods/x.ini","sha256":"{x}","action":"added"}}]}}"#).as_bytes());
        put(&root, "Backups/mods/velho/installed.json", format!(r#"{{"title":"Velho","status":"removed","files":[{{"path":"bin/velho.dll","sha256":"{x}","action":"added"}}]}}"#).as_bytes());

        let r = gather(&root, &kit, Some("LarpCity v1.3.0 - Windows NVIDIA (UPDATE)"));
        assert_eq!(r.reference.as_deref(), Some("LarpCity v1.3.0 (NVIDIA)"));
        let dlss = &r.by_path["bin/dlss/nvngx_dlss.dll"];
        assert_eq!((dlss.source, dlss.origin.code.as_str(), dlss.bytes), (Source::Official, "official", Some(58956912)));
        let xs = &r.by_path["bin/xess/libxess.dll"];
        assert_eq!((xs.source, xs.required, xs.origin.code.as_str(), xs.origin.detail.as_deref()), (Source::Kit, true, "kit", Some("kit XeSS")));
        assert_eq!(r.by_path["bin/optiscaler/optiscaler.dll"].owner_id.as_deref(), Some("optiscaler"));
        assert!(!r.by_path["bin/optiscaler/optiscaler.dll"].required, "perfil 9 fora: nao falta");
        let proxy = &r.by_path["bin/xinput1_4.dll"];
        assert_eq!((proxy.owner.as_deref(), proxy.owner_id.as_deref(), proxy.origin.code.as_str()), (Some("Proxy (teste)"), Some("proxy-teste"), "mod"));
        assert!(!r.by_path.contains_key("mods/x.ini"), "so runtimes");
        assert!(!r.by_path.contains_key("bin/velho.dll"), "mod removido nao conta");
        let xell = &r.by_name["libxell.dll"][0];
        assert_eq!((xell.version.as_deref(), xell.origin.code.as_str(), xell.origin.folder.as_deref()), (Some("1.3.2.10"), "kit_xess", Some("v3.0.2")));
        let mfg = &r.by_path["bin/mfg/mfgunlocker.dll"];
        assert!(!mfg.required, "terceiros: so confere se existir");
        assert_eq!((mfg.origin.code.as_str(), mfg.origin.name.as_deref()), ("third_party", Some("MFG Unlocker")));

        // outra versao ou outra placa: sem tabela oficial
        assert!(gather(&root, &kit, Some("LarpCity v1.3.1 - Windows NVIDIA")).reference.is_none());
        assert!(gather(&root, &kit, Some("LarpCity v1.3.0 - Windows AMD")).reference.is_none());
        // rc.4 UPDATE: no runtime in its zip, the v1.3.0 ones stay; the FULL rc.4 zip was never recorded
        let rc4 = gather(&root, &kit, Some("LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate) (UPDATE)"));
        assert_eq!(rc4.reference.as_deref(), Some("LarpCity v1.3.1-rc.4 UPDATE + v1.3.0 (NVIDIA)"));
        assert_eq!(rc4.by_path["bin/dlss/nvngx_dlss.dll"].sha256, dlss.sha256);
        assert!(gather(&root, &kit, Some("LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate)")).reference.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn xess_file_known_by_name_is_verified_without_record() {
        let root = tmp("byname");
        put(&root, "bin/mfg/RTXMFG-XeSS/libxell.dll", b"xell");
        let mut refs = Refs::default();
        refs.by_name.insert("libxell.dll".into(), vec![exp(&sha(b"xell"), Source::Kit, false)]);
        let st = inventory(&root, &refs, None, &fake_read);
        assert_eq!(file(&st, "bin/mfg/RTXMFG-XeSS/libxell.dll").state, CompState::Verified);
        assert_eq!(st.packages[0].id, "xemfg");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn package_of_paths() {
        assert_eq!(package_of("bin/larp.exe", None), "larp");
        assert_eq!(package_of("bin/shield.exe", None), "larp");
        assert_eq!(package_of("bin/vcruntime140_1.dll", None), "vcrt");
        assert_eq!(package_of("bin/d3d12/d3d12core.dll", None), "d3d12");
        assert_eq!(package_of("bin/mfg/rtxmfg-xess/libxess_fg.dll", None), "xemfg");
        assert_eq!(package_of("bin/mfg/mfgunlocker.dll", None), "mfg");
        assert_eq!(package_of("bin/dxgi.dll", Some("optiscaler")), "optiscaler");
        assert_eq!(package_of("bin/plugins/proxy-luau.asi", None), "mods");
    }

    #[test]
    fn exe_line_by_identity() {
        let mut id = build_id::BuildIdentity { kind: BuildKind::Unknown, sha256: Some("AA".into()), build_txt: Some("v1.3.0".into()), ..Default::default() };
        let f = exe_file(&id, None, &[], Some("bb"));
        assert_eq!((f.state, f.restore, f.source, f.expected_sha256.as_deref()), (CompState::Different, RestoreVia::OfficialRelease, Some(Source::Official), Some("BB")));
        assert_eq!(f.origin.code, "exe_unknown");
        assert_eq!(exe_file(&id, None, &[], None).source, None, "sem hash oficial: nada a repor");
        id.kind = BuildKind::Native;
        id.stage = Some("C".into());
        let f = exe_file(&id, None, &[], None);
        assert_eq!((f.state, f.restore, f.source, f.origin.code.as_str()), (CompState::Verified, RestoreVia::NativeBuild, Some(Source::Native), "native"));
        id.kind = BuildKind::Missing;
        assert_eq!(exe_file(&id, None, &[], None).state, CompState::Missing);
    }

    #[test]
    fn folder_path_only_package_folders() {
        let root = tmp("folder");
        std::fs::create_dir_all(root.join("bin").join("dlss")).unwrap();
        let l = Larp::new(&root);
        assert!(folder_path(&l, "bin/dlss").is_ok());
        assert!(folder_path(&l, "bin/xess").is_err(), "nao existe");
        assert!(folder_path(&l, "..").is_err());
        assert!(folder_path(&l, "DUKE-LARP-XESS").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A LARP with a changed sl.interposer, a missing nvngx_dlssg, a missing kit file (profile) and a
    /// missing mod file; the kit's backups hold a good sl.interposer, a zip in the update cache the dlssg.
    fn scene(name: &str) -> (PathBuf, ComponentsStatus, Vec<(&'static str, PathBuf)>) {
        let base = tmp(name);
        let root = base.join("Larp");
        put(&root, "bin/streamline/sl.interposer.dll", b"mexido");
        let mut refs = Refs::default();
        refs.add("bin/streamline/sl.interposer.dll", Expect { bytes: Some(4), ..exp(&sha(b"bom!"), Source::Official, true) });
        refs.add("bin/dlss/nvngx_dlssg.dll", exp(&sha(b"dlssg"), Source::Official, true));
        refs.add("bin/mfg/RTXMFG-XeSS/libxell.dll", exp(&sha(b"xell"), Source::Kit, true));
        refs.add("bin/xinput1_4.dll", Expect { owner_id: Some("proxy".into()), ..exp(&sha(b"proxy"), Source::Mod, true) });
        refs.add("bin/fsr/sem-copia.dll", exp(&sha(b"nenhuma"), Source::Official, true));
        let mut st = inventory(&root, &refs, None, &fake_read);
        st.profile = Some("5-xess-fg".into());
        let kit = base.join("kit");
        put(&kit, "Backups/20261209/bin__sl.interposer.dll", b"outro nome, ignorado");
        put(&kit, "Backups/20261209/sl.interposer.dll", b"bom!");
        let upd = base.join("updates");
        {
            let f = std::fs::File::create({
                std::fs::create_dir_all(&upd).unwrap();
                upd.join("larp-v1.3.0.zip")
            })
            .unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("larp/bin/dlss/nvngx_dlssg.dll", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, b"dlssg").unwrap();
            z.finish().unwrap();
        }
        (root, st, vec![("kit", kit), ("update_cache", upd)])
    }

    #[test]
    fn plan_prefers_local_copies_then_flows() {
        let (root, st, roots) = scene("plan");
        let plan = plan_in(&st, &[], &roots);
        let get = |p: &str| plan.iter().find(|i| i.path.eq_ignore_ascii_case(p)).unwrap_or_else(|| panic!("{p} fora do plano: {plan:?}")).clone();
        let a = get("bin/streamline/sl.interposer.dll");
        assert_eq!((a.action, a.from.as_deref()), (Action::LocalCopy, Some("kit")));
        let b = get("bin/dlss/nvngx_dlssg.dll");
        assert_eq!((b.action, b.from.as_deref()), (Action::LocalCopy, Some("update_cache")));
        let c = get("bin/mfg/RTXMFG-XeSS/libxell.dll");
        assert_eq!((c.action, c.target.as_deref()), (Action::Profile, Some("5-xess-fg")));
        let d = get("bin/xinput1_4.dll");
        assert_eq!((d.action, d.target.as_deref()), (Action::Mod, Some("proxy")));
        let e = get("bin/fsr/sem-copia.dll");
        assert_eq!((e.action, e.restore), (Action::None, RestoreVia::OfficialRelease));
        // so os pedidos
        assert_eq!(plan_in(&st, &["bin\\dlss\\nvngx_dlssg.dll".into()], &roots).len(), 1);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn restore_backs_up_writes_verified_and_undo_puts_back() {
        let (root, st, roots) = scene("restore");
        let calls = std::cell::RefCell::new(Vec::new());
        let delegate = |a: Action, t: &str| -> Result<String, String> {
            calls.borrow_mut().push((a, t.to_string()));
            if a == Action::Profile {
                put(&root, "bin/mfg/RTXMFG-XeSS/libxell.dll", b"xell");
                Ok("perfil aplicado\n".into())
            } else {
                Err("mod falhou".into())
            }
        };
        let rep = restore_in(&root, &st, &[], &roots, &FakeGate::free(), "20261210-120000", &delegate);
        let code = |p: &str| rep.items.iter().find(|i| i.path == p).map(|i| i.code.clone()).unwrap();
        assert_eq!(code("bin/streamline/sl.interposer.dll"), "restored");
        assert_eq!(code("bin/dlss/nvngx_dlssg.dll"), "restored");
        assert_eq!(code("bin/mfg/RTXMFG-XeSS/libxell.dll"), "restored");
        assert_eq!(code("bin/xinput1_4.dll"), "failed");
        assert_eq!(code("bin/fsr/sem-copia.dll"), "no_source");
        assert!(!rep.ok);
        assert_eq!(calls.borrow().len(), 2, "um perfil, um mod");
        assert_eq!(std::fs::read(root.join("bin/streamline/sl.interposer.dll")).unwrap(), b"bom!");
        assert_eq!(std::fs::read(root.join("bin/dlss/nvngx_dlssg.dll")).unwrap(), b"dlssg");
        // a copia do arquivo de antes, conferida
        let bak = root.join("Backups/components/20261210-120000/files/bin/streamline/sl.interposer.dll");
        assert_eq!(std::fs::read(&bak).unwrap(), b"mexido");
        assert!(!root.join("bin/streamline/sl.interposer.dll.shieldsix-restore.tmp").exists());
        let u = last_undo(&root).unwrap();
        assert_eq!(u.id, "20261210-120000");

        // desfazer: o mexido volta, o que nao existia sai; um arquivo mudado depois fica
        put(&root, "bin/mfg/RTXMFG-XeSS/libxell.dll", b"mudou depois");
        let un = undo_in(&root, &u.id, &FakeGate::free());
        let code = |p: &str| un.items.iter().find(|i| i.path == p).map(|i| i.code.clone()).unwrap();
        assert_eq!(code("bin/streamline/sl.interposer.dll"), "undone");
        assert_eq!(code("bin/dlss/nvngx_dlssg.dll"), "undone");
        assert_eq!(code("bin/mfg/RTXMFG-XeSS/libxell.dll"), "changed_since");
        assert_eq!(std::fs::read(root.join("bin/streamline/sl.interposer.dll")).unwrap(), b"mexido");
        assert!(!root.join("bin/dlss/nvngx_dlssg.dll").exists());
        assert!(last_undo(&root).is_none(), "desfeito uma vez so");
        assert_eq!(undo_in(&root, &u.id, &FakeGate::free()).refused.as_deref(), Some("nothing"));
        assert_eq!(undo_in(&root, "..\\x", &FakeGate::free()).refused.as_deref(), Some("nothing"));
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn restore_refused_with_the_game_open_touches_nothing() {
        let (root, st, roots) = scene("running");
        let never = |_: Action, _: &str| -> Result<String, String> { panic!("nenhum fluxo com o jogo aberto") };
        let rep = restore_in(&root, &st, &[], &roots, &FakeGate::new(&[true], true), "x1", &never);
        assert_eq!(rep.refused.as_deref(), Some("game_running"));
        assert!(rep.items.is_empty());
        assert_eq!(std::fs::read(root.join("bin/streamline/sl.interposer.dll")).unwrap(), b"mexido");
        assert!(!root.join("Backups").exists());
        assert_eq!(undo_in(&root, "x1", &FakeGate::new(&[true], true)).refused.as_deref(), Some("game_running"));
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    /// The local copies are written under the kit's lock, with the game checked again once it is held;
    /// the lock is let go before the flows (which take it themselves).
    #[test]
    fn restore_writes_under_the_kit_lock_and_rechecks_the_game() {
        let (root, st, roots) = scene("lock");
        let never = |_: Action, _: &str| -> Result<String, String> { panic!("nenhum fluxo") };
        let untouched = |root: &Path| {
            assert_eq!(std::fs::read(root.join("bin/streamline/sl.interposer.dll")).unwrap(), b"mexido");
            assert!(!root.join("Backups").exists());
        };
        // another action holds the lock
        let g = FakeGate::new(&[false], false);
        assert_eq!(restore_in(&root, &st, &[], &roots, &g, "x2", &never).refused.as_deref(), Some("busy"));
        assert!(g.asked.get());
        untouched(&root);
        // the game started while the lock was awaited
        let g = FakeGate::new(&[false, true], true);
        assert_eq!(restore_in(&root, &st, &[], &roots, &g, "x3", &never).refused.as_deref(), Some("game_running"));
        assert!(!g.locked.get());
        untouched(&root);
        // free: copies written, the lock let go before the flows
        let g = FakeGate::free();
        let flow = |_: Action, _: &str| -> Result<String, String> {
            assert!(!g.locked.get(), "fluxo com a trava do kit ainda presa");
            Ok(String::new())
        };
        let rep = restore_in(&root, &st, &[], &roots, &g, "x4", &flow);
        assert!(rep.undo_id.is_some());
        assert!(!g.locked.get());
        assert_eq!(std::fs::read(root.join("bin/streamline/sl.interposer.dll")).unwrap(), b"bom!");
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    /// Undo writes under the kit's lock too, with the game checked again once it is held.
    #[test]
    fn undo_writes_under_the_kit_lock_and_rechecks_the_game() {
        let root = tmp("undo-lock");
        put(&root, "bin/a.dll", b"A-new");
        let dir = comp_backups(&root).join("20260101-000002");
        put(&dir, "files/bin/a.dll", b"A-old");
        let rec = UndoRecord {
            id: "20260101-000002".into(),
            at: "x".into(),
            entries: vec![UndoEntry { path: "bin/a.dll".into(), had: true, before_sha256: Some(sha(b"A-old")), after_sha256: Some(sha(b"A-new")) }],
            undone: false,
        };
        write_undo(&dir, &rec).unwrap();
        let g = FakeGate::new(&[false], false);
        assert_eq!(undo_in(&root, "20260101-000002", &g).refused.as_deref(), Some("busy"));
        assert!(g.asked.get());
        let g = FakeGate::new(&[false, true], true);
        assert_eq!(undo_in(&root, "20260101-000002", &g).refused.as_deref(), Some("game_running"));
        assert!(!g.locked.get());
        assert_eq!(std::fs::read(root.join("bin/a.dll")).unwrap(), b"A-new");
        assert!(last_undo(&root).is_some());
        let g = FakeGate::free();
        assert!(undo_in(&root, "20260101-000002", &g).ok);
        assert!(!g.locked.get());
        assert_eq!(std::fs::read(root.join("bin/a.dll")).unwrap(), b"A-old");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn put_verified_refuses_wrong_bytes() {
        let root = tmp("putv");
        put(&root, "a.dll", b"velho");
        assert!(put_verified(&root.join("a.dll"), b"novo", &sha(b"outro")).is_err());
        assert_eq!(std::fs::read(root.join("a.dll")).unwrap(), b"velho");
        put_verified(&root.join("a.dll"), b"novo", &sha(b"novo")).unwrap();
        assert_eq!(std::fs::read(root.join("a.dll")).unwrap(), b"novo");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A tiny PE32+ with a .rsrc section holding RT_VERSION -> 1 -> 0409 -> VS_FIXEDFILEINFO 1.2.3.4.
    fn fake_pe() -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        let pe = 0x80;
        b[pe..pe + 4].copy_from_slice(b"PE\0\0");
        b[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        let opt_size: u16 = 240;
        b[pe + 20..pe + 22].copy_from_slice(&opt_size.to_le_bytes());
        let opt = pe + 24;
        b[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        let dd = opt + 112;
        let rva: u32 = 0x1000;
        b[dd + 16..dd + 20].copy_from_slice(&rva.to_le_bytes());
        b[dd + 20..dd + 24].copy_from_slice(&0x100u32.to_le_bytes());
        let sec = opt + opt_size as usize;
        b[sec..sec + 5].copy_from_slice(b".rsrc");
        b[sec + 8..sec + 12].copy_from_slice(&0x100u32.to_le_bytes());
        b[sec + 12..sec + 16].copy_from_slice(&rva.to_le_bytes());
        b[sec + 16..sec + 20].copy_from_slice(&0x100u32.to_le_bytes());
        b[sec + 20..sec + 24].copy_from_slice(&0x300u32.to_le_bytes());
        // resource tree at file 0x300
        let mut r = vec![0u8; 0x100];
        let w32 = |r: &mut Vec<u8>, o: usize, v: u32| r[o..o + 4].copy_from_slice(&v.to_le_bytes());
        let w16 = |r: &mut Vec<u8>, o: usize, v: u16| r[o..o + 2].copy_from_slice(&v.to_le_bytes());
        w16(&mut r, 14, 1);
        w32(&mut r, 16, 16);
        w32(&mut r, 20, 0x8000_0000 | 0x18);
        w16(&mut r, 0x18 + 14, 1);
        w32(&mut r, 0x18 + 16, 1);
        w32(&mut r, 0x18 + 20, 0x8000_0000 | 0x30);
        w16(&mut r, 0x30 + 14, 1);
        w32(&mut r, 0x30 + 16, 0x409);
        w32(&mut r, 0x30 + 20, 0x48);
        w32(&mut r, 0x48, rva + 0x60);
        w32(&mut r, 0x4C, 0x60);
        w32(&mut r, 0x80, 0xFEEF_04BD);
        w32(&mut r, 0x84, 0x0001_0000);
        w32(&mut r, 0x88, (1 << 16) | 2);
        w32(&mut r, 0x8C, (3 << 16) | 4);
        b[0x300..0x400].copy_from_slice(&r);
        b
    }

    #[test]
    fn pe_version_reads_fixed_file_info() {
        let root = tmp("pe");
        put(&root, "a.dll", &fake_pe());
        assert_eq!(pe_version(&root.join("a.dll")).as_deref(), Some("1.2.3.4"));
        put(&root, "b.dll", b"MZ nada");
        assert_eq!(pe_version(&root.join("b.dll")), None);
        put(&root, "c.dll", b"");
        assert_eq!(pe_version(&root.join("c.dll")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Read only: the developer's LARP folder, when present, against the official table.
    #[test]
    fn real_larp_folder_read_only() {
        let Some(dir) = larp::default_dir() else { return };
        let l = Larp::new(dir);
        if let Some(v) = pe_version(&l.bin().join("dlss").join("nvngx_dlss.dll")) {
            assert_eq!(v, "310.9.16.0");
        }
        let st = status(&l);
        assert!(st.total > 0);
        assert!(st.packages.iter().any(|p| p.id == "larp"));
    }

    /// A record naming a path outside the LARP folder (`..`, a drive, a leading slash, a stream)
    /// is never a file of this screen: not missing, never restored there.
    #[test]
    fn records_outside_the_larp_folder_are_ignored() {
        let root = tmp("outside");
        let kit = root.join("DUKE-LARP-XESS");
        let h = "A".repeat(64);
        let added = [r"..\\..\\evil.dll", r"C:\\Windows\\System32\\evil.dll", "/bin/evil.dll", "bin/x.dll:ads", r"bin\\ok.dll"]
            .iter()
            .map(|p| format!(r#"{{"path":"{p}","sha256":"{h}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        put(&kit, "Backups/state.json", format!(r#"{{"added":[{added}]}}"#).as_bytes());
        let r = gather(&root, &kit, None);
        assert!(r.by_path.contains_key("bin/ok.dll"));
        assert!(!r.by_path.keys().any(|k| k.contains("evil") || k.contains("ads")), "{:?}", r.by_path.keys());
        // even a status naming one (an older screen) restores nothing there
        let f = CompFile {
            path: "../evil.dll".into(),
            name: "evil.dll".into(),
            state: CompState::Missing,
            bytes: None,
            sha256: None,
            expected_sha256: Some(sha(b"evil")),
            expected_bytes: None,
            version: None,
            expected_version: None,
            source: Some(Source::Kit),
            origin: Origin::code("kit"),
            owner: None,
            owner_id: None,
            restore: RestoreVia::KitProfile,
        };
        let st = ComponentsStatus { packages: vec![CompPackage { id: "mods".into(), name: "m".into(), folder: "mods".into(), state: CompState::Missing, version: None, files: vec![f], releases: vec![] }], ..Default::default() };
        let copies = root.join("copies");
        put(&copies, "evil.dll", b"evil");
        let rep = restore_in(&root.join("Larp"), &st, &[], &[("kit", copies)], &FakeGate::free(), "20260101-000000", &|_, _| Ok(String::new()));
        assert!(rep.undo_id.is_none());
        assert!(!root.join("evil.dll").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An undo.json edited to name a file outside the LARP folder deletes nothing there.
    #[test]
    fn undo_never_touches_a_path_outside_the_larp_folder() {
        let base = tmp("undo-out");
        let root = base.join("Larp");
        put(&base, "outside.dll", b"precious");
        let dir = comp_backups(&root).join("20260101-000000");
        let rec = UndoRecord {
            id: "20260101-000000".into(),
            at: "x".into(),
            entries: vec![UndoEntry { path: "../outside.dll".into(), had: false, before_sha256: None, after_sha256: Some(sha(b"precious")) }],
            undone: false,
        };
        std::fs::create_dir_all(&dir).unwrap();
        write_undo(&dir, &rec).unwrap();
        let rep = undo_in(&root, "20260101-000000", &FakeGate::free());
        assert!(!rep.ok);
        assert_eq!(std::fs::read(base.join("outside.dll")).unwrap(), b"precious");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// An undo that could not put one file back (its copy unreadable, the file in use) can be tried
    /// again: the record stays open, and what already went back counts as done.
    #[test]
    fn undo_that_failed_half_way_can_be_tried_again() {
        let root = tmp("undo-retry");
        put(&root, "bin/a.dll", b"A-new");
        put(&root, "bin/b.dll", b"B-new");
        let dir = comp_backups(&root).join("20260101-000001");
        put(&dir, "files/bin/a.dll", b"A-old");
        let rec = UndoRecord {
            id: "20260101-000001".into(),
            at: "x".into(),
            entries: vec![
                UndoEntry { path: "bin/a.dll".into(), had: true, before_sha256: Some(sha(b"A-old")), after_sha256: Some(sha(b"A-new")) },
                UndoEntry { path: "bin/b.dll".into(), had: true, before_sha256: Some(sha(b"B-old")), after_sha256: Some(sha(b"B-new")) },
            ],
            undone: false,
        };
        write_undo(&dir, &rec).unwrap();
        // b's copy is missing: a goes back, b fails
        let rep = undo_in(&root, "20260101-000001", &FakeGate::free());
        assert!(!rep.ok);
        assert_eq!(std::fs::read(root.join("bin/a.dll")).unwrap(), b"A-old");
        assert!(last_undo(&root).is_some(), "the undo is still offered");
        // its copy back: the second try finishes it
        put(&dir, "files/bin/b.dll", b"B-old");
        let rep = undo_in(&root, "20260101-000001", &FakeGate::free());
        assert!(rep.ok, "{:?}", rep.items);
        assert_eq!(std::fs::read(root.join("bin/b.dll")).unwrap(), b"B-old");
        assert_eq!(std::fs::read(root.join("bin/a.dll")).unwrap(), b"A-old");
        assert!(last_undo(&root).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
