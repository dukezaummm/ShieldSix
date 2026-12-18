//! Which larp.exe is in a LARP folder, told by its SHA-256 (never by BUILD.txt, which an update or
//! a hand-made build does not always rewrite): an official build (a known official hash), one of the
//! kit's native builds (its manifest's `sha256` or `acceptedSha256`), or a build of unknown origin.
//! The hash of the 18 MB exe is kept by size and modification time, so a refresh does not read it again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::larp::{self, Larp, NativeBuild};

// ------------------------------------------------------------------ known builds

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct KnownOfficial {
    pub sha256: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub line: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Known {
    #[serde(default)]
    pub official: Vec<KnownOfficial>,
    /// What each native stage adds ("C" -> "XeSS-FG + XeLL").
    #[serde(default)]
    pub stages: HashMap<String, String>,
    /// The stage each native stage is made on ("J" -> "F"), when no manifest of Fonte\ says it.
    #[serde(default, rename = "basedOn")]
    pub based_on: HashMap<String, String>,
}

/// src-tauri\src\builds.json, built into the launcher.
pub fn known() -> &'static Known {
    static K: OnceLock<Known> = OnceLock::new();
    K.get_or_init(|| serde_json::from_str(include_str!("builds.json")).unwrap_or_default())
}

/// Official builds learned at run time (`%LOCALAPPDATA%\ShieldSix\known-builds.json`): each larp.exe a
/// verified release zip installed by an older launcher (which installed LarpCity versions) whose
/// BUILD.txt declared its SHA-256. Still read, so those builds stay known; nothing writes it now.
pub fn learned_path() -> PathBuf {
    crate::prefs::data_dir().join("known-builds.json")
}

