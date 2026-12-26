//! Looks of heroes (see `game::looks`): the saved ones, putting one on and taking it off again. A saved look is kept in
//! `looks.json`, the way back from a worn one in `looks-worn.json`.
use super::library::{dirs, foreign_addons, game, installed_mods, seat_mod, slot_err};
use super::recolor::{banned, hidden_path, load, of_mod, owners, picks_path, read_list, recipes_path, repaired, sync};
use super::{err, AppState};
use crate::game::effects::{self, Files};
use crate::game::hidden;
use crate::game::looks::{self, Before, Found, Have, HeroFiles, Look, ModRef, Recipes, Sent, Switch};
use crate::game::recolor::{plain, Owners};
use crate::game::sounds;
use crate::install::extract::Limits;
use crate::install::foreign::toggle_foreign;
use crate::install::gameinfo::write_atomic;
use crate::install::installer::{toggle_mod, Ctx};
use crate::install::journal::Journal;
use crate::library::describe::describe;
use crate::library::scan::{scan_addons, ExistingAddon};
use crate::library::store;
use crate::steam::locate::GameInstall;
use kae_source2::vpk_extract::VpkArchive;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

const MAX_SAVED: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Saved {
    pub id: u64,
    pub look: Look,
}

#[derive(Debug, Serialize)]
pub struct Worn {
    pub parcel: bool,
    pub look: Look,
}

#[derive(Debug, Serialize)]
pub struct Shelf {
    pub looks: Vec<Saved>,
    /// A look put on that can still be taken back.
    pub worn: Option<Worn>,
}

fn shelf_path(state: &AppState) -> PathBuf {
    state.app_dir.join("looks.json")
}

fn worn_path(state: &AppState) -> PathBuf {
    state.app_dir.join("looks-worn.json")
}

fn write<T: Serialize>(path: &Path, list: &[T]) -> Result<(), String> {
    write_atomic(path, &serde_json::to_vec_pretty(list).map_err(err)?).map_err(err)
}

#[tauri::command]
pub async fn looks_state(state: State<'_, AppState>, hero: String) -> Result<Shelf, String> {
    let looks = read_list::<Saved>(&shelf_path(&state))?.into_iter().filter(|s| s.look.hero == hero).collect();
    let worn = read_list::<Before>(&worn_path(&state))?.into_iter().find(|b| b.hero == hero).map(|b| Worn { parcel: b.parcel, look: b.look });
    Ok(Shelf { looks, worn })
}

/// Keeps a look; `replace`: the saved one it takes the place of.
#[tauri::command]
pub async fn look_put(state: State<'_, AppState>, look: Look, replace: Option<u64>) -> Result<Saved, String> {
    let look = look.clean()?;
    let _guard = state.busy.lock().await;
    let mut list: Vec<Saved> = read_list(&shelf_path(&state))?;
    let saved = match list.iter_mut().find(|s| Some(s.id) == replace) {
        Some(s) => {
            s.look = look;
            s.clone()
        }
        None => {
            if list.len() >= MAX_SAVED {
                return Err("look_shelf_full".into());
            }
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let id = list.iter().map(|s| s.id + 1).max().unwrap_or(0).max(now);
            list.push(Saved { id, look });
            list[list.len() - 1].clone()
        }
    };
    write(&shelf_path(&state), &list)?;
    Ok(saved)
}

#[tauri::command]
pub async fn look_rename(state: State<'_, AppState>, id: u64, name: String) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let mut list: Vec<Saved> = read_list(&shelf_path(&state))?;
    let s = list.iter_mut().find(|s| s.id == id).ok_or("look_gone")?;
    s.look = Look { name, ..s.look.clone() }.clean()?;
    write(&shelf_path(&state), &list)
}

#[tauri::command]
pub async fn look_delete(state: State<'_, AppState>, id: u64) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let mut list: Vec<Saved> = read_list(&shelf_path(&state))?;
    list.retain(|s| s.id != id);
    write(&shelf_path(&state), &list)
}

#[tauri::command]
pub fn look_code(look: Look, parcel: bool) -> Result<String, String> {
    looks::to_code(&Sent { parcel, look: look.clean()? })
}

#[tauri::command]
pub fn look_read(code: String) -> Result<Sent, String> {
    looks::from_code(&code)
}

/// One code for the looks of a whole team.
#[tauri::command]
pub fn look_party_code(mates: Vec<looks::Mate>) -> Result<String, String> {
    looks::party_code(mates)
}

#[tauri::command]
pub fn look_party_read(code: String) -> Result<Vec<looks::Mate>, String> {
    looks::read_party(&code)
}

