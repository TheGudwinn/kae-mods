//! Game launch, performance presets and repair commands.
use super::library::{dirs, game};
use super::{err, AppState};
use crate::game::checks::{self, Finding};
use crate::game::{graphics_sets, perf, ready_sets};
use crate::game::prefs::{self, GamePrefs};
use crate::install::extract::Limits;
use crate::install::installer::Ctx;
use crate::install::journal::Journal;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

fn prefs_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("game_prefs.json")
}

#[tauri::command]
pub fn get_game_prefs(state: State<'_, AppState>) -> GamePrefs {
    prefs::load(&prefs_path(&state))
}

/// Saves the options. The performance variables are written to `autoexec.cfg` when the game is known.
#[tauri::command]
pub async fn save_game_prefs(state: State<'_, AppState>, prefs: GamePrefs) -> Result<GamePrefs, String> {
    prefs.validate().map_err(err)?;
    let _guard = state.busy.lock().await;
    if let Ok(g) = game(&state) {
        let d = dirs(&state);
        let p = prefs.clone();
        tokio::task::spawn_blocking(move || {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            checks::write_performance(&ctx, &p).map(|_| ())
        })
        .await
        .map_err(err)?
        .map_err(err)?;
    }
    prefs::save(&prefs_path(&state), &prefs).map_err(err)?;
    Ok(prefs)
}

/// Starts Deadlock through Steam with the saved launch options.
#[tauri::command(async)]
pub fn launch_game(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    crate::game::vanilla::finish(&state.app_dir)?; // an earlier start without mods must not affect this one
    start_game(&app, &state)
}

/// How long the game may take to appear: Steam can stop to ask something or to download an update.
const VANILLA_WAIT: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// How long after that `gameinfo.gi` stays clean: the game reads it in the first moments of its start.
const VANILLA_HOLD: std::time::Duration = std::time::Duration::from_secs(20);

/// Starts Deadlock once without mods and puts `gameinfo.gi` back when the game is up (or did not come up).
/// `vanilla-ended` then says whether the game was seen.
#[tauri::command]
pub async fn launch_vanilla(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    use crate::game::vanilla;
    if game_running().await {
        return Err("game_running".into());
    }
    let _guard = state.busy.lock().await;
    let g = game(&state)?;
    let changed = vanilla::begin(&state.app_dir, &g.gameinfo)?;
    let args = match start_game(&app, &state) {
        Ok(a) => a,
        Err(e) => {
            vanilla::finish(&state.app_dir)?;
            return Err(e);
        }
    };
    if changed {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let since = std::time::Instant::now();
            let mut seen = false;
            while !seen && since.elapsed() < VANILLA_WAIT {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                seen = game_running().await;
            }
            if seen {
                tokio::time::sleep(VANILLA_HOLD).await;
            }
            let state = app.state::<AppState>();
            if !vanilla::active(&state.app_dir) {
                return; // the ordinary Play was pressed meanwhile and has put the file back
            }
            let mut done = Err(String::new());
            // the file can be held for a moment by the game or an antivirus
            for _ in 0..10 {
                {
                    let _guard = state.busy.lock().await;
                    done = vanilla::finish(&state.app_dir);
                }
                if done.is_ok() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
            let _ = app.emit("vanilla-ended", serde_json::json!({ "started": seen, "restored": done.is_ok() }));
        });
    }
    Ok(args)
}

fn start_game(app: &AppHandle, state: &AppState) -> Result<String, String> {
    let g = game(state)?;
    if !g.root.exists() {
        return Err("game_not_found".into());
    }
    let mut args = prefs::load(&prefs_path(state)).launch_args().map_err(err)?;
    // kills are read from the log, which the game writes only when asked
    if super::moments::load(&state.app_dir).on && !args.iter().any(|a| a == "-condebug") {
        args.push("-condebug".into());
    }
    let url = prefs::steam_url(&args);
    app.opener().open_url(&url, None::<&str>).map_err(err)?;
    Ok(args.join(" "))
}

/// Asks Steam to check the game's files, which brings back what is missing.
#[tauri::command]
pub fn verify_game_files(app: AppHandle) -> Result<(), String> {
    app.opener().open_url("steam://validate/1422450", None::<&str>).map_err(err)
}

