//! ShieldSix: launcher for LarpCity (LARP). Command registration and setup only;
//! the contract is src/api/types.ts (TypeScript) and the serde types of each module.

mod abtest;
mod autoprep;
mod bench;
mod autotune;
mod capture;
mod build_id;
mod compcat;
mod components;
mod crash;
mod display;
mod drivercache;
mod dist;
mod export;
mod game;
mod kit;
mod kitpkg;
mod lafy;
mod larp;
mod launcher;
mod mods;
mod mods_remote;
mod onboard;
mod optiscaler;
mod options;
mod padsdl;
mod pdf;
mod pcsetup;
mod perf;
mod memcheck;
mod mysetup;
mod prefs;
mod report;
mod rt;
mod runtimes;
mod saves;
mod saves_import;
mod sessions;
mod sys;
mod tools;
mod tray;
mod ui_text;
mod update;
mod vault;
mod wallpapers;
mod winevents;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

use kit::{ActionResult, KitAction, KitStatus, Profile, RebuildInfo, RebuildResult};
use larp::{Larp, PlayMode};
use perf::{Session, SessionSummary};
use prefs::Prefs;
use update::UpdateInfo;
use vault::{RestoreReport, SyncResult, VaultStatus};

type Res<T> = Result<T, String>;

/// Heavy or blocking work off the async runtime.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