/// Whether both looks dress the hero the same way, whatever they are called.
#[tauri::command]
pub fn look_same(a: Look, b: Look) -> bool {
    a.same_as(&b)
}

/// The addon files that are here, with what a look needs to know of them.
struct Mods {
    have: Vec<Have>,
    /// `print` of another manager's file -> its mod id as that manager writes it.
    foreign: BTreeMap<String, String>,
    addons: Vec<ExistingAddon>,
    owners: Owners,
}

/// `codes`: the names the hero's files go by; a file that dresses the hero is told by them.
async fn mods(state: &AppState, g: &GameInstall, codes: &[String]) -> Result<Mods, String> {
    let installed = installed_mods(state).await?;
    let db = state.db().await?;
    let mut own: BTreeMap<String, (i64, ModRef)> = BTreeMap::new();
    for m in installed {
        let meta = store::install_meta(&db.pool, m.id).await.map_err(err)?;
        let id = m.remote_id.filter(|i| m.source.as_deref() == Some("gamebanana") && looks::mod_number(i));
        let link = ModRef { id, file: meta.file_id.filter(|f| looks::mod_number(f)), name: m.name, version: m.version, print: String::new() };
        own.extend(m.files.iter().map(|f| (plain(&f.name).to_string(), (m.id, link.clone()))));
    }
    let (g, journal, ids, codes) = (g.clone(), dirs(state).journal, state.app_dir.join("foreign_ids.json"), codes.to_vec());
    let owners = own.iter().map(|(f, (id, _))| (f.clone(), *id)).collect();
    tokio::task::spawn_blocking(move || {
        let catalog: BTreeMap<String, String> = foreign_addons(&g, &journal, &ids)?.into_iter().filter_map(|a| Some((a.name, a.remote_id?))).collect();
        let addons = scan_addons(&g.addons_dir).map_err(err)?;
        let (mut have, mut foreign) = (Vec::new(), BTreeMap::new());
        for a in &addons {
            let Ok(files) = &a.entries else { continue };
            let print = looks::print(a);
            let mine = own.get(plain(&a.file_name));
            let link = match mine {
                Some((_, link)) => ModRef { print: print.clone(), ..link.clone() },
                None => {
                    let raw = catalog.get(&a.file_name);
                    if let Some(raw) = raw {
                        foreign.insert(print.clone(), raw.clone());
                    }
                    // other managers write `snd-12` for a sound
                    let id = raw.map(|r| r.replace("snd-", "s")).filter(|i| looks::mod_number(i));
                    ModRef { id, file: None, name: plain(&a.file_name).to_string(), version: None, print: print.clone() }
                }
            };
            let wears = describe(files).model_heroes.iter().any(|h| codes.iter().any(|c| c.eq_ignore_ascii_case(&h.code)));
            have.push(Have { file: a.file_name.clone(), link, own: mine.map(|(id, _)| *id), on: !a.disabled, wears, slot: Have::slot_in(&a.file_name) });
        }
        Ok(Mods { have, foreign, addons, owners })
    })
    .await
    .map_err(err)?
}

fn base_of(g: &GameInstall) -> Result<VpkArchive, String> {
    VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)
}

/// What of the hero a look can touch, with `addon` worn and `all` as the folder is.
fn hero_files(g: &GameInstall, hero: &str, codes: &[String], addon: Option<&str>, base: &VpkArchive, all: &[ExistingAddon]) -> Result<HeroFiles, String> {
    let (game, own, model) = super::hero::open_hero(&g.citadel_dir, &g.addons_dir, hero, codes, addon)?;
    let archive = own.as_ref().unwrap_or(&*game);
    let parts = hidden::parts(&archive.read_file(&model).map_err(err)?)?;
    let textures = parts.keys().filter_map(|m| kae_source2::color_texture(archive, m)).map(|t| if t.ends_with("_c") { t } else { t + "_c" }).collect();
    let files = Files::new(base, all);
    Ok(HeroFiles { effects: effects::abilities(&files, hero)?, sounds: sounds::abilities(&files, hero)?, model, textures, parts })
}

fn kept(state: &AppState) -> Result<Recipes, String> {
    Ok(Recipes { colors: load(state)?, picks: read_list(&picks_path(state))?, hidden: read_list(&hidden_path(state))? })
}

fn write_recipes(state: &AppState, r: &Recipes) -> Result<(), String> {
    write(&recipes_path(state), &r.colors)?;
    write(&picks_path(state), &r.picks)?;
    write(&hidden_path(state), &r.hidden)
}

