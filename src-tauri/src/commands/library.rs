//! Install / library commands.
use super::{err, AppState};
use crate::install::extract::Limits;
use crate::install::foreign::toggle_foreign;
use crate::install::error::InstallError;
use crate::install::installer::{install_mod as run_install, park_idle, place_moves, reorder_files, room_batch, seat, toggle_mod, uninstall_files, Ctx, Moves, OwnMod, ReorderItem};
use crate::install::journal::{Entry, Journal};
use crate::install::pak_order::{DISABLED_SUFFIX, first_free_slot, home_slot, max_slots, is_parked, slot_of};
use crate::library::describe::{describe, Content};
use crate::library::foreign_id;
use crate::library::identity_store::IdentityStore;
use crate::library::scan::{conflict_pairs, real_conflicts, scan_addons, Overlap};
use crate::library::store;
use crate::sources::ModFile;
use crate::steam::locate::GameInstall;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

pub(super) fn game(state: &AppState) -> Result<GameInstall, String> {
    state.game()?.ok_or_else(|| "game_not_found".to_string())
}

pub(super) struct Dirs {
    pub journal: PathBuf,
    pub staging: PathBuf,
    pub backups: PathBuf,
    pub downloads: PathBuf,
}

pub(super) fn dirs(state: &AppState) -> Dirs {
    Dirs {
        journal: state.app_dir.join("journal.jsonl"),
        staging: state.app_dir.join("staging"),
        backups: state.app_dir.join("backups"),
        downloads: state.app_dir.join("downloads"),
    }
}

#[derive(Serialize)]
pub struct InstallResult {
    pub mod_id: i64,
    pub name: String,
    pub slot: u8,
    pub overlaps: Vec<Overlap>,
}

#[derive(Serialize)]
pub struct InstalledFile {
    pub name: String,
    pub size: u64,
    pub present: bool,
    pub enabled: bool,
}

#[derive(Serialize)]
pub struct InstalledMod {
    pub id: i64,
    pub source: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub remote_id: Option<String>,
    pub slot: Option<u8>,
    /// Switched off and without a slot of its own: another mod needed it.
    pub parked: bool,
    pub enabled: bool,
    /// Game build the mod was installed on (for the patch warning).
    pub game_build: Option<String>,
    pub files: Vec<InstalledFile>,
}

#[derive(Serialize)]
pub struct ForeignAddon {
    pub name: String,
    pub size: u64,
    pub entries: Option<usize>,
    pub error: Option<String>,
    /// What the addon contains, worked out from the paths inside it.
    pub content: Option<Content>,
    /// Catalog mod id read from the other manager's file name or manifest (look it up for the real name).
    pub remote_id: Option<String>,
    /// The game loads this file (`pak##_dir.vpk`). Other managers switch a mod off by renaming its
    /// files (id prefix), so a file that is not loaded is a mod that is installed but turned off.
    pub enabled: bool,
    /// When the file was put into the addons folder (unix seconds), to tell whether the catalog page changed since.
    pub installed_at: Option<i64>,
}

#[derive(Serialize)]
pub struct LastAction {
    pub kind: String,
    pub mod_name: Option<String>,
}

pub(super) use crate::queue::safe_file_name;

fn batch_parts(batch: &str) -> (&str, Option<i64>) {
    let mut it = batch.split('-');
    let kind = it.next().unwrap_or("");
    (kind, it.next().and_then(|s| s.parse().ok()))
}

/// Takes back the files of an action that could not be recorded. Best effort: the first error is what matters.
pub(super) async fn undo_batch(state: &AppState, batch: &str) {
    let (path, batch) = (dirs(state).journal, batch.to_string());
    let _ = tokio::task::spawn_blocking(move || Journal::open(path).rollback_batch(&batch)).await;
}