/// True while the Deadlock process is running. Used to warn that changes apply only after a restart.
/// Looks at the process list by image name (Deadlock's executable is `project8.exe`); never touches the process.
#[tauri::command]
pub async fn game_running() -> bool {
    process_running(&["project8.exe", "deadlock.exe"]).await
}

/// True while a program with one of these file names (lower case) is running.
pub(super) async fn process_running(names: &'static [&'static str]) -> bool {
    tokio::task::spawn_blocking(move || {
        // only the names are asked for: this runs every few seconds, also while the game is being played
        let mut s = sysinfo::System::new();
        s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
        s.processes().values().any(|p| names.contains(&p.name().to_string_lossy().to_lowercase().as_str()))
    })
    .await
    .unwrap_or(false)
}

#[tauri::command(async)]
pub fn run_checks(state: State<'_, AppState>) -> Result<Vec<Finding>, String> {
    Ok(checks::run_checks(&game(&state)?))
}

/// Whether there is room for more than 99 switched-on files.
#[tauri::command(async)]
pub fn second_folder(state: State<'_, AppState>) -> bool {
    state.game().ok().flatten().is_some_and(|g| crate::install::pak_order::extra_dir(&g.addons_dir).is_dir())
}

#[tauri::command]
pub async fn set_second_folder(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    if game_running().await {
        return Err("game_running".into());
    }
    if crate::game::vanilla::active(&state.app_dir) {
        return Err("vanilla_active".into()); // gameinfo.gi is about to be put back
    }
    let g = game(&state)?;
    let d = dirs(&state);
    if !on {
        let own = super::library::own_mods(&state).await?;
        let (first, d) = (g.clone(), dirs(&state));
        let moves = tokio::task::spawn_blocking(move || {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &first, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            let batch = crate::install::installer::room_batch();
            crate::install::installer::leave_second_folder(&ctx, &batch, &own).map_err(|e| {
                let _ = journal.rollback_batch(&batch);
                if matches!(e, crate::install::error::InstallError::TooManySlots(_)) { "second_folder_in_use".into() } else { err(e) }
            })
        })
        .await
        .map_err(err)??;
        super::library::apply_moves(&state, &moves).await?;
        // a file somebody else put there is not ours to move
        if std::fs::read_dir(crate::install::pak_order::extra_dir(&g.addons_dir)).is_ok_and(|mut f| f.next().is_some()) {
            return Err("second_folder_foreign".into());
        }
    }
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        checks::set_second_folder(&ctx, on).map_err(err)
    })
    .await
    .map_err(err)?
}

/// The reason the switched-on mods would not load, or nothing. Quick: asked at start and before every launch.
#[tauri::command(async)]
pub fn mods_blocked(state: State<'_, AppState>) -> Result<Option<Finding>, String> {
    if crate::game::vanilla::active(&state.app_dir) {
        return Ok(None); // the mods are out on purpose and come back by themselves
    }
    Ok(checks::mods_blocked(&game(&state)?))
}

fn keep_path(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("keep_original.json")
}

