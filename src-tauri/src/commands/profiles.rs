//! Profile commands.
use super::library::{dirs, game, installed_mods, InstalledMod};
use super::{err, AppState};
use crate::install::extract::Limits;
use crate::install::installer::{switch_build, Ctx};
use crate::install::journal::Journal;
use crate::profiles::portable::{self, Files, LeftOut};
use crate::profiles::store;
use crate::profiles::{self, InstalledRef, ProfileEntry};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
pub struct ProfileEntryView {
    #[serde(flatten)]
    pub entry: ProfileEntry,
    pub installed: bool,
    /// The file the author of an imported build had, to download the same variant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
}

#[derive(Serialize)]
pub struct Imported {
    pub id: i64,
    #[serde(flatten)]
    pub left_out: LeftOut,
}

/// File choices of imported builds, by build id. Kept beside the database: a new migration would lock out
/// the previous version of the launcher, and without this file a build still works, only the choice is asked again.
fn choices_path(state: &AppState) -> PathBuf {
    state.app_dir.join("build-files.json")
}

fn choices(state: &AppState) -> BTreeMap<i64, Files> {
    std::fs::read(choices_path(state)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_choices(state: &AppState, id: i64, files: Option<Files>) -> Result<(), String> {
    let mut all = choices(state);
    match files.filter(|f| !f.is_empty()) {
        Some(f) => {
            all.insert(id, f);
        }
        None if all.remove(&id).is_none() => return Ok(()),
        None => {}
    }
    crate::install::gameinfo::write_atomic(&choices_path(state), &serde_json::to_vec(&all).map_err(err)?).map_err(err)
}

#[derive(Serialize)]
pub struct ProfileView {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub mods: Vec<ProfileEntryView>,
}

#[derive(Serialize)]
pub struct ApplyResult {
    pub enabled: usize,
    pub disabled: usize,
    pub missing: Vec<ProfileEntry>,
}

fn sql_err(e: sqlx::Error) -> String {
    if store::is_unique_violation(&e) { "name_taken".into() } else { e.to_string() }
}

/// Current library as profile entries (slot order, enabled state from disk).
fn snapshot(mods: &[InstalledMod]) -> Vec<ProfileEntry> {
    mods.iter()
        .filter_map(|m| {
            Some(ProfileEntry {
                source: m.source.clone()?,
                remote_id: m.remote_id.clone()?,
                name: m.name.clone(),
                version: m.version.clone(),
                enabled: m.enabled,
                position: 0,
            })
        })
        .enumerate()
        .map(|(i, mut e)| {
            e.position = i as i32;
            e
        })
        .collect()
}

async fn view(state: &AppState, id: i64, name: String, active: bool, installed: &[InstalledMod], files: Option<&Files>) -> Result<ProfileView, String> {
    let entries = store::entries_of(&state.db().await?.pool, id).await.map_err(err)?;
    let mods = entries
        .into_iter()
        .map(|e| {
            let is_installed = installed.iter().any(|m| m.source.as_deref() == Some(&e.source) && m.remote_id.as_deref() == Some(&e.remote_id));
            let file_id = files.and_then(|f| f.get(&e.remote_id)).cloned();
            ProfileEntryView { entry: e, installed: is_installed, file_id }
        })
        .collect();
    Ok(ProfileView { id, name, active, mods })
}

#[tauri::command]
pub async fn list_profiles(state: State<'_, AppState>) -> Result<Vec<ProfileView>, String> {
    let installed = installed_mods(&state).await?;
    let rows = store::list(&state.db().await?.pool).await.map_err(err)?;
    let files = choices(&state);
    let mut out = Vec::new();
    for (id, name, active) in rows {
        out.push(view(&state, id, name, active, &installed, files.get(&id)).await?);
    }
    Ok(out)
}

/// New profile from the current library state.
#[tauri::command]
pub async fn create_profile(state: State<'_, AppState>, name: String) -> Result<i64, String> {
    let name = profiles::clean_name(&name)?;
    let entries = snapshot(&installed_mods(&state).await?);
    store::create(&state.db().await?.pool, &name, &entries).await.map_err(sql_err)
}

#[tauri::command]
pub async fn update_profile_from_current(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let entries = snapshot(&installed_mods(&state).await?);
    let pool = &state.db().await?.pool;
    store::replace_entries(pool, id, &entries).await.map_err(err)?;
    store::set_active(pool, Some(id)).await.map_err(err)
}

/// Puts back what a build held before it was overwritten.
#[tauri::command]
pub async fn restore_profile(state: State<'_, AppState>, id: i64, mods: Vec<ProfileEntry>) -> Result<(), String> {
    store::replace_entries(&state.db().await?.pool, id, &mods).await.map_err(err)
}

/// Which build counts as the one in use, without touching any mod: the second half of undoing a switch.
#[tauri::command]
pub async fn set_active_profile(state: State<'_, AppState>, id: Option<i64>) -> Result<(), String> {
    store::set_active(&state.db().await?.pool, id).await.map_err(err)
}

#[tauri::command]
pub async fn rename_profile(state: State<'_, AppState>, id: i64, name: String) -> Result<(), String> {
    store::rename(&state.db().await?.pool, id, &profiles::clean_name(&name)?).await.map_err(sql_err)
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    store::delete(&state.db().await?.pool, id).await.map_err(err)?;
    save_choices(&state, id, None)
}

/// Switch to a profile: enable/disable installed mods to match it. One undoable action.
#[tauri::command]
pub async fn apply_profile(state: State<'_, AppState>, id: i64) -> Result<ApplyResult, String> {
    let _guard = state.busy.lock().await;
    let game = game(&state)?;
    let d = dirs(&state);
    let pool = &state.db().await?.pool;
    let entries = store::entries_of(pool, id).await.map_err(err)?;
    let installed = installed_mods(&state).await?;

    let refs: Vec<InstalledRef> = installed
        .iter()
        .filter_map(|m| Some(InstalledRef { id: m.id, source: m.source.clone()?, remote_id: m.remote_id.clone()?, enabled: m.enabled }))
        .collect();
    let plan = profiles::plan_apply(&entries, &refs);

    if !plan.disable.is_empty() || !plan.enable.is_empty() {
        let own: Vec<_> = installed.iter().map(|m| (m.id, m.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>())).collect();
        let (label, off, on) = (id.to_string(), plan.disable.clone(), plan.enable.clone());
        let moves = tokio::task::spawn_blocking(move || {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &game, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            switch_build(&ctx, &label, &own, &off, &on)
        })
        .await
        .map_err(err)?
        .map_err(super::library::slot_err)?;
        super::library::apply_moves(&state, &moves).await?;
    }
    store::set_active(pool, Some(id)).await.map_err(err)?;
    Ok(ApplyResult { enabled: plan.enable.len(), disabled: plan.disable.len(), missing: plan.missing })
}

#[tauri::command]
pub async fn export_profile(state: State<'_, AppState>, id: i64, path: String) -> Result<(), String> {
    let pool = &state.db().await?.pool;
    let name = store::name_of(pool, id).await.map_err(err)?.ok_or("profile_not_found")?;
    let entries = store::entries_of(pool, id).await.map_err(err)?;
    let json = serde_json::to_vec_pretty(&profiles::to_file(&name, entries)).map_err(err)?;
    tokio::fs::write(PathBuf::from(path), json).await.map_err(err)
}

/// Prefix of a profile share code, so a pasted code is recognised and a future format can be told apart.
const CODE_PREFIX: &str = "kae1:";
/// Codes made before the rename.
const LEGACY_CODE_PREFIX: &str = "kea1:";

/// The profile as one line of text (`kae1:` + base64url of the same JSON a profile file holds), to paste into a chat.
#[tauri::command]
pub async fn profile_code(state: State<'_, AppState>, id: i64) -> Result<String, String> {
    use base64::Engine;
    let pool = &state.db().await?.pool;
    let name = store::name_of(pool, id).await.map_err(err)?.ok_or("profile_not_found")?;
    let entries = store::entries_of(pool, id).await.map_err(err)?;
    let json = serde_json::to_vec(&profiles::to_file(&name, entries)).map_err(err)?;
    Ok(format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)))
}