fn current_larp() -> Res<Larp> {
    larp::resolve(prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo em Sobre.".to_string())
}

#[derive(Serialize, Clone)]
struct KitLine {
    action: &'static str,
    line: String,
}

fn emitter(app: &AppHandle, action: &'static str) -> impl Fn(String) + Sync + use<> {
    let app = app.clone();
    move |line: String| {
        let _ = app.emit("kit-output", KitLine { action, line });
    }
}

// ------------------------------------------------------------------ app

#[derive(Serialize)]
struct AppInfo {
    version: String,
    larp_dir: Option<String>,
    kit_dir: Option<String>,
    larp_found: bool,
    kit_found: bool,
    game_running: bool,
    /// reconstruir.ps1 is running (play is refused meanwhile).
    rebuilding: bool,
    /// A kit action, a LARP install or rollback holds the kit's lock or the LARP folder (play is refused meanwhile).
    kit_busy: bool,
    gpu: String,
    vram_gb: Option<f64>,
    /// "nvidia", "amd", "intel", "other" (by the PCI vendor id DXGI reports), "" when no card was read.
    gpu_vendor: &'static str,
    gpu_vendor_id: Option<u32>,
    vram_mb: Option<u64>,
    gpu_integrated: bool,
    /// Every real card's name (see sys::Hardware::gpus).
    gpus: Vec<String>,
    cpu: String,
    threads: u32,
    /// Physical cores (0 when Windows did not say).
    cores: u32,
    ram_gb: f64,
    /// The build in bin\larp.exe by its SHA-256 (official, native or unknown); None without a LARP folder.
    build: Option<build_id::BuildIdentity>,
}

fn app_info_now(app: &AppHandle) -> AppInfo {
    let l = larp::resolve(prefs::load().larp_dir.as_deref());
    let hw = sys::hardware();
    AppInfo {
        version: app.package_info().version.to_string(),
        larp_dir: l.as_ref().map(|l| l.root.to_string_lossy().into_owned()),
        kit_dir: l.as_ref().filter(|l| l.kit_found()).map(|l| l.kit().to_string_lossy().into_owned()),
        larp_found: l.is_some(),
        kit_found: l.as_ref().is_some_and(|l| l.kit_found()),
        game_running: game::running_for_screen(),
        rebuilding: kit::rebuilding(),
        kit_busy: kit::busy() && !(vault::busy() && !vault::restoring()),
        gpu: hw.gpu.clone(),
        vram_gb: hw.vram_gb,
        gpu_vendor: hw.gpu_vendor,
        gpu_vendor_id: hw.gpu_vendor_id,
        vram_mb: hw.vram_mb,
        gpu_integrated: hw.gpu_integrated,
        gpus: hw.gpus.clone(),
        cpu: hw.cpu.clone(),
        threads: hw.threads,
        cores: hw.cores,
        ram_gb: hw.ram_gb,
        build: l.as_ref().map(build_id::identify),
    }
}

#[tauri::command]
async fn app_info(app: AppHandle) -> Res<AppInfo> {
    blocking(move || Ok(app_info_now(&app))).await
}

#[tauri::command]
async fn set_larp_dir(app: AppHandle, path: String) -> Res<AppInfo> {
    blocking(move || {
        // only the build folder inside the install folder (`<install>\game`): never another install
        // (LarpCity, VODKA, Clancy), those are only read, for saves and cache
        let Some(p) = onboard::resolve_larp_pick(&path).filter(|p| dist::is_root(p) && dist::install_root().is_some_and(|r| dist::same_dir(&r, p))) else {
            // sem o caminho: a tela nao mostra pastas do computador
            return Err("A build do ShieldSix fica na pasta onde o ShieldSix foi instalado: nao ha outra pasta para escolher.".into());
        };
        {
            let _g = prefs::write_lock();
            let mut pr = prefs::load();
            pr.larp_dir = Some(p.to_string_lossy().into_owned());
            prefs::save(&pr)?;
        }
        Ok(app_info_now(&app))
    })
    .await
}

#[tauri::command]
async fn get_prefs() -> Res<Prefs> {
    blocking(|| Ok(prefs::load())).await
}

/// The first-run steps were finished or skipped ("Comecar", "Configurar depois"): the only command
/// that marks them done (set_prefs keeps the stored value, see prefs::merge_screen).
#[tauri::command]
async fn finish_onboarding() -> Res<Prefs> {
    blocking(|| {
        let _g = prefs::write_lock();
        let p = prefs::finished_onboarding(prefs::load());
        prefs::save(&p)?;
        Ok(p)
    })
    .await
}

#[tauri::command]
async fn set_prefs(prefs: Prefs) -> Res<Prefs> {
    blocking(move || {
        let _g = prefs::write_lock();
        // larp_dir is owned by set_larp_dir and the vault restore: the screen's copy may be stale
        // (or point at a folder that is gone), so the stored value wins and is never re-validated here.
        let p = prefs::merge_screen(prefs.normalized(), &prefs::load());
        if let Some(d) = p.vault_dir.as_deref() {
            std::fs::create_dir_all(d.trim()).map_err(|e| format!("A pasta do cofre {d} nao pode ser criada: {e}"))?;
        }
        crate::prefs::save(&p)?;
        Ok(p)
    })
    .await
}

// ------------------------------------------------------------------ kit

#[tauri::command]
async fn kit_status() -> Res<KitStatus> {
    blocking(|| {
        let l = current_larp()?;
        let mut st = kit::status(&l)?.0;
        // our root: the exe came with the launcher (no record in the kit's state.json)
        if let Some(inst) = dist::is_root(&l.root).then(|| dist::read_installed(&l.root)).flatten() {
            dist::kit_overlay(&mut st, &inst);
        }
        Ok(st)
    })
    .await
}

#[tauri::command]
async fn list_profiles() -> Res<Vec<Profile>> {
    blocking(|| {
        let l = current_larp()?;
        match kit::status(&l) {
            Ok((_, p)) if !p.is_empty() => Ok(p),
            Ok(_) => Ok(kit::profiles_from_files(&l, "o kit nao listou os perfis")),
            Err(e) => Ok(kit::profiles_from_files(&l, &format!("estado do kit indisponivel: {e}"))),
        }
    })
    .await
}

#[tauri::command]
async fn apply_profile(app: AppHandle, id: String, replace_optiscaler: Option<bool>) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        // replace_optiscaler: the user chose "use the kit's" over an OptiScaler of their own (profile 9 only).
        let replace = replace_optiscaler.unwrap_or(false);
        // Every profile runs on the ShieldSix build: the first one on a compatible folder puts it in
        // (once; switching profiles never swaps the exe again, nor takes it out).
        let r = if kit::native_offer(&l).ok {
            kit::native_install_apply_with(&l, &id, replace, &emitter(&app, "native_install"), &emitter(&app, "profile"))
        } else {
            kit::apply_profile_with(&l, &id, replace, &emitter(&app, "profile"))
        };
        if r.outcome != kit::Outcome::Fail {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

/// The optional tweak (`desempenho`) on or off: `duke.ps1 tweak -Name <name> -On|-Off`.
#[tauri::command]
async fn kit_tweak(app: AppHandle, name: String, on: bool) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        let r = kit::set_tweak(&l, &name, on, &emitter(&app, "tweak"));
        if r.outcome != kit::Outcome::Fail {
            // the performance tweak moves the upscaler's mode: "Ray tracing" in Automático follows (rt.rs)
            let _ = rt::reconcile_now(&options::Ctx::real(l.clone()));
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

/// options.ini's stream_budget: `duke.ps1 option -Key stream_budget -Value <v>` (a fixed list).
#[tauri::command]
async fn kit_stream_budget(app: AppHandle, value: String) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        let r = kit::set_stream_budget(&l, &value, &emitter(&app, "stream-budget"));
        if r.outcome != kit::Outcome::Fail {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

/// Ajuste automático (autotune.rs): the last decision, what is in use now, switched on or off.
#[tauri::command]
async fn autotune_status() -> Res<autotune::Status> {
    blocking(move || {
        let l = current_larp()?;
        Ok(autotune::status(&options::Ctx::real(l), &sessions::root()))
    })
    .await
}

/// Switches the automatic adjustment on or off (off puts everything back). Never while the game runs.
#[tauri::command]
async fn autotune_set_enabled(on: bool) -> Res<autotune::Status> {
    blocking(move || {
        let l = current_larp()?;
        if let Some(why) = options::refuse_now(game::running(), false) {
            return Err(why);
        }
        let ctx = options::Ctx::real(l);
        autotune::set_enabled(&ctx, on)?;
        Ok(autotune::status(&ctx, &sessions::root()))
    })
    .await
}

/// "Desfazer ajustes automáticos": every step back, the history kept. Never while the game runs.
#[tauri::command]
async fn autotune_undo() -> Res<autotune::Status> {
    blocking(move || {
        let l = current_larp()?;
        if let Some(why) = options::refuse_now(game::running(), false) {
            return Err(why);
        }
        let ctx = options::Ctx::real(l);
        autotune::undo_all(&ctx)?;
        Ok(autotune::status(&ctx, &sessions::root()))
    })
    .await
}

/// Preparar shaders sozinho (autoprep.rs): pending after an update, the background run, the switch.
#[tauri::command]
async fn autoprep_status() -> Res<autoprep::Status> {
    blocking(move || Ok(autoprep::status(&current_larp()?))).await
}

/// Starts the background preparation now (never with the game open).
#[tauri::command]
async fn autoprep_start(app: AppHandle) -> Res<autoprep::Status> {
    blocking(move || {
        let l = current_larp()?;
        autoprep::start(l.clone(), emitter(&app, "shader_prepare"))?;
        Ok(autoprep::status(&l))
    })
    .await
}

/// Cancelar: stops the background preparation (offered again when the launcher opens again).
#[tauri::command]
async fn autoprep_cancel() -> Res<autoprep::Status> {
    blocking(move || {
        autoprep::cancel();
        Ok(autoprep::status(&current_larp()?))
    })
    .await
}

/// "Agora não" before the automatic start.
#[tauri::command]
async fn autoprep_dismiss() -> Res<autoprep::Status> {
    blocking(move || {
        let l = current_larp()?;
        autoprep::dismiss(&l);
        Ok(autoprep::status(&l))
    })
    .await
}

/// "Preparar automaticamente após atualizar".
#[tauri::command]
async fn autoprep_set_enabled(on: bool) -> Res<autoprep::Status> {
    blocking(move || {
        autoprep::set_enabled(on);
        Ok(autoprep::status(&current_larp()?))
    })
    .await
}

/// The Xbox the game starts as: `duke.ps1 option -Key console -Value <series-s|series-x>` (a fixed
/// list; the kit's record only, read again by `play` through `kit::chosen_series_x`).
#[tauri::command]
async fn kit_console(app: AppHandle, value: String) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        Ok(kit::set_console(&l, &value, &emitter(&app, "console")))
    })
    .await
}

#[tauri::command]
async fn native_available() -> Res<kit::NativeOffer> {
    blocking(|| Ok(kit::native_offer(&current_larp()?))).await
}

/// Installs the kit's native build and applies profile `id` in one action (one lock, game closed).
#[tauri::command]
async fn native_install_apply(app: AppHandle, id: String) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        if let Some(why) = dist::refuses_swap(&l.root) {
            return Err(why);
        }
        let r = kit::native_install_apply(&l, &id, &emitter(&app, "native_install"), &emitter(&app, "profile"));
        if r.outcome != kit::Outcome::Fail {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

/// The ShieldSix build was on record and the LARP replaced bin\larp.exe (its updater, a repair):
/// back in when the folder still is the package it was made for. Null when nothing was done.
#[tauri::command]
async fn native_heal(app: AppHandle) -> Res<Option<ActionResult>> {
    blocking(move || {
        let l = current_larp()?;
        let r = kit::native_heal(&l, &emitter(&app, "native_install"));
        if r.as_ref().is_some_and(|r| r.outcome != kit::Outcome::Fail) {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

#[tauri::command]
async fn kit_action(app: AppHandle, action: KitAction) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        if matches!(action, KitAction::NativeInstall | KitAction::NativeRemove | KitAction::Rebuild) {
            if let Some(why) = dist::refuses_swap(&l.root) {
                return Err(why);
            }
        }
        let r = kit::run_action(&l, action, &emitter(&app, action.name()));
        if r.outcome != kit::Outcome::Fail && action == KitAction::NativeInstall {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

#[tauri::command]
async fn rebuild_info() -> Res<RebuildInfo> {
    blocking(|| {
        let l = current_larp()?;
        let mut r = kit::rebuild_info(&l);
        // our root: the build came with the launcher (its manifest may not be in the kit), so there
        // is no official exe to rebuild for and nothing to offer
        if dist::is_root(&l.root) {
            r.needed = false;
            r.ready = false;
            r.native_in_place = true;
        }
        Ok(r)
    })
    .await
}

#[tauri::command]
async fn rebuild_native(app: AppHandle) -> Res<RebuildResult> {
    blocking(move || {
        let l = current_larp()?;
        if let Some(why) = dist::refuses_swap(&l.root) {
            return Err(why);
        }
        Ok(kit::rebuild(&l, &emitter(&app, "rebuild")))
    })
    .await
}

// ------------------------------------------------------------------ vault

#[tauri::command]
async fn vault_status() -> Res<VaultStatus> {
    blocking(|| Ok(vault::status())).await
}

#[tauri::command]
async fn vault_sync(app: AppHandle) -> Res<SyncResult> {
    blocking(move || vault::sync(&current_larp()?, &emitter(&app, "vault"))).await
}

#[tauri::command]
async fn vault_restore(app: AppHandle) -> Res<RestoreReport> {
    // only the build that came with the launcher (`<install>\game`), the same gate as set_larp_dir
    // the folder's files changed: the kit's status is read again (profile, settings)
    blocking(move || vault::restore(&vault::restore_root()?, &emitter(&app, "vault")).inspect(|_| kit::invalidate_status())).await
}

#[tauri::command]
async fn vault_apply_settings(app: AppHandle, keys: Vec<String>) -> Res<ActionResult> {
    blocking(move || {
        let r = vault::apply_settings(&vault::restore_root()?, &keys, &emitter(&app, "vault"));
        kit::invalidate_status();
        Ok(r)
    })
    .await
}

#[tauri::command]
async fn set_heap(app: AppHandle, mb: u32) -> Res<ActionResult> {
    blocking(move || {
        let l = current_larp()?;
        Ok(kit::set_heap(&l, mb, &emitter(&app, "heap")))
    })
    .await
}

// ------------------------------------------------------------------ PC Setup

/// Read-only checks of this PC (card, driver, pagefile, NVIDIA heap, GPU choice, HAGS, overlays,
/// RAM and disk, folders). Nothing is changed; the heap fix is `set_heap`.
#[tauri::command]
async fn pcsetup_status() -> Res<pcsetup::PcSetup> {
    blocking(|| Ok(pcsetup::status(prefs::load().larp_dir.as_deref()))).await
}

/// "Meu Setup" (first-run hardware screen): card, processor, memory and, per technology, a final
/// verdict for this PC with the build ShieldSix ships (mysetup::judge). Read only.
#[tauri::command]
async fn my_setup(app: AppHandle) -> Res<mysetup::MySetup> {
    blocking(move || {
        let req = payload_dir(&app).and_then(|d| dist::load_payload(&d).ok()).map(|(m, _)| m.build.requires_cpu).unwrap_or_default();
        Ok(mysetup::judge(&mysetup::gather(&req)))
    })
    .await
}

/// The screen the launcher window is on (else the main one): monitor name from its EDID, size and
/// refresh rate now. For the assistant's screen step; read only.
#[tauri::command]
async fn display_info(app: AppHandle) -> Res<Option<display::DisplayInfo>> {
    let dev = app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten()).and_then(|m| m.name().cloned());
    blocking(move || Ok(display::read(dev.as_deref()))).await
}

/// "Aplicar recomendadas": what this PC should use (mysetup::recommend: profile order, upscaler,
/// quality, frame generation, console, streaming budget, heap), only what the card runs. Read only.
#[tauri::command]
async fn hw_recommend(app: AppHandle) -> Res<mysetup::HwRec> {
    blocking(move || {
        let req = payload_dir(&app).and_then(|d| dist::load_payload(&d).ok()).map(|(m, _)| m.build.requires_cpu).unwrap_or_default();
        let hw = crate::sys::hardware();
        Ok(mysetup::recommend(&mysetup::gather(&req), mysetup::rebar_seen(hw.gpu_vendor_id)))
    })
    .await
}

/// At the launcher's start: the last session never seen to close (the PC went down with the game
/// open) as a crash card, with its report (crash.rs). Null when there is none; read once (the mark goes).
#[tauri::command]
async fn crash_unfinished(app: AppHandle) -> Res<Option<crash::CrashBrief>> {
    blocking(move || {
        // the report is sent with the game folder the session ran from (the mark's), as it was written
        let found = crash::unfinished_at_start();
        if let Some((b, l)) = &found {
            report::spawn_on_crash(app.clone(), l.clone(), b.clone());
        }
        Ok(found.map(|(b, _)| b))
    })
    .await
}

/// "Reparar" on the crash card (the idea of Kelvaroq 0.3.1 launcher/ShellRepair.cs, rewritten):
/// the ShieldSix build put back when something replaced larp.exe, the driver's shader cache the
/// last game wrote set aside (made again on the next start), and the NVIDIA profile read again.
/// Only on the player's click, game closed. Lines for the screen.
#[tauri::command]
async fn crash_repair(app: AppHandle) -> Res<Vec<String>> {
    blocking(move || {
        if game::running() {
            return Err("Feche o jogo antes de reparar.".into());
        }
        let l = current_larp()?;
        let mut out = Vec::new();
        match kit::native_heal(&l, &emitter(&app, "native_install")) {
            Some(r) if r.outcome != kit::Outcome::Fail => {
                vault::sync_soon();
                out.push("Arquivos do jogo do ShieldSix repostos.".to_string());
            }
            Some(_) => out.push("Não deu para repor os arquivos do jogo do ShieldSix: veja o Log.".to_string()),
            None => {}
        }
        // the bad session is known only while this launcher runs (the crash it saw, or the unfinished one)
        let bad = crash::last_bad_run();
        let t = drivercache::repair(bad);
        if bad.is_none() && drivercache::folder().is_some_and(|d| d.is_dir()) {
            out.push("Cache de shaders do driver: nenhuma sessão ruim conhecida desde que o launcher abriu, nada separado.".to_string());
        }
        out.extend(t.lines());
        pcsetup::forget_heap();
        if let Some(w) = pcsetup::heap_before_play(&l, true) {
            out.push(w);
        }
        Ok(out)
    })
    .await
}

/// The NVIDIA shader heap now (`larp.exe nv-profile` of the build, query only) and the
/// recommendation for this card. Nothing is written; `set_heap` writes.
#[tauri::command]
async fn heap_read() -> Res<pcsetup::HeapRead> {
    blocking(|| Ok(pcsetup::heap_read(prefs::load().larp_dir.as_deref()))).await
}

/// One PC Setup fix, only on the user's click ("gpu_pref", "hags", "pagefile"); the value it
/// replaces is kept for `pcsetup_undo`. HKLM ones ask for administrator (UAC).
#[tauri::command]
async fn pcsetup_fix(fix: String) -> Res<pcsetup::FixResult> {
    blocking(move || Ok(pcsetup::apply(&fix, prefs::load().larp_dir.as_deref()))).await
}

/// Puts back the value a PC Setup fix replaced.
#[tauri::command]
async fn pcsetup_undo(fix: String) -> Res<pcsetup::FixResult> {
    blocking(move || Ok(pcsetup::undo(&fix))).await
}

// ------------------------------------------------------------------ Runtimes

/// The Windows runtimes LARP, the kit and the launcher need (Visual C++ x64, WebView2): read only.
#[tauri::command]
async fn runtimes_status() -> Res<runtimes::Runtimes> {
    blocking(|| Ok(runtimes::status(prefs::load().larp_dir.as_deref()))).await
}

/// Installs runtimes on the user's click (empty list: every missing one): official Microsoft
/// download, Authenticode check, quiet installer as administrator (UAC), then reads again.
#[tauri::command]
async fn runtimes_install(ids: Vec<String>) -> Res<runtimes::InstallReport> {
    blocking(move || Ok(runtimes::install(&ids, prefs::load().larp_dir.as_deref()))).await
}

// ------------------------------------------------------------------ the ShieldSix build (inside the install folder)

/// `<resource_dir>\resources\larp` with the payload, when the launcher carries it.
fn payload_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    dist::resource_payload_dir(app.path().resource_dir().ok().as_deref())
}

#[derive(Serialize, Clone)]
struct DistStatus {
    /// The launcher carries the build (resources\larp\payload.zip).
    bundled: bool,
    /// The build the launcher carries (MANIFEST.json), checked.
    build_id: Option<String>,
    build_line: Option<String>,
    /// The build is laid out in the install folder (`<install>\game`) and ready.
    ready: bool,
    /// Short form of `<install>\game` (no full path of this PC on screen).
    root_short: Option<String>,
    /// The folder has the build the launcher carries (or a sync is due).
    up_to_date: bool,
    synced_at: Option<String>,
    /// The LarpCity folder an older ShieldSix used (saves and cache may come from it).
    legacy: Option<String>,
    legacy_short: Option<String>,
    /// The build is being laid out (files checked, of how many).
    syncing: bool,
    progress: Option<(u32, u32)>,
    /// Why the last automatic layout failed (with Try again on screen).
    sync_error: Option<String>,
    /// The processor runs the build (x86-64-v3); the instruction sets it lacks otherwise.
    cpu_ok: bool,
    cpu_lacks: Vec<String>,
    /// Payload problem, said as is (a broken install).
    problem: Option<String>,
    /// Warnings about where ShieldSix was installed (OneDrive, space, [ ]) and where the cache is.
    health: Option<dist::RootHealth>,
    /// Why the kit could not prepare itself in the folder (automatic `duke install`); the next
    /// profile, option or tweak tries again. None: it went well or was not needed.
    kit_error: Option<String>,
    /// The kit is missing after the start (copy failed, or its scripts vanished right after).
    kit_place: Option<KitPlace>,
}

fn dist_status_now(app: &AppHandle) -> DistStatus {
    let p = prefs::load();
    let res = payload_dir(app);
    let loaded = res.as_deref().map(dist::load_payload);
    let (man, zip_sha, problem) = match loaded {
        Some(Ok((m, z))) => (Some(m), Some(z), None),
        Some(Err(e)) => (None, None, Some(e)),
        None => (None, None, None),
    };
    let root = dist::install_root();
    let ready_root = root.clone().filter(|r| dist::is_root(r));
    let installed = ready_root.as_deref().and_then(dist::read_installed);
    let up = match (&ready_root, &man, &zip_sha) {
        (Some(r), Some(m), Some(z)) => dist::up_to_date(r, m, z),
        (Some(_), None, None) => installed.is_some(),
        _ => false,
    };
    let req = man.as_ref().map(|m| m.build.requires_cpu.clone()).unwrap_or_default();
    let lacks = larp::cpu_lacks(&req, larp::cpu_has);
    DistStatus {
        bundled: res.is_some(),
        build_id: man.as_ref().map(|m| m.build.id.clone()),
        build_line: man.as_ref().map(|m| m.build_line.clone()).or_else(|| installed.as_ref().map(|i| i.build_line.clone())),
        ready: ready_root.is_some(),
        root_short: root.as_deref().map(pcsetup::short_path),
        up_to_date: up,
        synced_at: installed.map(|i| i.synced_at),
        legacy_short: p.legacy_larp_dir.as_deref().map(|d| pcsetup::short_path(std::path::Path::new(d))),
        legacy: p.legacy_larp_dir,
        syncing: dist::syncing(),
        progress: dist::progress(),
        sync_error: dist::last_error(),
        cpu_ok: lacks.is_empty(),
        cpu_lacks: lacks,
        problem,
        health: root.as_deref().map(dist::root_health),
        kit_error: kit::register_error(),
        kit_place: kit_place_now(),
    }
}

#[tauri::command]
async fn dist_status(app: AppHandle) -> Res<DistStatus> {
    blocking(move || Ok(dist_status_now(&app))).await
}

/// The kit's state after the start put the build in place, when the kit is missing.
#[derive(Serialize, Clone, Debug, PartialEq)]
struct KitPlace {
    /// "failed": the copy of the kit failed (note says why); "vanished": the kit folder is there
    /// but its Installer\duke.ps1 is gone (an antivirus, almost always); "missing": no kit at all.
    code: &'static str,
    note: Option<String>,
}

static KIT_PLACE: std::sync::Mutex<Option<KitPlace>> = std::sync::Mutex::new(None);

fn set_kit_place(k: Option<KitPlace>) {
    *KIT_PLACE.lock().unwrap_or_else(|e| e.into_inner()) = k;
}

/// The stored state, unless the kit is in place now (installed from the Kit or Mods tab since).
fn kit_place_now() -> Option<KitPlace> {
    let k = KIT_PLACE.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let found = dist::install_root().is_some_and(|r| (Larp { root: r }).kit_found());
    (!found).then_some(k)
}

/// What the screen is told about the kit at the end of the start: nothing when it is in place.
fn kit_place_state(failed_note: Option<String>, found: bool, kit_dir: bool) -> Option<KitPlace> {
    if found {
        return None;
    }
    if let Some(n) = failed_note {
        let n = n.trim().to_string();
        return Some(KitPlace { code: "failed", note: (!n.is_empty()).then_some(n) });
    }
    if kit_dir {
        return Some(KitPlace { code: "vanished", note: None });
    }
    Some(KitPlace { code: "missing", note: None })
}

/// Lays the build the launcher carries out in `<install>\game` (when its SHA-256 changed), then the
/// kit the launcher carries when the folder has none or an older one, then points the preferences
/// there. No choice: the folder is the install folder's. Errors are kept for the screen.
fn dist_ensure(app: &AppHandle) -> Res<dist::SyncReport> {
    let res = (|| {
        let root = dist::install_root().ok_or("Nao achei a pasta do ShieldSix.")?;
        let pay = payload_dir(app).ok_or("Este launcher nao traz a build: reinstale o ShieldSix.")?;
        if game::running() || kit::busy() {
            // the build already there stays in use; the new one goes in on the next start
            if dist::is_root(&root) {
                return Ok(dist::SyncReport { up_to_date: true, ..Default::default() });
            }
            return Err("Feche o jogo: a build do ShieldSix e posta com o jogo fechado.".to_string());
        }
        let r = dist::sync(&root, &pay, game::running())?;
        // the GPU preference of bin\\larp.exe (up to 0.6.1) goes to bin\\shield.exe
        let _ = pcsetup::carry_gpu_pref(&root.join("bin"));
        let l = Larp { root: root.clone() };
        let b = bundled_kit(app);
        // a kit that fails to go in no longer stops the start: the build is there, the preferences
        // still point at it and the screen says the real state (kit missing and why)
        let mut failed_note: Option<String> = None;
        if let (Some(zip), Some(sha)) = (&b.zip, &b.sha) {
            if !l.kit_found() || (!kitpkg::is_dev(&l.kit()) && kitpkg::update_available(b.version.as_deref(), kitpkg::installed_version(&l.kit()).as_deref())) {
                let k = kitpkg::install(&l, zip, Some(sha), false, &emitter(app, "kit_install"));
                if !k.ok {
                    failed_note = Some(k.note.unwrap_or_default());
                }
            }
        }
        // the kit's record (duke install, never setup): a failure does not stop the start, it is
        // kept and the next profile, option or tweak tries once more
        let _ = kit::register(&l, false, false);
        {
            let _g = prefs::write_lock();
            let (p, changed) = dist::migrate_prefs(prefs::load(), &root);
            if changed {
                prefs::save(&p)?;
            }
            // the game folder the old LarpCity folder named (only read), when the root names none yet
            if let Some(old) = p.legacy_larp_dir.as_deref() {
                dist::carry_game_dir(std::path::Path::new(old.trim()), &root);
            }
        }
        // looked at again at the end: a copy that went well and a duke.ps1 gone right after is
        // almost always an antivirus taking the kit's scripts away
        set_kit_place(kit_place_state(failed_note, l.kit_found(), l.kit().is_dir()));
        Ok(r)
    })();
    dist::set_last_error(res.as_ref().err().cloned());
    res
}

/// Lays the build out again after a failure (the screen's Try again). Same as at start.
#[tauri::command]
async fn dist_retry(app: AppHandle) -> Res<DistStatus> {
    blocking(move || {
        let r = dist_ensure(&app);
        if r.as_ref().is_ok_and(|r| !r.up_to_date) {
            vault::sync_soon();
        }
        let _ = app.emit("dist-synced", dist_status_now(&app));
        r.map(|_| dist_status_now(&app))
    })
    .await
}

/// Copies the cache of another install (only read) into the build folder's empty cache.
#[tauri::command]
async fn dist_import_cache(from: String) -> Res<dist::CacheImport> {
    blocking(move || {
        let l = current_larp()?;
        if !dist::is_root(&l.root) {
            return Err("A build do ShieldSix ainda esta sendo posta no lugar: espere terminar.".into());
        }
        // the kit's lock and the cache flag: no Jogar nor kit action while gigabytes are copied
        let _held = kit::hold_patient().ok_or("Outra acao do kit esta rodando: espere terminar.")?;
        dist::with_cache_busy(|running| dist::import_cache(std::path::Path::new(&from), &l.root, running))
    })
    .await
}

/// Avançado: moves the cache to `<dest>\ShieldSix-cache` on another disk (`None`: brings it back).
#[tauri::command]
async fn dist_move_cache(dest: Option<String>) -> Res<dist::CacheMove> {
    blocking(move || {
        let l = current_larp()?;
        if !dist::is_root(&l.root) {
            return Err("A build do ShieldSix ainda esta sendo posta no lugar: espere terminar.".into());
        }
        // the kit's lock and the cache flag: no Jogar nor kit action while the cache is copied
        let _held = kit::hold_patient().ok_or("Outra acao do kit esta rodando: espere terminar.")?;
        dist::with_cache_busy(|running| match dest.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => dist::move_cache(&l.root, std::path::Path::new(d), running),
            None => dist::restore_cache(&l.root, running),
        })
    })
    .await
}

/// The runtime DLLs of the ShieldSix build (Agility, DLSS, FSR, XeSS, and the optional ones): read only.
#[tauri::command]
async fn pkg_status() -> Res<Vec<runtimes::PkgItem>> {
    blocking(|| {
        let root = dist::install_root().filter(|r| dist::is_root(r));
        Ok(runtimes::pkg_status(root.map(|r| r.join("bin")).as_deref()))
    })
    .await
}

/// Downloads the runtime DLLs the user agreed to (empty: every required one missing) from each
/// publisher, checked by SHA-256 and signer; files already there are never replaced.
/// The package `pkg_install` is downloading now and how far (for the first-run screen's bar).
#[tauri::command]
fn pkg_progress() -> Option<runtimes::PkgProgress> {
    runtimes::pkg_progress()
}

#[tauri::command]
async fn pkg_install(ids: Vec<String>) -> Res<Vec<runtimes::Outcome>> {
    blocking(move || {
        let root = dist::install_root().filter(|r| dist::is_root(r)).ok_or("A build do ShieldSix ainda esta sendo posta no lugar: espere terminar.")?;
        let out = runtimes::pkg_install(&root, &ids);
        // the profiles a downloaded package unblocks show at once (the kit reads the folder again)
        kit::invalidate_status();
        Ok(out)
    })
    .await
}

// ------------------------------------------------------------------ kit install (onboarding)

/// The kit zip shipped in the resource folder: the install folder when installed, target\<profile>
/// in a dev run (tauri-build copies `resources/kit/*` there).
fn bundled_kit(app: &AppHandle) -> kitpkg::Bundled {
    kitpkg::bundled(app.path().resource_dir().ok().as_deref())
}

/// Whether a kit zip ships with the launcher (and its version), whether the LARP folder already has
/// the kit (and its version), and whether the shipped one should be offered as an update.
#[tauri::command]
async fn kit_bundle_info(app: AppHandle) -> Res<kitpkg::KitBundle> {
    blocking(move || {
        let b = bundled_kit(&app);
        let l = larp::resolve(prefs::load().larp_dir.as_deref());
        let kit_found = l.as_ref().is_some_and(|l| l.kit_found());
        let installed_version = l.as_ref().filter(|_| kit_found).and_then(|l| kitpkg::installed_version(&l.kit()));
        let usable = b.zip.is_some() && b.sha.is_some();
        let dev = kit_found && l.as_ref().is_some_and(|l| kitpkg::is_dev(&l.kit()));
        let update_available = usable && kit_found && !dev && kitpkg::update_available(b.version.as_deref(), installed_version.as_deref());
        Ok(kitpkg::KitBundle {
            bundled: b.zip.is_some(),
            has_sha: b.sha.is_some(),
            larp_found: l.is_some(),
            kit_found,
            version: b.version,
            installed_version,
            update_available,
            dev,
        })
    })
    .await
}

/// Installs the kit into the LARP folder: from the shipped zip (`zip` None, its SHA-256 required)
/// or from a zip the owner picked (checked against `<zip>.sha256` when that file is beside it).
#[tauri::command]
async fn kit_install(app: AppHandle, zip: Option<String>, setup: bool) -> Res<kitpkg::KitInstall> {
    blocking(move || {
        let l = current_larp()?;
        let (file, sha) = match zip.as_deref().map(str::trim).filter(|z| !z.is_empty()) {
            Some(z) => {
                let p = std::path::PathBuf::from(z);
                if !p.is_file() || !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
                    return Err("Escolha o arquivo .zip do kit.".into());
                }
                let side = std::fs::read_to_string(format!("{z}.sha256")).ok().and_then(|t| kitpkg::parse_sha(&t));
                (p, side)
            }
            None => {
                let b = bundled_kit(&app);
                let zip = b.zip.ok_or("Este launcher nao traz o kit: escolha o zip do kit.")?;
                (zip, Some(b.sha.ok_or("O kit que vem com o launcher esta sem o SHA-256: escolha o zip do kit.")?))
            }
        };
        let r = kitpkg::install(&l, &file, sha.as_deref(), setup, &emitter(&app, "kit_install"));
        if r.ok {
            vault::sync_soon();
        }
        Ok(r)
    })
    .await
}

// ------------------------------------------------------------------ onboarding

/// Looks for the LARP folder (preferences, beside the launcher, user folders, drive roots; about 3 s at most).
#[tauri::command]
async fn detect_larp() -> Res<onboard::LarpDetect> {
    blocking(|| Ok(onboard::detect_larp(prefs::load().larp_dir.as_deref()))).await
}

/// The saved game folder of the current LARP, or a search for folders with the game's program.
#[tauri::command]
async fn detect_game() -> Res<onboard::GameDetect> {
    blocking(|| Ok(onboard::detect_game(current_larp().ok().as_ref()))).await
}

#[tauri::command]
async fn game_dir_status() -> Res<onboard::GameDirStatus> {
    blocking(|| Ok(onboard::status(current_larp().ok().as_ref()))).await
}

/// Checks a folder picked by the user (nothing is written).
#[tauri::command]
async fn check_game_dir(path: String) -> Res<onboard::GameCheck> {
    blocking(move || onboard::check_picked(&path)).await
}

/// Names the game folder in `<larp>\game-dir.txt` (backup of the old file beside it).
#[tauri::command]
async fn set_game_dir(path: String) -> Res<onboard::GameDirSaved> {
    blocking(move || {
        let l = current_larp()?;
        if game::running() {
            return Err("Feche o jogo antes de trocar a pasta do jogo.".into());
        }
        if kit::busy() {
            return Err("Uma acao do kit esta mexendo na pasta do jogo: espere terminar.".into());
        }
        onboard::set_game_dir(&l, &path)
    })
    .await
}

// ------------------------------------------------------------------ mods

/// The kit's mod packages (DUKE-LARP-XESS\Mods\<id>) and the state of each in the LARP folder.
#[tauri::command]
async fn mods_list() -> Res<serde_json::Value> {
    blocking(|| {
        let l = current_larp()?;
        let mut list = mods::list(&l);
        // The last catalog read (no network here): updates, catalog-only mods.
        let (cat, status) = mods_remote::cached();
        mods_remote::decorate(&mut list, &l, cat.as_ref(), status);
        mods::for_screen(Ok(list))
    })
    .await
}

/// Reads the mods catalog (GitHub) when allowed: `force` (the screen's refresh) always, otherwise only with
/// "Procurar atualizações" on and not in the last minutes. Offline or rate-limited: the cached copy, no error.
#[tauri::command]
async fn mods_catalog(force: bool) -> Res<mods_remote::CatalogInfo> {
    blocking(move || {
        let net = force || prefs::load().check_updates;
        Ok(mods_remote::info(current_larp().ok().as_ref(), net, force))
    })
    .await
}

/// Downloads the catalog's version of a mod (size and SHA-256 checked) and installs it over the current one,
/// keeping the kit's previous package as `Mods\<id>.prev-<v>`; any failure puts everything back.
#[tauri::command]
async fn mods_update(id: String) -> Res<serde_json::Value> {
    blocking(move || mods::for_screen(changed((|| mods_remote::update(&current_larp()?, id.trim()))()))).await
}

/// Goes back to the version kept by the last update (`Mods\<id>.prev-<v>`).
#[tauri::command]
async fn mods_rollback(id: String) -> Res<serde_json::Value> {
    blocking(move || mods::for_screen(changed((|| mods_remote::rollback(&current_larp()?, id.trim()))()))).await
}

/// Installs a package: verified, originals backed up, record written, copied atomically, rolled back on failure.
#[tauri::command]
async fn mods_install(id: String) -> Res<serde_json::Value> {
    blocking(move || mods::for_screen(changed((|| mods::install(&current_larp()?, id.trim()))()))).await
}

/// Removes what the install put there (only files unchanged since) and puts the originals back.
#[tauri::command]
async fn mods_remove(id: String) -> Res<serde_json::Value> {
    blocking(move || mods::for_screen(changed((|| mods::remove(&current_larp()?, id.trim()))()))).await
}

/// A change to the LARP folder's files went through (or was tried): the kit's status, kept for a few
/// seconds, is read again on the next call (a mod puts DLLs in bin, which the kit's checks look at).
fn changed<T>(r: T) -> T {
    kit::invalidate_status();
    r
}

/// Opens the licences folder of a package (nothing else).
#[tauri::command]
async fn mods_open_licenses(app: AppHandle, id: String) -> Res<()> {
    blocking(move || {
        let p = mods::licenses_dir(&current_larp()?, id.trim())?;
        app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|_| "Não consegui abrir a pasta de licenças.".to_string())
    })
    .await
}

// ------------------------------------------------------------------ play

#[derive(Serialize)]
struct Started {
    started: bool,
    /// Capture and overlay programs open at Jogar and not silenced (capture.rs): a notice only, the
    /// game starts all the same.
    capture: Vec<&'static str>,
}

#[tauri::command]
async fn play(app: AppHandle, mode: PlayMode, no_mods: Option<bool>, bench: Option<bool>) -> Res<Started> {
    blocking(move || {
        let l = current_larp()?;
        let p = prefs::load();
        game::play(&app, &l, mode, p.live_monitor, p.close_on_play, no_mods.unwrap_or(false), bench.unwrap_or(false))?;
        Ok(Started { started: true, capture: capture::open_now() })
    })
    .await
}

/// "Nao avisar para este driver" on PC Setup's driver row: that driver version (AMD/Intel) is not
/// called old again; a new driver brings the warning back when it ages.
#[tauri::command]
async fn driver_quiet(version: String) -> Res<Prefs> {
    blocking(move || {
        let v = version.trim();
        if v.is_empty() || v.len() > 40 || !v.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err("Versao de driver invalida.".into());
        }
        let _g = prefs::write_lock();
        let mut p = prefs::load();
        if !p.driver_quiet.iter().any(|q| q == v) {
            p.driver_quiet.push(v.to_string());
        }
        prefs::save(&p)?;
        Ok(p)
    })
    .await
}

/// "Nao avisar de novo" on the capture notice: that program (capture.rs id) is not named again on Jogar.
#[tauri::command]
async fn capture_quiet(id: String) -> Res<Prefs> {
    blocking(move || {
        let _g = prefs::write_lock();
        let mut p = prefs::load();
        p.capture_quiet = capture::quieted(std::mem::take(&mut p.capture_quiet), id.trim())?;
        prefs::save(&p)?;
        Ok(p)
    })
    .await
}

// ------------------------------------------------------------------ sessions

#[tauri::command]
async fn list_sessions() -> Res<Vec<SessionSummary>> {
    blocking(|| Ok(sessions::list_in(&sessions::root()))).await
}

#[tauri::command]
async fn get_session(id: String) -> Res<Session> {
    blocking(move || sessions::load_in(&sessions::root(), &id)).await
}

/// Comparar A/B (abtest.rs): two kept sessions side by side, the verdict and what makes them not comparable.
#[tauri::command]
async fn abtest_compare(a: String, b: String) -> Res<abtest::Comparison> {
    blocking(move || abtest::compare_in(&sessions::root(), &a, &b)).await
}

/// "Teste de desempenho" (bench.rs): the report of each kept session, in the order asked.
#[tauri::command]
async fn bench_report(ids: Vec<String>) -> Res<Vec<bench::Report>> {
    blocking(move || ids.iter().map(|id| bench::report_in(&sessions::root(), id)).collect()).await
}

/// "Testar um ajuste": the waiting or finished test (None: no test).
#[tauri::command]
async fn abtest_plan() -> Res<Option<abtest::Plan>> {
    blocking(|| Ok(abtest::load(&abtest::plan_path()))).await
}

/// Starts a test: `a` (or the newest session) is kept as A; the next game becomes B.
#[tauri::command]
async fn abtest_plan_start(a: Option<String>) -> Res<abtest::Plan> {
    blocking(move || abtest::start_in(&abtest::plan_path(), &sessions::root(), a.as_deref(), &autotune::now_local())).await
}

/// Forgets the test (the sessions stay).
#[tauri::command]
async fn abtest_plan_clear() -> Res<()> {
    blocking(|| abtest::clear(&abtest::plan_path())).await
}

#[derive(Serialize)]
struct Imported {
    imported: u32,
}

#[tauri::command]
async fn import_sessions() -> Res<Imported> {
    blocking(|| Ok(Imported { imported: sessions::import_in(&sessions::root(), &current_larp()?)? })).await
}

#[tauri::command]
async fn rename_session(id: String, label: String) -> Res<SessionSummary> {
    blocking(move || sessions::rename_in(&sessions::root(), &id, &label)).await
}

#[tauri::command]
async fn read_log(lines: u32) -> Res<String> {
    blocking(move || sessions::tail_log(&current_larp()?, lines as usize)).await
}

// ------------------------------------------------------------------ open

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Which {
    Larp,
    Kit,
    Logs,
    Sessions,
    Docs,
    /// The Lafy Music mod's music folder (mods\<its data folder>\music).
    Music,
    /// The game folder named in game-dir.txt (the player's copy of the game).
    Game,
}

#[tauri::command]
async fn open_path(app: AppHandle, which: Which) -> Res<()> {
    blocking(move || {
        let p = match which {
            Which::Sessions => sessions::root(),
            w => {
                let l = current_larp()?;
                match w {
                    Which::Larp => l.root.clone(),
                    Which::Kit => l.kit(),
                    Which::Logs => l.logs(),
                    Which::Docs => l.docs(),
                    Which::Music => {
                        let m = mods::lafy_music_dir(&l);
                        if !m.is_dir() {
                            return Err("A pasta de músicas aparece depois de instalar o Lafy Music.".into());
                        }
                        m
                    }
                    Which::Game => match onboard::read_game_dir(&l.root) {
                        Some(d) => std::path::PathBuf::from(d),
                        None => return Err("A pasta do jogo ainda não foi escolhida.".into()),
                    },
                    Which::Sessions => unreachable!(),
                }
            }
        };
        if !p.is_dir() {
            return Err(format!("A pasta {} nao existe.", p.display()));
        }
        app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
    })
    .await
}

/// Opens Windows Security at "Virus & threat protection settings" (a fixed address, by the user's
/// click): where an exclusion is added by hand. Nothing is changed by the launcher.
#[tauri::command]
async fn open_defender_settings(app: AppHandle) -> Res<()> {
    app.opener().open_url("windowsdefender://threatsettings", None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> Res<()> {
    let u = url.trim();
    let ok = u.strip_prefix("https://").is_some_and(|rest| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        !host.is_empty() && !host.contains('@') && !u.chars().any(|c| c.is_whitespace() || c.is_control())
    });
    if !ok {
        return Err("So endereco https e aceito.".into());
    }
    app.opener().open_url(u, None::<&str>).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ pdf

#[derive(Serialize)]
struct Exported {
    path: String,
    bytes: u64,
}

/// Prints the current page of the window to `path` (WebView2 PrintToPdf, no dialog).
#[tauri::command]
async fn export_pdf(window: tauri::WebviewWindow, path: String) -> Res<Exported> {
    let p = pdf::validate_path(&path)?;
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel::<Res<()>>();
        let target = p.clone();
        window
            .with_webview(move |wv| pdf::print(wv, &target, tx))
            .map_err(|e| format!("Janela indisponível para exportar: {e}"))?;
        blocking(move || match rx.recv_timeout(Duration::from_secs(90)) {
            Ok(r) => r,
            Err(_) => Err("O PDF demorou demais para ser gerado.".into()),
        })
        .await?;
        let bytes = std::fs::metadata(&p).map(|m| m.len()).map_err(|e| format!("O PDF {} não foi gravado: {e}", export::file_name(&p)))?;
        pdf::remember(&p);
        Ok(Exported { path: p.to_string_lossy().into_owned(), bytes })
    }
    #[cfg(not(windows))]
    {
        let _ = (window, p);
        Err("Exportar PDF só funciona no Windows.".into())
    }
}

/// Copies the whole current play.log (as LARP wrote it, no colors) to `path` (.log).
#[tauri::command]
async fn export_log(path: String) -> Res<Exported> {
    blocking(move || {
        let p = export::validate_path(&path, "log")?;
        let src = current_larp()?.play_log();
        if !src.is_file() {
            return Err("Ainda não há play.log para exportar.".into());
        }
        if std::fs::canonicalize(&src).ok() == std::fs::canonicalize(&p).ok() {
            return Err("Escolha outro lugar: esse é o próprio play.log do jogo.".into());
        }
        let bytes = std::fs::copy(&src, &p).map_err(|e| format!("Não consegui gravar {}: {e}", export::file_name(&p)))?;
        pdf::remember(&p);
        Ok(Exported { path: p.to_string_lossy().into_owned(), bytes })
    })
    .await
}

/// Writes the Markdown report of a session (raw data for analysis) to `path`.
/// `live` (the screen's in-progress session) is exported as partial, with the header of the current play.log.
#[tauri::command]
async fn export_md(id: String, path: String, live: Option<Session>) -> Res<Exported> {
    blocking(move || {
        let p = export::validate_path(&path, "md")?;
        let root = sessions::root();
        let (session, header, unlocker, partial) = match live {
            Some(s) => (s, current_larp().map(|l| sessions::header_of(&l.play_log())).unwrap_or_default(), None, true),
            None => (sessions::load_in(&root, &id)?, sessions::header_in(&root, &id), sessions::unlocker_raw_in(&root, &id), false),
        };
        let hw = sys::hardware();
        let pc = export::Pc { gpu: hw.gpu.clone(), vram_gb: hw.vram_gb, cpu: hw.cpu.clone(), threads: hw.threads, ram_gb: hw.ram_gb };
        let text = export::render(&session, &export::MdContext::now(partial, Some(pc), header, unlocker));
        std::fs::write(&p, text.as_bytes()).map_err(|e| format!("Não consegui gravar {}: {e}", export::file_name(&p)))?;
        pdf::remember(&p);
        Ok(Exported { path: p.to_string_lossy().into_owned(), bytes: text.len() as u64 })
    })
    .await
}

/// Opens a file written by `export_pdf` or `export_md` in this run (any other path is refused).
#[tauri::command]
async fn open_file(app: AppHandle, path: String) -> Res<()> {
    let p = std::path::PathBuf::from(path.trim());
    if !pdf::was_exported(&p) || !p.is_file() {
        return Err("Só o arquivo exportado agora pode ser aberto.".into());
    }
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Test hook: SHIELDSIX_PDF_SELFTEST=<absolute .pdf path> makes the frontend open Desempenho
/// and export to that path once at startup. Unset (the normal case), it returns null and nothing happens.
#[tauri::command]
fn pdf_selftest() -> Option<String> {
    std::env::var("SHIELDSIX_PDF_SELFTEST").ok().filter(|s| !s.trim().is_empty())
}

// ------------------------------------------------------------------ updates

/// The LARP in the folder and the kit's native builds (local only: the launcher no longer fetches
/// or installs official LarpCity versions; Kit > Versão do LARP does).
#[tauri::command]
async fn check_update() -> Res<UpdateInfo> {
    blocking(move || Ok(update::check(current_larp().ok().as_ref()))).await
}

/// The NOTAS.txt of one of the kit's native builds (a folder of Fonte\ that `check_update` lists).
#[tauri::command]
async fn native_notes(folder: String) -> Res<String> {
    blocking(move || update::native_notes(&current_larp()?, &folder)).await
}

// ------------------------------------------------------------------ launcher self-update

/// Is there a newer ShieldSix? (no error while the channel is not configured)
#[tauri::command]
async fn launcher_update_check(app: AppHandle) -> Res<launcher::LauncherUpdate> {
    Ok(launcher::check(&app).await)
}

/// Downloads, verifies (signature) and runs the new installer; the launcher closes and reopens.
/// The portable copy (launcher::is_portable) only opens the download page of the latest release.
#[tauri::command]
async fn launcher_update_install(app: AppHandle) -> Res<()> {
    launcher::install(&app, || {
        if game::running() {
            Some("Feche o jogo (shield.exe) antes de atualizar o launcher.".into())
        } else if kit::busy() || kit::rebuilding() {
            Some("Uma ação do kit está rodando: espere terminar.".into())
        } else {
            None
        }
    })
    .await
}

/// The window's size and minimum (logical px) for a monitor work area (logical px, taskbar out):
/// the configured 1200x760 when it fits, else 95% of the area; the minimum never above that.
fn fit_size(avail_w: f64, avail_h: f64) -> (f64, f64, f64, f64) {
    let w = 1200f64.min((avail_w * 0.95).floor());
    let h = 760f64.min((avail_h * 0.95).floor());
    (w, h, 900f64.min(w), 540f64.min(h))
}

/// A small laptop (1366x768 at 125%, the taskbar) has less room than the configured window:
/// sized to the monitor's work area, so the bottom (the dock, Jogar) is never off screen.
fn fit_to_work_area(w: &tauri::WebviewWindow) {
    let Some(m) = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten()) else { return };
    let scale = m.scale_factor().max(0.5);
    let area = m.work_area();
    let (fw, fh, mw, mh) = fit_size(area.size.width as f64 / scale, area.size.height as f64 / scale);
    let _ = w.set_min_size(Some(tauri::LogicalSize::new(mw, mh)));
    let _ = w.set_size(tauri::LogicalSize::new(fw, fh));
    let _ = w.center();
}

/// At start, in the background: the build the launcher carries goes into `<install>\game` when it is
/// not there yet or changed (a progress line on screen, never a choice), and the preferences point
/// there (a LarpCity folder an older launcher used is kept for saves and cache, only read).
fn dist_startup(app: AppHandle) {
    std::thread::spawn(move || {
        let r = dist_ensure(&app);
        if r.as_ref().is_ok_and(|r| !r.up_to_date) {
            vault::sync_soon();
        }
        let _ = app.emit("dist-synced", dist_status_now(&app));
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // A second launch only brings the open window forward: two copies would race on prefs, sessions and the kit.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // also from the tray (hidden on the X with the game open)
            tray::bring_back(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                fit_to_work_area(&w);
            }
            vault::daily_loop();
            dist_startup(app.handle().clone());
            // crash reports that waited for internet go now
            report::flush_in_background();
            // the NVIDIA driver's shader cache: past the cap set aside, set aside 7 days ago deleted
            std::thread::spawn(|| {
                for l in drivercache::tidy().lines() {
                    eprintln!("{l}");
                }
            });
            // the NVIDIA profile read once now, in the background, for the check before Jogar
            std::thread::spawn(|| {
                if let Ok(l) = current_larp() {
                    pcsetup::warm_heap(&l);
                }
            });
            Ok(())
        })
        // the X with the game open hides to the tray; without a game it closes as usual
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            app_info,
            set_larp_dir,
            dist_status,
            dist_retry,
            dist_import_cache,
            dist_move_cache,
            pkg_status,
            pkg_install,
            pkg_progress,
            saves_import::saves_import_candidates,
            get_prefs,
            set_prefs,
            finish_onboarding,
            kit_status,
            list_profiles,
            apply_profile,
            kit_tweak,
            kit_stream_budget,
            autotune_status,
            autotune_set_enabled,
            autotune_undo,
            autoprep_status,
            autoprep_start,
            autoprep_cancel,
            autoprep_dismiss,
            autoprep_set_enabled,
            kit_console,
            native_available,
            native_install_apply,
            native_heal,
            kit_action,
            set_heap,
            kit_bundle_info,
            kit_install,
            play,
            list_sessions,
            get_session,
            abtest_compare,
            bench_report,
            abtest_plan,
            abtest_plan_start,
            abtest_plan_clear,
            import_sessions,
            rename_session,
            read_log,
            open_path,
            open_url,
            open_defender_settings,
            export_pdf,
            export_md,
            export_log,
            open_file,
            pdf_selftest,
            check_update,
            native_notes,
            launcher_update_check,
            launcher_update_install,
            rebuild_info,
            rebuild_native,
            vault_status,
            vault_sync,
            vault_restore,
            vault_apply_settings,
            detect_larp,
            detect_game,
            game_dir_status,
            check_game_dir,
            set_game_dir,
            mods_list,
            mods_install,
            mods_remove,
            mods_open_licenses,
            mods_catalog,
            mods_update,
            mods_rollback,
            pcsetup_status,
            my_setup,
            hw_recommend,
            heap_read,
            pcsetup_fix,
            pcsetup_undo,
            runtimes_status,
            runtimes_install,
            components::components_status,
            components::components_open,
            components::components_restore_plan,
            components::components_restore,
            components::components_undo,
            compcat::components_upstream,
            compcat::components_update,
            padsdl::padsdl_status,
            padsdl::pad_detect,
            padsdl::pads_now,
            lafy::lafy_upstream,
            lafy::lafy_installer_open,
            wallpapers::wallpaper_list,
            wallpapers::wallpaper_add,
            wallpapers::wallpaper_remove,
            wallpapers::wallpaper_data,
            padsdl::padsdl_set,
            options::options_status,
            options::options_set,
            rt::rt_set_mode,
            capture_quiet,
            driver_quiet,
            options::options_reset,
            options::options_apply,
            options::options_set_frame_generation,
            options::onboard_screen_apply,
            display_info,
            tools::zip_logs,
            tools::shader_cache_info,
            tools::shader_cache_clear,
            tools::shader_prepare,
            saves::saves_status,
            saves::saves_restore,
            saves::saves_open,
            saves_import::saves_import_plan,
            saves_import::saves_import_apply,
            saves_import::saves_import_undo,
            saves_import::saves_import_last,
            crash::crash_report_text,
            crash::crash_report_open,
            crash_unfinished,
            crash_repair,
            report::report_info,
            report::feedback_send,
            memcheck::memory_check,
            tray::quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fits_small_work_areas() {
        // a big monitor: the configured size
        assert_eq!(fit_size(1920.0, 1040.0), (1200.0, 760.0, 900.0, 540.0));
        // 1366x768 at 125%: 1093x582 logical after the taskbar
        let (w, h, mw, mh) = fit_size(1093.0, 582.0);
        assert!(w <= 1093.0 && h <= 582.0 && mw <= w && mh <= h);
        assert_eq!((mw, mh), (900.0, 540.0));
        // tinier still: the minimum follows the size down
        let (w, h, mw, mh) = fit_size(800.0, 500.0);
        assert_eq!((mw, mh), (w, h));
    }

    #[test]
    fn kit_place_says_the_real_state() {
        // in place: nothing to say, even after a failed copy that a later one fixed
        assert_eq!(kit_place_state(None, true, true), None);
        assert_eq!(kit_place_state(Some("x".into()), true, true), None);
        // the copy failed: its note goes along (an empty note is dropped)
        assert_eq!(kit_place_state(Some(" sem espaco ".into()), false, false), Some(KitPlace { code: "failed", note: Some("sem espaco".into()) }));
        assert_eq!(kit_place_state(Some("  ".into()), false, true), Some(KitPlace { code: "failed", note: None }));
        // the folder is there but duke.ps1 is gone: an antivirus, almost always
        assert_eq!(kit_place_state(None, false, true), Some(KitPlace { code: "vanished", note: None }));
        // no kit at all
        assert_eq!(kit_place_state(None, false, false), Some(KitPlace { code: "missing", note: None }));
    }
}