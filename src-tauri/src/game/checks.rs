//! Checks for the usual reasons a modded game misbehaves (mods ignored, broken camera, leftovers) and
//! the fixes for them. Every change to a game file is journaled with a backup, so it can be undone.
use super::prefs::{apply_block, GamePrefs, BLOCK_END, BLOCK_START};
use crate::install::error::InstallError;
use crate::install::foreign::toggle_foreign;
use crate::install::gameinfo::{ensure_addons_path, ensure_extra_path, ensure_pinned, without_extra_path, write_atomic, PatchResult};
use crate::install::installer::{set_enabled, Ctx};
use crate::install::journal::{content_hash, ensure_within, Op};
use crate::install::pak_order::{extra_dir, is_ours, names_in, EXTRA_SEARCH_PATH};
use crate::library::scan::{scan_addons, ExistingAddon};
use crate::steam::locate::GameInstall;
use kae_source2::{kv3::Kv, vpk_extract::VpkArchive};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Finding {
    /// Stable name the interface translates.
    pub kind: String,
    /// `error`, `warn` or `info`.
    pub severity: &'static str,
    /// Addon files or lines the finding is about.
    pub items: Vec<String>,
    /// Fix the interface can offer: `patch_gameinfo`, `disable`, `clean_temp`, `comment_autoexec`.
    pub fix: Option<&'static str>,
}

fn finding(kind: &str, severity: &'static str, items: Vec<String>, fix: Option<&'static str>) -> Finding {
    Finding { kind: kind.into(), severity, items, fix }
}

pub fn autoexec_path(game: &GameInstall) -> PathBuf {
    game.citadel_dir.join("cfg").join("autoexec.cfg")
}

/// A console variable that changes the camera or field of view.
fn is_camera_cvar(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("//") {
        return false;
    }
    let word = t.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let word = word.trim_start_matches('+');
    word.starts_with("cam_") || word.starts_with("fov") || word.starts_with("cl_fov") || word.starts_with("camera")
}

/// A path inside a mod that replaces camera behaviour.
fn is_camera_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("camera") || p.contains("/cam_") || p.ends_with(".vcam")
}

/// The entries of a compiled table: heroes, abilities and the like.
fn table_keys(archive: &VpkArchive, path: &str) -> Option<BTreeSet<String>> {
    let res = kae_source2::Resource::parse(archive.read_file(path).ok()?).ok()?;
    match kae_source2::kv3::parse(res.section_bytes("DATA")?).ok()? {
        Kv::Map(m) => Some(m.into_keys().collect()),
        _ => None,
    }
}

/// Mods that are on and replace a whole table of the game with a copy that lacks some of its entries: it was made
/// before an update, and everything Valve has added since is gone while the mod is on.
fn old_game_data(game: &GameInstall, addons: &[ExistingAddon]) -> Vec<String> {
    let is_table = |p: &str| p.starts_with("scripts/") && p.ends_with(".vdata_c");
    let carriers: Vec<(&ExistingAddon, Vec<&str>)> = addons
        .iter()
        .filter(|a| !a.disabled)
        .map(|a| (a, a.entries.iter().flatten().map(|f| f.path.as_str()).filter(|p| is_table(p)).collect::<Vec<_>>()))
        .filter(|(_, tables)| !tables.is_empty())
        .collect();
    if carriers.is_empty() {
        return Vec::new();
    }
    let Ok(base) = VpkArchive::open(&game.citadel_dir.join("pak01_dir.vpk")) else { return Vec::new() };
    let mut of_game: BTreeMap<&str, Option<BTreeSet<String>>> = BTreeMap::new();
    let mut out = Vec::new();
    for (addon, tables) in carriers {
        let Ok(own) = VpkArchive::open(&addon.path) else { continue };
        let old = tables.into_iter().any(|t| {
            let now = of_game.entry(t).or_insert_with(|| table_keys(&base, t));
            // a table that cannot be read is not called old
            matches!((now, table_keys(&own, t)), (Some(now), Some(had)) if !now.is_subset(&had))
        });
        if old {
            out.push(addon.file_name.clone());
        }
    }
    out
}