#[derive(Serialize)]
pub struct PortableCode {
    pub code: String,
    /// Mods whose file could not be found out; the code does not hold them.
    pub without: Vec<String>,
}

/// The build as an `mp1:` code for players of Grimoire and Shiv. That format names the exact file of every mod:
/// the installed one, the one an imported build came with, or the newest one on the mod's page.
#[tauri::command]
pub async fn portable_code(state: State<'_, AppState>, id: i64) -> Result<PortableCode, String> {
    let pool = &state.db().await?.pool;
    let name = store::name_of(pool, id).await.map_err(err)?.ok_or("profile_not_found")?;
    let entries = store::entries_of(pool, id).await.map_err(err)?;
    let mut files = choices(&state).remove(&id).unwrap_or_default();
    for m in installed_mods(&state).await? {
        if let (Some("gamebanana"), Some(remote)) = (m.source.as_deref(), m.remote_id) {
            files.extend(crate::library::store::install_meta(pool, m.id).await.map_err(err)?.file_id.map(|f| (remote, f)));
        }
    }
    let source = state.source();
    let unknown: Vec<String> = entries.iter().filter(|e| e.source == "gamebanana" && !files.contains_key(&e.remote_id)).map(|e| e.remote_id.clone()).collect();
    for some in unknown.chunks(4) {
        let asked = some.iter().map(|id| source.get_mod_details(id));
        for (id, page) in some.iter().zip(futures_util::future::join_all(asked).await) {
            let Ok(page) = page else { continue };
            let newest = page.files.iter().filter(|f| crate::library::updates::installable(&f.name)).max_by_key(|f| (f.av_clean, f.added));
            files.extend(newest.map(|f| (id.clone(), f.id.clone())));
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (json, without) = portable::write(&name, &entries, &files, now)?;
    Ok(PortableCode { code: portable::to_code(&json)?, without })
}

async fn store_portable(state: &AppState, p: portable::Portable) -> Result<Imported, String> {
    let id = store_imported(state, p.file).await?;
    // the build is already there; without the choices the player is only asked which file to take
    if let Err(e) = save_choices(state, id, Some(p.files)) {
        eprintln!("file choices of an imported build were not saved: {e}");
    }
    Ok(Imported { id, left_out: p.left_out })
}

/// Import a profile from a share code, ours or an `mp1:` one of Grimoire and Shiv. Same checks as a file: untrusted text, nothing is installed.
#[tauri::command]
pub async fn import_profile_code(state: State<'_, AppState>, code: String) -> Result<Imported, String> {
    use base64::Engine;
    if code.trim().starts_with(portable::CODE_PREFIX) {
        return store_portable(&state, portable::from_code(&code)?).await;
    }
    let body = code.trim().strip_prefix(CODE_PREFIX).or_else(|| code.trim().strip_prefix(LEGACY_CODE_PREFIX)).ok_or("not_a_profile:wrong code")?;
    if body.len() > profiles::MAX_FILE_BYTES * 2 {
        return Err("file_too_large".into());
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body.trim()).map_err(|_| "not_a_profile:bad code".to_string())?;
    let file = profiles::parse_profile_file(&bytes)?;
    Ok(Imported { id: store_imported(&state, file).await?, left_out: LeftOut::default() })
}

async fn store_imported(state: &AppState, file: profiles::ProfileFile) -> Result<i64, String> {
    let pool = &state.db().await?.pool;
    // Keep the imported name unique: "Name", "Name (2)", ...
    for n in 1..=50 {
        let candidate = if n == 1 { file.name.clone() } else { format!("{} ({n})", file.name) };
        match store::create(pool, &candidate, &file.mods).await {
            Ok(id) => return Ok(id),
            Err(e) if store::is_unique_violation(&e) => continue,
            Err(e) => return Err(err(e)),
        }
    }
    Err("name_taken".into())
}

/// Import a profile file. Never installs anything: entries for mods you do not have are listed as missing.
#[tauri::command]
pub async fn import_profile(state: State<'_, AppState>, path: String) -> Result<Imported, String> {
    let meta = tokio::fs::metadata(&path).await.map_err(err)?;
    if meta.len() as usize > profiles::MAX_FILE_BYTES {
        return Err("file_too_large".into());
    }
    let bytes = tokio::fs::read(&path).await.map_err(err)?;
    if portable::is_portable(&bytes) {
        return store_portable(&state, portable::parse(&bytes)?).await;
    }
    let file = profiles::parse_profile_file(&bytes)?;
    Ok(Imported { id: store_imported(&state, file).await?, left_out: LeftOut::default() })
}

const MOVE_MAX_BYTES: u64 = 4 << 20;

/// The "move to another computer" file: only this kind of file is written or read, at the place the player picked.
fn move_file(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("kaemove")) { Ok(p) } else { Err("not_a_move_file".into()) }
}

#[tauri::command]
pub fn move_save(path: String, text: String) -> Result<(), String> {
    std::fs::write(move_file(&path)?, text).map_err(err)
}

#[tauri::command]
pub fn move_read(path: String) -> Result<String, String> {
    let p = move_file(&path)?;
    if std::fs::metadata(&p).map_err(err)?.len() > MOVE_MAX_BYTES {
        return Err("file_too_large".into());
    }
    std::fs::read_to_string(p).map_err(err)
}
