//! Installing (or updating) the DUKE-LARP-XESS kit in a LARP folder, from a zip made by
//! `duke.ps1 export` (entries under `DUKE-LARP-XESS/`): the one shipped with the launcher
//! (`resources/kit/duke-kit-<version>.zip` + `<zip>.sha256`) or one the owner picks.
//!
//! The zip is checked first (its SHA-256 when one is given, every entry a plain relative path,
//! `Installer/duke.ps1` present, nothing of a PC's own state), unpacked into a side folder in the
//! LARP folder, and only then copied in. A kit file already there with other content is copied to
//! `<LARP>\DUKE-LARP-XESS-antes-<time>\` first (and that copy checked) before it is replaced. Files
//! the zip does not have (Backups\state.json, Configurations\, Diagnostics\, the owner's own files)
//! are never touched, so an update keeps the profile, the choices and the kit's records.
//!
//! The kit's version is the `VERSION` file at the top of the kit folder (written into the zip by
//! `scripts\bundle-kit.ps1`, so an installed kit has it too). Producing the shipped zip:
//! `scripts\bundle-kit.ps1` (or `scripts\release-launcher.ps1`, which calls it): it exports the kit
//! from a copy in a temp folder, runs the scrub gate and writes the zip and its SHA-256 here.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::kit::{self, ActionResult, Outcome};
use crate::larp::{self, Larp};

/// The zip as shipped in the app's resources: `duke-kit-<version>.zip` (or the older fixed name),
/// its hash beside it in `<zip>.sha256`.
pub const BUNDLED_ZIP: &str = "duke-kit.zip";
pub const BUNDLED_PREFIX: &str = "duke-kit-";
/// The folder inside the zip that `duke.ps1 export` writes.
pub const ZIP_ROOT: &str = "DUKE-LARP-XESS";
/// The kit's version file, at the top of the kit folder.
pub const VERSION_FILE: &str = "VERSION";
/// Marks the kit's development folder (where the kit is edited): the launcher never offers or
/// installs a shipped kit over it, since that would put older files over newer work. Not exported
/// (`duke.ps1 export` takes only listed files; the scrub gate refuses `*.local`).
pub const DEV_MARKER: &str = "DEV.local";
/// Nothing bigger is unpacked (the real kit is a few hundred MB).
const MAX_TOTAL: u64 = 4 << 30;
/// Folders that hold one PC's own state: never taken from a zip.
const STATE_DIRS: [&str; 3] = ["Backups", "Diagnostics", "Configurations"];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KitBundle {
    /// A kit zip ships with this launcher.
    pub bundled: bool,
    /// Its SHA-256 file is there too (a zip without one is not installed).
    pub has_sha: bool,
    pub larp_found: bool,
    pub kit_found: bool,
    /// The shipped kit's version (its zip's `VERSION`, else the file name), when one ships.
    pub version: Option<String>,
    /// The installed kit's version (`<kit>\VERSION`); None when there is no kit or no such file.
    pub installed_version: Option<String>,
    /// A kit is installed and the shipped one is newer (or the installed one has no version).
    pub update_available: bool,
    /// The installed kit is the kit's development folder (has `DEV.local`): never updated from here.
    pub dev: bool,
}

/// The kit zip that ships with the launcher.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bundled {
    pub zip: Option<PathBuf>,
    pub sha: Option<String>,
    pub version: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct KitInstall {
    pub ok: bool,
    pub outcome: Outcome,
    /// Files written that were not there.
    pub added: u32,
    /// Files there with other content, saved to the backup folder and replaced.
    pub replaced: u32,
    /// Files already there with the same content.
    pub same: u32,
    /// The backup folder's name (inside the LARP folder), when a file was replaced.
    pub backup: Option<String>,
    /// duke.ps1 setup after the files (None when it did not run).
    pub setup: Option<ActionResult>,
    pub note: Option<String>,
    pub output: String,
}

