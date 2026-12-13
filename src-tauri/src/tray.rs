//! The launcher window while the game runs: the X with the game open hides it to the tray
//! (icon with Abrir/Sair), and when the game closes the launcher comes back to the front
//! (from the tray, or minimized by hand or by "Minimizar ao jogar").

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

const TRAY_ID: &str = "shieldsix-tray";
const MENU_OPEN: &str = "tray-open";
const MENU_QUIT: &str = "tray-quit";

/// The window is hidden in the tray (closed on the X with the game open).
static IN_TRAY: AtomicBool = AtomicBool::new(false);

/// What the X of the window does.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CloseAction {
    /// game open: the window goes to the tray, the launcher keeps watching the game
    HideToTray,
    /// no game: the launcher closes as usual
    Exit,
}

pub fn close_action(game_running: bool) -> CloseAction {
    if game_running {
        CloseAction::HideToTray
    } else {
        CloseAction::Exit
    }
}

/// What "Sair" of the tray does.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum QuitAction {
    /// game open: the window comes back and asks first (the run would not be recorded)
    Ask,
    Exit,
}

pub fn quit_action(game_running: bool) -> QuitAction {
    if game_running {
        QuitAction::Ask
    } else {
        QuitAction::Exit
    }
}

/// When the game closes: the launcher comes back to the front when it was out of sight
/// (minimized by hand or by "Minimizar ao jogar", or hidden in the tray). A window left open
/// on the screen is not pulled forward.
pub fn restore_on_exit(minimized: bool, visible: bool, in_tray: bool) -> bool {
    minimized || !visible || in_tray
}

fn main_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window("main")
}

/// The tray texts in the launcher's language.
fn labels() -> (&'static str, &'static str) {
    if crate::prefs::load().lang.starts_with("en") {
        ("Open", "Quit")
    } else {
        ("Abrir", "Sair")
    }
}

/// The tray icon, made the first time it is needed (hidden while the window is on the screen).
fn ensure_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }
    let (open, quit) = labels();
    let open = MenuItem::with_id(app, MENU_OPEN, open, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("ShieldSix")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            MENU_OPEN => bring_back(app),
            MENU_QUIT => quit_from_tray(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                bring_back(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

fn set_tray_visible<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        let _ = t.set_visible(on);
    }
}

/// The X with the game open: the window goes to the tray. Until the game closes, a quiet check
/// brings it back (also for a game started outside the launcher, which has no watcher of ours).
pub fn hide_to_tray<R: Runtime>(app: &AppHandle<R>) {
    if ensure_tray(app).is_err() {
        // no tray on this system: minimize instead, the game's close still brings it back
        if let Some(w) = main_window(app) {
            let _ = w.minimize();
        }
        return;
    }
    set_tray_visible(app, true);
    if let Some(w) = main_window(app) {
        let _ = w.hide();
    }
    if IN_TRAY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        while IN_TRAY.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(2));
            if IN_TRAY.load(Ordering::SeqCst) && !crate::game::running() {
                // the launcher's own run has its watcher (session saved, game-exit); this is the fallback
                std::thread::sleep(Duration::from_secs(3));
                if IN_TRAY.load(Ordering::SeqCst) {
                    bring_back(&app);
                    // the screen goes to Inicio, as after the launcher's own run
                    let _ = app.emit("show-home", ());
                }
            }
        }
    });
}

/// The window back on the screen, in front, and the tray icon gone.
pub fn bring_back<R: Runtime>(app: &AppHandle<R>) {
    IN_TRAY.store(false, Ordering::SeqCst);
    if let Some(w) = main_window(app) {
        let _ = w.show();
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        let _ = w.set_focus();
    }
    set_tray_visible(app, false);
}

/// The game closed: the launcher comes back to the front when it was out of sight.
pub fn on_game_exit<R: Runtime>(app: &AppHandle<R>) {
    let Some(w) = main_window(app) else { return };
    let minimized = w.is_minimized().unwrap_or(false);
    let visible = w.is_visible().unwrap_or(true);
    if restore_on_exit(minimized, visible, IN_TRAY.load(Ordering::SeqCst)) {
        bring_back(app);
    }
}

/// "Sair" of the tray: with the game open the window comes back and the screen asks first.
fn quit_from_tray<R: Runtime>(app: &AppHandle<R>) {
    match quit_action(crate::game::running()) {
        QuitAction::Exit => app.exit(0),
        QuitAction::Ask => {
            bring_back(app);
            let _ = app.emit("quit-ask", ());
        }
    }
}

/// The X of the main window.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &tauri::WindowEvent) {
    if window.label() != "main" {
        return;
    }
    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
        if close_action(crate::game::running()) == CloseAction::HideToTray {
            api.prevent_close();
            hide_to_tray(window.app_handle());
        }
    }
}

/// "Sair mesmo assim" of the screen's question: the launcher closes, the game keeps running.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_hides_to_tray_only_with_the_game_open() {
        assert_eq!(close_action(true), CloseAction::HideToTray);
        assert_eq!(close_action(false), CloseAction::Exit);
    }

    #[test]
    fn quit_asks_only_with_the_game_open() {
        assert_eq!(quit_action(true), QuitAction::Ask);
        assert_eq!(quit_action(false), QuitAction::Exit);
    }

    #[test]
    fn game_close_brings_back_a_window_out_of_sight() {
        // minimized by hand (option off) or by "Minimizar ao jogar" (option on)
        assert!(restore_on_exit(true, true, false));
        // closed on the X with the game open: hidden in the tray
        assert!(restore_on_exit(false, false, true));
        assert!(restore_on_exit(false, false, false));
        // left open on the screen: not pulled forward
        assert!(!restore_on_exit(false, true, false));
    }
}