/// Installs an already downloaded archive: records the mod, picks the first free slot, copies the files.
/// Called by the download queue once a transfer has finished.
pub(super) async fn perform_install(state: &AppState, source_id: &str, remote_id: &str, mod_name: &str, version: Option<String>, file: &ModFile, dest: &Path) -> Result<InstallResult, String> {
    let _guard = state.busy.lock().await;
    let game = game(state)?;
    let d = dirs(state);
    let db = state.db().await?;

    if let Some(existing) = store::find_by_remote(&db.pool, source_id, remote_id).await.map_err(err)? {
        if existing.state == "installed" {
            return Err("already_installed".into());
        }
        store::delete_mod(&db.pool, existing.id).await.map_err(err)?; // previously removed: start clean
    }

    let db_id = store::insert_mod(&db.pool, source_id, remote_id, mod_name, version.as_deref()).await.map_err(err)?;
    let own = own_mods(state).await?;
    let g = game.clone();
    let archive = dest.to_path_buf();
    let outcome = tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        in_free_place(&ctx, &own, None, &[], |slot| run_install(&ctx, &archive, db_id, slot))
    })
    .await
    .map_err(err)?;
    let (outcome, moves) = outcome;
    apply_moves(state, &moves).await?;

    match outcome {
        Ok((out, slot)) => {
            let meta = store::Meta { version, file_id: Some(file.id.clone()).filter(|i| !i.is_empty()), file_md5: file.md5.clone(), game_build: game.build_id.clone() };
            let recorded = async {
                for f in &out.files {
                    store::add_file(&db.pool, db_id, &f.addon_name, &f.sha256, f.size as i64).await?;
                }
                store::set_batch(&db.pool, db_id, &out.batch).await?;
                store::set_meta(&db.pool, db_id, &meta).await
            }
            .await;
            // files the database does not know about would look like another manager's mod
            if let Err(e) = recorded {
                undo_batch(state, &out.batch).await;
                let _ = store::delete_mod(&db.pool, db_id).await;
                return Err(err(e));
            }
            Ok(InstallResult { mod_id: db_id, name: mod_name.to_string(), slot, overlaps: out.overlaps })
        }
        Err(e) => {
            let _ = store::delete_mod(&db.pool, db_id).await;
            Err(match e {
                InstallError::AlreadyInstalled(n) => format!("duplicate:{n}"),
                InstallError::AlreadyExists(_) | InstallError::TooManySlots(_) => "no_free_slots".into(),
                other => other.to_string(),
            })
        }
    }
}

/// Every installed mod with its stored file names.
pub(super) async fn own_mods(state: &AppState) -> Result<Vec<OwnMod>, String> {
    Ok(installed_mods(state).await?.into_iter().map(|m| (m.id, m.files.into_iter().map(|f| f.name).collect())).collect())
}

/// Runs `put` with one place after another until the files fit. When they fit nowhere, switched-off mods give
/// their slots away and it is tried again. The second value: stored names to change, whatever the result.
pub(super) fn in_free_place<T>(ctx: &Ctx, own: &[OwnMod], first: Option<u8>, leaving: &[String], put: impl Fn(u8) -> Result<T, InstallError>) -> (Result<(T, u8), InstallError>, Moves) {
    use super::mod_updates::{places, used_slots};
    let mut moves = Vec::new();
    let mut last = InstallError::TooManySlots(max_slots(&ctx.game.addons_dir));
    for round in 0..2 {
        if round == 1 {
            let batch = room_batch();
            match park_idle(ctx, &batch, own, &[]) {
                Ok(m) if m.is_empty() => break,
                Ok(m) => moves = m,
                Err(e) => {
                    let _ = ctx.journal.rollback_batch(&batch);
                    return (Err(e), moves);
                }
            }
        }
        let used = match used_slots(&ctx.game.addons_dir, leaving) {
            Ok(u) => u,
            Err(e) => return (Err(InstallError::Journal(e)), moves),
        };
        let first = first.or_else(|| first_free_slot(&used, max_slots(&ctx.game.addons_dir)));
        for slot in places(first, &used, max_slots(&ctx.game.addons_dir)) {
            match put(slot) {
                Ok(v) => return (Ok((v, slot)), moves),
                // a failed attempt leaves the folder as it was
                Err(e @ (InstallError::AlreadyExists(_) | InstallError::TooManySlots(_))) => last = e,
                Err(e) => return (Err(e), moves),
            }
        }
    }
    (Err(last), moves)
}