/// The shipped zip, its expected hash and its version, from the resource folder
/// (`<resource_dir>\resources\kit`, in the install folder and in `target\<profile>` alike). With
/// more than one `duke-kit-<version>.zip` there, the newest version wins.
pub fn bundled(resource_dir: Option<&Path>) -> Bundled {
    let Some(dir) = resource_dir.map(|d| d.join("resources").join("kit")) else { return Bundled::default() };
    let mut found: Vec<(PathBuf, Option<String>)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            if !e.path().is_file() || !lower.ends_with(".zip") {
                return None;
            }
            if lower == BUNDLED_ZIP {
                return Some((e.path(), None));
            }
            let v = lower.strip_prefix(BUNDLED_PREFIX)?.strip_suffix(".zip")?;
            Some((e.path(), Some(name[BUNDLED_PREFIX.len()..BUNDLED_PREFIX.len() + v.len()].to_string())))
        })
        .collect();
    // newest first: a versioned name over the fixed one, a higher version over a lower one
    found.sort_by(|a, b| match (&a.1, &b.1) {
        (Some(x), Some(y)) => cmp_version(y, x).unwrap_or_else(|| y.cmp(x)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    let Some((zip, name_version)) = found.into_iter().next() else { return Bundled::default() };
    let sha = std::fs::read_to_string(format!("{}.sha256", zip.display())).ok().and_then(|t| parse_sha(&t));
    let version = zip_version(&zip).or(name_version);
    Bundled { zip: Some(zip), sha, version }
}

/// A version as written in a VERSION file: its first line, trimmed; None when empty or odd.
pub fn parse_version(text: &str) -> Option<String> {
    let v = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    let ok = !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
    ok.then(|| v.to_string())
}

/// The `VERSION` entry of a kit zip (`DUKE-LARP-XESS/VERSION`), read from its index.
pub fn zip_version(zip_file: &Path) -> Option<String> {
    let f = std::fs::File::open(zip_file).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name(&format!("{ZIP_ROOT}/{VERSION_FILE}")).ok()?;
    if e.size() > 4096 {
        return None;
    }
    let mut s = String::new();
    e.read_to_string(&mut s).ok()?;
    parse_version(&s)
}

/// The installed kit's version: `<kit>\VERSION`.
pub fn installed_version(kit_dir: &Path) -> Option<String> {
    std::fs::read_to_string(kit_dir.join(VERSION_FILE)).ok().and_then(|t| parse_version(&t))
}

/// Whether the kit folder is the kit's development folder (`<kit>\DEV.local`).
pub fn is_dev(kit_dir: &Path) -> bool {
    kit_dir.join(DEV_MARKER).is_file()
}

/// Compares two versions part by part as numbers (`2026.12.10.1430` against `2026.9.1`; a missing
/// part counts as 0, a leading `v` is ignored). None when a part is not a number.
pub fn cmp_version(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    fn parts(v: &str) -> Option<Vec<u64>> {
        let v = v.trim();
        let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
        v.split(['.', '-', '_', '+']).map(|p| p.parse::<u64>().ok()).collect()
    }
    let (x, y) = (parts(a)?, parts(b)?);
    let n = x.len().max(y.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    Some((0..n).map(|i| at(&x, i).cmp(&at(&y, i))).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal))
}

/// Whether the shipped kit should be offered over the installed one: it is newer, or the installed
/// kit says no version (installed by hand or by an older launcher), or the two cannot be compared
/// and differ.
pub fn update_available(shipped: Option<&str>, installed: Option<&str>) -> bool {
    match (shipped, installed) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(s), Some(i)) => match cmp_version(s, i) {
            Some(o) => o.is_gt(),
            None => !s.eq_ignore_ascii_case(i),
        },
    }
}

/// The hash in a `.sha256` file: the first 64-hex-digit word (bare, or `hash  name` as sha256sum writes).
pub fn parse_sha(text: &str) -> Option<String> {
    text.trim_start_matches('\u{feff}')
        .split_whitespace()
        .find(|w| w.len() == 64 && w.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|w| w.to_ascii_lowercase())
}

/// The path of an entry under the kit folder, or None to skip it (folders). Err for an entry
/// that must not be in a kit zip.
fn kit_rel(name: &str, has_root: bool) -> Result<Option<PathBuf>, String> {
    let n = name.replace('\\', "/");
    if n.ends_with('/') {
        return Ok(None);
    }
    let rest = if has_root {
        match n.split_once('/') {
            Some((top, rest)) if top.eq_ignore_ascii_case(ZIP_ROOT) => rest.to_string(),
            _ => return Err(format!("entrada fora de {ZIP_ROOT}/ no zip: {name}")),
        }
    } else {
        n
    };
    let rel = crate::update::safe_entry(&rest).ok_or_else(|| format!("entrada insegura no zip: {name}"))?;
    let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    if STATE_DIRS.iter().any(|d| d.eq_ignore_ascii_case(&top)) {
        return Err(format!("o zip traz o estado de outro PC: não é um kit exportado pelo ShieldSix"));
    }
    Ok(Some(rel))
}