fn temp_files(addons: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(addons) else { return Vec::new() };
    let mut v: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".part") || n.ends_with(".tmp") || n.contains(".tmp."))
        .collect();
    v.sort();
    v
}

/// What is wrong with `gameinfo.gi`, if anything.
fn gameinfo_finding(game: &GameInstall) -> Option<Finding> {
    let Some(text) = std::fs::read(&game.gameinfo).ok().and_then(|b| String::from_utf8(b).ok()) else {
        return Some(finding("gameinfo_unreadable", "error", vec![], None));
    };
    if extra_dir(&game.addons_dir).is_dir() && matches!(ensure_extra_path(&text, EXTRA_SEARCH_PATH), PatchResult::Patched(_)) {
        return Some(finding("gameinfo_unpatched", "error", vec![], Some("patch_gameinfo")));
    }
    match ensure_addons_path(&text) {
        // the addons path is there; a folder listed before `Game citadel` must not become the game's own folder
        PatchResult::AlreadyPresent => matches!(ensure_pinned(&text), PatchResult::Patched(_)).then(|| finding("gameinfo_unpinned", "error", vec![], Some("patch_gameinfo"))),
        PatchResult::Patched(_) => Some(finding("gameinfo_unpatched", "error", vec![], Some("patch_gameinfo"))),
        PatchResult::Unrecognized => Some(finding("gameinfo_unrecognized", "error", vec![], None)),
    }
}

/// The quick check made at start and before every launch: will the game load the mods that are switched on?
/// A game patch can put back the original `gameinfo.gi`. Reads names only, never the mods, and changes nothing.
/// Without a switched-on mod there is nothing to lose, so nothing is reported.
pub fn mods_blocked(game: &GameInstall) -> Option<Finding> {
    let any_on = names_in(&game.addons_dir).ok()?.into_iter().any(|name| {
        name.ends_with("_dir.vpk") && (is_ours(&name) || crate::library::foreign_id::is_loaded_name(&name))
    });
    if any_on {
        gameinfo_finding(game)
    } else {
        None
    }
}

pub fn run_checks(game: &GameInstall) -> Vec<Finding> {
    let mut out: Vec<Finding> = gameinfo_finding(game).into_iter().collect();

    let addons = scan_addons(&game.addons_dir).unwrap_or_default();
    let broken: Vec<String> = addons.iter().filter(|a| a.entries.is_err()).map(|a| a.file_name.clone()).collect();
    if !broken.is_empty() {
        out.push(finding("broken_vpk", "warn", broken, Some("disable")));
    }

    let camera: Vec<String> = addons
        .iter()
        .filter(|a| !a.disabled)
        .filter(|a| a.entries.as_ref().map(|e| e.iter().any(|f| is_camera_path(&f.path))).unwrap_or(false))
        .map(|a| a.file_name.clone())
        .collect();
    if !camera.is_empty() {
        out.push(finding("camera_mod", "warn", camera, Some("disable")));
    }

    let old = old_game_data(game, &addons);
    if !old.is_empty() {
        out.push(finding("old_game_data", "warn", old, Some("disable")));
    }

    if let Ok(text) = std::fs::read_to_string(autoexec_path(game)) {
        let lines: Vec<String> = managed_free(&text).lines().filter(|l| is_camera_cvar(l)).map(|l| l.trim().to_string()).collect();
        if !lines.is_empty() {
            out.push(finding("autoexec_camera", "warn", lines, Some("comment_autoexec")));
        }
    }

    let temp = temp_files(&game.addons_dir);
    if !temp.is_empty() {
        out.push(finding("temp_files", "info", temp, Some("clean_temp")));
    }

    let disabled_ours = addons.iter().filter(|a| a.ours && a.disabled).count();
    if disabled_ours > 0 && addons.iter().all(|a| a.disabled) {
        out.push(finding("all_off", "info", vec![], None));
    }
    out
}

/// The text without our own managed block (its lines are not the user's).
fn managed_free(text: &str) -> String {
    apply_block(text, None)
}