/// Makes sure a switched-off mod has slots of its own again. Returns its file names, which may be new.
pub(super) async fn seat_mod(state: &AppState, id: i64) -> Result<Vec<String>, String> {
    let game = game(state)?;
    let d = dirs(state);
    let own = own_mods(state).await?;
    let moves = tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        let batch = room_batch();
        seat(&ctx, &batch, &own, &[id]).inspect_err(|_| {
            let _ = journal.rollback_batch(&batch);
        })
    })
    .await
    .map_err(err)?
    .map_err(slot_err)?;
    apply_moves(state, &moves).await?;
    store::files_of(&state.db().await?.pool, id).await.map_err(err)
}

pub(super) fn slot_err(e: InstallError) -> String {
    match e {
        InstallError::TooManySlots(_) => "no_free_slots".into(),
        other => other.to_string(),
    }
}

#[tauri::command]
pub async fn list_installed(state: State<'_, AppState>) -> Result<Vec<InstalledMod>, String> {
    installed_mods(&state).await
}

/// Installed mods with their on-disk state; also drops records whose files are gone.
pub(super) async fn installed_mods(state: &AppState) -> Result<Vec<InstalledMod>, String> {
    let db = state.db().await?;
    let addons = state.game().ok().flatten().map(|g| g.addons_dir);
    if let Some(dir) = &addons {
        migrate_legacy_names(&db.pool, dir).await?;
        // renames only while no other action is under way
        if let Ok(_guard) = state.busy.try_lock() {
            part_shared_names(&db.pool, dir).await?;
        }
    }
    let mut out = Vec::new();
    let mut owned: std::collections::HashMap<String, i64> = Default::default();
    for m in store::list_mods(&db.pool).await.map_err(err)? {
        if m.state != "installed" {
            continue;
        }
        let names = store::files_of(&db.pool, m.id).await.map_err(err)?;
        for n in &names {
            owned.insert(n.strip_suffix(DISABLED_SUFFIX).unwrap_or(n).to_string(), m.id);
        }
        let mut files = Vec::new();
        for n in names {
            let (present, enabled, size) = match &addons {
                Some(dir) => {
                    let on = dir.join(&n);
                    let off = dir.join(format!("{n}.disabled"));
                    match (std::fs::metadata(&on), std::fs::metadata(&off)) {
                        (Ok(md), _) => (true, true, md.len()),
                        (_, Ok(md)) => (true, false, md.len()),
                        _ => (false, false, 0),
                    }
                }
                None => (false, false, 0),
            };
            files.push(InstalledFile { name: n, size, present, enabled });
        }
        // Rows whose files are gone (e.g. after an undo) are stale; drop them.
        // While an action is under way they may only be between two names: then nothing is dropped.
        if addons.is_some() && !files.is_empty() && files.iter().all(|f| !f.present) {
            if state.busy.try_lock().is_ok() {
                store::delete_mod(&db.pool, m.id).await.map_err(err)?;
            }
            continue;
        }
        let game_build = store::install_meta(&db.pool, m.id).await.map_err(err)?.game_build;
        out.push(InstalledMod {
            game_build,
            id: m.id,
            source: m.source,
            slot: files.first().and_then(|f| home_slot(&f.name)),
            parked: files.iter().any(|f| is_parked(&f.name)),
            enabled: files.iter().any(|f| f.enabled),
            name: m.name,
            version: m.version,
            remote_id: m.remote_id,
            files,
        });
    }
    out.sort_by_key(|m| m.slot.unwrap_or(u8::MAX));
    // which files are ours is only known from the database: the game needs plain `pakNN_dir.vpk` names
    crate::install::pak_order::set_owned(owned);
    Ok(out)
}

