//! Launcher self-update through tauri-plugin-updater: the signed NSIS installer listed in a
//! `latest.json` (endpoint and public key in tauri.conf.json, plugins.updater).
//!
//! While the endpoint or the key are still the placeholders of the repository, the channel is
//! "not configured": checks answer without error and nothing is downloaded.
//!
//! The portable copy (the zip: `portatil.txt` next to shieldsix.exe) checks the same way but never
//! runs the installer: "update" opens the download page of the latest release instead.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

/// Marks of the placeholders in tauri.conf.json (plugins.updater). TODO(dono): trocar pela chave
/// publica gerada com `npx tauri signer generate` e pela URL do latest.json (scripts\release-launcher.ps1).
const PLACEHOLDER_PUBKEY: &str = "TODO";
const PLACEHOLDER_ENDPOINT: &str = "OWNER/REPO";

/// The marker file of the portable copy, next to shieldsix.exe (scripts\release-launcher.ps1 puts it in the zip).
pub const PORTABLE_MARK: &str = "portatil.txt";
/// Where the portable copy sends the player for a new version (the zip is downloaded by hand).
pub const RELEASES_URL: &str = "https://github.com/dukezaummm/ShieldSix/releases/latest";

/// Whether the launcher in `exe_dir` is the portable copy: the marker file sits next to the exe.
pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join(PORTABLE_MARK).is_file()
}

/// Whether this running launcher is the portable copy.
pub fn portable_here() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(is_portable)).unwrap_or(false)
}

#[derive(Serialize)]
pub struct LauncherRelease {
    pub version: String,
    pub notes: Option<String>,
    /// RFC 3339, from `pub_date` of latest.json.
    pub date: Option<String>,
}

#[derive(Serialize)]
pub struct LauncherUpdate {
    /// Endpoint and public key set (not the placeholders).
    pub configured: bool,
    pub current: String,
    pub available: Option<LauncherRelease>,
    pub checked_at: String,
    /// Kept for older screens: always None now (a failed check says it through `error_code`).
    pub error: Option<String>,
    /// The check could not tell: "offline" (no connection to the server) or "unavailable" (the
    /// release list could not be read: private or missing repository, a bad latest.json). The
    /// screen shows a neutral state for both; None when the check went through or is not configured.
    pub error_code: Option<&'static str>,
    /// The updater's own text of the failure (English, for the log only; never for the screen).
    pub error_detail: Option<String>,
    /// The portable copy (zip): a new version is downloaded from the release page, not installed.
    pub portable: bool,
}

/// The stable code of a failed check: "offline" when the server could not be reached, else "unavailable".
pub fn error_code(e: &str) -> &'static str {
    let e = e.to_ascii_lowercase();
    let offline = [
        "error sending request",
        "dns error",
        "failed to lookup",
        "connection refused",
        "connection reset",
        "connect error",
        "tcp connect",
        "timed out",
        "network is unreachable",
        "no route to host",
        "os error 11001",
        "os error 10060",
        "os error 10061",
        "os error 10065",
    ];
    if offline.iter().any(|k| e.contains(k)) {
        "offline"
    } else {
        "unavailable"
    }
}

/// Said when the release list cannot be read (install path).
const NO_SERVER: &str = "Não consegui falar com o servidor de atualizações agora. Tente mais tarde.";

#[derive(Serialize, Clone)]
pub struct LauncherProgress {
    pub bytes: u64,
    pub total: u64,
}

/// Whether the updater section of the config names a real endpoint and key.
pub fn is_configured(updater: Option<&Value>) -> bool {
    let Some(u) = updater else { return false };
    let key = u.get("pubkey").and_then(Value::as_str).unwrap_or("").trim();
    let endpoints: Vec<&str> = u.get("endpoints").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    !key.is_empty()
        && !key.contains(PLACEHOLDER_PUBKEY)
        && !endpoints.is_empty()
        && endpoints.iter().all(|e| e.starts_with("https://") && !e.contains(PLACEHOLDER_ENDPOINT))
}