pub(crate) fn stamp() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Replace `path` with `new`, keeping a verified backup and a journal entry for undo.
pub(crate) fn replace_journaled(ctx: &Ctx, batch: &str, path: &Path, old: &[u8], new: &[u8]) -> Result<(), InstallError> {
    std::fs::create_dir_all(ctx.backups)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut backup = ctx.backups.join(format!("{batch}_{name}"));
    // two files of the same name in one batch must not share a backup
    for n in 2.. {
        if !backup.exists() {
            break;
        }
        backup = ctx.backups.join(format!("{batch}_{n}_{name}"));
    }
    write_atomic(&backup, old)?;
    if std::fs::read(&backup)? != old {
        return Err(InstallError::Journal("backup does not match the original".into()));
    }
    ctx.journal.record(batch, Op::ReplaceFile { path: path.to_path_buf(), backup, written: Some(content_hash(new)) })?;
    write_atomic(path, new)?;
    Ok(())
}

pub fn fix_gameinfo(ctx: &Ctx) -> Result<String, InstallError> {
    let batch = format!("fix-gameinfo-{}", stamp());
    let bytes = std::fs::read(&ctx.game.gameinfo)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| InstallError::GameinfoUnrecognized)?;
    let step = |t: String, r: PatchResult| match r {
        PatchResult::Patched(new) => Ok(new),
        PatchResult::AlreadyPresent => Ok(t),
        PatchResult::Unrecognized => Err(InstallError::GameinfoUnrecognized),
    };
    let mut new = step(text.clone(), ensure_addons_path(&text))?;
    if extra_dir(&ctx.game.addons_dir).is_dir() {
        let r = ensure_extra_path(&new, EXTRA_SEARCH_PATH);
        new = step(new, r)?;
    }
    if let PatchResult::Patched(t) = ensure_pinned(&new) {
        new = t;
    }
    if new == text {
        return Ok(String::new());
    }
    if ensure_addons_path(&new) != PatchResult::AlreadyPresent {
        return Err(InstallError::GameinfoUnrecognized);
    }
    replace_journaled(ctx, &batch, &ctx.game.gameinfo, &bytes, new.as_bytes())?;
    Ok(batch)
}

/// Makes the second mods folder and lists it in `gameinfo.gi`, or takes both away again. It can go only while empty.
pub fn set_second_folder(ctx: &Ctx, on: bool) -> Result<(), InstallError> {
    let dir = extra_dir(&ctx.game.addons_dir);
    if on {
        let made = !dir.is_dir();
        std::fs::create_dir_all(&dir)?;
        return fix_gameinfo(ctx).map(|_| ()).inspect_err(|_| {
            if made {
                let _ = std::fs::remove_dir(&dir);
            }
        });
    }
    if !dir.is_dir() {
        return Ok(());
    }
    std::fs::remove_dir(&dir)?; // fails, and changes nothing, while there is a file in it
    let bytes = std::fs::read(&ctx.game.gameinfo)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| InstallError::GameinfoUnrecognized)?;
    let new = without_extra_path(&text, EXTRA_SEARCH_PATH);
    if new != text {
        replace_journaled(ctx, &format!("fix-gameinfo-{}", stamp()), &ctx.game.gameinfo, &bytes, new.as_bytes())?;
    }
    Ok(())
}

/// Comment out camera / field-of-view lines in `autoexec.cfg`.
pub fn fix_autoexec_camera(ctx: &Ctx) -> Result<String, InstallError> {
    let path = autoexec_path(ctx.game);
    let batch = format!("fix-autoexec-{}", stamp());
    let bytes = std::fs::read(&path)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| InstallError::GameinfoUnrecognized)?;
    let mut in_block = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with(BLOCK_START) {
            in_block = true;
        }
        if !in_block && is_camera_cvar(line) {
            out.push_str("// (disabled by Guddion) ");
        }
        if t.starts_with(BLOCK_END) {
            in_block = false;
        }
        out.push_str(line);
    }
    if out == text {
        return Ok(String::new());
    }
    replace_journaled(ctx, &batch, &path, &bytes, out.as_bytes())?;
    Ok(batch)
}

