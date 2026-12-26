//! The "My city" page (see `game::city`).
use super::library::game;
use super::recolor::{banned, of_mod, sync, Synced};
use super::AppState;
use crate::game::city::{self, PLACES};
use crate::install::gameinfo::write_atomic;
use crate::library::scan::scan_addons;
use base64::{engine::general_purpose::STANDARD, Engine};
use kae_source2::vpk_extract::VpkArchive;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(super) fn dir(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("city")
}

#[derive(Serialize)]
pub struct Spot {
    pub id: &'static str,
    pub group: &'static str,
    pub width: u32,
    pub height: u32,
    /// Pictures as data addresses: what is there without us, and the player's own.
    pub original: Option<String>,
    pub mine: Option<String>,
}

fn address(jpg: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", STANDARD.encode(jpg))
}

#[tauri::command]
pub async fn city_state(state: State<'_, AppState>) -> Result<Vec<Spot>, String> {
    let g = game(&state)?;
    let dir = dir(&state);
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let mut levels = BTreeMap::new();
        for p in &PLACES {
            levels.entry(p.texture()).or_insert_with(|| {
                let own = crate::game::recolor::winner(&all, p.texture()).and_then(|a| VpkArchive::open(&a.path).ok()?.read_file(p.texture()).ok());
                own.or_else(|| base.read_file(p.texture()).ok()).and_then(|b| city::level_of(b, 1024).ok())
            });
        }
        Ok(PLACES
            .iter()
            .filter_map(|p| {
                // a place the game no longer has is not offered
                let cut = p.cut(levels.get(p.texture())?.as_ref()?)?;
                let mut jpg = Vec::new();
                let rgb = image::DynamicImage::ImageRgba8(cut).to_rgb8();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82).encode_image(&rgb).ok()?;
                let (width, height) = p.size();
                Some(Spot { id: p.id, group: p.group, width, height, original: Some(address(&jpg)), mine: std::fs::read(city::file(&dir, p.id)).ok().map(|b| address(&b)) })
            })
            .collect())
    })
    .await
    .map_err(err)?
}

/// Puts pictures (files in base64) on places; nothing for a place gives it back what the game has there.
#[tauri::command]
pub async fn city_save(state: State<'_, AppState>, pictures: BTreeMap<String, Option<String>>) -> Result<Synced, String> {
    let mut ready = Vec::new();
    for (id, picture) in pictures {
        let place = city::place(&id).ok_or("bad_place")?;
        let made = match picture {
            None => None,
            Some(text) if text.len() > 16 << 20 => return Err("picture_too_large".into()),
            Some(text) => Some(city::accept(place, &STANDARD.decode(text).map_err(|_| "not_a_picture")?)?),
        };
        ready.push((place, made));
    }
    let g = game(&state)?;
    let textures: HashSet<&'static str> = ready.iter().filter(|(_, p)| p.is_some()).map(|(p, _)| p.texture()).collect();
    let mods: HashSet<String> = {
        let addons = g.addons_dir.clone();
        let all = tokio::task::spawn_blocking(move || scan_addons(&addons).map_err(err)).await.map_err(err)??;
        textures.iter().filter_map(|t| of_mod(&all, t)).collect()
    };
    if !banned(&state, &mods).await?.is_empty() {
        return Err("author_forbids".into());
    }
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let dir = dir(&state);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let mut before = Vec::new();
    for (place, made) in &ready {
        let path = city::file(&dir, place.id);
        before.push((path.clone(), std::fs::read(&path).ok()));
        match made {
            Some(b) => write_atomic(&path, b).map_err(err)?,
            None if path.exists() => std::fs::remove_file(&path).map_err(err)?, // our copy of the player's picture
            None => {}
        }
    }
    let done = sync(&state, super::recolor::owners(&state).await?).await;
    if done.is_err() {
        // nothing was written into the game, so the page keeps showing what is there
        for (path, old) in before {
            let _ = match old {
                Some(b) => write_atomic(&path, &b).map_err(err),
                None => std::fs::remove_file(&path).map_err(err),
            };
        }
    }
    done
}
