//! The player's own wallpapers ("Meus wallpapers" in About): images copied into
//! %LOCALAPPDATA%\ShieldSix\wallpapers, named by a short sha256 of their bytes. Only png, jpg/jpeg
//! and webp up to 15 MB, checked by extension AND by the file's first bytes. Nothing leaves the
//! machine; the screen gets an image back as a data URL (no file system scope is opened for it).

use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

/// Biggest image accepted (15 MB).
pub const MAX_BYTES: u64 = 15 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Wallpaper {
    /// File name inside the folder: 16 hex chars of the sha256 + ".png" | ".jpg" | ".webp".
    pub name: String,
    pub bytes: u64,
    /// When it was added (seconds since 1970, from the file's time).
    pub added: u64,
}

/// %LOCALAPPDATA%\ShieldSix\wallpapers (not created here: `add` makes it).
pub fn dir() -> PathBuf {
    crate::prefs::data_dir().join("wallpapers")
}

/// The stored extension by the file's first bytes: png, jpg or webp; anything else is refused.
fn kind(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

/// The picked file's extension, normalized (jpeg = jpg); None when it is not an accepted image.
fn ext_of(p: &Path) -> Option<&'static str> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "jpg" | "jpeg" => Some("jpg"),
        "webp" => Some("webp"),
        _ => None,
    }
}

/// A name this module could have made: 16 lowercase hex + an accepted extension. Anything else
/// (a path, "..", another file) is never read nor removed.
pub fn valid_name(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else { return false };
    stem.len() == 16 && stem.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) && matches!(ext, "png" | "jpg" | "webp")
}

/// Reads and checks the picked file: accepted extension, size between 1 byte and 15 MB, and the
/// first bytes of the same kind as the extension. Returns the bytes and the stored extension.
pub fn validate(src: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext_of(src).ok_or("wallpaper:type")?;
    let meta = std::fs::metadata(src).map_err(|_| "wallpaper:read")?;
    if !meta.is_file() {
        return Err("wallpaper:read".into());
    }
    if meta.len() == 0 || meta.len() > MAX_BYTES {
        return Err("wallpaper:size".into());
    }
    let bytes = std::fs::read(src).map_err(|_| "wallpaper:read")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("wallpaper:size".into());
    }
    match kind(&bytes) {
        Some(k) if k == ext => Ok((bytes, k)),
        _ => Err("wallpaper:image".into()),
    }
}

fn entry(p: &Path) -> Option<Wallpaper> {
    let name = p.file_name()?.to_str()?.to_string();
    if !valid_name(&name) {
        return None;
    }
    let meta = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    let added = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Some(Wallpaper { name, bytes: meta.len(), added })
}

/// Copies a checked image into `dir` (made if missing). The same image twice keeps one copy.
pub fn add_in(dir: &Path, src: &Path) -> Result<Wallpaper, String> {
    let (bytes, ext) = validate(src)?;
    let sum = crate::larp::hex(&Sha256::digest(&bytes));
    let name = format!("{}.{ext}", &sum[..16]);
    std::fs::create_dir_all(dir).map_err(|e| format!("não consegui criar a pasta dos wallpapers: {e}"))?;
    let dest = dir.join(&name);
    if !dest.is_file() {
        let tmp = dir.join(format!("{name}.tmp"));
        std::fs::write(&tmp, &bytes).map_err(|e| format!("não consegui copiar a imagem: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("não consegui copiar a imagem: {e}"));
        }
    }
    entry(&dest).ok_or_else(|| "não consegui copiar a imagem".to_string())
}

/// The wallpapers in `dir`, newest first (a missing folder is an empty list).
pub fn list_in(dir: &Path) -> Vec<Wallpaper> {
    let mut v: Vec<Wallpaper> = std::fs::read_dir(dir).map(|rd| rd.flatten().filter_map(|e| entry(&e.path())).collect()).unwrap_or_default();
    v.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.name.cmp(&b.name)));
    v
}

/// Removes one wallpaper by its name (only names this module makes; one already gone is fine).
pub fn remove_in(dir: &Path, name: &str) -> Result<(), String> {
    if !valid_name(name) {
        return Err("wallpaper:name".into());
    }
    match std::fs::remove_file(dir.join(name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("não consegui remover o wallpaper: {e}")),
    }
}