/// Files the first versions named `ddmm<id>_pakNN_dir.vpk` were never loaded by the game (it mounts only
/// `pakNN_dir.vpk`). They get the plain name, keeping their slot and on/off state, when that name is free.
async fn migrate_legacy_names(pool: &sqlx::PgPool, dir: &Path) -> Result<(), String> {
    use crate::install::pak_order::{addon_name, disabled_name, is_legacy};
    for m in store::list_mods(pool).await.map_err(err)? {
        for (row, name) in store::file_rows(pool, m.id).await.map_err(err)? {
            let Some(slot) = is_legacy(&name).then(|| slot_of(&name)).flatten() else { continue };
            let new = addon_name(m.id, slot);
            if dir.join(&new).exists() || dir.join(disabled_name(&new)).exists() {
                continue; // the plain name is taken by another file: leave this one alone
            }
            let (from, to) = if dir.join(&name).is_file() {
                (dir.join(&name), dir.join(&new))
            } else if dir.join(disabled_name(&name)).is_file() {
                (dir.join(disabled_name(&name)), dir.join(disabled_name(&new)))
            } else {
                continue;
            };
            std::fs::rename(&from, &to).map_err(err)?;
            store::set_file_name(pool, row, &new).await.map_err(err)?;
        }
    }
    Ok(())
}

/// Whether `name` is loaded from another file than ours, while ours waits switched off under the same name.
/// Versions up to 0.4.2 could give the slot of a switched-off mod to another addon.
fn lost_its_name(dir: &Path, name: &str, size: i64) -> bool {
    let len = |p: PathBuf| std::fs::metadata(p).ok().map(|m| m.len() as i64);
    let ours_waits = len(dir.join(crate::install::pak_order::disabled_name(name))) == Some(size);
    ours_waits && len(dir.join(name)).is_some_and(|other| other != size)
}

/// Gives such a switched-off file a parked name of its own, so both files can be told apart again.
async fn part_shared_names(pool: &sqlx::PgPool, dir: &Path) -> Result<(), String> {
    use crate::install::pak_order::{disabled_name, parked_name};
    for m in store::list_mods(pool).await.map_err(err)? {
        for (row, name, size) in store::file_sizes(pool, m.id).await.map_err(err)? {
            if slot_of(&name).is_none() || !lost_its_name(dir, &name, size) {
                continue;
            }
            let new = parked_name(m.id, &name);
            let to = dir.join(disabled_name(&new));
            if to.exists() {
                continue;
            }
            std::fs::rename(dir.join(disabled_name(&name)), &to).map_err(err)?;
            store::set_file_name(pool, row, &new).await.map_err(err)?;
        }
    }
    Ok(())
}

/// Addons in the game folder that this app did not install (other managers, manual copies).
#[tauri::command]
pub async fn list_foreign_addons(state: State<'_, AppState>) -> Result<Vec<ForeignAddon>, String> {
    let Some(g) = state.game().ok().flatten() else { return Ok(vec![]) };
    let _ = installed_mods(&state).await; // which plain-named files are ours
    let journal_path = dirs(&state).journal;
    let store_path = state.app_dir.join("foreign_ids.json");
    tokio::task::spawn_blocking(move || foreign_addons(&g, &journal_path, &store_path)).await.map_err(err)?
}

/// The addons other managers put into the game folder, each with the catalog id worked out for it.
pub(super) fn foreign_addons(g: &crate::steam::locate::GameInstall, journal_path: &Path, store_path: &Path) -> Result<Vec<ForeignAddon>, String> {
    {
        // The other manager's manifest first; our own journal fills in what it has lost.
        let mut owners = foreign_id::journal_owners(&Journal::open(journal_path).entries().unwrap_or_default());
        owners.extend(foreign_id::manifest_owners(&g.addons_dir));
        let foreign: Vec<_> = scan_addons(&g.addons_dir).map_err(err)?.into_iter().filter(|a| !a.ours).collect();
        // What was recognised before stays recognised when the other manager renames files or loses its manifest.
        let mut store = IdentityStore::load(store_path);
        let key_of = |a: &crate::library::scan::ExistingAddon| IdentityStore::key(a.size, a.entries.as_ref().ok().map(|e| e.len()));
        let present = foreign.iter().map(key_of).collect();
        let out: Vec<ForeignAddon> = foreign
            .into_iter()
            .map(|a| {
                let key = key_of(&a);
                let id = match foreign_id::identify(&a.file_name, &owners) {
                    Some(id) => {
                        store.remember(&key, &id);
                        Some(id)
                    }
                    None => store.lookup(&key).map(str::to_string),
                };
                ForeignAddon {
                    remote_id: id,
                    enabled: foreign_id::is_loaded_name(&a.file_name),
                    name: a.file_name,
                    installed_at: a.installed_at,
                    size: a.size,
                    entries: a.entries.as_ref().ok().map(|e| e.len()),
                    content: a.entries.as_ref().ok().map(|e| describe(e)),
                    error: a.entries.err(),
                }
            })
            .collect();
        store.retain_present(&present);
        store.save(store_path);
        Ok(out)
    }
}

