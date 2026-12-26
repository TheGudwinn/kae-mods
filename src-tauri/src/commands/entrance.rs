//! "My entrance" of the heroes page (see `game::entrance`). The pictures are drawn by the window; what is kept here
//! is the recipe and the three layers, so the package can be written again after the mods or the game change.
use super::library::{dirs, game};
use super::recolor::{is_banned, read_list};
use super::AppState;
use crate::game::entrance::{self, Show, MOTIONS, SOUNDS};
use crate::install::extract::Limits;
use crate::install::gameinfo::{ensure_compat_path, write_atomic, PatchResult};
use crate::install::installer::{room_batch, Ctx};
use crate::install::journal::Journal;
use crate::install::pak_order::slot_of;
use crate::library::scan::{scan_addons, ExistingAddon};
use base64::{engine::general_purpose::STANDARD, Engine};
use kae_source2::vpk_extract::VpkArchive;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::State;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

const LAYERS: [&str; 3] = ["back", "figure", "title"];
const MAX_PICTURE: usize = 8 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    /// The game's name of the hero (`hero_<name>` in its table).
    pub hero: String,
    pub codes: Vec<String>,
    /// The skin the pictures were drawn from.
    pub sign: String,
    pub motion: String,
    pub sound: Option<String>,
    pub seconds: f32,
    /// What the window needs to draw the pictures again: pose, angle, colours, words.
    pub design: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct Pictures {
    /// PNG files in base64.
    pub back: String,
    pub figure: String,
    pub title: String,
}

/// The skin a hero wears: the mod's file and what tells one version of it from another.
#[derive(Debug, Serialize)]
pub struct Worn {
    pub addon: Option<String>,
    pub sign: String,
}

#[derive(Debug, Serialize)]
pub struct Other {
    pub file: String,
    /// Its change stays: our copy of the panel is made from its copy.
    pub merged: bool,
}

#[derive(Debug, Serialize)]
pub struct EntranceState {
    pub worn: Worn,
    /// The author of the worn skin allows no changes, so no picture is made of it.
    pub banned: bool,
    pub kept: Option<Kept>,
    /// The skin is not the one the pictures show.
    pub stale: bool,
    /// Mods that change the same interface file.
    pub others: Vec<Other>,
    pub sounds: Vec<&'static str>,
}

#[derive(Debug, Default, Serialize)]
pub struct Synced {
    pub changed: bool,
}

fn list_path(state: &AppState) -> PathBuf {
    state.app_dir.join("entrances.json")
}

fn picture_path(app_dir: &Path, hero: &str, layer: &str) -> PathBuf {
    app_dir.join("entrances").join(format!("{hero}-{layer}.png"))
}

fn hero_code(hero: &str) -> Result<String, String> {
    let code = hero.trim_start_matches("hero_").to_ascii_lowercase();
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { Err("bad_hero".into()) } else { Ok(code) }
}

/// The mod with the lowest slot that changes the hero's models is the one the game shows.
fn worn(all: &[ExistingAddon], codes: &[String]) -> Worn {
    let codes: Vec<String> = codes.iter().map(|c| c.to_ascii_lowercase()).collect();
    let of_hero = |a: &ExistingAddon| -> Vec<String> {
        let Ok(entries) = &a.entries else { return Vec::new() };
        entries.iter().filter(|e| super::hero::touches_hero(std::slice::from_ref(&e.path), &codes)).map(|e| format!("{}:{}", e.path, e.crc)).collect()
    };
    let top = all.iter().filter(|a| !a.disabled).map(|a| (a, of_hero(a))).filter(|(_, f)| !f.is_empty()).min_by_key(|(a, _)| slot_of(&a.file_name).unwrap_or(u8::MAX));
    match top {
        None => Worn { addon: None, sign: "game".into() },
        Some((a, mut files)) => {
            files.sort();
            Worn { addon: Some(a.file_name.clone()), sign: format!("{:08x}", crc32fast::hash(files.join("\n").as_bytes())) }
        }
    }
}

/// The mods that change the ability bar, the one the game would load first.
fn others(all: &[ExistingAddon]) -> Vec<&ExistingAddon> {
    let mut found: Vec<&ExistingAddon> = all.iter().filter(|a| !a.disabled && a.entries.as_ref().is_ok_and(|e| e.iter().any(|f| f.path.eq_ignore_ascii_case(entrance::LAYOUT)))).collect();
    found.sort_by_key(|a| slot_of(&a.file_name).unwrap_or(u8::MAX));
    found
}

