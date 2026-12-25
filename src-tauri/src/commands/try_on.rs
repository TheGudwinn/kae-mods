//! A skin shown in 3D before it is installed. The file is unpacked into a folder of the launcher; the game's
//! folder is not touched. One file at a time: the next one, or closing the window, clears the folder.
use super::{err, AppState};
use crate::library::describe::{describe, HeroHit};
use crate::sources::ModFile;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

/// The run on screen and the switch that stops its download.
#[derive(Default)]
pub struct Current(std::sync::Mutex<Option<(u64, Arc<AtomicBool>)>>);

impl Current {
    fn begin(&self, run: u64) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        if let Some((_, old)) = self.0.lock().unwrap().replace((run, stop.clone())) {
            old.store(true, Ordering::Relaxed);
        }
        stop
    }

    /// False when another run has taken over already.
    fn end(&self, run: u64) -> bool {
        let mut now = self.0.lock().unwrap();
        match now.take() {
            Some((r, stop)) if r == run => {
                stop.store(true, Ordering::Relaxed);
                true
            }
            other => {
                *now = other;
                false
            }
        }
    }
}

const PREFIX: &str = "try:";

fn root(app_dir: &Path) -> PathBuf {
    app_dir.join("try-on")
}

fn archive_name(file: &ModFile) -> String {
    format!("{}.archive", crate::queue::safe_file_name(&file.id))
}

pub fn clear(app_dir: &Path) {
    let _ = std::fs::remove_dir_all(root(app_dir));
}

/// The folder and file name behind an `addon` of the viewer: `try:<run>:<file>` is a skin being tried on,
/// anything else is a file of the game's addons folder.
pub fn locate(app_dir: &Path, addons: &Path, addon: Option<String>) -> Result<(PathBuf, Option<String>), String> {
    let Some(rest) = addon.as_deref().and_then(|a| a.strip_prefix(PREFIX)) else { return Ok((addons.to_path_buf(), addon)) };
    let (run, file) = rest.split_once(':').ok_or("bad_addon")?;
    let run: u64 = run.parse().map_err(|_| "bad_addon")?;
    Ok((root(app_dir).join(run.to_string()).join("vpk"), Some(file.to_string())))
}

pub fn is_trial(addon: Option<&str>) -> bool {
    addon.is_some_and(|a| a.starts_with(PREFIX))
}

/// Hands the archive of a skin that was just tried on over to its installation, so it is not downloaded twice.
/// It passed the catalog's checksum when it was downloaded.
pub fn take_archive(app_dir: &Path, file: &ModFile, dest: &Path) -> bool {
    let Ok(runs) = std::fs::read_dir(root(app_dir)) else { return false };
    let name = archive_name(file);
    runs.flatten().any(|run| {
        let kept = run.path().join(&name);
        // while the skin is being unpacked or downloaded its folder has no `ready` mark
        run.path().join("ready").is_file() && dest.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::rename(kept, dest).is_ok()
    })
}

#[derive(serde::Serialize)]
pub struct TrySkin {
    /// What the viewer asks for, see `locate`.
    pub addon: String,
    pub file: String,
    pub heroes: Vec<HeroHit>,
}

/// The skins inside an archive, unpacked into `dir/vpk`.
fn unpack(archive: &Path, dir: &Path, run: u64) -> Result<Vec<TrySkin>, String> {
    use crate::install::extract::{detect_kind, extract_vpks, ArchiveKind, Limits};
    let out = dir.join("vpk");
    std::fs::create_dir_all(&out).map_err(err)?;
    let files = if detect_kind(archive).map_err(err)? == ArchiveKind::Vpk {
        let only = out.join("skin.vpk");
        std::fs::hard_link(archive, &only).or_else(|_| std::fs::copy(archive, &only).map(|_| ())).map_err(err)?;
        vec![only]
    } else {
        extract_vpks(archive, &out, &Limits::default()).map_err(err)?
    };
    let mut skins = Vec::new();
    for path in files {
        let heroes = describe(&crate::install::vpk::read_vpk_index(&path)?.files).model_heroes;
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !heroes.is_empty() {
            skins.push(TrySkin { addon: format!("{PREFIX}{run}:{file}"), file: file.to_string(), heroes });
        }
    }
    Ok(skins)
}

#[derive(serde::Serialize, Clone)]
struct TryProgress {
    run: u64,
    downloaded: u64,
    total: Option<u64>,
}

