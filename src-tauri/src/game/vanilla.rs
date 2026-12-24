//! One start of the game without mods. The mods stay where they are: their folders are taken out of
//! `gameinfo.gi`, which the game reads once while it starts, and the file is put back right after.
//!
//! The original text is saved in the launcher's own folder before the game's file is touched, so whatever
//! happens in between (a crash, a closed launcher) the next start of the launcher puts it back.
use crate::game::compat::SEARCH_PATH;
use crate::install::gameinfo::{ensure_addons_path, ensure_compat_path, without_mod_folders, write_atomic, PatchResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Saved {
    gameinfo: PathBuf,
    original: String,
    vanilla: String,
}

fn file(app_dir: &Path) -> PathBuf {
    app_dir.join("vanilla_start.json")
}

pub fn active(app_dir: &Path) -> bool {
    file(app_dir).exists()
}

/// Takes the mod folders out of `gameinfo.gi`. `false`: there were none, so the game starts clean as it is.
pub fn begin(app_dir: &Path, gameinfo: &Path) -> Result<bool, String> {
    finish(app_dir)?;
    let original = std::fs::read_to_string(gameinfo).map_err(|e| e.to_string())?;
    let vanilla = match without_mod_folders(&original) {
        PatchResult::Patched(t) => t,
        PatchResult::AlreadyPresent => return Ok(false),
        PatchResult::Unrecognized => return Err("gameinfo_unrecognized".into()),
    };
    let saved = Saved { gameinfo: gameinfo.to_path_buf(), original, vanilla };
    write_atomic(&file(app_dir), &serde_json::to_vec(&saved).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Err(e) = write_atomic(gameinfo, saved.vanilla.as_bytes()) {
        let _ = std::fs::remove_file(file(app_dir));
        return Err(e.to_string());
    }
    Ok(true)
}

/// Puts the saved file back. Safe to call at any time; without a saved file it does nothing.
pub fn finish(app_dir: &Path) -> Result<(), String> {
    let path = file(app_dir);
    let raw = match std::fs::read(&path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    if let Ok(saved) = serde_json::from_slice::<Saved>(&raw) {
        match std::fs::read_to_string(&saved.gameinfo) {
            Ok(now) => {
                if let Some(text) = restored(&now, &saved) {
                    write_atomic(&saved.gameinfo, text.as_bytes()).map_err(|e| e.to_string())?;
                }
            }
            // the game was removed or moved: there is nothing to put back
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// The text to write, or nothing when somebody else (a game update, another manager) changed the file meanwhile:
/// their version is newer than the saved one.
fn restored(now: &str, saved: &Saved) -> Option<String> {
    if now == saved.vanilla {
        return Some(saved.original.clone());
    }
    // a mod installed or cameras repaired from the launcher in the meantime: the same edit goes onto the original
    if matches!(ensure_addons_path(&saved.vanilla), PatchResult::Patched(t) if t == now) {
        return Some(match ensure_addons_path(&saved.original) {
            PatchResult::Patched(t) => t,
            _ => saved.original.clone(),
        });
    }
    if matches!(ensure_compat_path(&saved.vanilla, SEARCH_PATH), PatchResult::Patched(t) if t == now) {
        return Some(match ensure_compat_path(&saved.original, SEARCH_PATH) {
            PatchResult::Patched(t) => t,
            _ => saved.original.clone(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "GameInfo\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\tGame citadel/guddion_compat // guddion-compat\r\n\t\t\tGame\tcitadel/addons2/profile_1\r\n\t\t\tGame \"citadel\\addons\"\r\n\t\t\tMod citadel\r\n\t\t\tWrite citadel\r\n\t\t\tGame citadel\r\n\t\t\tGame core\r\n\t\t}\r\n\t}\r\n}\r\n";

    fn setup(text: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let (app, gi) = (d.path().join("app"), d.path().join("gameinfo.gi"));
        std::fs::create_dir(&app).unwrap();
        std::fs::write(&gi, text).unwrap();
        (d, app, gi)
    }

    #[test]
    fn mods_are_out_for_one_start_and_the_file_comes_back_byte_for_byte() {
        let (_d, app, gi) = setup(INFO);
        assert!(begin(&app, &gi).unwrap() && active(&app));
        let clean = std::fs::read_to_string(&gi).unwrap();
        assert!(!clean.contains("addons") && !clean.contains("compat"), "{clean}");
        assert!(clean.contains("\t\t\tGame citadel\r\n\t\t\tGame core\r\n"));
        finish(&app).unwrap();
        assert_eq!(std::fs::read_to_string(&gi).unwrap(), INFO);
        assert!(!active(&app));
        finish(&app).unwrap(); // nothing left to do
    }

    #[test]
    fn a_second_start_does_not_save_the_clean_file_as_the_original() {
        let (_d, app, gi) = setup(INFO);
        begin(&app, &gi).unwrap();
        begin(&app, &gi).unwrap();
        finish(&app).unwrap();
        assert_eq!(std::fs::read_to_string(&gi).unwrap(), INFO);
    }

    #[test]
    fn a_file_changed_by_a_game_update_is_left_alone() {
        let (_d, app, gi) = setup(INFO);
        begin(&app, &gi).unwrap();
        std::fs::write(&gi, "new stock file").unwrap();
        finish(&app).unwrap();
        assert_eq!(std::fs::read_to_string(&gi).unwrap(), "new stock file");
        assert!(!active(&app));
    }

    #[test]
    fn installing_a_mod_meanwhile_does_not_lose_the_other_folders() {
        let (_d, app, gi) = setup(INFO);
        begin(&app, &gi).unwrap();
        let PatchResult::Patched(t) = ensure_addons_path(&std::fs::read_to_string(&gi).unwrap()) else { panic!() };
        std::fs::write(&gi, t).unwrap();
        finish(&app).unwrap();
        assert_eq!(std::fs::read_to_string(&gi).unwrap(), INFO);
    }

    #[test]
    fn without_mod_folders_nothing_is_touched() {
        let stock = "GameInfo\n{\n\tSearchPaths\n\t{\n\t\tGame citadel\n\t\tGame core\n\t}\n}\n";
        let (_d, app, gi) = setup(stock);
        assert!(!begin(&app, &gi).unwrap() && !active(&app));
        std::fs::write(&gi, "not a gameinfo").unwrap();
        assert!(begin(&app, &gi).is_err() && !active(&app));
        assert_eq!(std::fs::read_to_string(&gi).unwrap(), "not a gameinfo");
    }
}