/// Unpacks the kit zip into `stage` (relative paths under the kit folder). The zip library checks
/// each entry's CRC as it is read to the end. Returns the files, in zip order.
pub fn unpack(zip_file: &Path, stage: &Path) -> Result<Vec<PathBuf>, String> {
    let f = std::fs::File::open(zip_file).map_err(|e| format!("nao consegui abrir o zip: {e}"))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip invalido: {e}"))?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|e| e.name().to_string())).collect();
    let has_root = !names.is_empty()
        && names.iter().all(|n| n.replace('\\', "/").split('/').next().is_some_and(|t| t.eq_ignore_ascii_case(ZIP_ROOT)));
    let mut total = 0u64;
    let mut plan = Vec::new();
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(|e| format!("zip invalido: {e}"))?;
        if e.is_symlink() {
            return Err(format!("o zip tem um atalho: {}", e.name()));
        }
        if e.is_dir() {
            continue;
        }
        let Some(rel) = kit_rel(e.name(), has_root)? else { continue };
        total = total.saturating_add(e.size());
        if total > MAX_TOTAL {
            return Err("o zip e grande demais para ser um kit".into());
        }
        plan.push((i, rel));
    }
    if !plan.iter().any(|(_, r)| r == &Path::new("Installer").join("duke.ps1")) {
        return Err("o zip não é um kit: falta o instalador do kit".into());
    }
    for (i, rel) in &plan {
        let mut e = z.by_index(*i).map_err(|e| format!("zip invalido: {e}"))?;
        let to = stage.join(rel);
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("nao consegui criar {}: {e}", p.display()))?;
        }
        let mut buf = Vec::with_capacity(e.size() as usize);
        e.read_to_end(&mut buf).map_err(|err| format!("{} esta danificado no zip: {err}", rel.display()))?;
        std::fs::write(&to, &buf).map_err(|e| format!("nao consegui gravar {}: {e}", to.display()))?;
    }
    Ok(plan.into_iter().map(|(_, r)| r).collect())
}

/// Copies `src` to `dst` through a side name and checks the copy against `sha`.
fn put_checked(src: &Path, dst: &Path, sha: &str) -> Result<(), String> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("nao consegui criar {}: {e}", p.display()))?;
    }
    let tmp = dst.with_extension(format!("shieldsix-part-{}", std::process::id()));
    std::fs::copy(src, &tmp).map_err(|e| format!("nao consegui copiar {}: {e}", dst.display()))?;
    if larp::sha256_file(&tmp).map_err(|e| e.to_string())? != sha {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("a copia de {} saiu diferente", dst.display()));
    }
    std::fs::rename(&tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("nao consegui gravar {}: {e}", dst.display())
    })
}

/// Copies the unpacked kit at `stage` into `kit_dir`. A file there with other content is first
/// copied to `backup_dir` (checked by hash). `VERSION` goes last, so a kit cut short is never taken
/// for the new one. On any error the files already replaced come back from `backup_dir`, the ones
/// added go, and the kit is as before. Returns (added, replaced, same).
pub fn place(stage: &Path, files: &[PathBuf], kit_dir: &Path, backup_dir: &Path, say: &mut dyn FnMut(String)) -> Result<(u32, u32, u32), String> {
    let (mut added, mut replaced, mut same) = (0u32, 0u32, 0u32);
    // (path, the old file's hash when it was replaced)
    let mut done: Vec<(PathBuf, Option<String>)> = Vec::new();
    let version = Path::new(VERSION_FILE);
    let ordered = files.iter().filter(|r| r.as_path() != version).chain(files.iter().filter(|r| r.as_path() == version));
    for rel in ordered {
        let step = (|| -> Result<Option<Option<String>>, String> {
            let src = stage.join(rel);
            let dst = kit_dir.join(rel);
            let sha = larp::sha256_file(&src).map_err(|e| format!("nao consegui ler {}: {e}", rel.display()))?;
            let old = if dst.is_file() {
                let old = larp::sha256_file(&dst).map_err(|e| format!("nao consegui ler {}: {e}", rel.display()))?;
                if old == sha {
                    return Ok(None);
                }
                put_checked(&dst, &backup_dir.join(rel), &old)?;
                Some(old)
            } else {
                None
            };
            put_checked(&src, &dst, &sha)?;
            Ok(Some(old))
        })();
        match step {
            Ok(None) => same += 1,
            Ok(Some(old)) => {
                if old.is_some() {
                    say(format!("guardado antes de trocar: {}", rel.display()));
                    replaced += 1;
                } else {
                    added += 1;
                }
                done.push((rel.clone(), old));
            }
            Err(e) => {
                let back = undo_place(&done, kit_dir, backup_dir);
                return Err(match back {
                    Ok(()) => format!("{e}. O kit anterior foi mantido."),
                    Err(b) => format!("{e}. Nao consegui devolver tudo ({b}): os arquivos de antes estao em {}.", backup_dir.display()),
                });
            }
        }
    }
    Ok((added, replaced, same))
}