/// The learned list in `path` (missing or unreadable: empty).
pub fn load_learned(path: &Path) -> Vec<KnownOfficial> {
    #[derive(Deserialize, Default)]
    struct F {
        #[serde(default)]
        official: Vec<KnownOfficial>,
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<F>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
        .official
        .into_iter()
        .filter(|o| is_sha(&o.sha256))
        .collect()
}

/// The built-in table plus `learned` (a built-in entry wins on the same hash).
pub fn known_with(learned: Vec<KnownOfficial>) -> Known {
    let mut k = known().clone();
    for o in learned {
        if !k.official.iter().any(|b| b.sha256.eq_ignore_ascii_case(&o.sha256)) {
            k.official.push(o);
        }
    }
    k
}

/// The built-in table plus the learned list of this PC.
pub fn known_all() -> Known {
    known_with(load_learned(&learned_path()))
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The SHA-256 BUILD.txt declares for the game's exe ("shield.exe SHA-256: <64 hex>"; LarpCity's
/// packages and ShieldSix builds up to 0.6.1 say "larp.exe SHA-256:"), upper case.
pub fn declared_sha(build_txt: &str) -> Option<String> {
    build_txt.lines().find_map(|l| {
        let l = l.trim().trim_start_matches('\u{feff}');
        let rest = larp::GAME_EXES.iter().find_map(|n| {
            let head = format!("{n} sha-256:");
            l.get(..head.len()).filter(|p| p.eq_ignore_ascii_case(&head)).map(|_| l[head.len()..].trim())
        })?;
        let h = rest.split_whitespace().next()?;
        is_sha(h).then(|| h.to_uppercase())
    })
}

// ------------------------------------------------------------------ identity

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BuildKind {
    /// A larp.exe published by larpcity/larp (by hash).
    Official,
    /// One of the kit's native builds (by hash).
    Native,
    /// A hash nobody knows: built by hand, a fork, a newer official not listed yet.
    #[default]
    Unknown,
    /// bin\larp.exe could not be read.
    Missing,
}

/// The build in bin\larp.exe. Shown in Tecnologias, Atualizações and Início; kept in each session.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct BuildIdentity {
    pub kind: BuildKind,
    /// SHA-256 of bin\larp.exe, upper case.
    #[serde(default)]
    pub sha256: Option<String>,
    /// First 8 characters of it.
    #[serde(default)]
    pub short: Option<String>,
    /// Official: its version; native: the official version it stands on. None for an unknown build.
    #[serde(default)]
    pub version: Option<String>,
    /// "nvidia", "amd", "intel" (official builds).
    #[serde(default)]
    pub variant: Option<String>,
    /// Native: the stage letter ("C").
    #[serde(default)]
    pub stage: Option<String>,
    /// Native: what the stage adds ("XeSS-FG + XeLL").
    #[serde(default)]
    pub features: Option<String>,
    /// Native: its stage and every stage it stands on, sorted ("C", "D", "E", "F", "J"): [`lineage`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lineage: Vec<String>,
    /// Native: matched an `acceptedSha256` (an earlier build of the same source).
    #[serde(default)]
    pub accepted: bool,
    /// The version BUILD.txt names (what an unknown build only claims).
    #[serde(default)]
    pub build_txt: Option<String>,
    /// The identity in words (Portuguese), for records: "Oficial v1.3.0".
    #[serde(default)]
    pub label: String,
}

impl BuildIdentity {
    /// The version that may be trusted (official or native), never BUILD.txt's alone.
    pub fn trusted_version(&self) -> Option<&str> {
        matches!(self.kind, BuildKind::Official | BuildKind::Native).then_some(self.version.as_deref()).flatten()
    }
    pub fn is_custom(&self) -> bool {
        self.kind == BuildKind::Unknown
    }
}

fn label_of(i: &BuildIdentity) -> String {
    let v = i.version.as_deref().unwrap_or("?");
    match i.kind {
        BuildKind::Official => format!("Oficial {v}"),
        BuildKind::Native => match &i.features {
            Some(f) => format!("Nativa {} ({f}) sobre {v}", i.stage.as_deref().unwrap_or("?")),
            None => format!("Nativa {} sobre {v}", i.stage.as_deref().unwrap_or("?")),
        },
        BuildKind::Unknown => format!("Personalizada (hash {})", i.short.as_deref().unwrap_or("?")),
        BuildKind::Missing => format!("{} ausente", larp::GAME_EXE),
    }
}

/// What an exe is for the LARP options gated by build (`builds` of data\larp-opcoes.json): `rc4` for
/// LARP v1.3.1-rc.4 and the final v1.3.1 made on it (official, or a native build of the kit on one;
/// every rc.4 option is in v1.3.1: weather_fix, session watch, fence wait), and for a native build of the
/// kit its stage and every stage it stands on ([`lineage`]): an option a stage brought ("F") is read
/// by that stage and by any made on it (J on F), with no list of stages here. A build of unknown
/// origin, or none, reads as none of them.
pub fn option_tokens(i: &BuildIdentity) -> Vec<String> {
    let mut t = Vec::new();
    if !matches!(i.kind, BuildKind::Official | BuildKind::Native) {
        return t;
    }
    if matches!(i.version.as_deref(), Some("v1.3.1-rc.4" | "v1.3.1")) {
        t.push("rc4".to_string());
    }
    if i.kind == BuildKind::Native {
        let own: Vec<String> = i.stage.iter().map(|s| s.trim().to_string()).collect();
        let stages = if i.lineage.is_empty() { &own } else { &i.lineage };
        t.extend(stages.iter().filter(|s| !s.is_empty() && *s != "rc4").cloned());
    }
    t
}

/// `stage` and `basedOn` of the BUILD-NATIVA.json of every build of the kit's Fonte\ that names both
/// (whatever processor it asks for), sorted.
pub fn stage_links_in(kit: &Path) -> Vec<(String, String)> {
    #[derive(Deserialize)]
    struct Link {
        #[serde(default)]
        stage: String,
        #[serde(default, rename = "basedOn")]
        based_on: String,
    }
    let Ok(rd) = std::fs::read_dir(kit.join("Fonte")) else { return Vec::new() };
    let mut v: Vec<(String, String)> = rd
        .flatten()
        .filter_map(|e| {
            let t = std::fs::read_to_string(e.path().join("BUILD-NATIVA.json")).ok()?;
            let l = serde_json::from_str::<Link>(t.trim_start_matches('\u{feff}')).ok()?;
            let (s, b) = (l.stage.trim(), l.based_on.trim());
            (!s.is_empty() && !b.is_empty()).then(|| (s.to_string(), b.to_string()))
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// A native stage and every stage it stands on, sorted: the `basedOn` of each build of that stage in
/// `links` (a stage rebuilt on itself, D on D, is passed over), followed as duke.ps1
/// Get-NativeLineage does; a stage no build of `links` places takes builds.json `basedOn`. J on F
/// on E on D on C: C, D, E, F, J. A loop ends where it closes.
pub fn lineage(stage: &str, links: &[(String, String)], known: &Known) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut todo = vec![stage.trim().to_string()];
    while let Some(s) = todo.pop() {
        if s.is_empty() || !seen.insert(s.clone()) {
            continue;
        }
        let mut parents: Vec<String> = links.iter().filter(|(st, b)| *st == s && *b != s).map(|(_, b)| b.clone()).collect();
        if parents.is_empty() {
            parents.extend(known.based_on.get(&s).map(|b| b.trim().to_string()));
        }
        todo.extend(parents);
    }
    seen.into_iter().collect()
}

fn short_of(sha: &str) -> String {
    sha.chars().take(8).collect::<String>().to_uppercase()
}

/// The identity of an exe of hash `exe_sha` (None: unreadable), from the kit's native manifests, the
/// known official hashes and BUILD.txt's first line. No file reads. (Tests; the app uses `classify_declared`.)
#[cfg(test)]
pub fn classify(exe_sha: Option<&str>, manifests: &[(String, NativeBuild)], known: &Known, build_line: Option<&str>) -> BuildIdentity {
    classify_declared(exe_sha, manifests, known, build_line, None)
}

/// The identity of an exe (as `classify`), plus the SHA-256 BUILD.txt declares for larp.exe (`declared`): an exe of exactly that
/// hash is the official build BUILD.txt describes (an update done outside the launcher). Native builds
/// and the known tables still come first.
pub fn classify_declared(exe_sha: Option<&str>, manifests: &[(String, NativeBuild)], known: &Known, build_line: Option<&str>, declared: Option<&str>) -> BuildIdentity {
    let build_txt = build_line.and_then(larp::version_of);
    let mut i = BuildIdentity { build_txt: build_txt.clone(), ..Default::default() };
    let Some(sha) = exe_sha.map(str::trim).filter(|s| !s.is_empty()) else {
        i.kind = BuildKind::Missing;
        i.label = label_of(&i);
        return i;
    };
    i.sha256 = Some(sha.to_uppercase());
    i.short = Some(short_of(sha));
    if let Some((_, m)) = manifests.iter().find(|(_, m)| m.is_exe(sha)) {
        i.kind = BuildKind::Native;
        i.stage = Some(m.stage.clone());
        // by builds.json alone here; `identify` follows the manifests of Fonte\ too
        i.lineage = lineage(&m.stage, &[], known);
        i.features = m.features.clone().filter(|f| !f.trim().is_empty()).or_else(|| known.stages.get(&m.stage).cloned());
        i.accepted = !m.sha256.eq_ignore_ascii_case(sha);
        // the official exe it stands on, by its hash first, else the manifest's forBuild
        let base = known.official.iter().find(|o| o.sha256.eq_ignore_ascii_case(&m.replaces_sha256));
        i.version = base.and_then(|o| o.version.clone()).or_else(|| larp::version_of(&m.for_build));
        i.variant = base.and_then(|o| o.variant.clone()).or_else(|| crate::update::variant_of(&m.for_build).map(str::to_string));
    } else if let Some(o) = known.official.iter().find(|o| o.sha256.eq_ignore_ascii_case(sha)) {
        i.kind = BuildKind::Official;
        i.version = build_txt.clone().or_else(|| o.version.clone());
        i.variant = build_line.and_then(crate::update::variant_of).map(str::to_string).or_else(|| o.variant.clone());
    } else if let Some((_, m)) = manifests.iter().find(|(_, m)| !m.replaces_sha256.is_empty() && m.replaces_sha256.eq_ignore_ascii_case(sha)) {
        // the official exe a native build of the kit was made for
        i.kind = BuildKind::Official;
        i.version = build_txt.clone().or_else(|| larp::version_of(&m.for_build));
        i.variant = build_line.or(Some(m.for_build.as_str())).and_then(crate::update::variant_of).map(str::to_string);
    } else if test_official(sha) || declared.is_some_and(|d| d.trim().eq_ignore_ascii_case(sha)) {
        i.kind = BuildKind::Official;
        i.version = build_txt.clone();
        i.variant = build_line.and_then(crate::update::variant_of).map(str::to_string);
    } else {
        i.kind = BuildKind::Unknown;
    }
    i.label = label_of(&i);
    i
}

/// Tests of other modules build LARP folders with a few fixed bytes as larp.exe: those count as official there.
#[cfg(test)]
fn test_official(sha: &str) -> bool {
    use sha2::{Digest, Sha256};
    [&b"exe"[..], b"MZ LARP_NO_MODS", b"x"].iter().any(|b| larp::hex(&Sha256::digest(b)).eq_ignore_ascii_case(sha))
}
#[cfg(not(test))]
fn test_official(_: &str) -> bool {
    false
}

// ------------------------------------------------------------------ hash cache

#[derive(Default)]
pub struct HashCache {
    entries: HashMap<PathBuf, (u64, Option<SystemTime>, String)>,
}

impl HashCache {
    /// The SHA-256 of `p`: the kept one while size and modification time are unchanged, else `hash(p)`.
    #[cfg(test)]
    pub fn get(&mut self, p: &Path, hash: impl Fn(&Path) -> std::io::Result<String>) -> std::io::Result<String> {
        let (len, mt) = Self::stamp(p)?;
        if let Some(h) = self.kept(p, len, mt) {
            return Ok(h);
        }
        let h = hash(p)?;
        self.keep(p, len, mt, &h);
        Ok(h)
    }

    /// Size and modification time of `p`.
    fn stamp(p: &Path) -> std::io::Result<(u64, Option<SystemTime>)> {
        let md = std::fs::metadata(p)?;
        Ok((md.len(), md.modified().ok()))
    }

    /// The kept hash of `p`, when size and modification time are the ones it was taken with.
    fn kept(&self, p: &Path, len: u64, mt: Option<SystemTime>) -> Option<String> {
        let (l, m, h) = self.entries.get(p)?;
        (*l == len && *m == mt && mt.is_some()).then(|| h.clone())
    }

    fn keep(&mut self, p: &Path, len: u64, mt: Option<SystemTime>, h: &str) {
        self.entries.insert(p.to_path_buf(), (len, mt, h.to_string()));
    }
}

static CACHE: Mutex<Option<HashCache>> = Mutex::new(None);

/// SHA-256 of a file, kept by size and modification time.
/// The hash itself runs outside the lock, so a big file never holds up the other callers.
pub fn sha_cached(p: &Path) -> std::io::Result<String> {
    sha_cached_with(&CACHE, p, larp::sha256_file)
}

fn sha_cached_with(cache: &Mutex<Option<HashCache>>, p: &Path, hash: impl Fn(&Path) -> std::io::Result<String>) -> std::io::Result<String> {
    let lock = || cache.lock().unwrap_or_else(|e| e.into_inner());
    let (len, mt) = HashCache::stamp(p)?;
    if let Some(h) = lock().get_or_insert_with(HashCache::default).kept(p, len, mt) {
        return Ok(h);
    }
    let h = hash(p)?;
    lock().get_or_insert_with(HashCache::default).keep(p, len, mt, &h);
    Ok(h)
}

/// The hash of bin\larp.exe (kept by size and modification time).
pub fn exe_sha(l: &Larp) -> Option<String> {
    sha_cached(&l.exe()).ok()
}

/// The identity of bin\larp.exe of a LARP folder.
pub fn identify(l: &Larp) -> BuildIdentity {
    let manifests = larp::native_manifests_for(l);
    let txt = std::fs::read_to_string(l.root.join("BUILD.txt")).unwrap_or_default();
    let known = known_all();
    let mut i = classify_declared(exe_sha(l).as_deref(), &manifests, &known, larp::build_line(l).as_deref(), declared_sha(&txt).as_deref());
    if let (BuildKind::Native, Some(s)) = (i.kind, i.stage.clone()) {
        i.lineage = lineage(&s, &stage_links_in(&l.kit()), &known);
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_shared_hash_cache_is_free_while_a_file_is_hashed() {
        let d = std::env::temp_dir().join(format!("shieldsix-shalock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("payload.zip");
        std::fs::write(&f, b"zip").unwrap();
        let cache: Mutex<Option<HashCache>> = Mutex::new(None);
        let calls = Cell::new(0);
        let h = |p: &Path| {
            calls.set(calls.get() + 1);
            // another caller (app_info's identify) gets the lock meanwhile
            assert!(cache.try_lock().is_ok(), "the cache is locked during the hash");
            larp::sha256_file(p)
        };
        let a = sha_cached_with(&cache, &f, h).unwrap();
        assert_eq!(a, larp::sha256_file(&f).unwrap());
        // kept: the second call does not hash again
        assert_eq!(sha_cached_with(&cache, &f, h).unwrap(), a);
        assert_eq!(calls.get(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    const OFFICIAL: &str = "486050EC3B81A4688138F298DB549116249FFE67E558EEB55B51638903C4115C";
    const NATIVE_C: &str = "C5235EEF7B3886C08E27B21D97DB1ECAA4ED79AE4B5E47A9B162784DF9B35778";
    const ACCEPTED_C: &str = "91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5";
    const LINE: &str = "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)";

    fn manifests() -> Vec<(String, NativeBuild)> {
        let c = NativeBuild {
            stage: "C".into(),
            for_build: LINE.into(),
            sha256: NATIVE_C.into(),
            replaces_sha256: OFFICIAL.into(),
            accepted_sha256: vec![ACCEPTED_C.into()],
            features: None,
        };
        vec![("etapa-C-xefg-xell".into(), c)]
    }

    #[test]
    fn built_in_table_has_the_official_130() {
        let k = known();
        assert!(k.official.iter().any(|o| o.sha256 == OFFICIAL && o.version.as_deref() == Some("v1.3.0")));
        assert_eq!(k.stages.get("C").map(String::as_str), Some("XeSS-FG + XeLL"));
    }

    #[test]
    fn official_native_accepted_unknown() {
        let m = manifests();
        let k = known();
        let o = classify(Some(&OFFICIAL.to_lowercase()), &m, k, Some(LINE));
        assert_eq!(o.kind, BuildKind::Official);
        assert_eq!(o.version.as_deref(), Some("v1.3.0"));
        assert_eq!(o.variant.as_deref(), Some("nvidia"));
        assert_eq!(o.label, "Oficial v1.3.0");
        assert_eq!(o.trusted_version(), Some("v1.3.0"));

        // BUILD.txt that lies does not make a native build official, and the version is the manifest's
        let n = classify(Some(NATIVE_C), &m, k, Some("LarpCity v9.9.9 - Windows AMD"));
        assert_eq!(n.kind, BuildKind::Native);
        assert_eq!(n.stage.as_deref(), Some("C"));
        assert_eq!(n.version.as_deref(), Some("v1.3.0"));
        assert!(!n.accepted);
        assert_eq!(n.label, "Nativa C (XeSS-FG + XeLL) sobre v1.3.0");

        let a = classify(Some(ACCEPTED_C), &m, k, Some(LINE));
        assert_eq!(a.kind, BuildKind::Native);
        assert!(a.accepted);

        let u = classify(Some("abcd1234ffff0000abcd1234ffff0000abcd1234ffff0000abcd1234ffff0000"), &m, k, Some(LINE));
        assert_eq!(u.kind, BuildKind::Unknown);
        assert_eq!(u.short.as_deref(), Some("ABCD1234"));
        assert_eq!(u.version, None);
        assert_eq!(u.trusted_version(), None);
        assert_eq!(u.build_txt.as_deref(), Some("v1.3.0"));
        assert!(u.is_custom());
        assert_eq!(u.label, "Personalizada (hash ABCD1234)");

        let x = classify(None, &m, k, Some(LINE));
        assert_eq!(x.kind, BuildKind::Missing);
        assert_eq!(x.trusted_version(), None);
    }

    #[test]
    fn manifest_replaces_sha_counts_as_official_without_the_table() {
        let m = manifests();
        let empty = Known::default();
        let o = classify(Some(OFFICIAL), &m, &empty, None);
        assert_eq!(o.kind, BuildKind::Official);
        assert_eq!(o.version.as_deref(), Some("v1.3.0"));
        assert_eq!(o.variant.as_deref(), Some("nvidia"));
        // no manifests, no table: the same hash is unknown
        assert_eq!(classify(Some(OFFICIAL), &[], &empty, Some(LINE)).kind, BuildKind::Unknown);
    }

    const NEW_131: &str = "64976E16BF2E3251C85A7C26401761DFB7C6A53293F0CA65FC4594CEBCA1E776";
    const LINE_131: &str = "LarpCity v1.3.1 - Windows NVIDIA (UPDATE)";

    fn build_txt_131(sha: &str) -> String {
        format!("{LINE_131}\nOfficial LarpCity builds come only from https://github.com/larpcity/larp/releases\nBranch: release/v1.3.1\nlarp.exe SHA-256: {sha}\n")
    }

    #[test]
    fn declared_sha_reads_the_build_txt_line() {
        assert_eq!(declared_sha(&build_txt_131(&NEW_131.to_lowercase())).as_deref(), Some(NEW_131));
        assert_eq!(declared_sha("\u{feff}LARP.EXE sha-256:   ABCD"), None);
        assert_eq!(declared_sha(LINE_131), None);
        assert_eq!(declared_sha("larp.exe SHA-256: zz"), None);
        let sha = "A".repeat(64);
        assert_eq!(declared_sha(&format!("ShieldSix LARP v1.3.1\nshield.exe SHA-256: {}\n", sha.to_lowercase())), Some(sha.clone()));
        assert_eq!(declared_sha(&format!("SHIELD.EXE sha-256:   {sha}")), Some(sha));
        assert_eq!(declared_sha("çççççççççççççççççç"), None);
    }

    #[test]
    fn new_official_release_by_build_txt_is_official_but_native_wins() {
        let m = manifests();
        let k = known();
        // a newer official the table does not list: BUILD.txt declaring this exe's hash makes it official
        let o = classify_declared(Some(NEW_131), &m, k, Some(LINE_131), Some(NEW_131));
        assert_eq!(o.kind, BuildKind::Official);
        assert_eq!(o.label, "Oficial v1.3.1");
        assert_eq!(o.variant.as_deref(), Some("nvidia"));
        // declared hash of another exe: still unknown
        assert_eq!(classify_declared(Some(NEW_131), &m, k, Some(LINE_131), Some(OFFICIAL)).kind, BuildKind::Unknown);
        assert_eq!(classify_declared(Some(NEW_131), &m, k, Some(LINE_131), None).kind, BuildKind::Unknown);
        // a native (or accepted) exe stays native even when BUILD.txt declares its hash
        let n = classify_declared(Some(ACCEPTED_C), &m, k, Some(LINE), Some(ACCEPTED_C));
        assert_eq!(n.kind, BuildKind::Native);
        assert!(n.accepted);
    }

    /// The final v1.3.1 has every rc.4 option, and stage Z (on it, made on I) all the stages below.
    #[test]
    fn v131_and_stage_z_tokens() {
        let k = known();
        let o = k.official.iter().find(|o| o.version.as_deref() == Some("v1.3.1")).expect("v1.3.1 in builds.json");
        assert_eq!(o.sha256, "8E0461E4868939D031B71E47AA9490D1A5B1C22535F41941280DB9664EA2DA96");
        assert_eq!(o.line.as_deref(), Some(LINE_131), "BUILD.txt first line of larp-v1.3.1-windows-UPDATE.zip");
        let official = BuildIdentity { kind: BuildKind::Official, version: Some("v1.3.1".into()), ..Default::default() };
        assert_eq!(option_tokens(&official), ["rc4"]);
        let old = BuildIdentity { kind: BuildKind::Official, version: Some("v1.3.0".into()), ..Default::default() };
        assert!(option_tokens(&old).is_empty());
        assert_eq!(lineage("Z", &[], k), ["C", "D", "E", "F", "I", "J", "Z"]);
        let z = BuildIdentity { kind: BuildKind::Native, version: Some("v1.3.1".into()), stage: Some("Z".into()), lineage: lineage("Z", &[], k), ..Default::default() };
        assert_eq!(option_tokens(&z), ["rc4", "C", "D", "E", "F", "I", "J", "Z"]);
        assert!(k.stages.contains_key("Z"));
    }

    /// Stage U (lot U) is made on Z: it reads every option of Z and the stages below, plus its own.
    #[test]
    fn stage_u_stands_on_z() {
        let k = known();
        assert!(k.stages.contains_key("U"));
        assert_eq!(k.based_on.get("U").map(String::as_str), Some("Z"));
        assert_eq!(lineage("U", &[], k), ["C", "D", "E", "F", "I", "J", "U", "Z"]);
        let u = BuildIdentity { kind: BuildKind::Native, version: Some("v1.3.1".into()), stage: Some("U".into()), lineage: lineage("U", &[], k), ..Default::default() };
        let t = option_tokens(&u);
        assert!(t.iter().any(|x| x == "Z") && t.iter().any(|x| x == "U") && t.iter().any(|x| x == "rc4"));
        // the manifest of Fonte\ wins over the table, as for every stage
        assert_eq!(lineage("U", &[("U".into(), "Z".into())], k), ["C", "D", "E", "F", "I", "J", "U", "Z"]);
    }

    #[test]
    fn learned_builds_still_read_and_merge() {
        let d = std::env::temp_dir().join(format!("shieldsix-learned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("known-builds.json");
        assert!(load_learned(&p).is_empty());
        // the file an older launcher wrote after installing v1.3.1: one good entry, one bad hash
        let e = KnownOfficial { sha256: NEW_131.into(), version: Some("v1.3.1".into()), variant: Some("nvidia".into()), line: Some(LINE_131.into()) };
        let text = serde_json::json!({ "official": [e.clone(), KnownOfficial { sha256: "zz".into(), version: None, variant: None, line: None }] });
        std::fs::write(&p, format!("\u{feff}{text}")).unwrap();
        let l = load_learned(&p);
        assert_eq!(l, vec![e]);
        let k = known_with(l);
        assert!(k.official.iter().any(|o| o.sha256 == OFFICIAL), "built-in kept");
        // without BUILD.txt's line (rewritten by hand), the learned table still says official v1.3.1
        let o = classify(Some(NEW_131), &manifests(), &k, None);
        assert_eq!(o.kind, BuildKind::Official);
        assert_eq!(o.version.as_deref(), Some("v1.3.1"));
        // a learned entry never shadows a built-in one of the same hash
        let fake = KnownOfficial { sha256: OFFICIAL.into(), version: Some("v0.0.1".into()), variant: None, line: None };
        let k2 = known_with(vec![fake]);
        assert_eq!(k2.official.iter().filter(|o| o.sha256 == OFFICIAL).count(), 1);
        // garbage file: empty, not an error
        std::fs::write(&p, "lixo").unwrap();
        assert!(load_learned(&p).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    const RC4: &str = "A8ADBCE46244E714F715E2BED0D6B56A47F12AB8DC01AC31A0AB1E869EA79782";
    const NATIVE_D_RC4: &str = "E080C55EFD6DCD232D02716C922470E2A8AA9C1E666472306C231B10EA607ABB";
    const LINE_RC4: &str = "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate) (UPDATE)";

    #[test]
    fn official_rc4_and_its_native_d_are_known() {
        let k = known();
        assert!(k.official.iter().any(|o| o.sha256 == RC4 && o.version.as_deref() == Some("v1.3.1-rc.4") && o.line.as_deref() == Some(LINE_RC4)));
        assert_eq!(k.stages.get("D").map(String::as_str), Some("XeSS-FG + XeLL + HUD-less"));
        // the official rc.4 exe by the table alone (no manifest, no BUILD.txt)
        let o = classify(Some(&RC4.to_lowercase()), &[], k, None);
        assert_eq!(o.kind, BuildKind::Official);
        assert_eq!(o.label, "Oficial v1.3.1-rc.4");
        assert_eq!(o.variant.as_deref(), Some("nvidia"));
        // with BUILD.txt's line too
        assert_eq!(classify(Some(RC4), &manifests(), k, Some(LINE_RC4)).label, "Oficial v1.3.1-rc.4");
        // the kit's stage D rebuilt on rc.4, even when BUILD.txt still says v1.3.0
        let mut m = manifests();
        m.push((
            "etapa-D-v1.3.1-rc.4".into(),
            NativeBuild { stage: "D".into(), for_build: LINE_RC4.into(), sha256: NATIVE_D_RC4.into(), replaces_sha256: RC4.into(), accepted_sha256: vec![], features: None },
        ));
        let n = classify(Some(NATIVE_D_RC4), &m, k, Some(LINE));
        assert_eq!(n.kind, BuildKind::Native);
        assert_eq!(n.stage.as_deref(), Some("D"));
        assert_eq!(n.version.as_deref(), Some("v1.3.1-rc.4"));
        assert_eq!(n.variant.as_deref(), Some("nvidia"));
        assert!(!n.accepted);
        assert_eq!(n.label, "Nativa D (XeSS-FG + XeLL + HUD-less) sobre v1.3.1-rc.4");
        assert_eq!(n.trusted_version(), Some("v1.3.1-rc.4"));
        // the v1.3.0 native C is still told apart
        assert_eq!(classify(Some(NATIVE_C), &m, k, Some(LINE_RC4)).label, "Nativa C (XeSS-FG + XeLL) sobre v1.3.0");
        // stage E on rc.4 (Fonte\etapa-E-v1.3.1-rc.4): named by builds.json, or by its own manifest's `features`
        const NATIVE_E_RC4: &str = "EEEE55EFD6DCD232D02716C922470E2A8AA9C1E666472306C231B10EA607ABB0";
        m.push((
            "etapa-E-v1.3.1-rc.4".into(),
            NativeBuild { stage: "E".into(), for_build: LINE_RC4.into(), sha256: NATIVE_E_RC4.into(), replaces_sha256: RC4.into(), accepted_sha256: vec![], features: None },
        ));
        assert_eq!(classify(Some(NATIVE_E_RC4), &m, k, Some(LINE_RC4)).label, "Nativa E (XeSS-FG + XeLL + HUD-less + estabilidade) sobre v1.3.1-rc.4");
        m.last_mut().unwrap().1.features = Some("XeSS-FG + XeLL + teste".into());
        assert_eq!(classify(Some(NATIVE_E_RC4), &m, k, Some(LINE_RC4)).label, "Nativa E (XeSS-FG + XeLL + teste) sobre v1.3.1-rc.4");
        m.last_mut().unwrap().1.features = Some("  ".into());
        assert_eq!(classify(Some(NATIVE_E_RC4), &m, k, Some(LINE_RC4)).features.as_deref(), Some("XeSS-FG + XeLL + HUD-less + estabilidade"));
        // the options each build reads (data\larp-opcoes.json `builds`): rc4 and the stages it stands on
        let tok = |sha: &str, line: &str| option_tokens(&classify(Some(sha), &m, k, Some(line)));
        assert_eq!(tok(NATIVE_E_RC4, LINE_RC4), ["rc4", "C", "D", "E"]);
        assert_eq!(tok(NATIVE_D_RC4, LINE_RC4), ["rc4", "C", "D"]);
        assert_eq!(tok(RC4, LINE_RC4), ["rc4"]);
        assert!(tok(OFFICIAL, LINE).is_empty());
        assert_eq!(tok(NATIVE_C, LINE), ["C"], "v1.3.0 native C: no rc.4 option, no D or later one");
        assert!(tok(&"ab".repeat(32), LINE_RC4).is_empty(), "custom: none");
        assert!(option_tokens(&classify(None, &m, k, Some(LINE_RC4))).is_empty());
        // F, J and I by builds.json alone: J reads what F, E and D brought, I (made on J) all of them
        const NATIVE_F_RC4: &str = "FFFF55EFD6DCD232D02716C922470E2A8AA9C1E666472306C231B10EA607ABB0";
        const NATIVE_J_RC4: &str = "AAAA55EFD6DCD232D02716C922470E2A8AA9C1E666472306C231B10EA607ABB0";
        const NATIVE_I_RC4: &str = "BBBB55EFD6DCD232D02716C922470E2A8AA9C1E666472306C231B10EA607ABB0";
        for (dir, stage, sha) in [("etapa-F-v1.3.1-rc.4", "F", NATIVE_F_RC4), ("etapa-J-v1.3.1-rc.4", "J", NATIVE_J_RC4), ("etapa-I-v1.3.1-rc.4", "I", NATIVE_I_RC4)] {
            m.push((dir.into(), NativeBuild { stage: stage.into(), for_build: LINE_RC4.into(), sha256: sha.into(), replaces_sha256: RC4.into(), accepted_sha256: vec![], features: None }));
        }
        let tok = |sha: &str, line: &str| option_tokens(&classify(Some(sha), &m, k, Some(line)));
        assert_eq!(tok(NATIVE_F_RC4, LINE_RC4), ["rc4", "C", "D", "E", "F"]);
        assert_eq!(tok(NATIVE_J_RC4, LINE_RC4), ["rc4", "C", "D", "E", "F", "J"]);
        assert_eq!(tok(NATIVE_I_RC4, LINE_RC4), ["rc4", "C", "D", "E", "F", "I", "J"]);
        assert_eq!(
            classify(Some(NATIVE_J_RC4), &m, k, Some(LINE_RC4)).label,
            "Nativa J (XeSS-FG + XeLL + HUD-less + estabilidade + tradutor NVIDIA + ritmo/threads) sobre v1.3.1-rc.4"
        );
        assert_eq!(
            classify(Some(NATIVE_I_RC4), &m, k, Some(LINE_RC4)).label,
            "Nativa I (XeSS-FG + XeLL + HUD-less + estabilidade + tradutor NVIDIA + ritmo/threads + preparo na CPU) sobre v1.3.1-rc.4"
        );
    }

    /// The stages a native build stands on come from the manifests' `basedOn` (any stage letter, no
    /// list in the code), builds.json only filling a stage no manifest places.
    #[test]
    fn lineage_follows_the_manifests_then_the_table() {
        let k = known();
        assert_eq!(k.based_on.get("J").map(String::as_str), Some("F"));
        assert_eq!(k.based_on.get("I").map(String::as_str), Some("J"));
        let links = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        // the kit's Fonte\ today: D on C (v1.3.0) and D on D (rc.4 rebuild), E on D, F on E, J on F, I on J
        let kit = links(&[("D", "C"), ("D", "D"), ("E", "D"), ("F", "E"), ("J", "F"), ("I", "J")]);
        assert_eq!(lineage("J", &kit, k), ["C", "D", "E", "F", "J"]);
        // a stage letter earlier in the alphabet made later (I on J) still reads J's switches
        assert_eq!(lineage("I", &kit, k), ["C", "D", "E", "F", "I", "J"]);
        // a future stage G made on J, known to no table: from its manifest alone
        let mut later = kit.clone();
        later.push(("G".into(), "J".into()));
        assert_eq!(lineage("G", &later, k), ["C", "D", "E", "F", "G", "J"]);
        // a stage no manifest and no table places: itself only
        assert_eq!(lineage("K", &later, k), ["K"]);
        // only the rc.4 rebuild of D (on itself) in Fonte\: the table gives C
        assert_eq!(lineage("D", &links(&[("D", "D")]), k), ["C", "D"]);
        // a manifest wins over the table (a J remade on E) and loops end
        assert_eq!(lineage("J", &links(&[("J", "E"), ("E", "J")]), k), ["E", "J"]);
        assert_eq!(lineage(" ", &kit, k), Vec::<String>::new());
        // tokens: the lineage when there is one, else the stage itself
        let mut n = BuildIdentity { kind: BuildKind::Native, stage: Some("G".into()), ..Default::default() };
        assert_eq!(option_tokens(&n), ["G"]);
        n.lineage = lineage("G", &later, k);
        assert_eq!(option_tokens(&n), ["C", "D", "E", "F", "G", "J"]);
        // read from the folders (BOM and a manifest without basedOn included)
        let d = std::env::temp_dir().join(format!("shieldsix-lineage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (dir, body) in [
            ("etapa-J", "\u{feff}{\"stage\": \"J\", \"basedOn\": \"F\"}"),
            ("etapa-F", "{\"stage\": \"F\", \"basedOn\": \"E\"}"),
            ("etapa-C", "{\"stage\": \"C\"}"),
            ("lixo", "nao e json"),
        ] {
            std::fs::create_dir_all(d.join("Fonte").join(dir)).unwrap();
            std::fs::write(d.join("Fonte").join(dir).join("BUILD-NATIVA.json"), body).unwrap();
        }
        assert_eq!(stage_links_in(&d), links(&[("F", "E"), ("J", "F")]));
        assert!(stage_links_in(&d.join("nada")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn identity_roundtrips_and_old_records_parse() {
        let u = classify(Some(NATIVE_C), &manifests(), known(), Some(LINE));
        let t = serde_json::to_string(&u).unwrap();
        assert!(t.contains("\"kind\":\"native\""));
        assert_eq!(serde_json::from_str::<BuildIdentity>(&t).unwrap(), u);
        let min: BuildIdentity = serde_json::from_str(r#"{"kind":"unknown"}"#).unwrap();
        assert_eq!(min.kind, BuildKind::Unknown);
    }

    #[test]
    fn cache_rehashes_only_when_size_or_time_change() {
        let d = std::env::temp_dir().join(format!("shieldsix-buildid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("larp.exe");
        std::fs::write(&f, b"one").unwrap();
        let calls = Cell::new(0);
        let h = |p: &Path| {
            calls.set(calls.get() + 1);
            larp::sha256_file(p)
        };
        let mut c = HashCache::default();
        let a = c.get(&f, h).unwrap();
        let b = c.get(&f, h).unwrap();
        assert_eq!(a, b);
        assert_eq!(calls.get(), 1);
        // other size
        std::fs::write(&f, b"three").unwrap();
        let c2 = c.get(&f, h).unwrap();
        assert_ne!(a, c2);
        assert_eq!(calls.get(), 2);
        // same size, other time
        std::fs::write(&f, b"four!").unwrap();
        let t = SystemTime::now() + std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(t).unwrap();
        let c3 = c.get(&f, h).unwrap();
        assert_ne!(c2, c3);
        assert_eq!(calls.get(), 3);
        assert_eq!(c3, larp::sha256_file(&f).unwrap());
        // gone: an error, not the old hash
        std::fs::remove_file(&f).unwrap();
        assert!(c.get(&f, h).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
