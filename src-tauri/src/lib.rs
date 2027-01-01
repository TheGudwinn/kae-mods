pub mod background;
pub mod commands;
pub mod db;
pub mod error;
pub mod game;
pub mod history;
pub mod install;
pub mod legacy;
pub mod presence;
pub mod library;
pub mod minecraft;
pub mod net;
pub mod profiles;
pub mod queue;
pub mod settings;
pub mod sources;
pub mod steam;

use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// The last `kaemods://` link nobody has read yet.
#[derive(Default)]
struct PendingLink(Mutex<Option<String>>);

#[tauri::command]
fn take_link(pending: tauri::State<'_, PendingLink>) -> Option<String> {
    pending.0.lock().ok()?.take()
}

fn keep_link(app: &tauri::AppHandle, url: String) {
    if let Ok(mut slot) = app.state::<PendingLink>().0.lock() {
        *slot = Some(url);
    }
    let _ = app.emit("deep-link", ());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // data of the earlier builds moves to the new folder before anything opens a file there
    #[cfg(windows)]
    {
        legacy::migrate();
        legacy::use_real_window_dir();
    }
    let net = Arc::new(net::NetService::new(net::config::NetConfig::default()).expect("default net config is valid"));
    let gb = Arc::new(sources::gamebanana::GameBanana::new(net.clone()));

    tauri::Builder::default()
        // first, so that a second start (a link clicked on the site) hands over to the running window
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            background::show(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .manage(PendingLink::default())
        .manage(background::Background::default())
        .on_window_event(background::on_window_event)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // started with Windows: the interface shows the window again if the tray is switched off
            if std::env::args().any(|a| a == background::HIDDEN) {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            // a development build must not take the scheme over from the installed launcher
            #[cfg(all(windows, not(debug_assertions)))]
            if let Err(e) = app.deep_link().register_all() {
                eprintln!("kaemods links are not registered: {e}");
            }
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                if let Some(url) = urls.first() {
                    keep_link(app.handle(), url.to_string());
                }
            }
            let links = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                if let Some(url) = event.urls().first() {
                    keep_link(&links, url.to_string());
                }
            });
            let app_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_dir)?;
            let edition = settings::Edition::from_updater_config(app.config().plugins.0.get("updater"));
            let mut loaded = settings::load(&app_dir.join("settings.json"), edition);
            if let Err(e) = net.update_config(loaded.net.clone()) {
                // A stored proxy that no longer builds must not stop the app from starting.
                eprintln!("saved network settings rejected ({e}); using defaults");
                loaded.net = net::config::NetConfig::default();
            }
            commands::try_on::clear(&app_dir);
            // the launcher was closed during a start without mods
            if let Err(e) = game::vanilla::finish(&app_dir) {
                eprintln!("gameinfo.gi was not put back after a start without mods: {e}");
            }
            app.manage(commands::AppState::new(net.clone(), gb.clone(), app_dir, loaded));
            commands::start_moments(app.handle());
            tauri::async_runtime::spawn(background::watch(app.handle().clone()));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { commands::trim_backups(&handle.state::<commands::AppState>()).await });
            // Warm up the local database in the background so the first install is not delayed.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<commands::AppState>();
                match state.db().await {
                    Ok(db) => {
                        // Nothing is running after a restart: interrupted transfers wait, paused, for the user.
                        if let Err(e) = queue::store::recover(&db.pool).await {
                            eprintln!("queue recovery failed: {e}");
                        }
                        let host = Arc::new(commands::TauriHost::new(handle.clone()));
                        tauri::async_runtime::spawn(queue::run(db.pool.clone(), state.queue.clone(), host));
                    }
                    Err(e) => eprintln!("database failed to start: {e}"),
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::detect_game,
            commands::pack_api,
            commands::squad_api,
            commands::friends_on,
            commands::set_friends_on,
            commands::friends_find,
            commands::friend_chat,
            commands::friends_api,
            commands::pack_draft,
            commands::pack_install,
            take_link,
            commands::account_status,
            commands::account_link,
            commands::account_poll,
            commands::account_logout,
            commands::account_sync,
            commands::set_account_sync,
            commands::sync_library,
            commands::player_matches,
            commands::player_search,
            commands::check_game_path,
            commands::search_mods,
            commands::mod_details,
            commands::list_categories,
            commands::hero_portraits,
            commands::hero_model,
            commands::hero_animations,
            commands::hero_animation,
            commands::recolor_state,
            commands::recolor_save,
            commands::changes_banned,
            commands::ability_colors,
            commands::ability_colors_save,
            commands::ability_sounds,
            commands::ability_sounds_save,
            commands::ability_sound_sample,
            commands::sync_recolors,
            commands::looks_state,
            commands::look_now,
            commands::look_put,
            commands::look_rename,
            commands::look_delete,
            commands::look_code,
            commands::look_read,
            commands::look_party_code,
            commands::look_party_read,
            commands::look_same,
            commands::look_inspect,
            commands::look_wear,
            commands::look_keep,
            commands::look_return,
            commands::city_state,
            commands::city_save,
            commands::own_files,
            commands::own_save,
            commands::creeps_state,
            commands::creeps_save,
            commands::creeps_model,
            commands::creeps_hats,
            commands::creeps_hat,
            commands::second_folder,
            commands::set_second_folder,
            background::set_background,
            background::autostart,
            background::set_autostart,
            commands::enqueue_install,
            commands::list_queue,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::remove_download,
            commands::clear_finished_downloads,
            commands::list_history,
            commands::clear_history,
            commands::pause_all_downloads,
            commands::resume_all_downloads,
            commands::list_installed,
            commands::list_foreign_addons,
            commands::describe_installed,
            commands::set_mod_enabled,
            commands::set_foreign_enabled,
            commands::uninstall_mod,
            commands::last_action,
            commands::undo_last,
            commands::dmm_preview,
            commands::dmm_import,
            commands::crosshair_state,
            commands::crosshair_apply,
            commands::autoexec_read,
            commands::autoexec_write,
            commands::move_save,
            commands::move_read,
            commands::moments_state,
            commands::moments_save,
            commands::moments_install_mod,
            commands::moments_clips,
            commands::moments_open,
            commands::moments_delete,
            commands::moments_open_folder,
            commands::install_local,
            commands::read_picture,
            commands::journal_mark,
            commands::undo_range,
            commands::reveal_addon,
            commands::restore_profile,
            commands::set_active_profile,
            commands::reorder_mods,
            commands::library_stats,
            commands::mod_conflicts,
            commands::check_mod_updates,
            commands::update_mod,
            commands::mod_versions,
            commands::switch_version,
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile_from_current,
            commands::rename_profile,
            commands::delete_profile,
            commands::apply_profile,
            commands::export_profile,
            commands::import_profile,
            commands::profile_code,
            commands::portable_code,
            commands::import_profile_code,
            commands::get_settings,
            commands::save_settings,
            commands::check_game_folder,
            commands::run_diagnostics,
            commands::app_version,
            commands::get_game_prefs,
            commands::save_game_prefs,
            commands::launch_game,
            commands::launch_vanilla,
            commands::verify_game_files,
            commands::game_running,
            commands::run_checks,
            commands::mods_blocked,
            commands::update_foreign,
            commands::scan_compat,
            commands::peek_mod_file,
            commands::try_skin,
            commands::end_try_skin,
            commands::fetch_content,
            commands::translate,
            commands::save_capture,
            commands::hero_clips,
            commands::hero_abilities,
            commands::hero_posters,
            commands::hero_art,
            commands::repair_models,
            commands::keep_original,
            commands::use_game_sounds,
            commands::shared_mods,
            commands::can_undo_repair,
            commands::undo_repair,
            commands::apply_fix,
            commands::perf_state,
            commands::perf_details,
            commands::perf_apply,
            commands::perf_add,
            commands::perf_keep_applied,
            commands::perf_delete,
            commands::perf_fix_foreign,
            commands::check_update,
            commands::is_installed,
            commands::mc_config,
            commands::mc_root,
            commands::mc_set_root,
            commands::mc_save_config,
            commands::mc_game_versions,
            commands::mc_loader_versions,
            commands::mc_instances,
            commands::mc_create_instance,
            commands::mc_update_instance,
            commands::mc_delete_instance,
            commands::mc_prepare,
            commands::mc_launch,
            commands::mc_running,
            commands::mc_stop,
            commands::mc_java,
            commands::mc_search,
            commands::mc_install_project,
            commands::mc_install_modpack,
            commands::mc_export_instance,
            commands::mc_import_pack,
            commands::mc_files,
            commands::mc_file_enabled,
            commands::mc_file_remove,
            commands::mc_open_folder,
            commands::mc_log,
            commands::mc_screenshots,
            commands::mc_check_updates,
            commands::mc_update_file,
            commands::mc_covers,
            commands::mc_set_cover,
            commands::mc_installed,
            commands::mc_project,
            commands::mc_file_meta,
            commands::mc_file_meta_cached,
            commands::mc_system_memory,
            commands::mc_cancel,
            commands::mc_ms_start,
            commands::mc_ms_poll,
            commands::mc_ms_logout,
            commands::mc_clone_instance,
            commands::mc_repair_instance,
            commands::mc_backup_saves,
            commands::mc_check_pack_update,
            commands::mc_update_pack,
            commands::mc_export_code,
            commands::mc_import_code,
            commands::mc_set_cover_url,
            commands::mc_screenshot,
            commands::mc_open_screenshot,
            commands::presence_set,
            commands::presence_available,
            commands::install_update
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(db) = app.state::<commands::AppState>().db.get() {
                    let _ = tauri::async_runtime::block_on(db.shutdown());
                }
            }
        });
}