fn load_keep(state: &AppState) -> crate::game::compat::Keep {
    std::fs::read(keep_path(state)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Keeps the hero models of these addon files as the author made them (`on`), or lets them be repaired again.
/// Only the choice is written; `repair_models` brings the package in line with it.
#[tauri::command]
pub async fn keep_original(state: State<'_, AppState>, files: Vec<String>, on: bool, part: Option<String>) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    if game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let (path, mut keep) = (keep_path(&state), load_keep(&state));
    tokio::task::spawn_blocking(move || {
        let plain = |n: &str| n.strip_suffix(crate::install::pak_order::DISABLED_SUFFIX).unwrap_or(n).to_string();
        let names: std::collections::HashSet<String> = files.iter().map(|f| plain(f)).collect();
        let addons: Vec<_> = crate::library::scan::scan_addons(&g.addons_dir).map_err(err)?.into_iter().filter(|a| names.contains(&plain(&a.file_name))).collect();
        for m in crate::game::compat::model_marks(&addons) {
            match &part {
                Some(p) if crate::game::compat::PARTS.contains(&p.as_str()) => {
                    // one fix only; «all of them» written earlier becomes the single ones
                    if keep.remove(&m) {
                        keep.extend(crate::game::compat::PARTS.iter().map(|p| format!("{m}#{p}")));
                    }
                    if on {
                        keep.insert(format!("{m}#{p}"));
                    } else {
                        keep.remove(&format!("{m}#{p}"));
                    }
                }
                Some(_) => return Err("unknown part".into()),
                None => {
                    for p in crate::game::compat::PARTS {
                        keep.remove(&format!("{m}#{p}"));
                    }
                    if on {
                        keep.insert(m);
                    } else {
                        keep.remove(&m);
                    }
                }
            }
        }
        crate::install::gameinfo::write_atomic(&path, &serde_json::to_vec(&keep).map_err(err)?).map_err(err)
    })
    .await
    .map_err(err)?
}

/// Looks into the enabled mods for models that may break on the current game version. Changes nothing.
#[tauri::command]
pub async fn scan_compat(state: State<'_, AppState>) -> Result<crate::game::compat::CompatReport, String> {
    let g = game(&state)?;
    let keep = load_keep(&state);
    tokio::task::spawn_blocking(move || -> Result<crate::game::compat::CompatReport, String> {
        let addons = crate::library::scan::scan_addons(&g.addons_dir).map_err(err)?;
        let pkg = g.citadel_dir.join(crate::game::compat::COMPAT_DIR).join(crate::game::compat::PACKAGE_FILE);
        let mut rep = crate::game::compat::scan(&addons, Some(&pkg), Some(&g.citadel_dir.join("pak01_dir.vpk")), &keep);
        let active = std::fs::read_to_string(&g.gameinfo)
            .map(|t| matches!(crate::install::gameinfo::ensure_path_before_addons(&t, crate::game::compat::SEARCH_PATH), crate::install::gameinfo::PatchResult::AlreadyPresent))
            .unwrap_or(true);
        if pkg.exists() && !active {
            rep.findings.push(crate::game::compat::CompatFinding { kind: "package_inactive".into(), severity: "warn", model: pkg.display().to_string(), mods: vec![] });
        }
        // the game was updated after the package was made: its models may have new camera data, so the copies
        // in the package are out of date
        let newer = |a: &std::path::Path, b: &std::path::Path| match (std::fs::metadata(a).and_then(|m| m.modified()), std::fs::metadata(b).and_then(|m| m.modified())) {
            (Ok(x), Ok(y)) => x > y,
            _ => false,
        };
        if pkg.exists() && newer(&g.citadel_dir.join("pak01_dir.vpk"), &pkg) {
            rep.findings.push(crate::game::compat::CompatFinding { kind: "compat_stale".into(), severity: "warn", model: pkg.display().to_string(), mods: vec![] });
        }
        Ok(rep)
    })
    .await
    .map_err(err)?
}

/// The newest repair that has not been taken back.
fn last_repair(entries: &[crate::install::journal::Entry]) -> Option<String> {
    entries.iter().rev().find(|e| !e.rolled_back && e.batch.starts_with("repair-camera-")).map(|e| e.batch.clone())
}

/// Whether there is a repair of the models and texts that can be taken back.
#[tauri::command]
pub async fn can_undo_repair(state: State<'_, AppState>) -> Result<bool, String> {
    let _guard = state.busy.lock().await;
    Ok(last_repair(&Journal::open(&dirs(&state).journal).entries().map_err(err)?).is_some())
}

/// Takes the newest repair back: the package and gameinfo.gi return to what they were before it.
#[tauri::command]
pub async fn undo_repair(state: State<'_, AppState>) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    if game_running().await {
        return Err("game_running".into());
    }
    let path = dirs(&state).journal;
    tokio::task::spawn_blocking(move || {
        let journal = Journal::open(path);
        let batch = last_repair(&journal.entries().map_err(err)?).ok_or("nothing_to_undo")?;
        journal.rollback_batch(&batch).map_err(err)?;
        Ok::<_, String>(())
    })
    .await
    .map_err(err)?
}

/// Uses the game's own sound list instead of the copy this mod file has at `path` (`on`), or the mod's again.
#[tauri::command]
pub async fn use_game_sounds(state: State<'_, AppState>, file: String, path: String, on: bool) -> Result<(), String> {
    let _guard = state.busy.lock().await;
    if game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let (keep_file, mut keep) = (keep_path(&state), load_keep(&state));
    tokio::task::spawn_blocking(move || {
        let addons = crate::library::scan::scan_addons(&g.addons_dir).map_err(err)?;
        let addon = addons.iter().find(|a| a.file_name == file).ok_or("no such mod file")?;
        let data = crate::install::vpk::read_vpk_entries(&addon.path)?;
        let entry = data.entries.iter().find(|e| e.path == path).ok_or("no such file in the mod")?;
        let bytes = crate::install::vpk::read_entry(&addon.path, &data, entry)?;
        let mark = crate::game::overlay::game_mark(&crate::install::journal::content_hash(&bytes));
        if on {
            keep.insert(mark);
        } else {
            keep.remove(&mark);
        }
        crate::install::gameinfo::write_atomic(&keep_file, &serde_json::to_vec(&keep).map_err(err)?).map_err(err)
    })
    .await
    .map_err(err)?
}

/// Repairs the camera data and the movement sounds of hero models (see `compat`). The fixed
/// models go into one separate package in `citadel/guddion_compat`, which `gameinfo.gi` lists before
/// `citadel/addons` so it wins over every mod. The mods themselves are not touched. Journaled.
/// `auto`: nobody asked, the package is only brought up to date: no model is added that is not in it yet.
#[tauri::command]
pub async fn repair_models(state: State<'_, AppState>, auto: bool) -> Result<crate::game::compat::RepairReport, String> {
    use crate::game::compat::{self, COMPAT_DIR, LEGACY_PACKAGE, PACKAGE_FILE, SEARCH_PATH};
    use crate::install::gameinfo::{ensure_compat_path, write_atomic, PatchResult};
    use crate::install::journal::Op;
    let _guard = state.busy.lock().await;
    // the game has the package open and reads it as it goes
    if game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let d = dirs(&state);
    let keep = load_keep(&state);
    tokio::task::spawn_blocking(move || -> Result<compat::RepairReport, String> {
        let addons = crate::library::scan::scan_addons(&g.addons_dir).map_err(err)?;
        let dir = g.citadel_dir.join(COMPAT_DIR);
        let package = dir.join(PACKAGE_FILE);
        let legacy = g.addons_dir.join(LEGACY_PACKAGE);
        let (files, rep) = {
            let known = |p: &std::path::Path| crate::install::vpk::read_vpk_entries(p).map(|d| d.entries.into_iter().map(|e| e.path).collect::<Vec<_>>()).unwrap_or_default();
            let only = auto.then(|| [&package, &legacy].into_iter().flat_map(|p| known(p)).collect());
            compat::repair_models(&g.citadel_dir.join("pak01_dir.vpk"), &addons, only.as_ref(), &keep)?
        };
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        let batch = format!("repair-camera-{}", checks::stamp());

        // nothing to repair: an old package (made from mods that have changed since) must not stay, it would
        // override the real models; the first version's file in addons goes too
        if files.is_empty() {
            for old_file in [&package, &legacy] {
                if old_file.exists() {
                    let old = std::fs::read(old_file).map_err(err)?;
                    let name = old_file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let backup = d.backups.join(format!("{batch}_{name}"));
                    std::fs::create_dir_all(&d.backups).map_err(err)?;
                    write_atomic(&backup, &old).map_err(err)?;
                    journal.record(&batch, Op::DeleteFile { path: old_file.clone(), backup }).map_err(err)?;
                    std::fs::remove_file(old_file).map_err(err)?;
                }
            }
            return Ok(rep);
        }
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        let bytes = crate::install::vpk::build_vpk(&refs);

        // gameinfo.gi first: if it cannot be patched, nothing else is written
        let gi_old = std::fs::read(&g.gameinfo).map_err(err)?;
        let gi_text = String::from_utf8(gi_old.clone()).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())?;
        let gi_new = match ensure_compat_path(&gi_text, SEARCH_PATH) {
            PatchResult::AlreadyPresent => None,
            PatchResult::Patched(t) => Some(t),
            PatchResult::Unrecognized => return Err("gameinfo.gi has a layout this app cannot edit safely".into()),
        };
        if !dir.exists() {
            journal.record(&batch, Op::CreateDir { path: dir.clone() }).map_err(err)?;
            std::fs::create_dir_all(&dir).map_err(err)?;
        }
        if package.exists() {
            let old = std::fs::read(&package).map_err(err)?;
            if old != bytes {
                checks::replace_journaled(&ctx, &batch, &package, &old, &bytes).map_err(err)?;
            } else if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&package) {
                // still right for the current game: mark it as checked now, so it is not taken for out of date
                let _ = f.set_modified(std::time::SystemTime::now());
            }
        } else {
            journal.record(&batch, Op::CreateFile { path: package.clone() }).map_err(err)?;
            write_atomic(&package, &bytes).map_err(err)?;
        }
        if let Some(t) = gi_new {
            checks::replace_journaled(&ctx, &batch, &g.gameinfo, &gi_old, t.as_bytes()).map_err(err)?;
        }
        if legacy.exists() {
            // the first version kept the package in addons; its models are in the new one now
            let old = std::fs::read(&legacy).map_err(err)?;
            let backup = d.backups.join(format!("{batch}_{LEGACY_PACKAGE}"));
            std::fs::create_dir_all(&d.backups).map_err(err)?;
            write_atomic(&backup, &old).map_err(err)?;
            journal.record(&batch, Op::DeleteFile { path: legacy.clone(), backup }).map_err(err)?;
            std::fs::remove_file(&legacy).map_err(err)?;
        }
        Ok(rep)
    })
    .await
    .map_err(err)?
}

