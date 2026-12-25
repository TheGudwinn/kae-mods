//! Updating installed mods: check for newer files, replace files atomically, undo.
use super::library::{dirs, game, installed_mods, safe_file_name};
use super::{err, AppState};
use crate::install::extract::Limits;
use crate::install::installer::{replace_files, toggle_mod, update_files, Ctx};
use super::library::undo_batch;
use crate::install::journal::Journal;
use crate::install::pak_order::{slot_of, DISABLED_SUFFIX};
use crate::library::scan::Overlap;
use crate::library::store::{self, Meta};
use crate::library::updates::{find_update, installable, InstalledFile};
use crate::library::versions::{self, Version};
use crate::net::download::Progress;
use crate::sources::ModFile;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
pub struct ModUpdate {
    pub mod_id: i64,
    pub name: String,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub file_name: String,
    /// Newest file on the page: what "keep the current one" remembers.
    pub newest_file_id: String,
    /// Files to choose from; empty when the update can be installed without asking.
    pub choices: Vec<ModFile>,
}

#[derive(Serialize)]
pub struct UpdateReport {
    pub updates: Vec<ModUpdate>,
    /// Mods that could be compared (installed by a version of the app that records the source file).
    pub checked: usize,
    /// Mods whose page could not be loaded.
    pub failed: usize,
    /// Some answers came from the offline cache, so "no update" may be out of date.
    pub offline: bool,
}

#[derive(Serialize)]
pub struct UpdateResult {
    pub name: String,
    pub slot: u8,
    pub overlaps: Vec<Overlap>,
}

