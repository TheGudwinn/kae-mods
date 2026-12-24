//! The colour editor of the heroes page (see `game::recolor`).
use super::library::{dirs, game, installed_mods};
use super::AppState;
use crate::game::recolor::{self, Built, Owners, Recolor, Tint};
use crate::install::extract::Limits;
use crate::install::gameinfo::{ensure_compat_path, write_atomic, PatchResult};
use crate::install::installer::{room_batch, Ctx};
use crate::install::journal::Journal;
use crate::library::scan::{scan_addons, ExistingAddon};
use serde::{Deserialize, Serialize};
use source2_model::vpk_extract::VpkArchive;
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn recipes_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("recolors.json")
}

/// A file that cannot be read is an error, not an empty list: saving over it would lose every recipe.
fn load(state: &AppState) -> Result<Vec<Recolor>, String> {
    match std::fs::read(recipes_path(state)) {
        Ok(b) => serde_json::from_slice(&b).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(err(e)),
    }
}

async fn owners(state: &AppState) -> Result<Owners, String> {
    Ok(installed_mods(state).await?.into_iter().flat_map(|m| m.files.into_iter().map(move |f| (recolor::plain(&f.name).to_string(), m.id))).collect())
}

fn addon_named<'a>(all: &'a [ExistingAddon], name: Option<&str>) -> Result<Option<&'a ExistingAddon>, String> {
    match name {
        None => Ok(None),
        Some(n) => all.iter().find(|a| recolor::plain(&a.file_name) == recolor::plain(n)).map(Some).ok_or_else(|| "addon_missing".into()),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Part {
    pub texture: String,
    #[serde(flatten)]
    pub tint: Tint,
    /// The launcher can write this texture's format.
    #[serde(default)]
    pub writable: bool,
}

/// The kept colours of these textures as they are in one mod (or in the game), and which of them can be changed.
#[tauri::command]
pub async fn recolor_state(state: State<'_, AppState>, addon: Option<String>, textures: Vec<String>) -> Result<Vec<Part>, String> {
    let g = game(&state)?;
    let (recipes, owners) = (load(&state)?, owners(&state).await?);
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let addon = addon_named(&all, addon.as_deref())?;
        let base = std::sync::Arc::new(VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?);
        let own = addon.map(|a| VpkArchive::open(&a.path).map(|v| v.with_fallbacks(vec![base.clone()]))).transpose().map_err(err)?;
        let archive = own.as_ref().unwrap_or(&*base);
        Ok(textures
            .into_iter()
            .map(|texture| {
                let now = recolor::source_in(addon, &owners, &texture);
                let kept = recipes.iter().rev().find(|r| r.texture == texture && recolor::same_source(&r.from, &now));
                let writable = archive.extract_entry(&texture).is_ok_and(|b| source2_model::vtex_write::writable(b));
                Part { tint: kept.map_or(Tint { hue: 0.0, saturation: 1.0, brightness: 1.0 }, |r| r.tint), texture, writable }
            })
            .collect())
    })
    .await
    .map_err(err)?
}

#[derive(Debug, Default, Serialize)]
pub struct Synced {
    /// Something was written.
    pub changed: bool,
    /// Textures that show in the game now.
    pub shown: Vec<String>,
    pub skipped: Vec<(String, String)>,
}