#[derive(Serialize)]
pub struct FixResult {
    pub changed: usize,
}

/// Applies one fix. `items` are the files the fix should touch (for `disable`).
#[tauri::command]
pub async fn apply_fix(state: State<'_, AppState>, fix: String, items: Vec<String>) -> Result<FixResult, String> {
    let _guard = state.busy.lock().await;
    let g = game(&state)?;
    let d = dirs(&state);
    tokio::task::spawn_blocking(move || -> Result<FixResult, String> {
        let journal = Journal::open(&d.journal);
        let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
        let changed = match fix.as_str() {
            "patch_gameinfo" => usize::from(!checks::fix_gameinfo(&ctx).map_err(err)?.is_empty()),
            "comment_autoexec" => usize::from(!checks::fix_autoexec_camera(&ctx).map_err(err)?.is_empty()),
            "clean_temp" => checks::clean_temp(&g).map_err(err)?,
            "disable" => checks::disable_addons(&ctx, &items).map_err(err)?,
            _ => return Err("unknown fix".into()),
        };
        Ok(FixResult { changed })
    })
    .await
    .map_err(err)?
}

#[derive(Serialize)]
pub struct PerfPreset {
    pub id: String,
    pub name: String,
    pub settings: usize,
    pub skipped: usize,
}

