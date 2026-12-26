//! The colour editor of the heroes page (see `game::recolor`).
use super::library::{dirs, game, installed_mods};
use super::AppState;
use crate::game::effects::{self, Files};
use crate::game::hidden::{self, Hidden};
use crate::game::recolor::{self, Built, Owners, Recolor, Tint};
use crate::game::sounds::{self, Pick};
use crate::install::extract::Limits;
use crate::install::gameinfo::{ensure_compat_path, write_atomic, PatchResult};
use crate::install::installer::{room_batch, Ctx};
use crate::install::journal::Journal;
use crate::library::scan::{scan_addons, ExistingAddon};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Mutex;
use kae_source2::vpk_extract::VpkArchive;
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(super) fn recipes_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("recolors.json")
}

/// A file that cannot be read is an error, not an empty list: saving over it would lose every recipe.
pub(super) fn load(state: &AppState) -> Result<Vec<Recolor>, String> {
    read_list(&recipes_path(state))
}

pub(super) fn picks_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("ability-sounds.json")
}

pub(super) fn hidden_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("hidden-parts.json")
}

/// What `game::hidden::wanted` works from. Without a hidden part the library is not asked for.
pub(super) async fn hidden_and_owners(state: &AppState) -> Result<(Vec<Hidden>, Owners), String> {
    let list: Vec<Hidden> = read_list(&hidden_path(state))?;
    let owners = if list.is_empty() { Owners::new() } else { owners(state).await? };
    Ok((list, owners))
}

/// Which of these addon files are mods whose authors allow no changes. Pages are asked for once; a mod that is not
/// known or whose page cannot be read is not on the list.
pub(super) async fn banned(state: &AppState, files: &HashSet<String>) -> Result<HashSet<String>, String> {
    static KNOWN: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
    if files.is_empty() {
        return Ok(HashSet::new());
    }
    let mut pages: Vec<(String, String)> = Vec::new();
    for m in installed_mods(state).await? {
        if let (Some("gamebanana"), Some(id)) = (m.source.as_deref(), m.remote_id) {
            pages.extend(m.files.iter().map(|f| (recolor::plain(&f.name).to_string(), id.clone())));
        }
    }
    let (g, journal, store) = (game(state)?, dirs(state).journal, state.app_dir.join("foreign_ids.json"));
    let foreign = tokio::task::spawn_blocking(move || super::library::foreign_addons(&g, &journal, &store)).await.map_err(err)??;
    pages.extend(foreign.into_iter().filter_map(|a| Some((recolor::plain(&a.name).to_string(), a.remote_id?))));
    pages.retain(|(f, _)| files.contains(f));
    let ask: Vec<String> = {
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        pages.iter().map(|(_, id)| id).filter(|id| !known.contains_key(*id)).cloned().collect::<BTreeSet<_>>().into_iter().collect()
    };
    let source = state.source();
    for some in ask.chunks(4) {
        let answers = futures_util::future::join_all(some.iter().map(|id| source.get_mod_details(id))).await;
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        known.extend(some.iter().zip(answers).filter_map(|(id, page)| Some((id.clone(), page.ok()?.no_changes))));
    }
    let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    Ok(pages.into_iter().filter(|(_, id)| known.get(id) == Some(&true)).map(|(f, _)| f).collect())
}

pub(super) async fn is_banned(state: &AppState, addon: Option<&str>) -> Result<bool, String> {
    let files: HashSet<String> = addon.map(|a| recolor::plain(a).to_string()).into_iter().collect();
    Ok(!banned(state, &files).await?.is_empty())
}

/// Whether the author of this addon allows no changes to it.
#[tauri::command]
pub async fn changes_banned(state: State<'_, AppState>, addon: Option<String>) -> Result<bool, String> {
    is_banned(&state, addon.as_deref()).await
}

pub(super) fn read_list<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<Vec<T>, String> {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(err(e)),
    }
}

