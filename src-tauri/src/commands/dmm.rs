//! Import from Deadlock Mod Manager.
use super::game::process_running;
use super::library::{dirs, game, installed_mods, undo_batch};
use super::{err, AppState};
use crate::game::checks::stamp;
use crate::game::crosshair::Crosshair;
use crate::install::extract::Limits;
use crate::install::installer::Ctx;
use crate::install::journal::Journal;
use crate::install::pak_order::is_ours;
use crate::install::vpk::read_vpk_index;
use crate::library::dmm::{self, DmmData, Fate, Planned};
use crate::library::store;
use crate::profiles::{store as builds, ProfileEntry};
use crate::steam::locate::GameInstall;
use serde::Serialize;
use std::collections::HashSet;
use tauri::State;

/// The program file of Deadlock Mod Manager.
const EXE: &str = "deadlock-mod-manager.exe";

#[derive(Serialize)]
pub struct Build {
    pub name: String,
    pub count: usize,
}

#[derive(Serialize)]
pub struct DmmPreview {
    pub mods: Vec<Planned>,
    pub builds: Vec<Build>,
    pub favorites: Vec<String>,
    pub randomizer: Vec<String>,
    pub crosshairs: Vec<Crosshair>,
    pub dmm_running: bool,
    pub game_running: bool,
}

#[derive(Serialize)]
pub struct DmmResult {
    pub mods: usize,
    pub builds: Vec<String>,
}

fn read_state() -> Result<Option<DmmData>, String> {
    let Some(path) = dmm::state_path() else { return Ok(None) };
    let text = std::fs::read_to_string(path).map_err(err)?;
    dmm::parse_state(&text).map(Some)
}

fn plan_for(g: &GameInstall, data: &DmmData, have: &HashSet<String>) -> Result<Vec<Planned>, String> {
    let dir = &g.addons_dir;
    let existing: HashSet<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashSet::new(),
        Err(e) => return Err(err(e)),
    };
    let usable = |f: &str| read_vpk_index(&dir.join(f)).is_ok_and(|i| !i.external_archives);
    Ok(dmm::plan(data, &dmm::read_manifest(dir), &existing, &is_ours, have, &usable))
}

async fn plan(state: &AppState) -> Result<Option<(GameInstall, DmmData, Vec<Planned>)>, String> {
    let g = game(state)?;
    let have: HashSet<String> = installed_mods(state).await?.into_iter().filter_map(|m| m.remote_id).collect();
    tokio::task::spawn_blocking(move || {
        let Some(data) = read_state()? else { return Ok(None) };
        let planned = plan_for(&g, &data, &have)?;
        Ok(Some((g, data, planned)))
    })
    .await
    .map_err(err)?
}

/// What an import would do. Reads only. `None`: Deadlock Mod Manager was never used on this computer.
#[tauri::command]
pub async fn dmm_preview(state: State<'_, AppState>) -> Result<Option<DmmPreview>, String> {
    let Some((_, data, mods)) = plan(&state).await? else { return Ok(None) };
    Ok(Some(DmmPreview {
        mods,
        builds: data.profiles.iter().map(|p| Build { name: p.name.clone(), count: p.mods.len() }).collect(),
        favorites: data.favorites,
        randomizer: data.randomizer,
        crosshairs: data.crosshairs,
        dmm_running: process_running(&[EXE]).await,
        game_running: super::game_running().await,
    }))
}

/// Takes the mods (one undoable action) and the builds over.
#[tauri::command]
pub async fn dmm_import(state: State<'_, AppState>, mods: bool, builds: bool) -> Result<DmmResult, String> {
    let _guard = state.busy.lock().await;
    if process_running(&[EXE]).await {
        return Err("dmm_running".into());
    }
    if super::game_running().await {
        return Err("game_running".into());
    }
    let (g, data, planned) = plan(&state).await?.ok_or("dmm_not_found")?;
    let mut out = DmmResult { mods: 0, builds: vec![] };
    if mods {
        out.mods = import_mods(&state, g, planned).await?;
    }
    if builds {
        out.builds = import_builds(&state, &data).await?;
    }
    Ok(out)
}

async fn import_mods(state: &AppState, g: GameInstall, planned: Vec<Planned>) -> Result<usize, String> {
    let taken: Vec<Planned> = planned.into_iter().filter(|p| matches!(p.fate, Fate::On | Fate::Off)).collect();
    if taken.is_empty() {
        return Ok(0);
    }
    let pool = &state.db().await?.pool;
    let batch = format!("dmm-{}", stamp());
    let (d, b, list, dir) = (dirs(state), batch.clone(), taken.clone(), g.addons_dir.clone());
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        dmm::take_over(&ctx, &b, &list)
    })
    .await
    .map_err(err)?
    .map_err(err)?;

    let recorded = async {
        for p in &taken {
            let source = dmm::source_of(&p.id);
            if let Some(old) = store::find_by_remote(pool, source, &p.id).await? {
                store::delete_mod(pool, old.id).await?; // removed here earlier: start clean
            }
            let id = store::insert_mod(pool, source, &p.id, &p.name, None).await?;
            store::set_batch(pool, id, &batch).await?;
            let files: Vec<(String, Option<String>, i64)> = p
                .files
                .iter()
                .map(|(_, name)| {
                    let size = [dir.join(name), dir.join(crate::install::pak_order::disabled_name(name))].iter().find_map(|f| std::fs::metadata(f).ok()).map_or(0, |m| m.len());
                    (name.clone(), None, size as i64)
                })
                .collect();
            store::replace_files(pool, id, &files).await?;
            // the game build stays unknown: nobody can tell on which one DMM installed the mod
            store::set_meta(pool, id, &store::Meta { version: None, file_id: p.file_id.clone(), file_md5: p.md5.clone(), game_build: None }).await?;
        }
        Ok::<_, sqlx::Error>(())
    }
    .await;
    if let Err(e) = recorded {
        undo_batch(state, &batch).await;
        let _ = store::delete_batch(pool, &batch).await;
        return Err(err(e));
    }
    Ok(taken.len())
}

async fn import_builds(state: &AppState, data: &DmmData) -> Result<Vec<String>, String> {
    let pool = &state.db().await?.pool;
    let mut out = Vec::new();
    for p in &data.profiles {
        let entries: Vec<ProfileEntry> = data
            .mods
            .iter()
            .filter(|m| p.mods.contains(&m.id))
            .take(crate::profiles::MAX_MODS)
            .enumerate()
            .map(|(i, m)| ProfileEntry { source: dmm::source_of(&m.id).into(), remote_id: m.id.clone(), name: m.name.clone(), version: None, enabled: true, position: i as i32 })
            .collect();
        for n in 1..=50 {
            let name = match n {
                1 => p.name.clone(),
                2 => format!("{} (DMM)", p.name),
                n => format!("{} (DMM {})", p.name, n - 1),
            };
            match builds::create(pool, &name, &entries).await {
                Ok(_) => {
                    out.push(name);
                    break;
                }
                Err(e) if builds::is_unique_violation(&e) => continue,
                Err(e) => return Err(err(e)),
            }
        }
    }
    Ok(out)
}