impl From<&perf::Preset> for PerfPreset {
    fn from(p: &perf::Preset) -> Self {
        Self { id: p.id.clone(), name: p.name.clone(), settings: p.entries.len(), skipped: p.skipped }
    }
}

#[derive(Serialize)]
pub struct PerfState {
    /// Those that come with the launcher.
    pub ready: Vec<PerfPreset>,
    pub presets: Vec<PerfPreset>,
    pub status: perf::PerfStatus,
}

/// One of our configs or one the player added.
fn config(state: &AppState, id: &str) -> Result<perf::Preset, String> {
    ready_sets::get(id).map_or_else(|| graphics_sets::get(&sets_dir(state), id), Ok)
}

/// Where the configs the player added are kept.
fn sets_dir(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("graphics")
}

fn read_gameinfo(g: &crate::steam::locate::GameInstall) -> Result<String, String> {
    String::from_utf8(std::fs::read(&g.gameinfo).map_err(err)?).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())
}

#[tauri::command(async)]
pub fn perf_state(state: State<'_, AppState>) -> Result<PerfState, String> {
    let g = game(&state)?;
    let text = read_gameinfo(&g)?;
    let presets = graphics_sets::list(&sets_dir(&state)).iter().map(PerfPreset::from).collect();
    let ready = ready_sets::list().iter().map(PerfPreset::from).collect();
    Ok(PerfState { ready, presets, status: perf::status(&text) })
}

#[tauri::command(async)]
pub fn perf_details(state: State<'_, AppState>, id: String) -> Result<Vec<(String, String)>, String> {
    config(&state, &id).map(|p| p.entries)
}