#[derive(Serialize, Clone)]
struct ProgressEvent {
    stage: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

/// Compares every installed GameBanana mod with its page. Pages are fetched one by one
/// (the source throttles itself), a failing page does not stop the others.
#[tauri::command]
pub async fn check_mod_updates(state: State<'_, AppState>) -> Result<UpdateReport, String> {
    let db = state.db().await?;
    let source = state.source();
    let mut report = UpdateReport { updates: vec![], checked: 0, failed: 0, offline: false };

    for m in installed_mods(&state).await? {
        let (Some(src), Some(remote)) = (m.source.as_deref(), m.remote_id.as_deref()) else { continue };
        if src != source.id() {
            continue;
        }
        let meta = store::install_meta(&db.pool, m.id).await.map_err(err)?;
        let Some(file_id) = meta.file_id.as_deref() else { continue }; // installed before this was recorded
        report.checked += 1;
        match source.get_mod_details(remote).await {
            Ok(d) => {
                report.offline |= d.cached_at.is_some();
                let installed = InstalledFile { file_id, version: meta.version.as_deref(), md5: meta.file_md5.as_deref() };
                if let Some(u) = find_update(&installed, d.summary.version.as_deref(), &d.files, installable) {
                    let newest = u.files.iter().max_by_key(|f| f.id.parse::<u64>().unwrap_or(0)).expect("an update has files");
                    report.updates.push(ModUpdate {
                        mod_id: m.id,
                        name: m.name.clone(),
                        installed_version: meta.version.clone(),
                        latest_version: d.summary.version.clone(),
                        file_name: newest.name.clone(),
                        newest_file_id: newest.id.clone(),
                        choices: if u.sure { vec![] } else { u.files.iter().map(|f| (*f).clone()).collect() },
                    });
                }
            }
            Err(_) => report.failed += 1,
        }
    }
    Ok(report)
}

/// Downloads the newer file and swaps it in as one undoable action. The mod keeps its slot and
/// its enabled/disabled state. Without `file_id` the answer is `choose_file` when there is more than
/// one sensible file.
#[tauri::command]
pub async fn update_mod(app: AppHandle, state: State<'_, AppState>, id: i64, file_id: Option<String>) -> Result<UpdateResult, String> {
    let name = installed_mods(&state).await.ok().and_then(|v| v.into_iter().find(|m| m.id == id)).map(|m| m.name).unwrap_or_default();
    let r = update_mod_impl(app, &state, id, Want::Update(file_id)).await;
    log_update(&state, &name, None, &r);
    r
}

/// Which files a mod gets instead of its present ones.
enum Want {
    /// A newer file; `choose_file` is the answer when there are several and none is named.
    Update(Option<String>),
    /// This file of the mod page, archived or not.
    Page(String),
    /// The copies this earlier action left.
    Copy(String),
}

#[derive(Serialize)]
pub struct Versions {
    pub list: Vec<Version>,
    /// Newest file on the page: after going back, updates to it are not offered.
    pub newest_file_id: Option<String>,
    /// The page did not load, so only the copies are listed.
    pub offline: bool,
}

/// Copies of the versions a mod had, from the latest update back.
async fn kept_versions(state: &AppState, id: i64) -> Result<Vec<(versions::Copy, Meta)>, String> {
    let rows = store::history_of(&state.db().await?.pool, id).await.map_err(err)?;
    let entries = Journal::open(&dirs(state).journal).entries().map_err(err)?;
    let mut out: Vec<_> = rows.into_iter().filter_map(|(batch, meta)| Some((versions::copy_of(&entries, &batch)?, meta))).collect();
    out.sort_by_key(|(c, _)| std::cmp::Reverse(c.replaced_at));
    Ok(out)
}

/// Every version an installed mod can be switched to.
#[tauri::command]
pub async fn mod_versions(state: State<'_, AppState>, id: i64) -> Result<Versions, String> {
    let m = installed_mods(&state).await?.into_iter().find(|m| m.id == id).ok_or("mod_not_found")?;
    let remote = m.remote_id.ok_or("update_no_source")?;
    let now = store::install_meta(&state.db().await?.pool, id).await.map_err(err)?;
    let kept = kept_versions(&state, id).await?;
    let page = match state.source().get_mod_details(&remote).await {
        Ok(d) => Some(d),
        Err(e) if kept.is_empty() => return Err(err(e)),
        Err(_) => None,
    };
    let newest = page.as_ref().and_then(|d| d.files.iter().filter(|f| installable(&f.name)).max_by_key(|f| f.id.parse::<u64>().unwrap_or(0)));
    Ok(Versions { newest_file_id: newest.map(|f| f.id.clone()), offline: page.is_none(), list: versions::list(&now, page.as_ref(), &kept) })
}

/// Puts another version of a mod in place of the present one, as one action that can be undone. With `copy` the
/// files come from this computer, otherwise `file_id` is downloaded from the mod page.
#[tauri::command]
pub async fn switch_version(app: AppHandle, state: State<'_, AppState>, id: i64, file_id: Option<String>, copy: Option<String>) -> Result<UpdateResult, String> {
    let want = match (copy, file_id) {
        (Some(batch), _) => Want::Copy(batch),
        (None, Some(file)) => Want::Page(file),
        (None, None) => return Err("no_update".into()),
    };
    let name = installed_mods(&state).await.ok().and_then(|v| v.into_iter().find(|m| m.id == id)).map(|m| m.name).unwrap_or_default();
    let r = update_mod_impl(app, &state, id, want).await;
    log_update(&state, &name, None, &r);
    r
}

/// Puts the end of an update into the history (a request for a choice of file is not an end).
fn log_update(state: &AppState, name: &str, file: Option<&str>, r: &Result<UpdateResult, String>) {
    let (st, detail, shown) = match r {
        Ok(u) => ("done", None, u.name.clone()),
        Err(e) if e == "choose_file" => return,
        Err(e) => ("failed", Some(e.clone()), name.to_string()),
    };
    crate::history::push(&state.app_dir, crate::history::Entry { at: crate::history::now(), kind: "update".into(), name: shown, file: file.map(str::to_string), state: st.into(), detail });
}

async fn update_mod_impl(app: AppHandle, state: &AppState, id: i64, want: Want) -> Result<UpdateResult, String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let db = state.db().await?;
    let source = state.source();

    let installed = installed_mods(&state).await?;
    let m = installed.iter().find(|m| m.id == id).ok_or("mod_not_found")?;
    let remote = m.remote_id.clone().ok_or("update_no_source")?;
    if m.slot.is_none() {
        return Err("update_no_source".into());
    }
    let old_meta = store::install_meta(&db.pool, id).await.map_err(err)?;