/// Undoes [`place`]: the replaced files back from `backup_dir` (checked by hash), the added ones removed.
fn undo_place(done: &[(PathBuf, Option<String>)], kit_dir: &Path, backup_dir: &Path) -> Result<(), String> {
    let mut first_err = None;
    for (rel, old) in done.iter().rev() {
        let dst = kit_dir.join(rel);
        let r = match old {
            Some(sha) => put_checked(&backup_dir.join(rel), &dst, sha),
            None => std::fs::remove_file(&dst).map_err(|e| format!("nao consegui tirar {}: {e}", rel.display())),
        };
        if let Err(e) = r {
            first_err.get_or_insert(e);
        }
    }
    match first_err {
        None => {
            // everything is back: the copies of this run are not needed
            let _ = std::fs::remove_dir_all(backup_dir);
            Ok(())
        }
        Some(e) => Err(e),
    }
}

/// Leftovers of earlier kit installs in the LARP folder: unpack folders (`.shieldsix-kit-*`) and
/// every backup of replaced files (`DUKE-LARP-XESS-antes-*`) but the newest. Returns what it removed.
pub fn clean_leftovers(root: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else { return Vec::new() };
    let dirs: Vec<String> = rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let antes = format!("{ZIP_ROOT}-antes-");
    let mut backups: Vec<&String> = dirs.iter().filter(|n| n.starts_with(&antes)).collect();
    // the stamp (yyyymmdd-hhmmss) sorts by time
    backups.sort();
    backups.pop();
    let mut gone = Vec::new();
    for n in dirs.iter().filter(|n| n.starts_with(".shieldsix-kit-")).chain(backups) {
        if std::fs::remove_dir_all(root.join(n)).is_ok() {
            gone.push(n.clone());
        }
    }
    gone
}

/// Unpacks and copies the kit zip into the LARP folder, then runs `duke.ps1 setup` when `setup`.
pub fn install(larp: &Larp, zip_file: &Path, expected_sha: Option<&str>, setup: bool, emit: &(dyn Fn(String) + Sync)) -> KitInstall {
    let fail = |why: &str| KitInstall { ok: false, outcome: Outcome::Fail, note: Some(why.to_string()), ..KitInstall::default() };
    if kit::game_running() {
        return fail("Feche o jogo antes de instalar o kit.");
    }
    let Some(held) = kit::hold_patient() else {
        return fail("Outra acao do kit ainda esta rodando. Espere ela terminar.");
    };
    install_held(larp, zip_file, expected_sha, setup.then_some(&held), emit)
}

