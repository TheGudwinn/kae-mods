//! The crosshair, the player's own `autoexec.cfg` and mods installed from a file on this computer.
use super::library::{dirs, game, perform_install, InstallResult};
use super::{err, AppState};
use crate::game::checks::{read_autoexec, write_autoexec};
use crate::game::crosshair::{self, Crosshair};
use crate::install::extract::Limits;
use crate::install::installer::Ctx;
use crate::install::journal::Journal;
use crate::sources::ModFile;
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
pub struct CrosshairState {
    /// What the game uses now; nothing until the game has saved its settings once.
    pub current: Option<Crosshair>,
    /// The Steam Cloud copy of the signed-in account was found and will be changed too.
    pub cloud: bool,
    /// `autoexec.cfg` still has the crosshair of Deadlock Mod Manager; writing ours takes it out.
    pub dmm_leftover: bool,
}

#[tauri::command]
pub fn crosshair_state(state: State<'_, AppState>) -> Result<CrosshairState, String> {
    let g = game(&state)?;
    Ok(CrosshairState { current: crosshair::load(&crosshair::settings_path(&g)).map_err(err)?, cloud: crosshair::cloud_copy().is_some(), dmm_leftover: crosshair::dmm_leftover(&g) })
}

#[tauri::command]
pub async fn crosshair_apply(state: State<'_, AppState>, crosshair: Crosshair) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    if super::game_running().await {
        return Err("game_running".into()); // the game writes its own settings over ours when it closes
    }
    let (g, d) = (game(&state)?, dirs(&state));
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        crosshair::apply(&ctx, crosshair::cloud_copy().as_deref(), &crosshair)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// The text of `autoexec.cfg` without the block this app manages itself.
#[tauri::command]
pub fn autoexec_read(state: State<'_, AppState>) -> Result<String, String> {
    read_autoexec(&game(&state)?).map_err(err)
}

/// Replaces that text. `was`: what the editor started from; another change of the file since is not overwritten.
#[tauri::command]
pub async fn autoexec_write(state: State<'_, AppState>, text: String, was: String) -> Result<String, String> {
    let _guard = state.busy.lock().await;
    if text.len() > 256 * 1024 || text.contains('\0') {
        return Err("autoexec_too_big".into());
    }
    let (g, d) = (game(&state)?, dirs(&state));
    tokio::task::spawn_blocking(move || {
        if read_autoexec(&g).map_err(err)? != was {
            return Err("autoexec_changed".to_string());
        }
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        write_autoexec(&ctx, &text).map_err(err)?;
        read_autoexec(&g).map_err(err)
    })
    .await
    .map_err(err)?
}

/// The bytes of a picture dropped on the window, for the background of the launcher. Only pictures, and not huge ones.
#[tauri::command]
pub async fn read_picture(path: String) -> Result<tauri::ipc::Response, String> {
    const MAX: u64 = 40 * 1024 * 1024;
    let path = PathBuf::from(path);
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !["png", "jpg", "jpeg", "webp", "bmp", "gif", "avif"].contains(&ext.as_str()) || tokio::fs::metadata(&path).await.map_err(err)?.len() > MAX {
        return Err("not a picture".into());
    }
    Ok(tauri::ipc::Response::new(tokio::fs::read(&path).await.map_err(err)?))
}

/// Installs a mod from a .vpk or an archive the player picked.
#[tauri::command]
pub async fn install_local(state: State<'_, AppState>, path: String) -> Result<InstallResult, String> {
    let path = PathBuf::from(path);
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("no_files")?;
    if !crate::library::updates::installable(&file_name) {
        return Err(format!("unsupported_format:{file_name}"));
    }
    let size = std::fs::metadata(&path).map_err(err)?.len();
    let name = path.file_stem().map(|n| n.to_string_lossy().trim_end_matches("_dir").replace('_', " ")).unwrap_or_else(|| file_name.clone());
    let file = ModFile { id: String::new(), name: file_name.clone(), size, url: String::new(), md5: None, av_clean: false, added: 0 };
    let r = perform_install(&state, "local", &format!("local-{}", crate::game::checks::stamp()), &name, None, &file, &path).await;
    let (st, detail) = match &r {
        Ok(_) => ("done", None),
        Err(e) => ("failed", Some(e.clone())),
    };
    crate::history::push(&state.app_dir, crate::history::Entry { at: crate::history::now(), kind: "install".into(), name, file: Some(file_name), state: st.into(), detail });
    r
}
