//! Ferramentas da tela Kit que nao passam pelo duke.ps1:
//! - juntar logs para suporte: o proprio `larp zip-logs` (apps/larp/src/ziplogs.rs no LARP 1.3.0),
//!   com as mesmas pastas que o launch.ps1 da (LARP_CACHE_DIR = <Larp>\cache, LARP_DATA_DIR = <Larp>\data);
//! - limpar o cache de shaders: apaga o conteudo de <Larp>\cache\shaders e <Larp>\cache\pipelines
//!   (o LARP_CACHE_DIR do launch.ps1, linha 42). dstorage e images ficam; as pastas em si ficam.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::larp::{self, Larp};

/// Subpastas do cache que guardam shaders traduzidos e pipelines compilados.
pub const SHADER_PARTS: [&str; 2] = ["shaders", "pipelines"];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ZipLogs {
    pub ok: bool,
    /// Caminho do zip que o larp escreveu (dentro da pasta do LARP).
    pub zip: Option<String>,
    pub kb: Option<u64>,
    /// Arquivos que o larp disse ter posto no zip.
    pub files: u32,
    pub output: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CacheInfo {
    pub dir: String,
    pub exists: bool,
    pub bytes: u64,
    pub files: u64,
    /// Earlier games left a list of pipelines: "Preparar shaders" has something to make.
    pub list: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CacheClear {
    pub ok: bool,
    pub freed: u64,
    pub files: u64,
    /// Itens que nao sairam (arquivo em uso, sem permissao).
    pub failed: u64,
    pub output: String,
}

#[derive(Serialize, Clone)]
struct Line {
    action: &'static str,
    line: String,
}

fn current() -> Result<Larp, String> {
    larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo em Sobre.".to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

// ------------------------------------------------------------------ zip-logs

/// A linha final do `larp zip-logs`: "Logs zipped (12 KB): C:\...\logs\larp-logs-....zip".
pub fn parse_zipped(out: &str) -> Option<(u64, PathBuf)> {
    out.lines().rev().find_map(|l| {
        let rest = l.trim().strip_prefix("Logs zipped (")?;
        let (kb, path) = rest.split_once(" KB): ")?;
        let kb: u64 = kb.trim().parse().ok()?;
        let path = path.trim();
        (!path.is_empty()).then(|| (kb, PathBuf::from(path)))
    })
}

/// O zip so conta se ficou dentro da pasta do LARP (logs\ ou a raiz), onde o larp o escreve.
pub fn zip_inside(root: &Path, zip: &Path) -> bool {
    let ext = zip.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let parent = zip.parent().map(Path::to_path_buf);
    ext && (parent.as_deref() == Some(root) || parent.as_deref() == Some(&root.join("logs")))
}

/// `p` para a tela: "C:\...\pasta" (o helper do PC Setup), nunca as pastas do dono.
pub fn short(p: &Path) -> String {
    crate::pcsetup::short_path(p)
}

/// `text` com cada caminho sob `root` (maiusculas ou nao) trocado pela forma curta da raiz:
/// "C:\Users\x\Larp\logs\a.zip" vira "C:\...\Larp\logs\a.zip".
pub fn hide_root(text: &str, root: &Path) -> String {
    let full = root.to_string_lossy();
    let full = full.trim_end_matches(['\\', '/']);
    if full.is_empty() {
        return text.to_string();
    }
    let short = short(root);
    // ASCII lower case keeps every byte offset, so the indices fit the original text
    let (lt, lf) = (text.to_ascii_lowercase(), full.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(i) = lt[from..].find(&lf) {
        let at = from + i;
        out.push_str(&text[from..at]);
        out.push_str(&short);
        from = at + lf.len();
    }
    out.push_str(&text[from..]);
    out
}

/// O resultado para a tela (caminhos curtos) e o zip com o caminho completo (so para o Explorer).
fn zip_logs_at(l: &Larp, emit: &dyn Fn(String)) -> (ZipLogs, Option<PathBuf>) {
    let (r, full) = zip_logs_raw(l, &|line: String| emit(hide_root(&line, &l.root)));
    let r = ZipLogs { zip: r.zip.as_deref().map(|z| hide_root(z, &l.root)), output: hide_root(&r.output, &l.root), ..r };
    (r, full)
}

fn zip_logs_raw(l: &Larp, emit: &dyn Fn(String)) -> (ZipLogs, Option<PathBuf>) {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(l.exe());
    c.arg("zip-logs").current_dir(&l.root).creation_flags(larp::CREATE_NO_WINDOW);
    // como o launch.ps1: nada de LARP_* herdado, e as pastas do pacote
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_ascii_uppercase().starts_with("LARP_")) {
        c.env_remove(k);
    }
    c.env("LARP_CACHE_DIR", l.root.join("cache")).env("LARP_DATA_DIR", l.root.join("data"));
    // a shield.exe of our own, not the game (game::spawn_own)
    let out = match crate::game::output_own(&mut c, std::time::Duration::from_secs(120)) {
        Ok(o) => o,
        Err(e) => {
            let msg = format!("Nao deu para rodar o {}: {e}", l.exe_name());
            emit(msg.clone());
            return (ZipLogs { ok: false, zip: None, kb: None, files: 0, output: msg }, None);
        }
    };
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        emit(line.to_string());
    }
    let files = text.lines().filter(|l| l.trim_start().starts_with("in the zip: ")).count() as u32;
    match parse_zipped(&text).filter(|(_, p)| zip_inside(&l.root, p) && p.is_file()) {
        Some((kb, p)) if out.status.success() => (ZipLogs { ok: true, zip: Some(p.to_string_lossy().into_owned()), kb: Some(kb), files, output: text }, Some(p)),
        _ => (ZipLogs { ok: false, zip: None, kb: None, files, output: text }, None),
    }
}

#[tauri::command]
pub async fn zip_logs(app: AppHandle) -> Result<ZipLogs, String> {
    blocking(move || {
        let l = current()?;
        if !l.exe().is_file() {
            return Err("O programa do jogo não foi encontrado na pasta do jogo. Escolha a pasta de novo em Sobre.".into());
        }
        let emit = |line: String| {
            let _ = app.emit("kit-output", Line { action: "zip_logs", line });
        };
        let (r, full) = zip_logs_at(&l, &emit);
        // mostra o zip no Explorer, ja selecionado (o caminho completo fica aqui, nunca vai a tela)
        if let Some(z) = full {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", z.display())).creation_flags(larp::CREATE_NO_WINDOW).spawn();
        }
        Ok(r)
    })
    .await
}

// ------------------------------------------------------------------ cache de shaders

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Bytes e arquivos sob `dir`, sem seguir links nem junctions.
pub fn tree_size(dir: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = fs::symlink_metadata(e.path()) else { continue };
            if m.file_type().is_symlink() {
                continue;
            } else if m.is_dir() {
                stack.push(e.path());
            } else {
                bytes += m.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

pub fn cache_info(cache: &Path) -> CacheInfo {
    let (mut bytes, mut files) = (0, 0);
    for part in SHADER_PARTS {
        let d = cache.join(part);
        if d.is_dir() && !is_link(&d) {
            let (b, f) = tree_size(&d);
            bytes += b;
            files += f;
        }
    }
    CacheInfo { dir: short(cache), exists: cache.is_dir(), bytes, files, list: crate::game::has_pipeline_list(cache) }
}

/// Apaga o conteudo de cache\shaders e cache\pipelines. As pastas ficam (o larp as recria de qualquer
/// jeito); link ou junction nunca e seguido: um link dentro e removido como link, um link no lugar da
/// pasta e deixado como esta.
pub fn clear_cache(cache: &Path) -> CacheClear {
    let mut out = Vec::new();
    let (mut freed, mut files, mut failed) = (0, 0, 0);
    if is_link(cache) {
        return CacheClear { ok: false, freed, files, failed, output: format!("{} e um link: nada apagado.", short(cache)) };
    }
    for part in SHADER_PARTS {
        let d = cache.join(part);
        if !d.is_dir() {
            continue;
        }
        if is_link(&d) {
            out.push(format!("{part}: e um link, deixado como esta."));
            continue;
        }
        let Ok(rd) = fs::read_dir(&d) else {
            failed += 1;
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = fs::symlink_metadata(&p) else { continue };
            let (b, f) = if m.is_dir() && !m.file_type().is_symlink() { tree_size(&p) } else { (m.len(), 1) };
            let r = if m.is_dir() && !m.file_type().is_symlink() {
                fs::remove_dir_all(&p)
            } else if std::os::windows::fs::FileTypeExt::is_symlink_dir(&m.file_type()) {
                // link ou junction de pasta: sai so o link (is_dir() e falso para um link no Windows)
                fs::remove_dir(&p)
            } else {
                fs::remove_file(&p)
            };
            match r {
                Ok(()) => {
                    freed += b;
                    files += f;
                }
                Err(err) => {
                    failed += 1;
                    // so cache\<parte>\<nome>, nunca as pastas do dono
                    out.push(format!("{part}\\{}: {err}", e.file_name().to_string_lossy()));
                }
            }
        }
        out.push(format!("{part}: limpo"));
    }
    CacheClear { ok: failed == 0, freed, files, failed, output: out.join("\n") }
}

/// The cache folder to clear: `<root>\cache`, or, when Avançado moved it to another disk (a junction
/// to `<disk>\ShieldSix-cache`, made by the launcher), that folder itself. Any other link is left
/// alone ([`clear_cache`] refuses it).
pub fn cache_to_clear(root: &Path) -> PathBuf {
    let cache = root.join("cache");
    match crate::dist::cache_target(root) {
        Some(t) if is_link(&cache) && t.file_name().is_some_and(|n| n.eq_ignore_ascii_case(crate::dist::CACHE_AWAY)) && t.is_dir() && !is_link(&t) => t,
        _ => cache,
    }
}

/// [`clear_cache`] under the kit's lock (nada de limpar no meio de uma atualizacao ou reaplicacao),
/// com o jogo checado de novo depois de pegar a trava: um Jogar que pegou a trava antes ja tem o
/// jogo aberto quando a solta.
pub fn clear_guarded<H>(cache: &Path, running: impl Fn() -> bool, hold: impl FnOnce() -> Option<H>) -> Result<CacheClear, String> {
    const OPEN: &str = "Feche o jogo antes de limpar o cache de shaders.";
    if running() {
        return Err(OPEN.into());
    }
    let Some(_held) = hold() else {
        return Err("Uma acao do kit esta rodando: tente de novo quando terminar.".into());
    };
    if running() {
        return Err(OPEN.into());
    }
    Ok(clear_cache(cache))
}

#[tauri::command]
pub async fn shader_cache_info()-> Result<CacheInfo, String> {
    blocking(|| Ok(cache_info(&current()?.root.join("cache")))).await
}

#[tauri::command]
pub async fn shader_cache_clear(app: AppHandle) -> Result<CacheClear, String> {
    blocking(move || {
        let l = current()?;
        let r = clear_guarded(&cache_to_clear(&l.root), crate::game::running, crate::kit::hold_patient)?;
        for line in r.output.lines() {
            let _ = app.emit("kit-output", Line { action: "shader_cache", line: line.to_string() });
        }
        Ok(r)
    })
    .await
}

// ------------------------------------------------------------------ preparar shaders

/// Ferramentas' "Preparar shaders" ([`crate::game::prepare_shaders`]): the game opens on its loading
/// screen, makes the shaders earlier games used and closes by itself.
#[tauri::command]
pub async fn shader_prepare(app: AppHandle) -> Result<crate::game::ShaderPrep, String> {
    blocking(move || {
        let l = current()?;
        let say = |line: String| {
            let _ = app.emit("kit-output", Line { action: "shader_prepare", line });
        };
        let r = crate::game::prepare_shaders(&l, &say)?;
        crate::autoprep::after_manual(&l, &r);
        Ok(r)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-tools-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parses_the_zipped_line() {
        let out = "in the zip: logs/play.log\nin the zip: options.ini\nLogs zipped (12 KB): C:\\L\\logs\\larp-logs-1.zip\nReview the ZIP before sharing.";
        assert_eq!(parse_zipped(out), Some((12, PathBuf::from("C:\\L\\logs\\larp-logs-1.zip"))));
        assert_eq!(parse_zipped("No log files found yet."), None);
        assert_eq!(parse_zipped("Logs zipped (x KB): C:\\a.zip"), None);
    }

    #[test]
    fn zip_must_stay_in_the_larp_folder() {
        let root = Path::new("C:\\L");
        assert!(zip_inside(root, Path::new("C:\\L\\logs\\a.zip")));
        assert!(zip_inside(root, Path::new("C:\\L\\a.ZIP")));
        assert!(!zip_inside(root, Path::new("C:\\Other\\a.zip")));
        assert!(!zip_inside(root, Path::new("C:\\L\\logs\\a.txt")));
        assert!(!zip_inside(root, Path::new("C:\\L\\logs\\sub\\a.zip")));
    }

    #[test]
    fn clears_only_shaders_and_pipelines_contents() {
        let cache = tmp("clear");
        for (rel, n) in [("shaders/a.bin", 100), ("shaders/sub/b.bin", 50), ("pipelines/p.blob", 30), ("dstorage/d.bin", 7), ("images/i.bin", 9), ("top.txt", 3)] {
            let p = cache.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, vec![0u8; n]).unwrap();
        }
        let info = cache_info(&cache);
        assert_eq!((info.bytes, info.files, info.exists), (180, 3, true));
        let r = clear_cache(&cache);
        assert!(r.ok, "{}", r.output);
        assert_eq!((r.freed, r.files, r.failed), (180, 3, 0));
        // as pastas ficam, vazias; o resto do cache nao e tocado
        assert!(cache.join("shaders").is_dir() && fs::read_dir(cache.join("shaders")).unwrap().next().is_none());
        assert!(cache.join("pipelines").is_dir() && fs::read_dir(cache.join("pipelines")).unwrap().next().is_none());
        assert!(cache.join("dstorage/d.bin").is_file() && cache.join("images/i.bin").is_file() && cache.join("top.txt").is_file());
        assert_eq!(cache_info(&cache).bytes, 0);
        let _ = fs::remove_dir_all(&cache);
    }

    /// A junction inside cache\shaders goes as a link: its target and the files there are kept,
    /// and it does not count as a failure.
    #[test]
    fn junction_inside_is_removed_as_a_link_only() {
        let root = tmp("junction");
        let cache = root.join("cache");
        let outside = root.join("precious");
        fs::create_dir_all(cache.join("shaders")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.bin"), b"keep").unwrap();
        let link = cache.join("shaders").join("j");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&outside).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stdout));
        let r = clear_cache(&cache);
        assert!(r.ok, "{}", r.output);
        assert!(fs::symlink_metadata(&link).is_err(), "the link itself is gone");
        assert_eq!(fs::read(outside.join("keep.bin")).unwrap(), b"keep");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_cache_moved_to_another_disk_is_cleared_there_and_other_links_are_not() {
        let base = tmp("moved");
        let root = base.join("game");
        let away = base.join("D").join(crate::dist::CACHE_AWAY);
        fs::create_dir_all(away.join("shaders")).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(away.join("shaders").join("a.bin"), b"aaaa").unwrap();
        fs::write(away.join("keep.txt"), b"k").unwrap();
        let link = root.join("cache");
        let mk = |l: &Path, t: &Path| {
            let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(l).arg(t).output().unwrap();
            assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stdout));
        };
        mk(&link, &away);
        // the launcher's own folder on the other disk: cleared there, the link stays
        let to = cache_to_clear(&root);
        assert_eq!(fs::canonicalize(&to).unwrap(), fs::canonicalize(&away).unwrap());
        let r = clear_cache(&to);
        assert!(r.ok && r.files == 1, "{}", r.output);
        assert!(!away.join("shaders").join("a.bin").exists());
        assert!(away.join("keep.txt").is_file() && is_link(&link));
        // a link to any other folder: left alone, as before
        fs::remove_dir(&link).unwrap();
        let other = base.join("precious");
        fs::create_dir_all(other.join("shaders")).unwrap();
        fs::write(other.join("shaders").join("b.bin"), b"b").unwrap();
        mk(&link, &other);
        assert_eq!(cache_to_clear(&root), link);
        assert!(!clear_cache(&cache_to_clear(&root)).ok);
        assert!(other.join("shaders").join("b.bin").is_file());
        // a plain folder: itself
        fs::remove_dir(&link).unwrap();
        fs::create_dir_all(&link).unwrap();
        assert_eq!(cache_to_clear(&root), link);
        let _ = fs::remove_dir_all(&base);
    }

    /// The game started while the kit's lock was awaited: nothing is deleted.
    #[test]
    fn game_started_while_waiting_for_the_lock_deletes_nothing() {
        let root = tmp("race");
        let cache = root.join("cache");
        fs::create_dir_all(cache.join("shaders")).unwrap();
        fs::write(cache.join("shaders").join("a.bin"), b"a").unwrap();
        let calls = std::cell::Cell::new(0);
        let running = || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        };
        assert!(clear_guarded(&cache, running, || Some(())).is_err());
        assert!(cache.join("shaders").join("a.bin").is_file());
        assert!(clear_guarded(&cache, || false, || None::<()>).is_err());
        assert!(cache.join("shaders").join("a.bin").is_file());
        assert!(clear_guarded(&cache, || false, || Some(())).unwrap().ok);
        assert!(!cache.join("shaders").join("a.bin").exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// Nada que vai a tela tem as pastas do dono: o cache, o zip, as linhas do larp e as falhas.
    #[test]
    fn no_owner_path_reaches_the_screen() {
        let root = tmp("short");
        let cache = root.join("cache");
        fs::create_dir_all(cache.join("shaders")).unwrap();
        let owner = root.parent().unwrap().to_string_lossy().to_ascii_lowercase();
        let info = cache_info(&cache);
        assert_eq!(info.dir, short(&cache));
        assert!(info.dir.ends_with("\\...\\cache") && !info.dir.to_ascii_lowercase().contains(&owner), "{}", info.dir);
        // o texto do larp zip-logs: a raiz, em qualquer caixa, vira a forma curta
        let larp = Path::new(r"C:\Users\Dono\Jogos\Larp");
        let line = r"Logs zipped (12 KB): c:\users\dono\jogos\larp\logs\a.zip";
        assert_eq!(hide_root(line, larp), r"Logs zipped (12 KB): C:\...\Larp\logs\a.zip");
        assert_eq!(hide_root("sem caminho", larp), "sem caminho");
        assert_eq!(hide_root("Á C:\\Users\\Dono\\Jogos\\Larp", larp), "Á C:\\...\\Larp");
        // uma falha (arquivo em uso) diz so cache\<parte>\<nome>
        let busy = cache.join("shaders").join("busy.bin");
        fs::write(&busy, b"x").unwrap();
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new().read(true).share_mode(0).open(&busy).unwrap()
        };
        let r = clear_cache(&cache);
        drop(held);
        assert_eq!(r.failed, 1);
        assert!(r.output.contains("shaders\\busy.bin: "), "{}", r.output);
        assert!(!r.output.to_ascii_lowercase().contains(&owner), "{}", r.output);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_cache_is_not_an_error() {
        let root = tmp("missing");
        let cache = root.join("cache");
        let info = cache_info(&cache);
        assert_eq!((info.exists, info.bytes, info.files), (false, 0, 0));
        let r = clear_cache(&cache);
        assert!(r.ok);
        assert_eq!((r.freed, r.files), (0, 0));
        let _ = fs::remove_dir_all(&root);
    }
}