/// Writes the recipes and rebuilds the package; when that fails, they are as before.
async fn keep_recipes(state: &AppState, old: &Recipes, new: &Recipes) -> Result<usize, String> {
    let done = match write_recipes(state, new) {
        Ok(()) => async { sync(state, owners(state).await?).await }.await,
        Err(e) => Err(e),
    };
    if done.is_err() {
        write_recipes(state, old)?;
    }
    done.map(|d| d.skipped.len())
}

fn needs_repair(g: &GameInstall, old: &Recipes, new: &Recipes) -> bool {
    let repaired = repaired(&g.citadel_dir);
    old.hidden.iter().chain(&new.hidden).any(|h| repaired.contains(&h.model) && !(old.hidden.contains(h) && new.hidden.contains(h)))
}

/// The look the hero has now, not saved and without a name.
#[tauri::command]
pub async fn look_now(state: State<'_, AppState>, hero: String, codes: Vec<String>) -> Result<Look, String> {
    let g = game(&state)?;
    let m = mods(&state, &g, &codes).await?;
    let recipes = kept(&state)?;
    let mut look = tokio::task::spawn_blocking(move || -> Result<Look, String> {
        let skin = looks::worn(&m.have).map(|h| h.file.clone());
        let files = hero_files(&g, &hero, &codes, skin.as_deref(), &base_of(&g)?, &m.addons)?;
        Ok(looks::capture(&hero, &files, &m.have, &m.addons, &m.owners, &recipes))
    })
    .await
    .map_err(err)??;
    // files of other managers are known by their file names only; the page tells the real one
    let source = state.source();
    for link in &mut look.mods {
        if link.name.ends_with(".vpk") {
            if let Some(page) = match &link.id {
                Some(id) => source.get_mod_details(id).await.ok(),
                None => None,
            } {
                link.name = page.summary.name;
            }
        }
    }
    Ok(look)
}

#[derive(Debug, Serialize)]
pub struct ModState {
    /// `skin`, `sounds` or `effects`.
    pub role: &'static str,
    /// `here`, `other` (another version or variant), `useless` (nothing in it fits) or `missing`.
    pub status: &'static str,
    pub id: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub have_version: Option<String>,
    /// What to install when it is missing.
    pub file_id: Option<String>,
    pub size: Option<u64>,
    pub nsfw: bool,
    /// The catalog's virus check has not cleared the file that would be installed.
    pub flagged: bool,
    /// The look changes it, and its author allows no changes.
    pub forbidden: bool,
}

#[derive(Debug, Serialize)]
pub struct Inspect {
    pub mods: Vec<ModState>,
    /// The addon file to draw the preview with.
    pub skin_file: Option<String>,
}

/// What of a look is here, without changing anything.
#[tauri::command]
pub async fn look_inspect(state: State<'_, AppState>, look: Look, codes: Vec<String>) -> Result<Inspect, String> {
    let look = look.clean()?;
    let g = game(&state)?;
    let m = mods(&state, &g, &codes).await?;
    let fits = |i: usize| {
        let skin = look.skin == Some(i);
        move |h: &Have| !skin || h.wears
    };
    let found: Vec<Found> = look.mods.iter().enumerate().map(|(i, l)| looks::find(l, &m.have, fits(i))).collect();
    let changed: HashSet<String> = look.changed_mods().into_iter().filter_map(|i| Some(plain(&found[i].file()?.file).to_string())).collect();
    let no = looks::forbidden(&look, &m.have, &banned(&state, &changed).await?);
    let source = state.source();
    let mut out = Vec::new();
    let mut skin_file = None;
    for (i, (link, found)) in look.mods.iter().zip(&found).enumerate() {
        let role = if look.skin == Some(i) {
            "skin"
        } else if look.abilities.iter().any(|a| a.sound == Some(looks::Sound::Mod(i))) {
            "sounds"
        } else {
            "effects"
        };
        let mut s = ModState { role, status: "missing", id: link.id.clone(), name: link.name.clone(), version: link.version.clone(), have_version: None, file_id: link.file.clone(), size: None, nsfw: false, flagged: false, forbidden: no.contains(&i) };
        match found {
            Found::Exact(h) | Found::Other(h) => {
                s.status = if matches!(found, Found::Exact(_)) { "here" } else { "other" };
                s.have_version = h.link.version.clone();
                if role == "skin" {
                    skin_file = Some(h.file.clone());
                }
            }
            Found::Useless => s.status = "useless",
            Found::Missing => {
                if let Some(page) = match &link.id {
                    Some(id) => source.get_mod_details(id).await.ok(),
                    None => None,
                } {
                    let file = page.files.iter().chain(&page.old_files).find(|f| Some(&f.id) == link.file.as_ref()).or_else(|| page.files.first());
                    s.file_id = file.map(|f| f.id.clone());
                    s.size = file.map(|f| f.size);
                    s.flagged = file.is_some_and(|f| !f.av_clean);
                    s.nsfw = page.summary.nsfw;
                    s.name = page.summary.name;
                    s.forbidden = page.no_changes && look.changed_mods().contains(&i);
                }
            }
        }
        out.push(s);
    }
    Ok(Inspect { mods: out, skin_file })
}