/// As [`install`], under the kit's lock the caller holds; `setup` (with that lock) runs duke.ps1 setup after.
/// The tests call this without the lock, so another test holding it never makes them fail.
fn install_held(larp: &Larp, zip_file: &Path, expected_sha: Option<&str>, setup: Option<&kit::Held>, emit: &(dyn Fn(String) + Sync)) -> KitInstall {
    let mut out = String::new();
    let mut say = |l: String| {
        out.push_str(&l);
        out.push('\n');
        emit(l);
    };
    let fail = |why: String, out: String| KitInstall { ok: false, outcome: Outcome::Fail, note: Some(why), output: out, ..KitInstall::default() };
    if is_dev(&larp.kit()) {
        return fail("Esta e a pasta de desenvolvimento do kit (tem DEV.local): o launcher nao instala um kit por cima dela. Nada foi mudado.".into(), out);
    }
    if let Some(want) = expected_sha {
        say("Conferindo o SHA-256 do zip do kit...".into());
        match larp::sha256_file(zip_file) {
            Ok(got) if got.eq_ignore_ascii_case(want) => say("SHA-256 confere.".into()),
            Ok(_) => return fail("O zip do kit nao confere com o SHA-256 esperado: nada foi instalado.".into(), out),
            Err(e) => return fail(format!("Nao consegui ler o zip do kit: {e}"), out),
        }
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let stage = larp.root.join(format!(".shieldsix-kit-{stamp}"));
    let backup_name = format!("{ZIP_ROOT}-antes-{stamp}");
    let backup_dir = larp.root.join(&backup_name);
    say("Abrindo o zip do kit...".into());
    let placed = unpack(zip_file, &stage).and_then(|files| {
        say(format!("{} arquivos no zip. Copiando para a pasta do kit...", files.len()));
        place(&stage, &files, &larp.kit(), &backup_dir, &mut say)
    });
    // the side folder is this run's own; older ones and all but the newest backup go too
    let _ = std::fs::remove_dir_all(&stage);
    for n in clean_leftovers(&larp.root) {
        say(format!("sobra de uma instalacao anterior do kit apagada: {n}"));
    }
    kit::invalidate_status();
    let (added, replaced, same) = match placed {
        Ok(n) => n,
        Err(e) => return fail(format!("Kit nao instalado: {e}"), out),
    };
    say(format!("Kit copiado: {added} novos, {replaced} trocados, {same} iguais."));
    let backup = (replaced > 0).then(|| {
        say(format!("Os arquivos trocados foram guardados em {backup_name}."));
        backup_name.clone()
    });
    let setup_r = setup.map(|held| {
        say("=== duke.ps1 setup".into());
        // its lines go to the screen as they come; its own output is in `setup`
        let r = kit::run_duke_held(larp, &["setup"], emit, held);
        say(format!("setup terminou com codigo {}", r.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())));
        r
    });
    let outcome = setup_r.as_ref().map(|r| r.outcome).unwrap_or(Outcome::Ok);
    let note = setup_r.as_ref().and_then(|r| r.note.clone());
    KitInstall { ok: outcome != Outcome::Fail, outcome, added, replaced, same, backup, setup: setup_r, note, output: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-kitpkg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (n, b) in entries {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn sha_files_read_bare_or_with_a_name() {
        let h = "A".repeat(64);
        assert_eq!(parse_sha(&h), Some("a".repeat(64)));
        assert_eq!(parse_sha(&format!("\u{feff}{h}  duke-kit.zip\r\n")), Some("a".repeat(64)));
        assert_eq!(parse_sha("SHA256 nada"), None);
        assert_eq!(parse_sha(&"g".repeat(64)), None);
    }

    #[test]
    fn entries_are_checked() {
        assert_eq!(kit_rel("DUKE-LARP-XESS/Installer/duke.ps1", true).unwrap(), Some(Path::new("Installer").join("duke.ps1")));
        assert_eq!(kit_rel("DUKE-LARP-XESS/Docs/", true).unwrap(), None);
        assert_eq!(kit_rel("Installer/duke.ps1", false).unwrap(), Some(Path::new("Installer").join("duke.ps1")));
        assert!(kit_rel("Outro/x.txt", true).is_err());
        assert!(kit_rel("DUKE-LARP-XESS/../bin/larp.exe", true).is_err());
        assert!(kit_rel("DUKE-LARP-XESS/C:/x", true).is_err());
        assert!(kit_rel("DUKE-LARP-XESS/Backups/state.json", true).is_err());
        assert!(kit_rel("diagnostics/x.log", false).is_err());
    }

    #[test]
    fn kit_zip_installs_without_losing_existing_files() {
        let base = tmp("install");
        let larp = Larp::new(base.join("Larp"));
        std::fs::create_dir_all(larp.bin()).unwrap();
        let zip = base.join("kit.zip");
        zip_of(
            &zip,
            &[
                ("DUKE-LARP-XESS/Installer/duke.ps1", b"duke v2"),
                ("DUKE-LARP-XESS/Profiles/7-intel-nativo.json", b"{}"),
                ("DUKE-LARP-XESS/README.md", b"leia"),
            ],
        );
        // already there: one file the same, one different, one the zip does not have
        let k = larp.kit();
        std::fs::create_dir_all(k.join("Installer")).unwrap();
        std::fs::write(k.join("Installer").join("duke.ps1"), b"duke v1 edited").unwrap();
        std::fs::write(k.join("README.md"), b"leia").unwrap();
        std::fs::write(k.join("mine.txt"), b"mine").unwrap();
        let sha = larp::sha256_file(&zip).unwrap();

        // a wrong hash installs nothing
        let r = install_held(&larp, &zip, Some(&"0".repeat(64)), None, &|_| {});
        assert!(!r.ok && r.note.unwrap().contains("SHA-256"));
        assert_eq!(std::fs::read(k.join("Installer").join("duke.ps1")).unwrap(), b"duke v1 edited");

        let r = install_held(&larp, &zip, Some(&sha.to_uppercase()), None, &|_| {});
        assert!(r.ok, "{}", r.output);
        assert_eq!((r.added, r.replaced, r.same), (1, 1, 1));
        assert_eq!(std::fs::read(k.join("Installer").join("duke.ps1")).unwrap(), b"duke v2");
        assert_eq!(std::fs::read(k.join("mine.txt")).unwrap(), b"mine");
        let b = r.backup.unwrap();
        assert!(b.starts_with("DUKE-LARP-XESS-antes-"));
        assert_eq!(std::fs::read(larp.root.join(&b).join("Installer").join("duke.ps1")).unwrap(), b"duke v1 edited");
        // no side folders left behind
        let left: Vec<String> = std::fs::read_dir(&larp.root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(!left.iter().any(|n| n.starts_with(".shieldsix-kit")), "{left:?}");
        assert!(larp.kit_found());

        // again: all the same, nothing backed up
        let r = install_held(&larp, &zip, None, None, &|_| {});
        assert_eq!((r.added, r.replaced, r.same, r.backup), (0, 0, 3, None));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_kit_update_cut_short_puts_the_old_kit_back() {
        let base = tmp("rollback");
        let larp = Larp::new(base.join("Larp"));
        std::fs::create_dir_all(larp.bin()).unwrap();
        let k = larp.kit();
        let v1 = base.join("v1.zip");
        zip_of(&v1, &[("DUKE-LARP-XESS/VERSION", b"1.0"), ("DUKE-LARP-XESS/Installer/duke.ps1", b"duke v1"), ("DUKE-LARP-XESS/Installer/m1.ps1", b"m v1")]);
        assert!(install_held(&larp, &v1, None, None, &|_| {}).ok);
        // v2: VERSION first in the zip, one file replaced, one added, then one that cannot be written
        let v2 = base.join("v2.zip");
        zip_of(
            &v2,
            &[
                ("DUKE-LARP-XESS/VERSION", b"2.0"),
                ("DUKE-LARP-XESS/Installer/duke.ps1", b"duke v2"),
                ("DUKE-LARP-XESS/Installer/novo.ps1", b"novo"),
                ("DUKE-LARP-XESS/Profiles/preso.json", b"{}"),
            ],
        );
        // a folder where the file goes: its copy fails, as a file held by the antivirus would
        std::fs::create_dir_all(k.join("Profiles").join("preso.json").join("x")).unwrap();
        let r = install_held(&larp, &v2, None, None, &|_| {});
        assert!(!r.ok);
        assert!(r.note.as_deref().unwrap_or("").contains("kit anterior foi mantido"), "{:?}", r.note);
        // the kit is v1 again, whole: nothing of v2 stays
        assert_eq!(installed_version(&k).as_deref(), Some("1.0"));
        assert_eq!(std::fs::read(k.join("Installer").join("duke.ps1")).unwrap(), b"duke v1");
        assert_eq!(std::fs::read(k.join("Installer").join("m1.ps1")).unwrap(), b"m v1");
        assert!(!k.join("Installer").join("novo.ps1").exists());
        // no backup folder nor unpack folder left (everything went back)
        let left: Vec<String> = std::fs::read_dir(&larp.root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(!left.iter().any(|n| n.starts_with(".shieldsix-kit") || n.starts_with("DUKE-LARP-XESS-antes-")), "{left:?}");
        // the blocker gone, v2 goes in and VERSION says so
        std::fs::remove_dir_all(k.join("Profiles").join("preso.json")).unwrap();
        let r = install_held(&larp, &v2, None, None, &|_| {});
        assert!(r.ok, "{}", r.output);
        assert_eq!(installed_version(&k).as_deref(), Some("2.0"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn leftovers_of_earlier_installs_go_and_the_newest_backup_stays() {
        let base = tmp("leftovers");
        for n in [".shieldsix-kit-20261212-042916", "DUKE-LARP-XESS-antes-20261212-040000", "DUKE-LARP-XESS-antes-20261212-050000", "DUKE-LARP-XESS-antes-20261211-235959"] {
            std::fs::create_dir_all(base.join(n).join("Installer")).unwrap();
            std::fs::write(base.join(n).join("Installer").join("duke.ps1"), b"x").unwrap();
        }
        // the kit itself, the game's folders and a file with a like name are never touched
        std::fs::create_dir_all(base.join("DUKE-LARP-XESS").join("Backups")).unwrap();
        std::fs::create_dir_all(base.join("bin")).unwrap();
        std::fs::write(base.join("DUKE-LARP-XESS-antes-nota.txt"), b"x").unwrap();
        let mut gone = clean_leftovers(&base);
        gone.sort();
        assert_eq!(gone, [".shieldsix-kit-20261212-042916", "DUKE-LARP-XESS-antes-20261211-235959", "DUKE-LARP-XESS-antes-20261212-040000"]);
        assert!(base.join("DUKE-LARP-XESS-antes-20261212-050000").is_dir());
        assert!(base.join("DUKE-LARP-XESS").join("Backups").is_dir() && base.join("bin").is_dir());
        assert!(base.join("DUKE-LARP-XESS-antes-nota.txt").is_file());
        assert!(clean_leftovers(&base).is_empty(), "once");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn zips_that_are_not_a_kit_are_refused() {
        let base = tmp("refuse");
        let larp = Larp::new(base.join("Larp"));
        std::fs::create_dir_all(larp.bin()).unwrap();
        let no_duke = base.join("a.zip");
        zip_of(&no_duke, &[("DUKE-LARP-XESS/README.md", b"x")]);
        assert!(install_held(&larp, &no_duke, None, None, &|_| {}).note.unwrap().contains("falta o instalador do kit"));
        let state = base.join("b.zip");
        zip_of(&state, &[("DUKE-LARP-XESS/Installer/duke.ps1", b"x"), ("DUKE-LARP-XESS/Backups/state.json", b"{}")]);
        assert!(!install_held(&larp, &state, None, None, &|_| {}).ok);
        let evil = base.join("c.zip");
        zip_of(&evil, &[("DUKE-LARP-XESS/Installer/duke.ps1", b"x"), ("DUKE-LARP-XESS/../../evil.txt", b"x")]);
        assert!(!install_held(&larp, &evil, None, None, &|_| {}).ok);
        assert!(!base.join("evil.txt").exists());
        // nothing of a refused zip reached the kit folder
        assert!(!larp.kit().exists());
        let junk = base.join("d.zip");
        std::fs::write(&junk, b"not a zip").unwrap();
        assert!(!install_held(&larp, &junk, None, None, &|_| {}).ok);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn bundled_zip_is_optional() {
        let base = tmp("bundle");
        assert_eq!(bundled(None), Bundled::default());
        assert_eq!(bundled(Some(&base)), Bundled::default());
        let d = base.join("resources").join("kit");
        std::fs::create_dir_all(&d).unwrap();
        // only the readme that keeps the resource glob happy: no kit
        std::fs::write(d.join("LEIA-ME.txt"), b"x").unwrap();
        assert_eq!(bundled(Some(&base)), Bundled::default());
        // the older fixed name still works
        std::fs::write(d.join(BUNDLED_ZIP), b"z").unwrap();
        std::fs::write(d.join("duke-kit.zip.sha256"), "b".repeat(64)).unwrap();
        assert_eq!(bundled(Some(&base)), Bundled { zip: Some(d.join(BUNDLED_ZIP)), sha: Some("b".repeat(64)), version: None });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn bundled_zip_with_a_version_wins_and_reads_its_version_file() {
        let base = tmp("bundlever");
        let d = base.join("resources").join("kit");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(BUNDLED_ZIP), b"z").unwrap();
        zip_of(&d.join("duke-kit-2026.9.1.zip"), &[("DUKE-LARP-XESS/Installer/duke.ps1", b"x")]);
        // a higher version by number (10 > 9), its VERSION entry saying the same
        zip_of(&d.join("duke-kit-2026.10.2.0915.zip"), &[("DUKE-LARP-XESS/VERSION", b"2026.10.2.0915\r\n"), ("DUKE-LARP-XESS/Installer/duke.ps1", b"x")]);
        std::fs::write(d.join("duke-kit-2026.10.2.0915.zip.sha256"), format!("{}  duke-kit-2026.10.2.0915.zip\n", "C".repeat(64))).unwrap();
        let b = bundled(Some(&base));
        assert_eq!(b.zip, Some(d.join("duke-kit-2026.10.2.0915.zip")));
        assert_eq!(b.sha, Some("c".repeat(64)));
        assert_eq!(b.version.as_deref(), Some("2026.10.2.0915"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn versions_compare_by_number() {
        use std::cmp::Ordering::*;
        assert_eq!(cmp_version("2026.12.10.1430", "2026.9.30.2359"), Some(Greater));
        assert_eq!(cmp_version("1.2", "1.2.0.0"), Some(Equal));
        assert_eq!(cmp_version("v1.10", "1.9"), Some(Greater));
        assert_eq!(cmp_version("1.2-3", "1.2.4"), Some(Less));
        assert_eq!(cmp_version("1.2beta", "1.2"), None);
        assert!(update_available(Some("2026.12.10"), Some("2026.12.9.2359")));
        assert!(!update_available(Some("2026.12.10"), Some("2026.12.10.0")));
        assert!(!update_available(Some("2026.1.1"), Some("2026.12.10")));
        assert!(update_available(Some("2026.12.10"), None));
        assert!(!update_available(None, Some("1")));
        assert!(!update_available(Some("abc"), Some("ABC")));
        assert!(update_available(Some("abc"), Some("abd")));
        assert_eq!(parse_version("\u{feff} 2026.12.10.1430 \r\nresto"), Some("2026.12.10.1430".into()));
        assert_eq!(parse_version("   "), None);
        assert_eq!(parse_version("1.0 com espaco"), None);
    }

    #[test]
    fn kit_update_keeps_the_records_profile_and_choices_of_this_pc() {
        let base = tmp("update");
        let larp = Larp::new(base.join("Larp"));
        std::fs::create_dir_all(larp.bin()).unwrap();
        let k = larp.kit();
        // a kit set up on this PC: v1, its records, its configurations and diagnostics, a profile the owner edited
        let v1 = base.join("v1.zip");
        zip_of(
            &v1,
            &[
                ("DUKE-LARP-XESS/VERSION", b"2026.11.1.1000"),
                ("DUKE-LARP-XESS/Installer/duke.ps1", b"duke v1"),
                ("DUKE-LARP-XESS/Profiles/5-xess-fg.json", b"{\"v\":1}"),
            ],
        );
        assert!(install_held(&larp, &v1, None, None, &|_| {}).ok);
        assert_eq!(installed_version(&k).as_deref(), Some("2026.11.1.1000"));
        let state = br#"{"machine":"PC","profile":"7-intel-nativo","edits":[]}"#;
        std::fs::create_dir_all(k.join("Backups").join("original-1")).unwrap();
        std::fs::write(k.join("Backups").join("state.json"), state).unwrap();
        std::fs::write(k.join("Backups").join("original-1").join("settings.ini"), b"orig").unwrap();
        std::fs::create_dir_all(k.join("Configurations")).unwrap();
        std::fs::write(k.join("Configurations").join("escolhas.json"), b"{\"heap\":2048}").unwrap();
        std::fs::create_dir_all(k.join("Diagnostics")).unwrap();
        std::fs::write(k.join("Diagnostics").join("baseline.json"), b"{}").unwrap();
        std::fs::write(k.join("Profiles").join("9-meu.json"), b"{\"mine\":true}").unwrap();

        // the launcher ships v2: newer, offered, installed over it
        let v2 = base.join("v2.zip");
        zip_of(
            &v2,
            &[
                ("DUKE-LARP-XESS/VERSION", b"2026.12.10.1430"),
                ("DUKE-LARP-XESS/Installer/duke.ps1", b"duke v2"),
                ("DUKE-LARP-XESS/Profiles/5-xess-fg.json", b"{\"v\":2}"),
            ],
        );
        assert!(update_available(zip_version(&v2).as_deref(), installed_version(&k).as_deref()));
        let sha = larp::sha256_file(&v2).unwrap();
        let r = install_held(&larp, &v2, Some(&sha), None, &|_| {});
        assert!(r.ok, "{}", r.output);
        assert_eq!((r.added, r.replaced, r.same), (0, 3, 0));
        assert_eq!(installed_version(&k).as_deref(), Some("2026.12.10.1430"));
        assert!(!update_available(zip_version(&v2).as_deref(), installed_version(&k).as_deref()));
        assert_eq!(std::fs::read(k.join("Installer").join("duke.ps1")).unwrap(), b"duke v2");
        // this PC's own state is untouched
        assert_eq!(std::fs::read(k.join("Backups").join("state.json")).unwrap(), state);
        assert_eq!(std::fs::read(k.join("Backups").join("original-1").join("settings.ini")).unwrap(), b"orig");
        assert_eq!(std::fs::read(k.join("Configurations").join("escolhas.json")).unwrap(), b"{\"heap\":2048}");
        assert_eq!(std::fs::read(k.join("Diagnostics").join("baseline.json")).unwrap(), b"{}");
        assert_eq!(std::fs::read(k.join("Profiles").join("9-meu.json")).unwrap(), b"{\"mine\":true}");
        // the replaced v1 files are kept aside, checked
        let b = larp.root.join(r.backup.unwrap());
        assert_eq!(std::fs::read(b.join("Profiles").join("5-xess-fg.json")).unwrap(), b"{\"v\":1}");
        assert_eq!(std::fs::read(b.join(VERSION_FILE)).unwrap(), b"2026.11.1.1000");

        // the kit's development folder: never installed over, nothing changed
        assert!(!is_dev(&k));
        std::fs::write(k.join(DEV_MARKER), b"").unwrap();
        assert!(is_dev(&k));
        let r = install_held(&larp, &v2, Some(&sha), None, &|_| {});
        assert!(!r.ok);
        assert!(r.note.as_deref().unwrap_or("").contains("desenvolvimento"));
        assert_eq!(std::fs::read(k.join("Installer").join("duke.ps1")).unwrap(), b"duke v2");
        let _ = std::fs::remove_dir_all(&base);
    }
}