/// Downloads a file of a mod and lists the hero skins in it. `run` is a number the window picks for itself.
#[tauri::command]
pub async fn try_skin(app: AppHandle, state: State<'_, AppState>, run: u64, mod_id: String, file_id: String) -> Result<Vec<TrySkin>, String> {
    super::library::game(&state)?;
    let stop = state.try_on.begin(run);
    clear(&state.app_dir);
    let source = state.source();
    let details = source.get_mod_details(&mod_id).await.map_err(err)?;
    let file = details.files.iter().find(|f| f.id == file_id).ok_or("no_files")?.clone();
    if !crate::library::updates::installable(&file.name) {
        return Err(format!("unsupported_format:{}", file.name));
    }
    if !file.av_clean {
        return Err("try_unchecked".into());
    }
    let dir = root(&state.app_dir).join(run.to_string());
    let result = async {
        std::fs::create_dir_all(&dir).map_err(err)?;
        let archive = dir.join(archive_name(&file));
        let last = AtomicU64::new(0);
        let started = std::time::Instant::now();
        source
            .download(&file, &archive, &stop, &|p| {
                let now = started.elapsed().as_millis() as u64;
                if now.saturating_sub(last.load(Ordering::Relaxed)) >= 150 || Some(p.downloaded) == p.total {
                    last.store(now, Ordering::Relaxed);
                    let _ = app.emit("try-progress", TryProgress { run, downloaded: p.downloaded, total: p.total });
                }
            })
            .await
            .map_err(err)?;
        let to = dir.clone();
        let skins = tokio::task::spawn_blocking(move || unpack(&archive, &to, run)).await.map_err(err)??;
        std::fs::write(dir.join("ready"), b"").map_err(err)?;
        if stop.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        Ok(skins)
    }
    .await;
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// The window was closed. `keep`: the skin is being installed, so its archive stays for that.
#[tauri::command(async)]
pub fn end_try_skin(state: State<'_, AppState>, run: u64, keep: bool) {
    if state.try_on.end(run) && !keep {
        clear(&state.app_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str) -> ModFile {
        serde_json::from_value(serde_json::json!({ "id": id, "name": "a.zip", "size": 3, "url": "", "md5": null, "av_clean": true })).unwrap()
    }

    #[test]
    fn a_tried_skin_is_read_from_the_launchers_folder_and_nothing_else() {
        let (app, addons) = (Path::new("app"), Path::new("addons"));
        assert_eq!(locate(app, addons, None).unwrap(), (addons.to_path_buf(), None));
        assert_eq!(locate(app, addons, Some("pak01_dir.vpk".into())).unwrap(), (addons.to_path_buf(), Some("pak01_dir.vpk".into())));
        assert_eq!(locate(app, addons, Some("try:7:a.vpk".into())).unwrap(), (app.join("try-on").join("7").join("vpk"), Some("a.vpk".into())));
        assert!(locate(app, addons, Some("try:../x:a.vpk".into())).is_err());
    }

    #[test]
    fn a_newer_run_stops_the_one_before_and_is_not_ended_by_it() {
        let c = Current::default();
        let (first, second) = (c.begin(1), c.begin(2));
        assert!(first.load(Ordering::Relaxed));
        assert!(!c.end(1));
        assert!(!second.load(Ordering::Relaxed));
        assert!(c.end(2) && second.load(Ordering::Relaxed));
    }

    #[test]
    fn an_archive_is_handed_over_once_and_only_when_it_is_complete() {
        let app = tempfile::tempdir().unwrap();
        let run = root(app.path()).join("5");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("42.archive"), b"abc").unwrap();
        let dest = app.path().join("downloads").join("42_a.zip");
        assert!(!take_archive(app.path(), &file("42"), &dest), "still being unpacked");
        std::fs::write(run.join("ready"), b"").unwrap();
        assert!(!take_archive(app.path(), &file("43"), &dest), "another file");
        assert!(take_archive(app.path(), &file("42"), &dest));
        assert_eq!(std::fs::read(&dest).unwrap(), b"abc");
        assert!(!take_archive(app.path(), &file("42"), &dest));
    }

    #[test]
    fn only_files_with_a_hero_are_offered() {
        use crate::install::vpk::build_vpk;
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("x.archive");
        std::fs::write(&archive, build_vpk(&[("models/heroes_wip/haze/haze.vmdl_c", b"x")])).unwrap();
        let skins = unpack(&archive, dir.path(), 9).unwrap();
        assert_eq!((skins.len(), skins[0].addon.as_str(), skins[0].heroes[0].code.as_str()), (1, "try:9:skin.vpk", "haze"));

        let hud = tempfile::tempdir().unwrap();
        std::fs::write(&archive, build_vpk(&[("panorama/layout/hud.vxml_c", b"x")])).unwrap();
        assert!(unpack(&archive, hud.path(), 9).unwrap().is_empty());
        std::fs::write(&archive, b"not an archive").unwrap();
        assert!(unpack(&archive, hud.path(), 9).is_err());
    }

    /// Downloads real skins and draws them from the launcher's folder; the game is only read. Run by hand:
    /// `KAE_CITADEL=<game/citadel> KAE_TRY=<mod ids> cargo test --lib live_try -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_try() {
        use crate::sources::ModSource;
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let net = Arc::new(crate::net::NetService::new(Default::default()).unwrap());
        let gb = crate::sources::gamebanana::GameBanana::new(net);
        for id in std::env::var("KAE_TRY").unwrap().split(',') {
            let d = gb.get_mod_details(id).await.unwrap();
            let file = d.files.iter().filter(|f| f.av_clean).min_by_key(|f| f.size).unwrap();
            let app = tempfile::tempdir().unwrap();
            let dir = root(app.path()).join("5");
            std::fs::create_dir_all(&dir).unwrap();
            let archive = dir.join(archive_name(file));
            gb.download(file, &archive, &AtomicBool::new(false), &|_| {}).await.unwrap();
            let skins = unpack(&archive, &dir, 5).unwrap();
            println!("{id} {} [{}] {} bytes, skins: {}", d.summary.name, d.summary.category.clone().unwrap_or_default(), file.size, skins.len());
            for s in skins {
                let (folder, name) = locate(app.path(), Path::new("nowhere"), Some(s.addon.clone())).unwrap();
                for h in &s.heroes {
                    let r = super::super::hero::render(&citadel, &folder, h.code.trim_end_matches("_prisoner"), &[h.code.clone()], name.as_deref());
                    println!("  {} {} -> {:?}", s.file, h.code, r.map(|g| g.len()));
                }
            }
            std::fs::write(dir.join("ready"), b"").unwrap();
            assert!(take_archive(app.path(), file, &app.path().join("downloads/x")));
        }
    }
}