/// Switches the mods, telling what was really switched. A failure puts back what was done.
async fn switch(state: &AppState, g: &GameInstall, wanted: &[Switch], foreign: &BTreeMap<String, String>) -> Result<Vec<Switch>, String> {
    let mut done = Vec::new();
    for s in wanted {
        match switch_one(state, g, s, foreign).await {
            Ok(true) => done.push(s.clone()),
            Ok(false) => {}
            Err(e) => {
                unswitch(state, g, &done, foreign).await;
                return Err(e);
            }
        }
    }
    Ok(done)
}

async fn unswitch(state: &AppState, g: &GameInstall, done: &[Switch], foreign: &BTreeMap<String, String>) {
    for s in done.iter().rev() {
        let _ = switch_one(state, g, &Switch { on: !s.on, ..s.clone() }, foreign).await;
    }
}

/// `false`: it is that way already, or it is gone.
async fn switch_one(state: &AppState, g: &GameInstall, s: &Switch, foreign: &BTreeMap<String, String>) -> Result<bool, String> {
    let (game, d, s) = (g.clone(), dirs(state), s.clone());
    let names = match s.own {
        Some(id) => {
            let names = store::files_of(&state.db().await?.pool, id).await.map_err(err)?;
            let on = names.iter().any(|n| game.addons_dir.join(n).is_file());
            let off = names.iter().any(|n| game.addons_dir.join(format!("{n}.disabled")).is_file());
            if (s.on && (on || !off)) || (!s.on && !on) {
                return Ok(false);
            }
            if s.on { seat_mod(state, id).await? } else { names }
        }
        None => Vec::new(),
    };
    let id = foreign.get(&s.print).filter(|i| crate::library::foreign_id::is_catalog_id(i)).cloned();
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        match s.own {
            Some(own) => toggle_mod(&ctx, own, &names, s.on).map(|_| true).map_err(err),
            None => {
                let all = scan_addons(&game.addons_dir).map_err(err)?;
                let Some(a) = all.iter().find(|a| !a.ours && a.disabled == s.on && looks::print(a) == s.print) else { return Ok(false) };
                toggle_foreign(&ctx, id.as_deref(), std::slice::from_ref(&a.file_name), s.on).map(|_| true).map_err(slot_err)
            }
        }
    })
    .await
    .map_err(err)?
}

#[derive(Debug, Serialize)]
pub struct Put {
    /// Changes that had nothing to go on (another version of a mod, a mod with sounds that is not here).
    pub missed: usize,
    /// The repaired model of the hero has to be made again (`repair_models`).
    pub repair: bool,
}