pub fn configured(app: &AppHandle) -> bool {
    is_configured(app.config().plugins.0.get("updater"))
}

fn rfc3339(ts: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| d.to_rfc3339())
}

pub async fn check(app: &AppHandle) -> LauncherUpdate {
    let current = app.package_info().version.to_string();
    let checked_at = chrono::Local::now().to_rfc3339();
    let portable = portable_here();
    if !configured(app) {
        return LauncherUpdate { configured: false, current, available: None, checked_at, error: None, error_code: None, error_detail: None, portable };
    }
    let res = match app.updater() {
        Ok(u) => u.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    match res {
        Ok(found) => LauncherUpdate {
            configured: true,
            current,
            available: found.map(|u| LauncherRelease {
                version: u.version.clone(),
                notes: u.body.clone().filter(|b| !b.trim().is_empty()),
                date: u.date.and_then(|d| rfc3339(d.unix_timestamp())),
            }),
            checked_at,
            error: None,
            error_code: None,
            error_detail: None,
            portable,
        },
        Err(e) => LauncherUpdate { configured: true, current, available: None, checked_at, error: None, error_code: Some(error_code(&e)), error_detail: Some(e), portable },
    }
}

/// Appends the real failure of an install step to `launcher-update.log` (the app's log folder)
/// and gives the player's message ([`NO_SERVER`]). Never shown on screen.
fn no_server(app: &AppHandle, step: &str, e: &dyn std::fmt::Display) -> String {
    use std::io::Write;
    use tauri::Manager;
    if let Ok(dir) = app.path().app_log_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("launcher-update.log")) {
            let _ = writeln!(f, "{} install {step}: {e}", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
        }
    }
    NO_SERVER.to_string()
}

