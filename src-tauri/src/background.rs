//! Working from the tray. Closing the window only hides it while the player has that switched on; a loop then puts
//! back `gameinfo.gi` when a game patch has reset it, so the mods are in place before the next start.
use crate::commands::{self, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

const TRAY: &str = "main";
/// Start argument of the entry in the Windows start-up list: no window, only the tray.
pub const HIDDEN: &str = "--hidden";
/// Steam writes the file in the middle of an update: it is left alone until it has been quiet for this long.
const QUIET: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Background(AtomicBool);

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The interface says whether the launcher stays in the tray, with the menu texts in its language.
#[tauri::command]
pub fn set_background(app: AppHandle, state: State<'_, Background>, on: bool, open: String, quit: String) -> Result<(), String> {
    let e = |e: tauri::Error| e.to_string();
    app.remove_tray_by_id(TRAY);
    // on only once there is an icon to come back with: a hidden window without one would be lost
    state.0.store(false, Ordering::Relaxed);
    if !on {
        show_if_hidden(&app);
        return Ok(());
    }
    let menu = Menu::with_items(&app, &[&MenuItem::with_id(&app, "open", open, true, None::<&str>).map_err(e)?, &MenuItem::with_id(&app, "quit", quit, true, None::<&str>).map_err(e)?]).map_err(e)?;
    let mut tray = TrayIconBuilder::with_id(TRAY).tooltip("Kae Mods").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, ev| match ev.id().as_ref() {
        "open" => show(app),
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|tray, ev| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
            show(tray.app_handle());
        }
    })
    .build(&app)
    .map_err(e)?;
    state.0.store(true, Ordering::Relaxed);
    Ok(())
}

fn show_if_hidden(app: &AppHandle) {
    if app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true)) {
        show(app);
    }
}

pub fn on_window_event(window: &tauri::Window, ev: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = ev {
        if window.label() == "main" && window.state::<Background>().0.load(Ordering::Relaxed) && window.hide().is_ok() {
            api.prevent_close();
        }
    }
}

fn quiet(modified: Option<SystemTime>, now: SystemTime) -> bool {
    modified.is_some_and(|m| now.duration_since(m).is_ok_and(|d| d >= QUIET))
}

/// Puts the mods back after a game patch while the launcher is in the tray, and tells the interface.
pub async fn watch(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if !app.state::<Background>().0.load(Ordering::Relaxed) {
            continue;
        }
        let state = app.state::<AppState>();
        let Ok(Some(found)) = commands::mods_blocked(state.clone()) else { continue };
        let Ok(Some(game)) = state.game() else { continue };
        let modified = std::fs::metadata(&game.gameinfo).and_then(|m| m.modified()).ok();
        if found.fix != Some("patch_gameinfo") || !quiet(modified, SystemTime::now()) || commands::game_running().await {
            continue;
        }
        match commands::apply_fix(state, "patch_gameinfo".into(), vec![]).await {
            Ok(r) if r.changed > 0 => drop(app.emit("mods-returned", ())),
            Ok(_) => {}
            Err(e) => eprintln!("the mods were not put back after a patch: {e}"),
        }
    }
}

#[cfg(windows)]
mod start {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Kae Mods";

    pub fn get() -> bool {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN).is_ok_and(|k| k.get_value::<String, _>(NAME).is_ok())
    }

    pub fn set(on: bool) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        if on {
            key.set_value(NAME, &format!("\"{}\" {}", std::env::current_exe()?.display(), super::HIDDEN))
        } else {
            match key.delete_value(NAME) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
}

/// Whether the launcher starts with Windows (in the tray).
#[tauri::command(async)]
pub fn autostart() -> bool {
    #[cfg(windows)]
    return start::get();
    #[cfg(not(windows))]
    false
}

#[tauri::command(async)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    // a development build must not put itself in the start-up list
    #[cfg(all(windows, not(debug_assertions)))]
    return start::set(on).map_err(|e| e.to_string());
    #[cfg(not(all(windows, not(debug_assertions))))]
    if on { Err("unsupported_here".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_steam_is_still_writing_is_left_alone() {
        let now = SystemTime::now();
        assert!(!quiet(None, now));
        assert!(!quiet(Some(now - Duration::from_secs(3)), now));
        assert!(!quiet(Some(now + Duration::from_secs(60)), now), "a clock set back is no reason to hurry");
        assert!(quiet(Some(now - Duration::from_secs(30)), now));
    }
}