pub(super) async fn owners(state: &AppState) -> Result<Owners, String> {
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
        let own = addon.map(|a| VpkArchive::open(&a.path).map(|v| v.then_look_in(vec![base.clone()]))).transpose().map_err(err)?;
        let archive = own.as_ref().unwrap_or(&*base);
        Ok(textures
            .into_iter()
            .map(|texture| {
                let now = recolor::source_in(addon, &owners, &texture);
                let kept = recipes.iter().rev().find(|r| r.texture == texture && recolor::same_source(&r.from, &now));
                let writable = archive.read_file(&texture).is_ok_and(|b| kae_source2::vtex_write::writable(b));
                Part { tint: kept.map_or(recolor::AS_IS, |r| r.tint), texture, writable }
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
    // going back to the author's colours is always allowed
    if parts.iter().any(|p| p.tint.clean().is_some()) && is_banned(&state, addon.as_deref()).await? {
        return Err("author_forbids".into());
    }
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let owners = owners(&state).await?;
    let mut recipes = load(&state)?;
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
    keep(&state, recipes, owners).await
}

/// Writes the recipes down and brings the package in line with them.
async fn keep(state: &AppState, recipes: Vec<Recolor>, owners: Owners) -> Result<Synced, String> {
    keep_list(state, &recipes_path(state), recipes, owners).await
}

async fn keep_list<T: Serialize + serde::de::DeserializeOwned>(state: &AppState, path: &std::path::Path, list: Vec<T>, owners: Owners) -> Result<Synced, String> {
    let old: Vec<T> = read_list(path)?;
    write_atomic(path, &serde_json::to_vec_pretty(&list).map_err(err)?).map_err(err)?;
    let done = sync(state, owners).await;
    if done.is_err() {
        // what is kept must match what the game shows
        let _ = write_atomic(path, &serde_json::to_vec_pretty(&old).map_err(err)?);
    }
    done
}

#[derive(Debug, Serialize)]
pub struct HeroPart {
    /// As `hidden::plain_material` writes it.
    pub material: String,
    pub hidden: bool,
    /// Its pieces can be left out.
    pub writable: bool,
}

/// The parts of the hero's model as it is in one mod (or in the game).
#[tauri::command]
pub async fn hidden_parts(state: State<'_, AppState>, hero: String, codes: Vec<String>, addon: Option<String>) -> Result<Vec<HeroPart>, String> {
    let g = game(&state)?;
    let (list, owners) = hidden_and_owners(&state).await?;
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let from = addon_named(&all, addon.as_deref())?;
        let (base, own, model) = super::hero::open_hero(&g.citadel_dir, &g.addons_dir, &hero, &codes, addon.as_deref())?;
        let bytes = own.as_ref().unwrap_or(&*base).read_file(&model).map_err(err)?;
        let now = recolor::source_in(from, &owners, &model);
        let kept = list.iter().rev().find(|h| h.model == model && recolor::same_source(&h.from, &now));
        Ok(hidden::parts(&bytes)?.into_iter().map(|(material, writable)| HeroPart { hidden: kept.is_some_and(|h| h.materials.contains(&material)), material, writable }).collect())
    })
    .await
    .map_err(err)?
}

#[derive(Debug, Serialize)]
pub struct HiddenSaved {
    /// The change shows in the game (this skin is the one worn).
    pub shown: bool,
    /// The model lies among the repaired ones: `repair_models` has to make it again.
    pub repair: bool,
}

/// Keeps which parts of the hero are not drawn; none = the whole hero again.
#[tauri::command]
pub async fn hidden_save(state: State<'_, AppState>, hero: String, codes: Vec<String>, addon: Option<String>, materials: Vec<String>) -> Result<HiddenSaved, String> {
    if !materials.is_empty() && is_banned(&state, addon.as_deref()).await? {
        return Err("author_forbids".into());
    }
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let owners = owners(&state).await?;
    let mut list: Vec<Hidden> = read_list(&hidden_path(&state))?;
    let (list, owners, model, shown, repair) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let from = addon_named(&all, addon.as_deref())?;
        let (base, own, model) = super::hero::open_hero(&g.citadel_dir, &g.addons_dir, &hero, &codes, addon.as_deref())?;
        let from = recolor::source_in(from, &owners, &model);
        list.retain(|h| h.model != model || !recolor::same_source(&h.from, &from));
        let materials: BTreeSet<String> = materials.iter().map(|m| hidden::plain_material(m)).collect();
        if !materials.is_empty() {
            // tried before it is kept
            hidden::apply(&own.as_ref().unwrap_or(&*base).read_file(&model).map_err(err)?, &materials)?;
            list.push(Hidden { model: model.clone(), from: from.clone(), materials });
        }
        let worn = recolor::source_in(recolor::winner(&all, &model), &owners, &model);
        let repair = repaired(&g.citadel_dir).contains(&model);
        Ok((list, owners, model, recolor::same_source(&from, &worn), repair))
    })
    .await
    .map_err(err)??;
    let done = keep_list(&state, &hidden_path(&state), list, owners).await?;
    if let Some((_, why)) = done.skipped.iter().find(|(m, _)| *m == model) {
        return Err(why.clone());
    }
    Ok(HiddenSaved { shown, repair })
}