/// Downloads the new installer (progress in "launcher-update-progress"), checks its signature
/// and runs it (NSIS passive). On Windows the plugin closes the launcher and the installer opens
/// the new version; elsewhere the app restarts itself. The portable copy only opens the download
/// page of the latest release (no installer runs over a folder the installer does not own).
pub async fn install(app: &AppHandle, blocked: impl Fn() -> Option<String>) -> Result<(), String> {
    if portable_here() {
        use tauri_plugin_opener::OpenerExt;
        return app.opener().open_url(RELEASES_URL, None::<&str>).map_err(|_| "Não consegui abrir a página de download da versão nova.".to_string());
    }
    if !configured(app) {
        return Err("O canal de atualização do launcher ainda não foi configurado.".into());
    }
    if let Some(why) = blocked() {
        return Err(why);
    }
    // the player sees NO_SERVER; the updater's own text (bad key, bad signature, offline) goes to the log
    let upd = app
        .updater()
        .map_err(|e| no_server(app, "updater", &e))?
        .check()
        .await
        .map_err(|e| no_server(app, "check", &e))?
        .ok_or("Não há versão nova do launcher.")?;
    let a = app.clone();
    let mut got: u64 = 0;
    let bytes = upd
        .download(
            move |chunk, total| {
                got += chunk as u64;
                let _ = a.emit("launcher-update-progress", LauncherProgress { bytes: got, total: total.unwrap_or(0) });
            },
            || {},
        )
        .await
        .map_err(|e| format!("O download da versão {} falhou ou a assinatura não confere: {e}", upd.version))?;
    // the game may have been opened during the download
    if let Some(why) = blocked() {
        return Err(why);
    }
    upd.install(bytes).map_err(|e| format!("O instalador da versão {} não abriu: {e}", upd.version))?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn placeholders_are_not_configured() {
        assert!(!is_configured(None));
        assert!(!is_configured(Some(&json!({}))));
        assert!(!is_configured(Some(&json!({
            "pubkey": "TODO_CHAVE_PUBLICA",
            "endpoints": ["https://github.com/OWNER/REPO/releases/latest/download/latest.json"]
        }))));
        assert!(!is_configured(Some(&json!({
            "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWdu",
            "endpoints": ["https://github.com/OWNER/REPO/releases/latest/download/latest.json"]
        }))));
        assert!(!is_configured(Some(&json!({ "pubkey": "dW50cnVzdGVk", "endpoints": [] }))));
        assert!(!is_configured(Some(&json!({ "pubkey": "dW50cnVzdGVk", "endpoints": ["http://example.com/latest.json"] }))));
    }

    #[test]
    fn a_failed_check_gives_a_stable_code_not_the_updaters_text() {
        assert_eq!(error_code("Could not fetch a valid release JSON from the remote"), "unavailable");
        assert_eq!(error_code("the remote returned an unexpected status code: 404 Not Found"), "unavailable");
        assert_eq!(error_code("error sending request for url (https://github.com/x/latest.json)"), "offline");
        assert_eq!(error_code("dns error: failed to lookup address information"), "offline");
        assert_eq!(error_code("operation timed out"), "offline");
        assert_eq!(error_code("Uma conexão (os error 10060)"), "offline");
        assert_eq!(error_code(""), "unavailable");
        // the screen gets the code; the text stays out of `error`
        let u = LauncherUpdate { configured: true, current: "0.4.1".into(), available: None, checked_at: "t".into(), error: None, error_code: Some("unavailable"), error_detail: Some("Could not fetch".into()), portable: false };
        let j = serde_json::to_value(&u).unwrap();
        assert_eq!(j["error_code"], "unavailable");
        assert!(j["error"].is_null());
        assert_eq!(j["portable"], false);
    }

    #[test]
    fn real_values_are_configured() {
        assert!(is_configured(Some(&json!({
            "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWdu",
            "endpoints": ["https://github.com/shield/shieldsix/releases/latest/download/latest.json"]
        }))));
    }

    /// The NSIS installer (installMode currentUser) installs to $LOCALAPPDATA\${PRODUCTNAME}, the
    /// same folder as prefs::data_dir(). Its uninstaller (also run by updates over an older version)
    /// deletes only the files it installed (main exe, each resource, uninstall.exe) and RMDir's
    /// folders without /r; "delete app data" does RmDir /r on $LOCALAPPDATA\${BUNDLEID}.
    /// So user data is safe while: the identifier is not the data folder's name, and no installed
    /// file or resource folder has the name of something kept in the data folder.
    #[test]
    fn installer_never_owns_user_data() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let conf: Value = serde_json::from_str(&std::fs::read_to_string(root.join("tauri.conf.json")).unwrap()).unwrap();
        let product = conf["productName"].as_str().unwrap();
        let ident = conf["identifier"].as_str().unwrap();
        let prefs_src = std::fs::read_to_string(root.join("src").join("prefs.rs")).unwrap();
        assert!(prefs_src.contains(&format!("base.join(\"{product}\")")), "data_dir deixou de ser %LOCALAPPDATA%\\{product}: revise esta prova");
        assert!(!ident.eq_ignore_ascii_case(product), "\"apagar dados\" do desinstalador apagaria a pasta de dados");

        // names kept in the data folder: every data_dir().join("<name>") in the sources
        let mut data = Vec::new();
        for e in std::fs::read_dir(root.join("src")).unwrap() {
            let text = std::fs::read_to_string(e.unwrap().path()).unwrap_or_default();
            for part in text.split("data_dir().join(\"").skip(1) {
                if let Some(name) = part.split('"').next() {
                    data.push(name.to_ascii_lowercase());
                }
            }
        }
        assert!(data.iter().any(|d| d == "prefs.json") && data.iter().any(|d| d == "sessions"), "nomes da pasta de dados nao encontrados: {data:?}");

        // names the installer writes at the top of $INSTDIR
        let mut owned = vec!["shieldsix.exe".to_string(), "uninstall.exe".to_string()];
        for r in conf["bundle"]["resources"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            owned.push(r.split(['/', '\\']).next().unwrap().to_ascii_lowercase());
        }
        for o in &owned {
            assert!(!data.contains(o), "o instalador grava/apaga \"{o}\", que tambem e dado do usuario na mesma pasta");
        }
        assert!(!owned.contains(&crate::dist::ROOT_DIR.to_ascii_lowercase()), "o instalador nao pode ser dono da pasta da build (saves e cache)");

        // the build folder (<install>\game): our hook deletes only the payload's files, never on an update
        let hooks = conf["bundle"]["windows"]["nsis"]["installerHooks"].as_str().expect("installerHooks");
        let nsh = std::fs::read_to_string(root.join(hooks)).unwrap();
        assert!(nsh.contains("!macro NSIS_HOOK_POSTUNINSTALL") && nsh.contains("$UpdateMode <> 1"));
        assert!(nsh.contains(&format!("$INSTDIR\\{}\\{}", crate::dist::ROOT_DIR, crate::dist::UNINSTALL_LIST)));
        for line in nsh.lines().map(str::trim).filter(|l| !l.starts_with(';')) {
            let low = line.to_ascii_lowercase();
            if low.starts_with("rmdir /r") {
                assert!(low.ends_with("\\bin\\shader-replace\""), "so o pacote de shaders sai inteiro: {line}");
            }
            for kept in ["\\data", "\\cache", "\\logs", "options.ini", "game-dir.txt", "duke-larp-xess", "prefs.json"] {
                assert!(!(low.starts_with("delete") || low.starts_with("rmdir")) || !low.contains(kept), "o desinstalador mexe em dado do usuario: {line}");
            }
        }
    }

    /// The portable copy is told by the marker file next to the exe, nothing else: a folder named like
    /// it, an empty folder or a missing one are the installed launcher.
    #[test]
    fn portable_is_the_marker_next_to_the_exe() {
        let dir = std::env::temp_dir().join(format!("shieldsix-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_portable(&dir));
        // a folder with the marker's name is not the marker
        std::fs::create_dir_all(dir.join(PORTABLE_MARK)).unwrap();
        assert!(!is_portable(&dir));
        std::fs::remove_dir(dir.join(PORTABLE_MARK)).unwrap();
        std::fs::write(dir.join(PORTABLE_MARK), "x").unwrap();
        assert!(is_portable(&dir));
        assert!(!is_portable(&dir.join("game")));
        assert!(!is_portable(&dir.join("nao-existe")));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(RELEASES_URL.starts_with("https://github.com/") && RELEASES_URL.ends_with("/releases/latest"));
    }

    /// The marker never collides with the installer or the data folder: the installer does not ship it
    /// (it is not a resource) and nothing of the user's data has its name, so installer_never_owns_user_data
    /// keeps holding for the installed launcher.
    #[test]
    fn portable_marker_is_neither_installed_nor_user_data() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let conf: Value = serde_json::from_str(&std::fs::read_to_string(root.join("tauri.conf.json")).unwrap()).unwrap();
        for r in conf["bundle"]["resources"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            assert!(!r.to_ascii_lowercase().contains(PORTABLE_MARK), "o instalador levaria o marcador do portatil: {r}");
        }
        for e in std::fs::read_dir(root.join("src")).unwrap() {
            let text = std::fs::read_to_string(e.unwrap().path()).unwrap_or_default();
            assert!(!text.contains(&format!("data_dir().join(\"{PORTABLE_MARK}\")")), "o marcador do portatil nao pode ser dado do usuario");
        }
        installer_never_owns_user_data();
    }

    #[test]
    fn dates_are_rfc3339() {
        assert_eq!(rfc3339(0).as_deref(), Some("1970-01-01T00:00:00+00:00"));
    }
}
