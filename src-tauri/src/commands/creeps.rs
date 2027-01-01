//! Colours of the lane troopers (see `game::creeps`).
use super::library::game;
use super::recolor::{owners, sync, Synced};
use super::AppState;
use crate::game::creeps::{self, Choices, Colors};
use crate::install::gameinfo::write_atomic;
use crate::library::scan::scan_addons;
use kae_source2::vpk_extract::VpkArchive;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(super) fn path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("creeps.json")
}

#[derive(Debug, Serialize)]
pub struct Creeps {
    /// The addon with the creep mod; none = it is not installed or is switched off.
    pub addon: Option<String>,
    /// Without an addon that is on: the file of the mod that is switched off.
    pub off: Option<String>,
    /// The head colours the mod itself has.
    pub original: Option<Colors>,
    /// The player's choices by kind.
    pub mine: Choices,
}

#[tauri::command]
pub async fn creeps_state(state: State<'_, AppState>) -> Result<Creeps, String> {
    let (g, mine) = (game(&state)?, creeps::kept(&path(&state)));
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let found = creeps::found(&all);
        let off = if found.is_some() { None } else { creeps::switched_off(&all).map(|a| a.file_name.clone()) };
        Ok(Creeps { off, addon: found.as_ref().map(|(a, _)| a.file_name.clone()), original: found.map(|f| f.1), mine })
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn creeps_hats() -> Result<serde_json::Value, String> {
    serde_json::from_str(crate::game::hats::CATALOGUE).map_err(err)
}

#[tauri::command]
pub fn creeps_hat(id: String) -> Result<tauri::ipc::Response, String> {
    crate::game::hats::model(&id).map(|b| tauri::ipc::Response::new(b.to_vec())).ok_or_else(|| "bad_hat".into())
}

/// One trooper as the mod draws it, as a binary glTF. The page puts the player's colours on it.
#[tauri::command]
pub async fn creeps_model(state: State<'_, AppState>, kind: String, side: String) -> Result<tauri::ipc::Response, String> {
    let name = match (side.as_str(), kind.as_str()) {
        ("amber" | "sapphire", "ranged") => format!("{side}_trooper_01"),
        ("amber" | "sapphire", "melee") => format!("{side}_trooper_01_melee"),
        ("amber" | "sapphire", "medic") => format!("{side}_medic_01"),
        _ => return Err("bad_creep".into()),
    };
    let entry = format!("models/npc_units/troopers/{name}/{name}.vmdl_c");
    // the clip the trooper stands in, without a target
    let clip = match kind.as_str() {
        "melee" => "trooper_melee/dmx/animation/primary_idle",
        "medic" => "trooper_medic/dmx/animation/idle_has_target",
        _ => "trooper_humanoid/dmx/animation/primary_idle_no_target",
    };
    let idle = format!("models/animgraph2/{clip}.vnmclip_c");
    let g = game(&state)?;
    let glb = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let (addon, _) = creeps::found(&all).ok_or("no_mod")?;
        let base = Arc::new(VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?);
        let own = VpkArchive::open(&addon.path).map_err(err)?.then_look_in(vec![base.clone()]);
        let glb = kae_source2::model_as_glb(&own, &entry).map(|out| kae_source2::stand_in(out, &base, &own, &entry, &idle).glb).map_err(err);
        glb
    })
    .await
    .map_err(err)??;
    Ok(tauri::ipc::Response::new(glb))
}

/// Keeps the player's colours; empty = all back to the mod's own.
#[tauri::command]
pub async fn creeps_save(state: State<'_, AppState>, mut choices: Choices) -> Result<Synced, String> {
    choices.retain(|kind, c| creeps::KINDS.contains(&kind.as_str()) && *c != Default::default());
    if choices.values().flat_map(|c| [&c.friend, &c.enemy, &c.body, &c.extra]).flatten().any(|c| creeps::rgb(c).is_none()) {
        return Err("bad_color".into());
    }
    if choices.values().filter_map(|c| c.hat.as_ref()).any(|h| !h.sane()) {
        return Err("bad_hat".into());
    }
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let file = path(&state);
    let old = std::fs::read(&file).ok();
    if !choices.is_empty() {
        write_atomic(&file, &serde_json::to_vec_pretty(&choices).map_err(err)?).map_err(err)?;
    } else if file.exists() {
        std::fs::remove_file(&file).map_err(err)?; // our own note of the player's choice
    }
    let done = sync(&state, owners(&state).await?).await;
    if done.is_err() {
        // what is kept must match what the game shows
        let _ = match old {
            Some(b) => write_atomic(&file, &b).map_err(err),
            None => std::fs::remove_file(&file).map_err(err),
        };
    }
    done
}