/// Models in the package of repaired ones.
pub(super) fn repaired(citadel: &std::path::Path) -> BTreeSet<String> {
    use crate::game::compat::{COMPAT_DIR, PACKAGE_FILE};
    let read = crate::install::vpk::read_vpk_entries(&citadel.join(COMPAT_DIR).join(PACKAGE_FILE));
    read.map(|d| d.entries.into_iter().map(|e| e.path).collect()).unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct AbilityColors {
    pub class: String,
    /// The few colours the ability is made of, before any change; none = it has nothing to recolour.
    pub colors: Vec<[u8; 3]>,
    /// The effects are from a mod whose author allows no changes.
    pub locked: bool,
    #[serde(flatten)]
    pub tint: Tint,
}

#[derive(Debug, Deserialize)]
pub struct AbilityTint {
    pub class: String,
    #[serde(flatten)]
    pub tint: Tint,
}

fn hero_code(hero: &str) -> Result<String, String> {
    let code = hero.to_ascii_lowercase();
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { Err("bad_hero".into()) } else { Ok(code) }
}

/// The mod whose copy of this file the game uses.
pub(super) fn of_mod(all: &[ExistingAddon], file: &str) -> Option<String> {
    recolor::winner(all, file).map(|a| recolor::plain(&a.file_name).to_string())
}

/// The mods the effects of a hero's abilities are from.
async fn effect_mods(g: &crate::steam::locate::GameInstall, code: &str) -> Result<HashSet<String>, String> {
    let (g, code) = (g.clone(), code.to_string());
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        Ok(effects::abilities(&Files::new(&base, &all), &code)?.iter().flat_map(|a| &a.files).filter_map(|f| of_mod(&all, f)).collect())
    })
    .await
    .map_err(err)?
}

/// The abilities of a hero with the colours of their effects, as the game shows them with the mods that are on.
#[tauri::command]
pub async fn ability_colors(state: State<'_, AppState>, hero: String) -> Result<Vec<AbilityColors>, String> {
    let code = hero_code(&hero)?;
    let g = game(&state)?;
    let (recipes, owners) = (load(&state)?, owners(&state).await?);
    let banned = banned(&state, &effect_mods(&g, &code).await?).await?;
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let files = Files::new(&base, &all);
        Ok(effects::abilities(&files, &code)?
            .into_iter()
            .map(|a| {
                let seen: Vec<_> = a.files.iter().flat_map(|f| files.colours(f)).collect();
                let kept = a.files.iter().find_map(|f| {
                    let now = recolor::source_in(recolor::winner(&all, f), &owners, f);
                    recipes.iter().rev().find(|r| r.texture == *f && recolor::same_source(&r.from, &now))
                });
                AbilityColors { locked: a.files.iter().any(|f| of_mod(&all, f).is_some_and(|m| banned.contains(&m))), class: a.class, colors: effects::main_colours(&seen), tint: kept.map_or(recolor::AS_IS, |r| r.tint) }
            })
            .collect())
    })
    .await
    .map_err(err)?
}

/// Keeps the colours of these abilities. Like with textures, a change belongs to the mod (or the game) whose effect
/// was changed: with another mod in front its own colours show.
#[tauri::command]
pub async fn ability_colors_save(state: State<'_, AppState>, hero: String, abilities: Vec<AbilityTint>) -> Result<Synced, String> {
    let code = hero_code(&hero)?;
    let banned = banned(&state, &effect_mods(&game(&state)?, &code).await?).await?;
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let owners = owners(&state).await?;
    let mut recipes = load(&state)?;
    let (recipes, owners) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let files = Files::new(&base, &all);
        for a in effects::abilities(&files, &code)? {
            let Some(want) = abilities.iter().find(|w| w.class == a.class) else { continue };
            if want.tint.clean().is_some() && a.files.iter().any(|f| of_mod(&all, f).is_some_and(|m| banned.contains(&m))) {
                return Err("author_forbids".into());
            }
            for f in a.files {
                let from = recolor::source_in(recolor::winner(&all, &f), &owners, &f);
                recipes.retain(|r| r.texture != f || !recolor::same_source(&r.from, &from));
                if let Some(tint) = want.tint.clean().filter(|_| !files.colours(&f).is_empty()) {
                    recipes.push(Recolor { texture: f, from, tint });
                }
            }
        }
        Ok((recipes, owners))
    })
    .await
    .map_err(err)??;
    keep(&state, recipes, owners).await
}

#[derive(Debug, Serialize)]
pub struct AbilitySounds {
    pub class: String,
    /// How many sounds only this ability plays; none = nothing to choose.
    pub count: usize,
    /// The addon files that are on and bring some of them, the one that wins first.
    pub addons: Vec<String>,
    /// `silence`, `game`, one of `addons`, or nothing while the order of the mods decides.
    pub pick: Option<String>,
}

/// The abilities of a hero with the mods whose sounds can be heard on them.
#[tauri::command]
pub async fn ability_sounds(state: State<'_, AppState>, hero: String) -> Result<Vec<AbilitySounds>, String> {
    let code = hero_code(&hero)?;
    let g = game(&state)?;
    let (picks, owners) = (read_list::<Pick>(&picks_path(&state))?, owners(&state).await?);
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        Ok(sounds::abilities(&Files::new(&base, &all), &code)?
            .into_iter()
            .map(|a| AbilitySounds { addons: sounds::bringing(&a.files, &all), pick: sounds::chosen(&a.files, &picks, &all, &owners), count: a.files.len(), class: a.class })
            .collect())
    })
    .await
    .map_err(err)?
}