/// Adds a config from a file the player picked, or from pasted text.
#[tauri::command(async)]
pub fn perf_add(state: State<'_, AppState>, name: String, text: Option<String>, path: Option<String>) -> Result<PerfPreset, String> {
    let (text, stem) = match (text, path) {
        (Some(t), _) => (t, String::new()),
        (None, Some(p)) => {
            let p = std::path::PathBuf::from(p);
            if std::fs::metadata(&p).map_err(err)?.len() > graphics_sets::MAX_TEXT as u64 {
                return Err("config_too_big".into());
            }
            let text = String::from_utf8(std::fs::read(&p).map_err(err)?).map_err(|_| "config_not_text".to_string())?;
            (text, p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
        }
        _ => return Err("config_empty".into()),
    };
    if text.len() > graphics_sets::MAX_TEXT {
        return Err("config_too_big".into());
    }
    let name = if name.trim().is_empty() { stem } else { name };
    graphics_sets::add(&sets_dir(&state), &name, graphics_sets::parse(&text)).map(|p| PerfPreset::from(&p))
}

/// Keeps the config that is applied now: it may come from a version that brought its own configs.
#[tauri::command(async)]
pub fn perf_keep_applied(state: State<'_, AppState>) -> Result<PerfPreset, String> {
    let text = read_gameinfo(&game(&state)?)?;
    let name = perf::status(&text).name.unwrap_or_else(|| "Config".into());
    let lines: String = perf::applied_entries(&text).iter().map(|(k, v)| format!("\"{k}\" \"{v}\"\n")).collect();
    graphics_sets::add(&sets_dir(&state), &name, graphics_sets::parse(&lines)).map(|p| PerfPreset::from(&p))
}

/// Deletes an added config. When it is applied, the game keeps its values until it is turned off.
#[tauri::command(async)]
pub fn perf_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    graphics_sets::remove(&sets_dir(&state), &id)
}

/// Apply a config (`id`) or take the applied one out (`None`). Undo restores gameinfo.gi from the backup.
#[tauri::command]
pub async fn perf_apply(state: State<'_, AppState>, id: Option<String>) -> Result<perf::PerfStatus, String> {
    let _guard = state.busy.lock().await;
    let g = game(&state)?;
    let d = dirs(&state);
    let set = id.map(|id| config(&state, &id)).transpose()?;
    tokio::task::spawn_blocking(move || -> Result<perf::PerfStatus, String> {
        let old = std::fs::read(&g.gameinfo).map_err(err)?;
        let text = String::from_utf8(old.clone()).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())?;
        let new = match &set {
            Some(set) => perf::apply(&text, set).map_err(err)?,
            None => perf::remove(&text),
        };
        if new != text {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            let batch = format!("performance-gi-{}", checks::stamp());
            checks::replace_journaled(&ctx, &batch, &g.gameinfo, &old, new.as_bytes()).map_err(err)?;
        }
        Ok(perf::status(&new))
    })
    .await
    .map_err(err)?
}

/// Takes another manager's performance overlay out of gameinfo.gi. The file is backed up and the change is journaled like every other edit.
#[tauri::command]
pub async fn perf_fix_foreign(state: State<'_, AppState>) -> Result<perf::PerfStatus, String> {
    let _guard = state.busy.lock().await;
    let g = game(&state)?;
    let d = dirs(&state);
    tokio::task::spawn_blocking(move || -> Result<perf::PerfStatus, String> {
        let old = std::fs::read(&g.gameinfo).map_err(err)?;
        let text = String::from_utf8(old.clone()).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())?;
        let new = perf::remove_foreign(&text).map_err(err)?;
        if new != text {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            let batch = format!("performance-gi-{}", checks::stamp());
            checks::replace_journaled(&ctx, &batch, &g.gameinfo, &old, new.as_bytes()).map_err(err)?;
        }
        Ok(perf::status(&new))
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    /// The test itself is a running program with a known name.
    #[tokio::test]
    async fn finds_a_running_program_by_name() {
        let exe = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        let names: &'static [&'static str] = Box::leak(Box::new([&*exe.leak()]));
        assert!(super::process_running(names).await);
        assert!(!super::process_running(&["no-such-program-here.exe"]).await);
    }
}