    let (sources, new_meta, downloaded) = if let Want::Copy(batch) = &want {
        let (copy, meta) = kept_versions(state, id).await?.into_iter().find(|(c, _)| &c.batch == batch).ok_or("version_gone")?;
        let _ = app.emit("install-progress", ProgressEvent { stage: "install", downloaded: 0, total: None });
        (copy.files, meta, None)
    } else {
        let details = source.get_mod_details(&remote).await.map_err(err)?;
        let file_id = old_meta.file_id.clone().unwrap_or_default();
        let installed_file = InstalledFile { file_id: &file_id, version: old_meta.version.as_deref(), md5: old_meta.file_md5.as_deref() };
        let live = |id: &String| details.files.iter().find(|f| &f.id == id && installable(&f.name));
        let mut version = details.summary.version.clone().or(old_meta.version.clone());
        let file = match &want {
            Want::Copy(_) => unreachable!("handled above"),
            Want::Update(_) if file_id.is_empty() => return Err("update_no_source".into()),
            Want::Update(Some(id)) => live(id).ok_or("no_update")?,
            Want::Page(id) => match live(id) {
                Some(f) => f,
                None => {
                    // the page tells only its present version; an archived file has one if it was installed here before
                    version = kept_versions(state, m.id).await?.into_iter().find(|(_, k)| k.file_id.as_ref() == Some(id)).and_then(|(_, k)| k.version);
                    details.old_files.iter().find(|f| &f.id == id && installable(&f.name)).ok_or("version_gone")?
                }
            },
            Want::Update(None) => {
                let u = find_update(&installed_file, details.summary.version.as_deref(), &details.files, installable).ok_or("no_update")?;
                if !u.sure {
                    return Err("choose_file".into());
                }
                u.files[0]
            }
        }
        .clone();

        let dest = d.downloads.join(format!("{}_{}", file.id, safe_file_name(&file.name)));
        let last = AtomicU64::new(0);
        let app2 = app.clone();
        let on_progress = move |p: Progress| {
            let prev = last.load(Ordering::Relaxed);
            if p.downloaded.saturating_sub(prev) >= 256 * 1024 || Some(p.downloaded) == p.total {
                last.store(p.downloaded, Ordering::Relaxed);
                let _ = app2.emit("install-progress", ProgressEvent { stage: "download", downloaded: p.downloaded, total: p.total });
            }
        };
        source.download(&file, &dest, &AtomicBool::new(false), &on_progress).await.map_err(err)?;
        let _ = app.emit("install-progress", ProgressEvent { stage: "install", downloaded: 0, total: None });

        let meta = Meta { version, file_id: Some(file.id.clone()), file_md5: file.md5.clone(), game_build: game.build_id.clone() };
        (vec![dest.clone()], meta, Some(dest))
    };

    let old_names = if m.enabled { m.files.iter().map(|f| f.name.clone()).collect() } else { super::library::seat_mod(state, id).await? };
    let slot = old_names.first().and_then(|n| slot_of(n)).ok_or("update_no_source")?;
    let g = game.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        let from: Vec<&std::path::Path> = sources.iter().map(|p| p.as_path()).collect();
        replace_files(&ctx, &from, id, &old_names, slot)
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        crate::install::error::InstallError::AlreadyExists(_) => "update_slot_conflict".to_string(),
        other => other.to_string(),
    })?;

    let rows: Vec<(String, Option<String>, i64)> = outcome.files.iter().map(|f| (f.addon_name.clone(), Some(f.sha256.clone()), f.size as i64)).collect();
    // the old names stay in the database until this succeeds, so the old files have to be back if it does not
    if let Err(e) = store::replace_files(&db.pool, id, &rows).await {
        undo_batch(&state, &outcome.batch).await;
        return Err(err(e));
    }
    store::save_history(&db.pool, &outcome.batch, id, &old_meta).await.map_err(err)?;
    store::set_meta(&db.pool, id, &new_meta).await.map_err(err)?;
    store::set_batch(&db.pool, id, &outcome.batch).await.map_err(err)?;
    if let Some(dest) = downloaded {
        let _ = std::fs::remove_file(dest);
    }
    Ok(UpdateResult { name: m.name.clone(), slot, overlaps: outcome.overlaps })
}

/// Load slot in the name of another manager's file: `pak05_dir.vpk`, or `123_pak05_dir.vpk` when switched off.
fn foreign_slot(name: &str) -> Option<u8> {
    let base = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name).strip_suffix("_dir.vpk")?;
    let digits = base.rsplit_once("_pak").map(|(_, d)| d).or_else(|| base.strip_prefix("pak"))?;
    digits.parse().ok()
}