/// Keeps whose sounds an ability has. `picks`: ability -> as in `AbilitySounds::pick`.
#[tauri::command]
pub async fn ability_sounds_save(state: State<'_, AppState>, hero: String, picks: std::collections::BTreeMap<String, Option<String>>) -> Result<Synced, String> {
    let code = hero_code(&hero)?;
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let owners = owners(&state).await?;
    let mut kept: Vec<Pick> = read_list(&picks_path(&state))?;
    let (kept, owners) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let game_has: std::collections::HashSet<String> = base.file_names().into_iter().filter(|p| p.ends_with(".vsnd_c")).collect();
        for a in sounds::abilities(&Files::new(&base, &all), &code)? {
            let Some(want) = picks.get(&a.class) else { continue };
            kept.retain(|p| p.ability != a.class && !a.files.contains(&p.sound));
            kept.extend(sounds::pick(&a, want.as_deref(), &all, &owners, |s| game_has.contains(s))?);
        }
        Ok((kept, owners))
    })
    .await
    .map_err(err)??;
    keep_list(&state, &picks_path(&state), kept, owners).await
}

/// One recording of the ability (MP3) as `from` has it, to listen to before choosing.
#[tauri::command]
pub async fn ability_sound_sample(state: State<'_, AppState>, hero: String, class: String, from: Option<String>) -> Result<tauri::ipc::Response, String> {
    let code = hero_code(&hero)?;
    let g = game(&state)?;
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let files = Files::new(&base, &all);
        let a = sounds::abilities(&files, &code)?.into_iter().find(|a| a.class == class).ok_or("no_sound")?;
        let addon = match from.as_deref() {
            None | Some("game") => None,
            Some(n) => addon_named(&all, Some(n))?,
        };
        let own = addon.map(|a| VpkArchive::open(&a.path)).transpose().map_err(err)?;
        let read = |f: &String| match (&own, from.is_some()) {
            (Some(v), _) => v.read_file(f).ok(),
            (None, true) => base.read_file(f).or_else(|e| a.stands_for.get(f).map_or(Err(e), |g| base.read_file(g))).ok(),
            (None, false) => files.read(f),
        };
        // the sound of casting tells an ability best; loops and steps are the fallback
        let mut order: Vec<&String> = a.files.iter().collect();
        order.sort_by_key(|f| !f.contains("cast"));
        let found = order.into_iter().find_map(|f| read(f).and_then(|b| sounds::recording(&b).map(<[u8]>::to_vec)));
        found.map(tauri::ipc::Response::new).ok_or_else(|| "no_sound".to_string())
    })
    .await
    .map_err(err)?
}

/// Follows the mods: called after they change and at start. Writes only when something is different.
#[tauri::command]
pub async fn sync_recolors(state: State<'_, AppState>) -> Result<Synced, String> {
    let _guard = state.busy.lock().await;
    let g = game(&state)?;
    if load(&state)?.is_empty() && read_list::<Pick>(&picks_path(&state))?.is_empty() && read_list::<Hidden>(&hidden_path(&state))?.is_empty() && !crate::game::city::any(&super::city::dir(&state)) && !recolor::package(&g.citadel_dir).exists() {
        return Ok(Synced::default());
    }
    let owners = owners(&state).await?;
    sync(&state, owners).await
}

pub(super) async fn sync(state: &AppState, owners: Owners) -> Result<Synced, String> {
    if crate::game::vanilla::active(&state.app_dir) {
        return Ok(Synced::default()); // the mods are out on purpose; the next check after they return does it
    }
    let (recipes, picks, parts) = (load(state)?, read_list::<Pick>(&picks_path(state))?, read_list::<Hidden>(&hidden_path(state))?);
    let running = super::game::game_running().await;
    let g = game(state)?;
    let d = dirs(state);
    let city = super::city::dir(state);
    let built_path = state.app_dir.join("recolor-built.json");
    tokio::task::spawn_blocking(move || {
        let game_pak = g.citadel_dir.join("pak01_dir.vpk");
        let package = recolor::package(&g.citadel_dir);
        let built: Built = std::fs::read(&built_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let mut jobs = recolor::jobs(&recipes, &all, &owners, &game_pak);
        jobs.extend(sounds::jobs(&picks, &all, &owners, &game_pak));
        jobs.extend(hidden::jobs(&parts, &all, &owners, &game_pak, &repaired(&g.citadel_dir)));
        jobs.extend(crate::game::city::jobs(&city, &all, &game_pak));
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