/// The image as a data URL for the screen; "wallpaper:gone" when it is no longer there or no longer
/// an image (the screen then goes back to the default banner). The size comes from the file's
/// metadata first, so a file swapped for something huge (or a folder) is refused without reading it.
pub fn data_in(dir: &Path, name: &str) -> Result<String, String> {
    if !valid_name(name) {
        return Err("wallpaper:name".into());
    }
    let path = dir.join(name);
    let meta = std::fs::metadata(&path).map_err(|_| "wallpaper:gone")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES {
        return Err("wallpaper:gone".into());
    }
    let bytes = std::fs::read(&path).map_err(|_| "wallpaper:gone")?;
    // it may have grown between the two looks
    if bytes.len() as u64 > MAX_BYTES {
        return Err("wallpaper:gone".into());
    }
    let ext = kind(&bytes).ok_or("wallpaper:gone")?;
    Ok(format!("data:{};base64,{}", mime(ext), base64(&bytes)))
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[tauri::command]
pub async fn wallpaper_list() -> Result<Vec<Wallpaper>, String> {
    blocking(|| Ok(list_in(&dir()))).await
}

#[tauri::command]
pub async fn wallpaper_add(path: String) -> Result<Wallpaper, String> {
    blocking(move || add_in(&dir(), Path::new(path.trim()))).await
}

#[tauri::command]
pub async fn wallpaper_remove(name: String) -> Result<(), String> {
    blocking(move || remove_in(&dir(), name.trim())).await
}

#[tauri::command]
pub async fn wallpaper_data(name: String) -> Result<String, String> {
    blocking(move || data_in(&dir(), name.trim())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, 1, 2, 3];
    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];
    const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 abc";

    fn tmp(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("ss-wall-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn validate_checks_extension_header_and_size() {
        let d = tmp("val");
        let ok = |n: &str, b: &[u8]| {
            let p = d.join(n);
            std::fs::write(&p, b).unwrap();
            validate(&p)
        };
        assert_eq!(ok("a.png", PNG).unwrap().1, "png");
        assert_eq!(ok("a.JPEG", JPG).unwrap().1, "jpg");
        assert_eq!(ok("a.jpg", JPG).unwrap().1, "jpg");
        assert_eq!(ok("a.webp", WEBP).unwrap().1, "webp");
        assert_eq!(ok("a.gif", PNG).unwrap_err(), "wallpaper:type");
        assert_eq!(ok("a.png", JPG).unwrap_err(), "wallpaper:image");
        assert_eq!(ok("a.jpg", b"not an image").unwrap_err(), "wallpaper:image");
        assert_eq!(ok("e.png", b"").unwrap_err(), "wallpaper:size");
        assert_eq!(validate(&d.join("missing.png")).unwrap_err(), "wallpaper:read");
        // a folder named like an image is not a file
        std::fs::create_dir_all(d.join("dir.png")).unwrap();
        assert_eq!(validate(&d.join("dir.png")).unwrap_err(), "wallpaper:read");
        // one byte past 15 MB
        let big = d.join("big.png");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(validate(&big).unwrap_err(), "wallpaper:size");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn add_copies_once_lists_and_removes() {
        let src = tmp("src");
        let dir = tmp("dst").join("wallpapers");
        assert!(list_in(&dir).is_empty(), "missing folder = empty list");
        let a = src.join("Foto de férias.jpeg");
        std::fs::write(&a, JPG).unwrap();
        let w = add_in(&dir, &a).unwrap();
        assert!(valid_name(&w.name) && w.name.ends_with(".jpg"), "{}", w.name);
        assert_eq!(w.bytes, JPG.len() as u64);
        assert_eq!(std::fs::read(dir.join(&w.name)).unwrap(), JPG);
        // the same bytes again: same name, still one file, no .tmp left behind
        assert_eq!(add_in(&dir, &a).unwrap().name, w.name);
        let b = src.join("b.png");
        std::fs::write(&b, PNG).unwrap();
        let w2 = add_in(&dir, &b).unwrap();
        // stray files in the folder are not listed
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        std::fs::write(dir.join("0123456789abcdef.gif"), b"x").unwrap();
        let names: Vec<String> = list_in(&dir).into_iter().map(|x| x.name).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&w.name) && names.contains(&w2.name));
        // data URL with the right type
        assert!(data_in(&dir, &w2.name).unwrap().starts_with("data:image/png;base64,iVBORw0KGgo"));
        remove_in(&dir, &w.name).unwrap();
        assert!(!dir.join(&w.name).exists());
        remove_in(&dir, &w.name).unwrap(); // already gone is fine
        assert_eq!(data_in(&dir, &w.name).unwrap_err(), "wallpaper:gone");
        assert_eq!(list_in(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn data_checks_size_before_reading() {
        let dir = tmp("data");
        // over 15 MB (sparse, never read): refused from the metadata alone
        let big = dir.join("0123456789abcdef.png");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(data_in(&dir, "0123456789abcdef.png").unwrap_err(), "wallpaper:gone");
        // empty file and a folder with a valid name are gone too
        std::fs::write(dir.join("0123456789abcdef.jpg"), b"").unwrap();
        assert_eq!(data_in(&dir, "0123456789abcdef.jpg").unwrap_err(), "wallpaper:gone");
        std::fs::create_dir_all(dir.join("0123456789abcdef.webp")).unwrap();
        assert_eq!(data_in(&dir, "0123456789abcdef.webp").unwrap_err(), "wallpaper:gone");
        // a file that is not an image any more
        std::fs::write(dir.join("fedcba9876543210.png"), b"not an image").unwrap();
        assert_eq!(data_in(&dir, "fedcba9876543210.png").unwrap_err(), "wallpaper:gone");
        // a small real image is still read
        std::fs::write(dir.join("fedcba9876543210.jpg"), JPG).unwrap();
        assert!(data_in(&dir, "fedcba9876543210.jpg").unwrap().starts_with("data:image/jpeg;base64,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_from_outside_are_refused() {
        let dir = tmp("names");
        std::fs::write(dir.join("keep.txt"), b"x").unwrap();
        for bad in ["..\\keep.txt", "../keep.txt", "keep.txt", "C:\\Windows\\win.ini", "0123456789ABCDEF.png", "0123456789abcde.png", "0123456789abcdef.gif", "0123456789abcdef.png.tmp", ""] {
            assert!(!valid_name(bad), "{bad}");
            assert_eq!(remove_in(&dir, bad).unwrap_err(), "wallpaper:name");
            assert_eq!(data_in(&dir, bad).unwrap_err(), "wallpaper:name");
        }
        assert!(dir.join("keep.txt").exists());
        assert!(valid_name("0123456789abcdef.webp"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(crate::report::base64_decode(&base64(PNG)).unwrap(), PNG);
    }
}