#[derive(Serialize)]
pub struct AddonContent {
    /// Addon file name without the `.disabled` suffix, as stored for the mod's files.
    pub name: String,
    pub content: Content,
}

/// What each addon installed by this app contains (models, textures, which hero, ...).
#[tauri::command]
pub async fn describe_installed(state: State<'_, AppState>) -> Result<Vec<AddonContent>, String> {
    let Some(g) = state.game().ok().flatten() else { return Ok(vec![]) };
    let _ = installed_mods(&state).await;
    tokio::task::spawn_blocking(move || {
        scan_addons(&g.addons_dir).map_err(err).map(|v| {
            v.into_iter()
                .filter(|a| a.ours)
                .filter_map(|a| {
                    let name = a.file_name.strip_suffix(DISABLED_SUFFIX).unwrap_or(&a.file_name).to_string();
                    a.entries.ok().map(|e| AddonContent { name, content: describe(&e) })
                })
                .collect()
        })
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn set_mod_enabled(state: State<'_, AppState>, id: i64, enabled: bool) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let names = if enabled { seat_mod(&state, id).await? } else { store::files_of(&state.db().await?.pool, id).await.map_err(err)? };
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        toggle_mod(&ctx, id, &names, enabled).map(|_| ())
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Switch a mod installed by another manager on or off (renaming its files the way that manager does).
/// `files` are the addon file names of the mod; `id` is its catalog id when known.
#[tauri::command]
pub async fn set_foreign_enabled(state: State<'_, AppState>, files: Vec<String>, id: Option<String>, enabled: bool) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        toggle_foreign(&ctx, id.as_deref().filter(|i| crate::library::foreign_id::is_catalog_id(i)), &files, enabled).map(|_| ())
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        crate::install::error::InstallError::TooManySlots(_) => "no_free_slots".to_string(),
        other => other.to_string(),
    })
}

#[tauri::command]
pub async fn uninstall_mod(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let db = state.db().await?;
    let names = store::files_of(&db.pool, id).await.map_err(err)?;
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        uninstall_files(&ctx, id, &names).map(|_| ())
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    store::set_state(&db.pool, id, "removed").await.map_err(err)
}

/// A batch that only moved switched-off mods between slots: no action of the player.
fn is_room(batch: &str) -> bool {
    batch_parts(batch).0 == "room"
}

fn last_batch(path: &Path) -> Result<Option<String>, String> {
    let entries = Journal::open(path).entries().map_err(err)?;
    Ok(entries.into_iter().rev().find(|e| !e.rolled_back && !is_room(&e.batch)).map(|e| e.batch))
}

/// Keeps the copies of removed and replaced mods within their limits. Runs once at start and not after every
/// action, so whatever was done since the launcher was opened can be undone.
pub async fn trim_backups(state: &AppState) {
    use crate::install::backups;
    let _guard = state.busy.lock().await;
    let d = dirs(state);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs() as i64).unwrap_or(0);
    let done = tokio::task::spawn_blocking(move || backups::trim(&d.backups, &Journal::open(&d.journal), now, backups::MAX_AGE_SECS, backups::MAX_BYTES)).await;
    match done {
        Ok(Ok(t)) if t.files > 0 => println!("old copies of mods removed: {} files, {} MB", t.files, t.bytes / 1_048_576),
        Ok(Err(e)) => eprintln!("old copies of mods were not checked: {e}"),
        _ => {}
    }
}

/// What "Undo" would revert right now.
#[tauri::command]
pub async fn last_action(state: State<'_, AppState>) -> Result<Option<LastAction>, String> {
    let journal = dirs(&state).journal;
    let Some(batch) = last_batch(&journal)? else { return Ok(None) };
    // its copies are no longer kept: there is nothing to offer, and older actions wait behind this one
    if !Journal::open(&journal).undoable(&batch)? {
        return Ok(None);
    }
    let (kind, id) = batch_parts(&batch);
    let mod_name = match (kind, id) {
        ("profile", Some(id)) => crate::profiles::store::name_of(&state.db().await?.pool, id).await.map_err(err)?,
        (_, Some(id)) => store::get_mod(&state.db().await?.pool, id).await.map_err(err)?.map(|m| m.name),
        _ => None,
    };
    Ok(Some(LastAction { kind: kind.to_string(), mod_name }))
}

/// Revert the most recent file change. Only the newest action can be undone, so the game folder
/// always returns through the same states it went through.
#[tauri::command]
pub async fn undo_last(state: State<'_, AppState>) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let d = dirs(&state);
    let Some(batch) = last_batch(&d.journal)? else { return Ok(()) };
    revert_batch(&state, &d.journal, &batch).await
}

/// Where the journal ends now: the first half of the range `undo_range` takes.
#[tauri::command]
pub async fn journal_mark(state: State<'_, AppState>) -> Result<u64, String> {
    let _guard = state.busy.lock().await;
    Ok(Journal::open(&dirs(&state).journal).entries().map_err(err)?.last().map_or(0, |e| e.id))
}

/// The batches written after `from` up to `to`, newest first. `Err` when anything else is newer or stands between
/// them: undoing out of order could put a file back over one that has taken its slot since.
fn batches_between(entries: &[Entry], from: u64, to: u64, kinds: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for e in entries.iter().rev().filter(|e| e.id > from && !e.rolled_back && !is_room(&e.batch)) {
        if e.id > to || !kinds.iter().any(|k| k == batch_parts(&e.batch).0) {
            return Err("undo_newer".into());
        }
        if !out.contains(&e.batch) {
            out.push(e.batch.clone());
        }
    }
    Ok(out)
}

/// Takes back everything one action did, however many mods it touched.
#[tauri::command]
pub async fn undo_range(state: State<'_, AppState>, from: u64, to: u64, kinds: Vec<String>) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let path = dirs(&state).journal;
    let batches = batches_between(&Journal::open(&path).entries().map_err(err)?, from, to, &kinds)?;
    for batch in batches {
        revert_batch(&state, &path, &batch).await?;
    }
    Ok(())
}

/// Shows a file of the addons folder in Explorer.
#[tauri::command]
pub async fn reveal_addon(app: tauri::AppHandle, state: State<'_, AppState>, name: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = game(&state)?.addons_dir;
    if crate::install::pak_order::bare(&name).contains(['/', '\\']) || name == ".." {
        return Err("no_files".into());
    }
    let file = [dir.join(&name), dir.join(crate::install::pak_order::disabled_name(&name))].into_iter().find(|p| p.is_file()).ok_or("no_files")?;
    app.opener().reveal_item_in_dir(file).map_err(err)
}

async fn revert_batch(state: &AppState, journal: &Path, batch: &str) -> Result<(), String> {
    // slots handed out since then go back first, or the files would not be where this action left them
    let entries = Journal::open(journal).entries().map_err(err)?;
    let end = entries.iter().rev().find(|e| e.batch == batch).map_or(0, |e| e.id);
    let mut steps: Vec<String> = Vec::new();
    for e in entries.iter().rev().filter(|e| e.id > end && !e.rolled_back && is_room(&e.batch)) {
        if !steps.contains(&e.batch) {
            steps.push(e.batch.clone());
        }
    }
    steps.push(batch.to_string());
    for b in steps {
        let (journal_path, one) = (journal.to_path_buf(), b.clone());
        tokio::task::spawn_blocking(move || Journal::open(journal_path).rollback_batch(&one)).await.map_err(err)?.map_err(err)?;
        if matches!(batch_parts(&b).0, "room" | "profile") {
            let back: Moves = place_moves(&entries, &b).into_iter().map(|(old, new)| (new, old)).collect();
            apply_moves(state, &back).await?;
        }
    }

    let db = state.db().await?;
    match batch_parts(batch) {
        ("install", Some(id)) => store::delete_mod(&db.pool, id).await.map_err(err)?,
        ("dmm", _) => store::delete_batch(&db.pool, batch).await.map_err(err)?,
        ("uninstall", Some(id)) => store::set_state(&db.pool, id, "installed").await.map_err(err)?,
        // After undoing a profile switch the library no longer matches any profile.
        ("profile", _) => crate::profiles::store::set_active(&db.pool, None).await.map_err(err)?,
        ("reorder", _) => undo_reorder_names(state, journal, batch).await?,
        ("update", Some(id)) => super::mod_updates::restore_after_undo(state, id, batch).await?,
        _ => {}
    }
    Ok(())
}

/// Renames the stored file names the way a reorder moved the files. The files only differ by slot now, so the
/// disk cannot tell which mod owns which file; the moves are what is known.
pub(super) async fn apply_moves(state: &AppState, moves: &[(String, String)]) -> Result<(), String> {
    if moves.is_empty() {
        return Ok(());
    }
    let db = state.db().await?;
    for m in store::list_mods(&db.pool).await.map_err(err)? {
        for (row, name) in store::file_rows(&db.pool, m.id).await.map_err(err)? {
            if let Some((_, new)) = moves.iter().find(|(old, _)| *old == name) {
                store::set_file_name(&db.pool, row, new).await.map_err(err)?;
            }
        }
    }
    Ok(())
}

/// After the journal rolled a reorder back: the stored names go back as well.
async fn undo_reorder_names(state: &AppState, journal: &Path, batch: &str) -> Result<(), String> {
    let entries = Journal::open(journal).entries().map_err(err)?;
    let back: Vec<(String, String)> = crate::install::installer::reorder_moves(&entries, batch).into_iter().map(|(old, new)| (new, old)).collect();
    apply_moves(state, &back).await
}

/// Sets the load priority of all installed mods. `order` lists every installed mod id, highest
/// priority first. Files are renamed so slots follow the order; one undoable action.
#[tauri::command]
pub async fn reorder_mods(state: State<'_, AppState>, order: Vec<i64>) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let installed = installed_mods(&state).await?;

    let mut want = order.clone();
    want.sort_unstable();
    let mut have: Vec<i64> = installed.iter().map(|m| m.id).collect();
    have.sort_unstable();
    if want != have {
        return Err("order_mismatch".into());
    }
    let items: Vec<ReorderItem> = order
        .iter()
        .filter_map(|id| installed.iter().find(|m| m.id == *id))
        .map(|m| ReorderItem { mod_id: m.id, files: m.files.iter().map(|f| f.name.clone()).filter(|n| !is_parked(n)).collect() })
        .collect();

    let journal_path = d.journal.clone();
    let moves = crate::install::installer::plan_reorder(&items).map_err(err)?;
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&journal_path);
        let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        reorder_files(&ctx, &items).map(|_| ())
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    if !moves.is_empty() {
        apply_moves(&state, &moves).await?;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct LibraryStats {
    /// Files in the game's addons folder that this app did not install.
    pub foreign: usize,
    /// Size of the addons this app installed.
    pub disk_bytes: u64,
    /// Paths provided by several enabled addons with different content (one of them silently wins).
    pub conflicts: usize,
}

#[tauri::command]
pub async fn library_stats(state: State<'_, AppState>) -> Result<LibraryStats, String> {
    let _ = installed_mods(&state).await;
    let Some(g) = state.game().ok().flatten() else {
        return Ok(LibraryStats { foreign: 0, disk_bytes: 0, conflicts: 0 });
    };
    tokio::task::spawn_blocking(move || {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        Ok(LibraryStats {
            foreign: all.iter().filter(|a| !a.ours).count(),
            disk_bytes: all.iter().filter(|a| a.ours).map(|a| a.size).sum(),
            conflicts: real_conflicts(&all),
        })
    })
    .await
    .map_err(err)?
}

/// Which enabled mods override each other's files, and who wins.
#[tauri::command]
pub async fn mod_conflicts(state: State<'_, AppState>) -> Result<Vec<crate::library::scan::ConflictPair>, String> {
    let Some(g) = state.game().ok().flatten() else { return Ok(vec![]) };
    tokio::task::spawn_blocking(move || scan_addons(&g.addons_dir).map(|all| conflict_pairs(&all)).map_err(err)).await.map_err(err)?
}

/// Largest archive the preview will download just to look inside.
const PEEK_MAX_BYTES: u64 = 250 << 20;

/// Downloads a mod file into a scratch folder, reads the VPK directories inside and reports what the mod
/// changes, without installing anything. The scratch folder is removed afterwards, whatever the result.
#[tauri::command]
pub async fn peek_mod_file(state: State<'_, AppState>, mod_id: String, file_id: String) -> Result<crate::library::describe::Content, String> {
    let source = state.source();
    let details = source.get_mod_details(&mod_id).await.map_err(err)?;
    let file = details.files.iter().find(|f| f.id == file_id).ok_or("no_files")?.clone();
    if !crate::library::updates::installable(&file.name) {
        return Err(format!("unsupported_format:{}", file.name));
    }
    if file.size > PEEK_MAX_BYTES {
        return Err("peek_too_big".into());
    }
    let dir = state.app_dir.join("peek").join(format!("{}_{}", file.id, crate::game::checks::stamp()));
    std::fs::create_dir_all(&dir).map_err(err)?;
    let result = async {
        let archive = dir.join("archive");
        let pause = std::sync::atomic::AtomicBool::new(false);
        source.download(&file, &archive, &pause, &|_| {}).await.map_err(err)?;
        let out = dir.join("vpk");
        std::fs::create_dir_all(&out).map_err(err)?;
        let task = tokio::task::spawn_blocking(move || -> Result<crate::library::describe::Content, String> {
            let vpks = crate::install::extract::extract_vpks(&archive, &out, &Limits::default()).map_err(err)?;
            let mut files = Vec::new();
            for v in vpks {
                files.extend(crate::install::vpk::read_vpk_index(&v)?.files);
            }
            Ok(crate::library::describe::describe(&files))
        });
        task.await.map_err(err)?
    }
    .await;
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_taken_by_another_file_is_noticed() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("pak07_dir.vpk.disabled"), b"ours").unwrap();
        assert!(!lost_its_name(d.path(), "pak07_dir.vpk", 4));
        std::fs::write(d.path().join("pak07_dir.vpk"), b"someone else").unwrap();
        assert!(lost_its_name(d.path(), "pak07_dir.vpk", 4));
        assert!(!lost_its_name(d.path(), "pak07_dir.vpk", 12));
    }
    use crate::install::journal::Op;

    fn entry(id: u64, batch: &str, rolled_back: bool) -> Entry {
        Entry { id, ts: 0, batch: batch.into(), op: Op::CreateDir { path: PathBuf::new() }, rolled_back }
    }
    fn kinds(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_group_is_taken_back_newest_first_and_nothing_older() {
        let all = [entry(1, "install-1-0", false), entry(2, "toggle-1-5", false), entry(3, "toggle-1-5", false), entry(4, "foreign-g9-5", false)];
        assert_eq!(batches_between(&all, 1, 4, &kinds(&["toggle", "foreign"])).unwrap(), ["foreign-g9-5", "toggle-1-5"]);
        assert!(batches_between(&all, 4, 4, &kinds(&["toggle"])).unwrap().is_empty());
    }

    #[test]
    fn a_newer_or_foreign_action_stops_the_undo() {
        let all = [entry(1, "uninstall-1-0", false), entry(2, "install-2-0", false), entry(3, "uninstall-3-0", false)];
        assert!(batches_between(&all, 0, 1, &kinds(&["uninstall"])).is_err());
        assert!(batches_between(&all, 0, 3, &kinds(&["uninstall"])).is_err());
        // what has been undone already does not stand in the way
        let undone = [entry(1, "uninstall-1-0", false), entry(2, "install-2-0", true)];
        assert_eq!(batches_between(&undone, 0, 1, &kinds(&["uninstall"])).unwrap(), ["uninstall-1-0"]);
    }
}