/// Puts the look on: switches its mods, writes the recipes and rebuilds the package. What was is kept for `look_return`.
#[tauri::command]
pub async fn look_wear(state: State<'_, AppState>, look: Look, codes: Vec<String>, parcel: bool) -> Result<Put, String> {
    let look = look.clean()?;
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    if crate::game::vanilla::active(&state.app_dir) {
        return Err("look_vanilla".into());
    }
    let g = game(&state)?;
    let worn: Vec<Before> = read_list(&worn_path(&state))?;
    let old = kept(&state)?;
    let m = mods(&state, &g, &codes).await?;

    let base = Arc::new(base_of(&g)?);
    let heard: HashSet<String> = sounds::abilities(&Files::new(&base, &m.addons), &look.hero)?.into_iter().flat_map(|a| a.files).map(|f| f.to_ascii_lowercase()).collect();
    let plan = looks::plan(&look, &m.have, |h| {
        let files = m.addons.iter().find(|a| a.file_name == h.file).and_then(|a| a.entries.as_ref().ok());
        files.is_some_and(|f| f.iter().any(|e| heard.contains(&e.path.to_ascii_lowercase())))
    })?;
    let changed: HashSet<String> = look.changed_mods().into_iter().filter_map(|i| Some(plain(&looks::find(&look.mods[i], &m.have, |h| look.skin != Some(i) || h.wears).file()?.file).to_string())).collect();
    if !looks::forbidden(&look, &m.have, &banned(&state, &changed).await?).is_empty() {
        return Err("author_forbids".into());
    }

    let done = switch(&state, &g, &plan.switches, &m.foreign).await?;
    let applied = async {
        let owners = owners(&state).await?;
        // effects of a mod whose author allows no changes stay as they are
        let (g2, hero) = (g.clone(), look.hero.clone());
        let all = tokio::task::spawn_blocking(move || scan_addons(&g2.addons_dir).map_err(err)).await.map_err(err)??;
        let effect_mods: HashSet<String> = effects::abilities(&Files::new(&base, &all), &hero)?.iter().flat_map(|a| &a.files).filter_map(|f| of_mod(&all, f)).collect();
        let locked = if look.changes_effects() { banned(&state, &effect_mods).await? } else { HashSet::new() };
        let (g2, look2, codes, plan2, old2, base2) = (g.clone(), look.clone(), codes.clone(), plan, old.clone(), base.clone());
        let (new, mut missed) = tokio::task::spawn_blocking(move || -> Result<(Recipes, usize), String> {
            let skin = plan2.skin.as_ref().and_then(|p| all.iter().find(|a| !a.disabled && looks::print(a) == *p)).map(|a| a.file_name.clone());
            let hero = hero_files(&g2, &look2.hero, &codes, skin.as_deref(), &base2, &all)?;
            let files = Files::new(&base2, &all);
            let in_game: BTreeSet<String> = base2.file_names().into_iter().filter(|p| p.ends_with(".vsnd_c")).collect();
            let free = |f: &str| !of_mod(&all, f).is_some_and(|m| locked.contains(&m));
            let held = hero.effects.iter().filter(|a| look2.abilities.iter().any(|l| l.class == a.class && l.tint.is_some()) && a.files.iter().any(|f| !free(f))).count();
            let has_colours = |f: &str| free(f) && !files.colours(f).is_empty();
            let (new, missed) = looks::lay(&look2, &plan2, &hero, &all, &owners, &old2, has_colours, |s| in_game.contains(s))?;
            Ok((new, missed + held + plan2.silent.len()))
        })
        .await
        .map_err(err)??;
        missed += keep_recipes(&state, &old, &new).await?;
        Ok::<_, String>((new, missed))
    }
    .await;
    let (new, missed) = match applied {
        Ok(x) => x,
        Err(e) => {
            unswitch(&state, &g, &done, &m.foreign).await;
            return Err(e);
        }
    };

    let repair = needs_repair(&g, &old, &new);
    let hero = look.hero.clone();
    let back = done.into_iter().map(|s| Switch { on: !s.on, ..s }).collect();
    let mut before = Before::new(look, parcel, &old, &new, back);
    let mut worn = worn;
    if let Some(at) = worn.iter().position(|b| b.hero == hero) {
        before = before.after(worn.remove(at));
    }
    worn.push(before);
    write(&worn_path(&state), &worn)?;
    Ok(Put { missed, repair })
}

/// The worn look stays: there is no way back to keep any more.
#[tauri::command]
pub async fn look_keep(state: State<'_, AppState>, hero: String) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let mut worn: Vec<Before> = read_list(&worn_path(&state))?;
    worn.retain(|b| b.hero != hero);
    write(&worn_path(&state), &worn)
}

/// Takes the worn look off: mods, colours, parts and sounds are as they were before it.
#[tauri::command]
pub async fn look_return(state: State<'_, AppState>, hero: String) -> Result<Put, String> {
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    if crate::game::vanilla::active(&state.app_dir) {
        return Err("look_vanilla".into());
    }
    let g = game(&state)?;
    let mut worn: Vec<Before> = read_list(&worn_path(&state))?;
    let at = worn.iter().position(|b| b.hero == hero).ok_or("look_gone")?;
    let before = worn.remove(at);
    let m = mods(&state, &g, &[]).await?;
    let mut wanted = before.mods.clone();
    wanted.sort_by_key(|s| s.on);
    let done = switch(&state, &g, &wanted, &m.foreign).await?;
    let old = kept(&state)?;
    let new = before.restore(&old);
    if let Err(e) = keep_recipes(&state, &old, &new).await {
        unswitch(&state, &g, &done, &m.foreign).await;
        return Err(e);
    }
    write(&worn_path(&state), &worn)?;
    Ok(Put { missed: 0, repair: needs_repair(&g, &old, &new) })
}
