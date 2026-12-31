//! Own recordings and menu backgrounds (see `game::ownsound`).
use super::library::game;
use super::recolor::{sync, Synced};
use super::AppState;
use crate::game::ownsound;
use crate::install::gameinfo::write_atomic;
use base64::{engine::general_purpose::STANDARD, Engine};
use kae_source2::vpk_extract::VpkArchive;
use serde::Serialize;
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(super) fn dir(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("own")
}

#[derive(Serialize)]
pub struct OwnFiles {
    /// Moment of a match -> whether a recording is kept for it.
    pub sounds: Vec<(&'static str, bool)>,
    /// Hero background -> the kept picture as a data address.
    pub backgrounds: Vec<(String, Option<String>)>,
}

#[tauri::command]
pub async fn own_files(state: State<'_, AppState>) -> Result<OwnFiles, String> {
    let g = game(&state)?;
    let dir = dir(&state);
    tokio::task::spawn_blocking(move || {
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let all = base.file_names();
        Ok(OwnFiles {
            sounds: ownsound::SLOTS.iter().map(|(slot, _)| (*slot, ownsound::file(&dir, slot).is_file())).collect(),
            backgrounds: ownsound::backgrounds(all.iter().map(String::as_str))
                .into_iter()
                .map(|n| {
                    let mine = std::fs::read(ownsound::picture_file(&dir, &n)).ok().map(|b| format!("data:image/jpeg;base64,{}", STANDARD.encode(b)));
                    (n, mine)
                })
                .collect(),
        })
    })
    .await
    .map_err(err)?
}

/// Keeps or drops one own file and rebuilds the package; `kind` is `sound` or `background`.
#[tauri::command]
pub async fn own_save(state: State<'_, AppState>, kind: String, name: String, data: Option<String>) -> Result<Synced, String> {
    let dir = dir(&state);
    let decode = |text: &str| if text.len() > 16 << 20 { Err("file_too_large".to_string()) } else { STANDARD.decode(text).map_err(err) };
    let (path, made) = match kind.as_str() {
        "sound" => {
            let (slot, _) = ownsound::SLOTS.iter().find(|s| s.0 == name).ok_or("bad_place")?;
            (ownsound::file(&dir, slot), data.map(|t| decode(&t).and_then(|b| ownsound::mp3(&b).map(|m| m.frames))).transpose()?)
        }
        "background" => {
            ownsound::background(&name).ok_or("bad_place")?;
            (ownsound::picture_file(&dir, &name), data.map(|t| decode(&t).and_then(|b| ownsound::accept_picture(&b))).transpose()?)
        }
        _ => return Err("bad_place".into()),
    };
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    std::fs::create_dir_all(path.parent().ok_or("bad_place")?).map_err(err)?;
    let before = std::fs::read(&path).ok();
    match &made {
        Some(b) => write_atomic(&path, b).map_err(err)?,
        None if path.exists() => std::fs::remove_file(&path).map_err(err)?, // our copy of the player's file
        None => {}
    }
    let done = sync(&state, super::recolor::owners(&state).await?).await;
    if done.is_err() {
        // nothing was written into the game, so the page keeps showing what is there
        let _ = match before {
            Some(b) => write_atomic(&path, &b).map_err(err),
            None => std::fs::remove_file(&path).map_err(err),
        };
    }
    done
}