/// The layout our copy is made from and whether it is the winning mod's.
fn layout_base(all: &[ExistingAddon], base: &VpkArchive) -> Result<(Vec<u8>, bool), String> {
    let theirs = others(all).first().and_then(|a| VpkArchive::open(&a.path).ok()?.read_file(entrance::LAYOUT).ok()).filter(|b| entrance::with_script(b).is_ok());
    match theirs {
        Some(b) => Ok((b, true)),
        None => Ok((base.read_file(entrance::LAYOUT).map_err(err)?, false)),
    }
}

fn hero_id(base: &VpkArchive, hero: &str) -> Option<i64> {
    let res = kae_source2::Resource::parse(base.read_file("scripts/heroes.vdata_c").ok()?).ok()?;
    let data = kae_source2::kv3::parse(res.section_bytes("DATA")?).ok()?;
    data.get(&format!("hero_{hero}"))?.get("m_HeroID")?.whole()
}

#[tauri::command]
pub async fn entrance_state(state: State<'_, AppState>, hero: String, codes: Vec<String>) -> Result<EntranceState, String> {
    let hero = hero_code(&hero)?;
    let g = game(&state)?;
    let kept = read_list::<Kept>(&list_path(&state))?.into_iter().find(|k| k.hero == hero);
    let (worn, others) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let all = scan_addons(&g.addons_dir).map_err(err)?;
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let merged = layout_base(&all, &base)?.1;
        let others = others(&all).iter().enumerate().map(|(i, a)| Other { file: a.file_name.clone(), merged: merged && i == 0 }).collect();
        Ok((worn(&all, &codes), others))
    })
    .await
    .map_err(err)??;
    let banned = is_banned(&state, worn.addon.as_deref()).await?;
    let stale = kept.as_ref().is_some_and(|k| k.sign != worn.sign);
    Ok(EntranceState { worn, banned, kept, stale, others, sounds: SOUNDS.iter().map(|(event, _)| *event).collect() })
}