/// Write (or remove) the performance block of `autoexec.cfg` for `prefs`.
pub fn write_performance(ctx: &Ctx, prefs: &GamePrefs) -> Result<Option<String>, InstallError> {
    let path = autoexec_path(ctx.game);
    let batch = format!("performance-{}", stamp());
    let block = prefs.autoexec_block();
    match std::fs::read(&path) {
        Ok(bytes) => {
            let text = String::from_utf8(bytes.clone()).map_err(|_| InstallError::GameinfoUnrecognized)?;
            let new = apply_block(&text, block.as_deref());
            if new == text {
                return Ok(None);
            }
            replace_journaled(ctx, &batch, &path, &bytes, new.as_bytes())?;
            Ok(Some(batch))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let Some(b) = block else { return Ok(None) };
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            ctx.journal.record(&batch, Op::CreateFile { path: path.clone() })?;
            write_atomic(&path, b.as_bytes())?;
            Ok(Some(batch))
        }
        Err(e) => Err(e.into()),
    }
}

/// The player's own part of `autoexec.cfg` (without the block of the performance page), lines ending in `\n`.
pub fn read_autoexec(game: &GameInstall) -> Result<String, InstallError> {
    match std::fs::read(autoexec_path(game)) {
        Ok(bytes) => Ok(apply_block(&String::from_utf8(bytes).map_err(|_| not_utf8())?, None).replace("\r\n", "\n")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

fn not_utf8() -> InstallError {
    InstallError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, "autoexec_not_utf8"))
}

/// Replaces the player's own part and keeps the managed block, which moves to the end.
pub fn write_autoexec(ctx: &Ctx, text: &str) -> Result<(), InstallError> {
    let path = autoexec_path(ctx.game);
    let batch = format!("autoexec-{}", stamp());
    let own = apply_block(&text.replace("\r\n", "\n"), None);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let old = String::from_utf8(bytes.clone()).map_err(|_| not_utf8())?;
            let flat = old.replace("\r\n", "\n");
            let block = match (flat.find(BLOCK_START), flat.find(BLOCK_END)) {
                (Some(s), Some(e)) if e > s => Some(format!("{}\n", &flat[s..e + BLOCK_END.len()])),
                _ => None,
            };
            let mut new = apply_block(&own, block.as_deref());
            if old.contains("\r\n") {
                new = new.replace('\n', "\r\n");
            }
            if new != old {
                replace_journaled(ctx, &batch, &path, &bytes, new.as_bytes())?;
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if own.trim().is_empty() {
                return Ok(());
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            ctx.journal.record(&batch, Op::CreateFile { path: path.clone() })?;
            write_atomic(&path, own.as_bytes())?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

/// Switch addon files off: ours get the `.disabled` suffix, other managers' files follow their convention.
pub fn disable_addons(ctx: &Ctx, files: &[String]) -> Result<usize, InstallError> {
    let mut n = 0;
    let mut foreign: Vec<String> = Vec::new();
    for f in files {
        ensure_within(&ctx.game.addons_dir, &ctx.game.addons_dir.join(f))?;
        if is_ours(f) {
            if !set_enabled(ctx, f, false)?.is_empty() {
                n += 1;
            }
        } else {
            foreign.push(f.clone());
        }
    }
    if !foreign.is_empty() {
        toggle_foreign(ctx, None, &foreign, false)?;
        n += foreign.len();
    }
    Ok(n)
}

/// Delete download leftovers from the addons folder. Only the app's own temporary names are touched.
pub fn clean_temp(game: &GameInstall) -> std::io::Result<usize> {
    let mut n = 0;
    for name in temp_files(&game.addons_dir) {
        std::fs::remove_file(game.addons_dir.join(name))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::extract::Limits;
    use crate::install::journal::Journal;

    #[test]
    fn camera_cvars() {
        assert!(is_camera_cvar("cam_idealdist 200"));
        assert!(is_camera_cvar("  fov_desired 110"));
        assert!(is_camera_cvar("+cl_fov 90"));
        assert!(!is_camera_cvar("// fov 90"));
        assert!(!is_camera_cvar("fps_max 144"));
        assert!(!is_camera_cvar("bind f fov_x"));
    }

    #[test]
    fn camera_paths() {
        assert!(is_camera_path("scripts/camera/default.vdata"));
        assert!(is_camera_path("panorama/images/x.vcam"));
        assert!(!is_camera_path("models/heroes/abrams/abrams.vmdl_c"));
    }

    #[test]
    fn own_autoexec_text_keeps_the_managed_block() {
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        let journal = Journal::open(tmp.path().join("j.jsonl"));
        let (staging, backups) = (tmp.path().join("s"), tmp.path().join("b"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        assert_eq!(read_autoexec(&game).unwrap(), "");
        write_autoexec(&ctx, "").unwrap();
        assert!(!autoexec_path(&game).exists(), "nothing to write, nothing created");
        write_autoexec(&ctx, "snd_gain 1").unwrap();
        write_performance(&ctx, &GamePrefs { fps_max: 144, ..Default::default() }).unwrap();
        write_autoexec(&ctx, "cl_showfps 1\n").unwrap();
        let text = std::fs::read_to_string(autoexec_path(&game)).unwrap();
        assert!(text.starts_with("cl_showfps 1\n") && text.contains("fps_max 144") && !text.contains("snd_gain"));
        assert_eq!(read_autoexec(&game).unwrap(), "cl_showfps 1\n");
        // Windows line endings are kept
        std::fs::write(autoexec_path(&game), "a 1\r\nb 2\r\n").unwrap();
        write_autoexec(&ctx, "a 1\nb 3\n").unwrap();
        assert_eq!(std::fs::read_to_string(autoexec_path(&game)).unwrap(), "a 1\r\nb 3\r\n");
    }

    #[test]
    fn the_second_folder_gives_room_and_can_be_left() {
        use crate::install::installer::{leave_second_folder, seat, toggle_mod};
        use crate::install::pak_order::{addon_name, disabled_name, max_slots, parked_name, slot_of};
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        let journal = Journal::open(tmp.path().join("j.jsonl"));
        let (staging, backups) = (tmp.path().join("s"), tmp.path().join("b"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        let addons = &game.addons_dir;
        for s in 1..=99 {
            std::fs::write(addons.join(addon_name(0, s)), b"x").unwrap();
        }
        let parked = parked_name(7, "pak05_dir.vpk");
        std::fs::write(addons.join(disabled_name(&parked)), b"seven").unwrap();
        let own = vec![(7, vec![parked])];
        assert!(matches!(seat(&ctx, "room-0-1", &own, &[7]), Err(InstallError::TooManySlots(99))));

        fix_gameinfo(&ctx).unwrap();
        let before = std::fs::read_to_string(&game.gameinfo).unwrap();
        set_second_folder(&ctx, true).unwrap();
        assert!(gameinfo_finding(&game).is_none() && max_slots(addons) == 198);
        // a game patch takes both lines out: one fix puts both back
        std::fs::write(&game.gameinfo, before.lines().filter(|l| !l.contains("addons")).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        assert_eq!(gameinfo_finding(&game).unwrap().fix, Some("patch_gameinfo"));
        fix_gameinfo(&ctx).unwrap();
        assert!(gameinfo_finding(&game).is_none());

        let moves = seat(&ctx, "room-0-2", &own, &[7]).unwrap();
        let name = moves[0].1.clone();
        assert_eq!(slot_of(&name), Some(100));
        let own = vec![(7, vec![name.clone()])];
        let batch = toggle_mod(&ctx, 7, &own[0].1, true).unwrap();
        assert_eq!(std::fs::read(game.citadel_dir.join("kae_addons2/pak01_dir.vpk")).unwrap(), b"seven");
        let seen = scan_addons(addons).unwrap();
        assert_eq!((seen.len(), seen[99].file_name.as_str()), (100, name.as_str()));
        journal.rollback_batch(&batch).unwrap();
        toggle_mod(&ctx, 7, &own[0].1, true).unwrap();

        assert!(set_second_folder(&ctx, false).is_err(), "not while a mod is in it");
        assert!(matches!(leave_second_folder(&ctx, "room-0-3", &own), Err(InstallError::TooManySlots(99))));
        std::fs::remove_file(addons.join("pak40_dir.vpk")).unwrap();
        let back = leave_second_folder(&ctx, "room-0-4", &own).unwrap();
        assert_eq!(back, [(name, "pak40_dir.vpk".to_string())]);
        set_second_folder(&ctx, false).unwrap();
        assert!(!game.citadel_dir.join("kae_addons2").exists() && max_slots(addons) == 99);
        assert!(!std::fs::read_to_string(&game.gameinfo).unwrap().contains("kae_addons2"));
        // undoing the move brings the folder back, and the check asks for its line again
        journal.rollback_batch("room-0-4").unwrap();
        assert_eq!(gameinfo_finding(&game).unwrap().fix, Some("patch_gameinfo"));
    }

    fn fake_game(dir: &Path) -> GameInstall {
        let citadel = dir.join("game").join("citadel");
        std::fs::create_dir_all(citadel.join("cfg")).unwrap();
        std::fs::create_dir_all(citadel.join("addons")).unwrap();
        std::fs::write(
            citadel.join("gameinfo.gi"),
            "\"GameInfo\"
{
	FileSystem
	{
		SearchPaths
		{
			Game	citadel
		}
	}
}
",
        )
        .unwrap();
        GameInstall { root: dir.to_path_buf(), citadel_dir: citadel.clone(), addons_dir: citadel.join("addons"), gameinfo: citadel.join("gameinfo.gi"), build_id: None }
    }

    #[test]
    fn finds_and_fixes_the_usual_problems() {
        use crate::install::extract::Limits;
        use crate::install::journal::Journal;
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        std::fs::write(autoexec_path(&game), "bind x jump
cam_idealdist 300
").unwrap();
        std::fs::write(game.addons_dir.join("x.vpk.part"), b"half").unwrap();

        let kinds = |g: &GameInstall| run_checks(g).into_iter().map(|f| f.kind).collect::<Vec<_>>();
        let k = kinds(&game);
        assert!(k.contains(&"gameinfo_unpatched".to_string()) && k.contains(&"autoexec_camera".to_string()) && k.contains(&"temp_files".to_string()), "{k:?}");

        let journal = Journal::open(tmp.path().join("journal.jsonl"));
        let (staging, backups) = (tmp.path().join("staging"), tmp.path().join("backups"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        fix_gameinfo(&ctx).unwrap();
        fix_autoexec_camera(&ctx).unwrap();
        assert_eq!(clean_temp(&game).unwrap(), 1);
        assert!(kinds(&game).is_empty(), "{:?}", kinds(&game));
        let ae = std::fs::read_to_string(autoexec_path(&game)).unwrap();
        assert!(ae.contains("bind x jump
") && ae.contains("// (disabled by Guddion) cam_idealdist 300"), "{ae:?}");

        // The journal can undo what the fixes changed.
        let batches: Vec<String> = journal.entries().unwrap().into_iter().map(|e| e.batch).collect();
        for b in batches.iter().rev() {
            journal.rollback_batch(b).unwrap();
        }
        assert!(kinds(&game).contains(&"gameinfo_unpatched".to_string()));
    }

    #[test]
    fn a_patch_that_resets_gameinfo_is_noticed_only_with_mods_on() {
        use crate::install::extract::Limits;
        use crate::install::journal::Journal;
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        let original = std::fs::read(&game.gameinfo).unwrap();
        let addon = |n: &str| game.addons_dir.join(n);

        assert_eq!(mods_blocked(&game), None, "no mods");
        std::fs::write(addon("ddmm3_pak01_dir.vpk.disabled"), b"x").unwrap();
        assert_eq!(mods_blocked(&game), None, "only a switched-off mod");
        std::fs::write(addon("pak02_dir.vpk"), b"x").unwrap();
        assert_eq!(mods_blocked(&game).unwrap().fix, Some("patch_gameinfo"));

        let journal = Journal::open(tmp.path().join("journal.jsonl"));
        let (staging, backups) = (tmp.path().join("staging"), tmp.path().join("backups"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        fix_gameinfo(&ctx).unwrap();
        assert_eq!(mods_blocked(&game), None, "fixed");

        std::fs::write(&game.gameinfo, original).unwrap(); // the game patch
        assert_eq!(mods_blocked(&game).unwrap().kind, "gameinfo_unpatched");
        std::fs::write(&game.gameinfo, "not a gameinfo").unwrap();
        assert_eq!(mods_blocked(&game).unwrap().fix, None, "an unknown file is reported, not touched");
    }

    /// `{ <key> = true ... }` as a compiled table.
    fn table(keys: &[&str]) -> Vec<u8> {
        let n = keys.len() as u32;
        let mut body: Vec<u8> = [n, n].iter().copied().chain(0..n).flat_map(u32::to_le_bytes).collect();
        body.resize(body.len().next_multiple_of(8), 0);
        let names: Vec<u8> = keys.iter().flat_map(|k| k.bytes().chain([0])).collect();
        body.extend(&names);
        body.push(9);
        body.extend(keys.iter().map(|_| 13));
        body.extend(0xffee_dd00u32.to_le_bytes());
        let mut data = vec![0u8; 72];
        for (at, v) in [(0, 0x4b_5633_04), (32, n + 2), (40, names.len() as u32 + n + 1), (48, body.len() as u32)] {
            data[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        data.extend(body);
        let mut out: Vec<u8> = (28 + data.len() as u32).to_le_bytes().to_vec();
        out.extend([12u8, 0, 1, 0]);
        out.extend([8u32, 1].iter().flat_map(|v| v.to_le_bytes()));
        out.extend(b"DATA");
        out.extend([8u32, data.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
        out.extend(data);
        out
    }

    #[test]
    fn a_mod_with_an_older_table_is_found() {
        use crate::install::vpk::build_vpk;
        const T: &str = "scripts/abilities.vdata_c";
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        let put = |name: &str, bytes: Vec<u8>| std::fs::write(game.addons_dir.join(name), build_vpk(&[(T, &bytes)])).unwrap();
        std::fs::write(game.citadel_dir.join("pak01_dir.vpk"), build_vpk(&[(T, &table(&["a", "b", "new"]))])).unwrap();
        put("pak02_dir.vpk", table(&["a", "b", "new", "own"]));
        put("pak03_dir.vpk", b"not a table".to_vec());
        let old = || run_checks(&game).into_iter().find(|f| f.kind == "old_game_data");
        assert_eq!(old(), None, "a full copy with additions, and a file that cannot be read, are left alone");
        put("pak04_dir.vpk", table(&["a", "b"]));
        let f = old().unwrap();
        assert_eq!((f.items, f.fix), (vec!["pak04_dir.vpk".to_string()], Some("disable")));
        std::fs::rename(game.addons_dir.join("pak04_dir.vpk"), game.addons_dir.join("pak04_dir.vpk.disabled")).unwrap();
        assert_eq!(old(), None, "a mod that is off changes nothing");
    }

    #[test]
    fn performance_block_is_written_and_removed() {
        use crate::game::prefs::VSync;
        use crate::install::extract::Limits;
        use crate::install::journal::Journal;
        let tmp = tempfile::tempdir().unwrap();
        let game = fake_game(tmp.path());
        let journal = Journal::open(tmp.path().join("journal.jsonl"));
        let (staging, backups) = (tmp.path().join("staging"), tmp.path().join("backups"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        let p = GamePrefs { fps_max: 120, vsync: VSync::Off, ..Default::default() };
        assert!(write_performance(&ctx, &p).unwrap().is_some());
        let text = std::fs::read_to_string(autoexec_path(&game)).unwrap();
        assert!(text.contains("fps_max 120") && text.contains("mat_vsync 0"));
        assert!(write_performance(&ctx, &p).unwrap().is_none(), "same settings change nothing");
        write_performance(&ctx, &GamePrefs::default()).unwrap();
        assert!(!std::fs::read_to_string(autoexec_path(&game)).unwrap().contains("fps_max"));
    }
}