/// Keeps the colours of these textures and brings the package in line. A part without a change is forgotten.
#[tauri::command]
pub async fn recolor_save(state: State<'_, AppState>, addon: Option<String>, parts: Vec<Part>) -> Result<Synced, String> {
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let owners = owners(&state).await?;
    let old = load(&state)?;
    let mut recipes = old.clone();
    {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let addon = addon_named(&all, addon.as_deref())?;
        for p in parts {
            if !p.texture.ends_with(".vtex_c") {
                return Err("bad_texture".into());
            }
            let from = recolor::source_in(addon, &owners, &p.texture);
            recipes.retain(|r| r.texture != p.texture || !recolor::same_source(&r.from, &from));
            if let Some(tint) = p.tint.clean() {
                recipes.push(Recolor { texture: p.texture, from, tint });
            }
        }
    }
    let path = recipes_path(&state);
    write_atomic(&path, &serde_json::to_vec_pretty(&recipes).map_err(err)?).map_err(err)?;
    let done = sync(&state, recipes, owners).await;
    if done.is_err() {
        // what is kept must match what the game shows
        let _ = write_atomic(&path, &serde_json::to_vec_pretty(&old).map_err(err)?);
    }
    done
}

/// Follows the mods: called after they change and at start. Writes only when something is different.
#[tauri::command]
pub async fn sync_recolors(state: State<'_, AppState>) -> Result<Synced, String> {
    let _guard = state.busy.lock().await;
    let recipes = load(&state)?;
    let g = game(&state)?;
    if recipes.is_empty() && !recolor::package(&g.citadel_dir).exists() {
        return Ok(Synced::default());
    }
    let owners = owners(&state).await?;
    sync(&state, recipes, owners).await
}

async fn sync(state: &AppState, recipes: Vec<Recolor>, owners: Owners) -> Result<Synced, String> {
    if crate::game::vanilla::active(&state.app_dir) {
        return Ok(Synced::default()); // the mods are out on purpose; the next check after they return does it
    }
    let running = super::game::game_running().await;
    let g = game(state)?;
    let d = dirs(state);
    let built_path = state.app_dir.join("recolor-built.json");
    tokio::task::spawn_blocking(move || {
        let game_pak = g.citadel_dir.join("pak01_dir.vpk");
        let package = recolor::package(&g.citadel_dir);
        let built: Built = std::fs::read(&built_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let jobs = recolor::jobs(&recipes, &scan_addons(&g.addons_dir).map_err(err)?, &owners, &game_pak);
        let gi_old = std::fs::read(&g.gameinfo).map_err(err)?;
        let gi_new = if jobs.is_empty() {
            None
        } else {
            let text = String::from_utf8(gi_old.clone()).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())?;
            match ensure_compat_path(&text, crate::game::compat::SEARCH_PATH) {
                PatchResult::AlreadyPresent => None,
                PatchResult::Patched(t) => Some(t),
                PatchResult::Unrecognized => return Err("gameinfo.gi has a layout this app cannot edit safely".into()),
            }
        };
        let shown: Vec<String> = jobs.iter().map(|j| j.texture().to_string()).collect();
        let fresh = recolor::up_to_date(&jobs, &built, &package);
        if fresh && gi_new.is_none() {
            return Ok(Synced { changed: false, shown, skipped: vec![] });
        }
        if running {
            return Err("game_running".into());
        }
        let mut skipped = Vec::new();
        if !fresh {
            let (bytes, now, bad) = recolor::build(&jobs, &built, &package, &game_pak)?;
            if bytes.is_empty() {
                if package.exists() {
                    std::fs::remove_file(&package).map_err(err)?; // made by this app from the recipes, nothing is lost
                }
            } else {
                std::fs::create_dir_all(package.parent().ok_or("no_folder")?).map_err(err)?;
                write_atomic(&package, &bytes).map_err(err)?;
            }
            write_atomic(&built_path, &serde_json::to_vec(&now).map_err(err)?).map_err(err)?;
            skipped = bad;
        }
        if let Some(t) = gi_new {
            // no action of the player to undo, but the old gameinfo.gi is kept like every other time
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            crate::game::checks::replace_journaled(&ctx, &room_batch(), &g.gameinfo, &gi_old, t.as_bytes()).map_err(err)?;
        }
        let shown = shown.into_iter().filter(|t| !skipped.iter().any(|(s, _)| s == t)).collect();
        Ok(Synced { changed: true, shown, skipped })
    })
    .await
    .map_err(err)?
}