/// The entrances whose skin changed and may be drawn again.
#[tauri::command]
pub async fn entrance_stale(state: State<'_, AppState>) -> Result<Vec<(Kept, Worn)>, String> {
    let kept = read_list::<Kept>(&list_path(&state))?;
    if kept.is_empty() {
        return Ok(Vec::new());
    }
    let g = game(&state)?;
    let all = tokio::task::spawn_blocking(move || scan_addons(&g.addons_dir).map_err(err)).await.map_err(err)??;
    let mut out = Vec::new();
    for k in kept {
        let now = worn(&all, &k.codes);
        if now.sign != k.sign && !is_banned(&state, now.addon.as_deref()).await? {
            out.push((k, now));
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn entrance_save(state: State<'_, AppState>, kept: Kept, pictures: Pictures) -> Result<Synced, String> {
    let mut kept = kept;
    kept.hero = hero_code(&kept.hero)?;
    if !MOTIONS.contains(&kept.motion.as_str()) || kept.sound.as_deref().is_some_and(|s| !SOUNDS.iter().any(|(e, _)| *e == s)) {
        return Err("bad_entrance".into());
    }
    kept.seconds = if kept.seconds.is_finite() { kept.seconds.clamp(0.8, 5.0) } else { 2.0 };
    let mut layers = Vec::new();
    for (name, text) in LAYERS.iter().zip([&pictures.back, &pictures.figure, &pictures.title]) {
        let png = STANDARD.decode(text).map_err(|_| "not_a_picture".to_string())?;
        if png.len() > MAX_PICTURE {
            return Err("picture_too_large".into());
        }
        entrance::png_size(&png)?;
        layers.push((*name, png));
    }
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let g = game(&state)?;
    let now = {
        let codes = kept.codes.clone();
        tokio::task::spawn_blocking(move || scan_addons(&g.addons_dir).map(|all| worn(&all, &codes)).map_err(err)).await.map_err(err)??
    };
    if now.sign != kept.sign {
        return Err("skin_changed".into());
    }
    if is_banned(&state, now.addon.as_deref()).await? {
        return Err("author_forbids".into());
    }
    std::fs::create_dir_all(state.app_dir.join("entrances")).map_err(err)?;
    for (name, png) in layers {
        write_atomic(&picture_path(&state.app_dir, &kept.hero, name), &png).map_err(err)?;
    }
    let mut list: Vec<Kept> = read_list(&list_path(&state))?;
    list.retain(|k| k.hero != kept.hero);
    list.push(kept);
    write_atomic(&list_path(&state), &serde_json::to_vec_pretty(&list).map_err(err)?).map_err(err)?;
    sync(&state).await
}

#[tauri::command]
pub async fn entrance_remove(state: State<'_, AppState>, hero: String) -> Result<Synced, String> {
    let hero = hero_code(&hero)?;
    let _guard = state.busy.lock().await;
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let mut list: Vec<Kept> = read_list(&list_path(&state))?;
    list.retain(|k| k.hero != hero);
    write_atomic(&list_path(&state), &serde_json::to_vec_pretty(&list).map_err(err)?).map_err(err)?;
    for layer in LAYERS {
        let _ = std::fs::remove_file(picture_path(&state.app_dir, &hero, layer)); // our own drawings
    }
    sync(&state).await
}

/// Follows the mods and the game: called after they change and at start. Writes only when something is different.
#[tauri::command]
pub async fn sync_entrance(state: State<'_, AppState>) -> Result<Synced, String> {
    let _guard = state.busy.lock().await;
    sync(&state).await
}

async fn sync(state: &AppState) -> Result<Synced, String> {
    if crate::game::vanilla::active(&state.app_dir) {
        return Ok(Synced::default()); // the mods are out on purpose; the next check after they return does it
    }
    let kept: Vec<Kept> = read_list(&list_path(state))?;
    let g = game(state)?;
    let package = entrance::package(&g.citadel_dir);
    if kept.is_empty() && !package.exists() {
        return Ok(Synced::default());
    }
    let running = super::game::game_running().await;
    let d = dirs(state);
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        // a hero the game no longer has, or a drawing that is gone, is left out
        let ready: Vec<(&Kept, i64, [Vec<u8>; 3])> = kept
            .iter()
            .filter_map(|k| {
                let id = hero_id(&base, &k.hero)?;
                let [back, figure, title] = LAYERS.map(|l| std::fs::read(picture_path(&app_dir, &k.hero, l)).ok());
                Some((k, id, [back?, figure?, title?]))
            })
            .collect();
        let old = std::fs::read(&package).ok();
        let new = if ready.is_empty() {
            None
        } else {
            let all = scan_addons(&g.addons_dir).map_err(err)?;
            let shows: Vec<Show> = ready
                .iter()
                .map(|(k, id, [back, figure, title])| Show { hero: &k.hero, hero_id: *id, motion: &k.motion, sound: k.sound.as_deref(), seconds: k.seconds, back, figure, title })
                .collect();
            Some(entrance::build(&shows, &layout_base(&all, &base)?.0)?)
        };
        let gi_old = std::fs::read(&g.gameinfo).map_err(err)?;
        let gi_new = if new.is_none() {
            None
        } else {
            let text = String::from_utf8(gi_old.clone()).map_err(|_| "gameinfo.gi is not valid UTF-8".to_string())?;
            match ensure_compat_path(&text, crate::game::compat::SEARCH_PATH) {
                PatchResult::AlreadyPresent => None,
                PatchResult::Patched(t) => Some(t),
                PatchResult::Unrecognized => return Err("gameinfo.gi has a layout this app cannot edit safely".into()),
            }
        };
        if old == new && gi_new.is_none() {
            return Ok(Synced { changed: false });
        }
        if running {
            return Err("game_running".into());
        }
        match new {
            Some(bytes) => {
                std::fs::create_dir_all(package.parent().ok_or("no_folder")?).map_err(err)?;
                write_atomic(&package, &bytes).map_err(err)?;
            }
            None if old.is_some() => std::fs::remove_file(&package).map_err(err)?, // made by this app from the recipes
            None => {}
        }
        if let Some(t) = gi_new {
            let journal = Journal::open(&d.journal);
            let ctx = Ctx { game: &g, staging: &d.staging, backups: &d.backups, journal: &journal, limits: Limits::default() };
            crate::game::checks::replace_journaled(&ctx, &room_batch(), &g.gameinfo, &gi_old, t.as_bytes()).map_err(err)?;
        }
        Ok(Synced { changed: true })
    })
    .await
    .map_err(err)?
}

/// The recording one of the offered sounds plays (MP3), to listen to before choosing.
#[tauri::command]
pub async fn entrance_sound(state: State<'_, AppState>, event: String) -> Result<tauri::ipc::Response, String> {
    let g = game(&state)?;
    let file = SOUNDS.iter().find(|(e, _)| *e == event).map(|(_, f)| *f).ok_or("no_sound")?;
    tokio::task::spawn_blocking(move || {
        let base = VpkArchive::open(&g.citadel_dir.join("pak01_dir.vpk")).map_err(err)?;
        let bytes = base.read_file(file).map_err(err)?;
        let found = crate::game::sounds::recording(&bytes).map(<[u8]>::to_vec);
        found.map(tauri::ipc::Response::new).ok_or_else(|| "no_sound".to_string())
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::vpk::build_vpk;

    #[test]
    fn the_worn_skin_is_the_first_mod_with_the_heros_model() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, path: &str, data: &[u8]| std::fs::write(dir.path().join(name), build_vpk(&[(path, data)])).unwrap();
        put("pak07_dir.vpk", "models/heroes_staging/atlas/atlas.vmdl_c", b"one");
        put("pak05_dir.vpk", "materials/other.vmat_c", b"x");
        let codes = vec!["atlas".to_string()];
        let first = worn(&scan_addons(dir.path()).unwrap(), &codes);
        assert_eq!(first.addon.as_deref(), Some("pak07_dir.vpk"));
        put("pak03_dir.vpk", "models/heroes_staging/atlas/atlas.vmdl_c", b"two");
        let second = worn(&scan_addons(dir.path()).unwrap(), &codes);
        assert_eq!(second.addon.as_deref(), Some("pak03_dir.vpk"));
        assert_ne!(first.sign, second.sign);
        assert_eq!(worn(&scan_addons(dir.path()).unwrap(), &["bebop".to_string()]).sign, "game");
        put("pak09_dir.vpk", entrance::LAYOUT, b"x");
        assert_eq!(others(&scan_addons(dir.path()).unwrap()).len(), 1);
    }

    /// `KAE_CITADEL` and `KAE_PROBE` (a folder): a mod with drawn placeholders for one hero, to try in the game.
    #[test]
    #[ignore]
    fn live_probe() {
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let out = PathBuf::from(std::env::var("KAE_PROBE").unwrap());
        let base = VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let id = hero_id(&base, "atlas").unwrap();
        let png = |paint: &dyn Fn(u32, u32) -> [u8; 4]| {
            let picture = image::RgbaImage::from_fn(1920, 1080, |x, y| image::Rgba(paint(x, y)));
            let mut bytes = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            bytes.into_inner()
        };
        let back = png(&|x, y| {
            let edge = 300 + x / 12;
            if y > edge && y < edge + 420 { [21, 24, 32, 235] } else if y > edge - 14 && y < edge + 434 { [232, 176, 75, 255] } else { [0; 4] }
        });
        let figure = png(&|x, y| {
            let (dx, dy) = (x as i64 - 560, y as i64 - 380);
            if dx * dx + dy * dy < 120 * 120 || (y > 500 && y < 900 && (x as i64 - 560).abs() < 90 + (y as i64 - 500) / 3) { [224, 92, 72, 255] } else { [0; 4] }
        });
        // the letters KAE out of bars
        let title = png(&|x, y| {
            let (x, y) = (x as i64 - 1000, y as i64 - 470);
            if !(0..200).contains(&y) { return [0; 4]; }
            let near = |v: i64, at: i64| (v - at).abs() < 18;
            let k = (0..40).contains(&x) || ((40..140).contains(&x) && (near(x - 40, (y - 100).abs())));
            let a = (190..230).contains(&x) || (300..340).contains(&x) || ((230..300).contains(&x) && (y < 36 || near(y, 110)));
            let e = (390..430).contains(&x) || ((430..520).contains(&x) && (y < 36 || near(y, 100) || y > 164));
            if k || a || e { [245, 240, 230, 255] } else { [0; 4] }
        });
        let show = Show { hero: "atlas", hero_id: id, motion: "slam", sound: Some("UI.RevealRank"), seconds: 2.2, back: &back, figure: &figure, title: &title };
        let layout = base.read_file(entrance::LAYOUT).unwrap();
        let package = entrance::build(&[show], &layout).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("pak90_dir.vpk"), &package).unwrap();
        println!("LIVE hero id {id}, {} bytes", package.len());
        let read = VpkArchive::open(&out.join("pak90_dir.vpk")).unwrap();
        println!("LIVE {:?}", read.file_names());
    }
}