/// Where to try to put the new files of a mod, best first: its old place, after every used slot, the longest free
/// gap (if they do not fit there, they fit nowhere). How many files there are is only known once it is unpacked.
pub(super) fn places(first: Option<u8>, used: &[u8]) -> Vec<u8> {
    let max = crate::install::pak_order::MAX_SLOTS as u8;
    let run = |s: u8| (s..=max).take_while(|n| !used.contains(n)).count();
    let after = used.iter().copied().max().unwrap_or(0).saturating_add(1);
    let gap = (1..=max).rev().filter(|s| run(*s) > 0).max_by_key(|s| run(*s));
    let mut out: Vec<u8> = Vec::new();
    for s in first.into_iter().chain((after <= max).then_some(after)).chain(gap) {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Load slots used by files in the addons folder, those of `leaving` aside.
pub(super) fn used_slots(dir: &std::path::Path, leaving: &[String]) -> Result<Vec<u8>, String> {
    Ok(crate::library::scan::scan_addons(dir).map_err(err)?.iter().filter(|a| !leaving.contains(&a.file_name)).filter_map(|a| slot_of(&a.file_name).or_else(|| foreign_slot(&a.file_name))).collect())
}

/// Updates a mod that another manager installed, without leaving the app: downloads the chosen file,
/// swaps the other manager's files for the new ones as one undoable action and keeps the mod's place in
/// the load order and its on/off state. From then on this app manages the mod. When the mod page has
/// several files and `file_id` is not given, the answer is `choose_file`.
#[tauri::command]
pub async fn update_foreign(app: AppHandle, state: State<'_, AppState>, remote_id: String, file_id: Option<String>, name: Option<String>) -> Result<UpdateResult, String> {
    let shown = name.unwrap_or_else(|| remote_id.clone());
    let r = update_foreign_impl(app, &state, remote_id, file_id).await;
    log_update(&state, &shown, None, &r);
    r
}

async fn update_foreign_impl(app: AppHandle, state: &AppState, remote_id: String, file_id: Option<String>) -> Result<UpdateResult, String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let db = state.db().await?;
    let source = state.source();
    if store::find_by_remote(&db.pool, source.id(), &remote_id).await.map_err(err)?.is_some_and(|m| m.state == "installed") {
        return Err("already_installed".into());
    }

    let (g0, journal_path, store_path, rid) = (game.clone(), d.journal.clone(), state.app_dir.join("foreign_ids.json"), remote_id.clone());
    let old: Vec<super::library::ForeignAddon> = tokio::task::spawn_blocking(move || super::library::foreign_addons(&g0, &journal_path, &store_path))
        .await
        .map_err(err)??
        .into_iter()
        .filter(|f| f.remote_id.as_deref() == Some(rid.as_str()))
        .collect();
    if old.is_empty() {
        return Err("mod_not_found".into());
    }
    let was_enabled = old.iter().any(|f| f.enabled);
    let old_names: Vec<String> = old.iter().map(|f| f.name.clone()).collect();
    let mut old_slots: Vec<u8> = old_names.iter().filter_map(|n| foreign_slot(n)).collect();
    old_slots.sort_unstable();

    let details = source.get_mod_details(&remote_id).await.map_err(err)?;
    let candidates: Vec<&crate::sources::ModFile> = details.files.iter().filter(|f| installable(&f.name)).collect();
    let file = match &file_id {
        Some(id) => candidates.iter().copied().find(|f| &f.id == id),
        None if candidates.len() == 1 => candidates.first().copied(),
        None => None,
    }
    .ok_or("choose_file")?
    .clone();

    let dest = d.downloads.join(format!("{}_{}", file.id, safe_file_name(&file.name)));
    let last = AtomicU64::new(0);
    let app2 = app.clone();
    let on_progress = move |p: Progress| {
        let prev = last.load(Ordering::Relaxed);
        if p.downloaded.saturating_sub(prev) >= 256 * 1024 || Some(p.downloaded) == p.total {
            last.store(p.downloaded, Ordering::Relaxed);
            let _ = app2.emit("install-progress", ProgressEvent { stage: "download", downloaded: p.downloaded, total: p.total });
        }
    };
    source.download(&file, &dest, &AtomicBool::new(false), &on_progress).await.map_err(err)?;
    let _ = app.emit("install-progress", ProgressEvent { stage: "install", downloaded: 0, total: None });

    let name = details.summary.name.clone();
    let db_id = store::insert_mod(&db.pool, source.id(), &remote_id, &name, details.summary.version.as_deref()).await.map_err(err)?;
    // The new files take the old files' place; when they do not fit there, another free one.
    let own: Vec<_> = super::library::own_mods(state).await?.into_iter().filter(|(id, _)| *id != db_id).collect();
    let first = old_slots.first().copied();
    let (g, archive, names, d1) = (game.clone(), dest.clone(), old_names.clone(), dirs(&state));
    let outcome = tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d1.journal);
        let ctx = Ctx { game: &g, staging: &d1.staging, backups: &d1.backups, journal: &journal, limits: Limits::default() };
        super::library::in_free_place(&ctx, &own, first, &names, |slot| update_files(&ctx, &archive, db_id, &names, slot))
    })
    .await
    .map_err(err)?;
    let (outcome, moves) = outcome;
    super::library::apply_moves(state, &moves).await?;
    let (outcome, slot) = match outcome {
        Ok(v) => v,
        Err(e) => {
            let _ = store::delete_mod(&db.pool, db_id).await;
            let _ = std::fs::remove_file(&dest);
            return Err(match e {
                crate::install::error::InstallError::AlreadyExists(_) => "update_slot_conflict".to_string(),
                crate::install::error::InstallError::TooManySlots(_) => "no_free_slots".to_string(),
                crate::install::error::InstallError::AlreadyInstalled(n) => format!("duplicate:{n}"),
                other => other.to_string(),
            });
        }
    };

    let mut toggled = None;
    // `update_files` only sees names, so a mod the other manager had switched off is switched off again here.
    if !was_enabled {
        let (g, d2, files) = (game.clone(), dirs(&state), outcome.files.iter().map(|f| f.addon_name.clone()).collect::<Vec<_>>());
        let toggle = tokio::task::spawn_blocking(move || {
            let journal = Journal::open(&d2.journal);
            let ctx = Ctx { game: &g, staging: &d2.staging, backups: &d2.backups, journal: &journal, limits: Limits::default() };
            toggle_mod(&ctx, db_id, &files, false)
        })
        .await
        .map_err(err)?;
        match toggle {
            Ok(batch) => toggled = Some(batch),
            Err(e) => {
                undo_batch(&state, &outcome.batch).await;
                let _ = store::delete_mod(&db.pool, db_id).await;
                return Err(err(e));
            }
        }
    }

    let rows: Vec<(String, Option<String>, i64)> = outcome.files.iter().map(|f| (f.addon_name.clone(), Some(f.sha256.clone()), f.size as i64)).collect();
    if let Err(e) = store::replace_files(&db.pool, db_id, &rows).await {
        // newest first: the switch-off renamed the files the update created
        if let Some(batch) = &toggled {
            undo_batch(&state, batch).await;
        }
        undo_batch(&state, &outcome.batch).await;
        let _ = store::delete_mod(&db.pool, db_id).await;
        return Err(err(e));
    }
    store::set_batch(&db.pool, db_id, &outcome.batch).await.map_err(err)?;
    let meta = Meta { version: details.summary.version.clone(), file_id: Some(file.id.clone()), file_md5: file.md5.clone(), game_build: game.build_id.clone() };
    store::set_meta(&db.pool, db_id, &meta).await.map_err(err)?;
    let _ = std::fs::remove_file(&dest);
    Ok(UpdateResult { name, slot, overlaps: outcome.overlaps })
}

/// After the journal rolled an update back: put the old metadata back and keep the file rows whose files are
/// there. An update that took over another manager's mod has no saved metadata: it is that manager's again.
pub(super) async fn restore_after_undo(state: &AppState, mod_id: i64, batch: &str) -> Result<(), String> {
    let db = state.db().await?;
    match store::take_history(&db.pool, batch).await.map_err(err)? {
        Some((id, meta)) => store::set_meta(&db.pool, id, &meta).await.map_err(err)?,
        None => return store::delete_mod(&db.pool, mod_id).await.map_err(err),
    }
    let Some(game) = state.game().ok().flatten() else { return Ok(()) };
    let mut rows = Vec::new();
    for n in store::files_of(&db.pool, mod_id).await.map_err(err)? {
        let size = std::fs::metadata(game.addons_dir.join(&n)).or_else(|_| std::fs::metadata(game.addons_dir.join(format!("{n}{DISABLED_SUFFIX}")))).map(|m| m.len());
        if let Ok(size) = size {
            rows.push((n, None, size as i64));
        }
    }
    if rows.is_empty() {
        return store::delete_mod(&db.pool, mod_id).await.map_err(err);
    }
    store::replace_files(&db.pool, mod_id, &rows).await.map_err(err)
}

#[cfg(test)]
mod tests {
    use super::places;

    #[test]
    fn new_files_find_a_free_place_even_when_the_last_slot_is_taken() {
        assert_eq!(places(Some(5), &[1, 2, 9]), [5, 10], "its own place first");
        // 99 is taken: there is nothing after it, but 40..=42 are free
        let used: Vec<u8> = (1..=99).filter(|n| !(40..=42).contains(n) && *n != 7).collect();
        assert_eq!(places(Some(7), &used), [7, 40]);
        assert_eq!(places(None, &(1..=99).collect::<Vec<u8>>()), Vec::<u8>::new());
        assert_eq!(places(None, &[]), [1]);
    }
}
