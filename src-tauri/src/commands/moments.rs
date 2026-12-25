//! Clips of kills: while the game is open its window is recorded, the log tells when something happened,
//! and a minute later the piece around that moment is saved.
use super::library::{dirs, game, perform_install, InstallResult};
use super::{err, AppState};
use crate::game::moments::{Clip, Kind, AFTER, BEFORE};
use crate::sources::ModFile;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// The interface mod that writes kills and deaths to the log; its source is in `assets/moments/build`.
const MOD: &[u8] = include_bytes!("../../assets/moments/moments.vpk");
const MOD_SCRIPT: &str = "panorama/scripts/kaemods/kae_moments.vjs_c";
const MOD_NAME: &str = "Kae Mods Moments";
const PREFIX: &str = "Deadlock ";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub on: bool,
    pub kills: bool,
    pub deaths: bool,
    pub assists: bool,
    /// 30 pictures a second and half the memory, for a weak computer.
    pub light: bool,
    /// Where clips go. Chosen by the player: videos are large.
    pub folder: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self { on: false, kills: true, deaths: false, assists: false, light: false, folder: None }
    }
}

impl Config {
    fn wants(&self, k: Kind) -> bool {
        match k {
            Kind::Kill => self.kills,
            Kind::Death => self.deaths,
            Kind::Assist => self.assists,
        }
    }
}

/// What happens now, for the page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub recording: bool,
    /// The graphics card does the compression.
    pub hardware: bool,
    pub sound: bool,
    /// Clips that wait for their second minute.
    pub waiting: usize,
    /// The game runs but its log does not grow: it was started without `-condebug`.
    pub no_log: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Moments {
    config: Mutex<Config>,
    status: Mutex<Status>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn config_path(app_dir: &Path) -> PathBuf {
    app_dir.join("moments.json")
}

/// A missing or broken file means the defaults, and by default nothing is recorded.
pub(super) fn load(app_dir: &Path) -> Config {
    std::fs::read(config_path(app_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn store(app_dir: &Path, c: &Config) -> std::io::Result<()> {
    let path = config_path(app_dir);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(c).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path)
}

#[derive(Serialize)]
pub struct MomentsState {
    #[serde(flatten)]
    config: Config,
    status: Status,
    /// The interface mod is installed and on.
    mod_ready: bool,
    /// An older version of it is installed: it misses kills.
    mod_old: bool,
}

/// Enabled addons with our script, and whether each is the version of this app. The mod is tiny, so large files are not opened.
fn our_mods(addons: &Path) -> Vec<(String, bool)> {
    use crate::install::pak_order::{bare, names_in};
    let files = names_in(addons).unwrap_or_default().into_iter().map(|n| (addons.join(&n), n)).filter(|(p, n)| {
        let name = bare(n).to_lowercase();
        name.starts_with("pak") && name.ends_with("_dir.vpk") && std::fs::metadata(p).is_ok_and(|m| m.len() < 256 * 1024)
    });
    files
        .filter(|(p, _)| crate::install::vpk::read_vpk_index(p).is_ok_and(|v| v.files.iter().any(|f| f.path == MOD_SCRIPT)))
        .map(|(p, n)| (n, std::fs::read(&p).is_ok_and(|b| b == MOD)))
        .collect()
}

#[tauri::command]
pub async fn moments_state(state: State<'_, AppState>, moments: State<'_, Moments>) -> Result<MomentsState, String> {
    let mods = state.game()?.map(|g| our_mods(&g.addons_dir)).unwrap_or_default();
    let config = lock(&moments.config).clone();
    let status = lock(&moments.status).clone();
    Ok(MomentsState { config, status, mod_ready: !mods.is_empty() && mods.iter().all(|m| m.1), mod_old: mods.iter().any(|m| !m.1) })
}

#[tauri::command]
pub async fn moments_save(state: State<'_, AppState>, moments: State<'_, Moments>, config: Config) -> Result<(), String> {
    match &config.folder {
        Some(f) => {
            if !f.is_absolute() {
                return Err("moments_folder".into());
            }
            std::fs::create_dir_all(f).map_err(|_| "moments_folder")?;
        }
        None if config.on => return Err("moments_folder".into()),
        None => {}
    }
    store(&state.app_dir, &config).map_err(err)?;
    *lock(&moments.config) = config;
    Ok(())
}

#[tauri::command]
pub async fn moments_install_mod(state: State<'_, AppState>) -> Result<InstallResult, String> {
    if super::game::game_running().await {
        return Err("game_running".into());
    }
    let mods = our_mods(&game(&state)?.addons_dir);
    // an older version goes first: two mods with the same files would get in each other's way
    for (file, _) in mods.iter().filter(|m| !m.1) {
        let db = state.db().await?;
        let mut owner = None;
        for m in crate::library::store::list_mods(&db.pool).await.map_err(err)? {
            if m.state == "installed" && crate::library::store::files_of(&db.pool, m.id).await.map_err(err)?.contains(file) {
                owner = Some(m.id);
            }
        }
        super::library::uninstall_mod(state.clone(), owner.ok_or("moments_old_mod")?).await?;
    }
    if mods.iter().any(|m| m.1) {
        return Err("already_installed".into());
    }
    let dir = dirs(&state).downloads;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join("kae-moments.vpk");
    std::fs::write(&path, MOD).map_err(err)?;
    let file = ModFile { id: String::new(), name: "kae-moments.vpk".into(), size: MOD.len() as u64, url: String::new(), md5: None, av_clean: false, added: 0 };
    let r = perform_install(&state, "local", "kae-moments", MOD_NAME, None, &file, &path).await;
    let _ = std::fs::remove_file(&path);
    r
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClipFile {
    pub name: String,
    /// `2026-12-23 19:05`, the time of the player's clock.
    pub date: String,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub size: u64,
}

/// `Deadlock 2026-12-23 19-05-22 kill-2 death-1.mp4`: the name alone says everything, so clips may be moved or deleted freely.
fn clip_name(clip: &Clip, when: &str) -> String {
    let sum = |k: Kind| clip.moments.iter().filter(|m| m.kind == k).map(|m| m.count).sum::<u32>();
    let parts: String = [(Kind::Kill, "kill"), (Kind::Death, "death"), (Kind::Assist, "assist")].into_iter().map(|(k, n)| (n, sum(k))).filter(|(_, n)| *n > 0).map(|(w, n)| format!(" {w}-{n}")).collect();
    format!("{PREFIX}{when}{parts}.mp4")
}

fn parse_clip(name: &str) -> Option<ClipFile> {
    let mut words = name.strip_prefix(PREFIX)?.strip_suffix(".mp4")?.split(' ');
    let (day, time) = (words.next()?, words.next()?);
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if !digits(day, 10) || !digits(time, 8) {
        return None;
    }
    let mut c = ClipFile { name: name.into(), date: format!("{day} {}", time[..5].replace('-', ":")), kills: 0, deaths: 0, assists: 0, size: 0 };
    for w in words {
        let (what, n) = w.split_once('-')?;
        let n = n.parse().ok()?;
        match what {
            "kill" => c.kills = n,
            "death" => c.deaths = n,
            "assist" => c.assists = n,
            _ => return None,
        }
    }
    Some(c)
}

fn list(folder: &Path) -> Vec<ClipFile> {
    let mut out: Vec<ClipFile> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(ClipFile { size: e.metadata().ok()?.len(), ..parse_clip(&e.file_name().to_string_lossy())? }))
        .collect();
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}

fn folder(m: &Moments) -> Result<PathBuf, String> {
    lock(&m.config).folder.clone().ok_or_else(|| "moments_folder".to_string())
}

/// Only a clip of ours inside the chosen folder: the name comes from the page.
fn clip_path(m: &Moments, name: &str) -> Result<PathBuf, String> {
    if name.contains(['/', '\\', ':']) || parse_clip(name).is_none() {
        return Err("no_files".into());
    }
    let p = folder(m)?.join(name);
    if p.is_file() { Ok(p) } else { Err("no_files".into()) }
}

#[tauri::command]
pub async fn moments_clips(moments: State<'_, Moments>) -> Result<Vec<ClipFile>, String> {
    Ok(folder(&moments).map(|f| list(&f)).unwrap_or_default())
}

#[tauri::command]
pub async fn moments_open(app: AppHandle, moments: State<'_, Moments>, name: String) -> Result<(), String> {
    app.opener().open_path(clip_path(&moments, &name)?.to_string_lossy(), None::<&str>).map_err(err)
}

#[tauri::command]
pub async fn moments_open_folder(app: AppHandle, moments: State<'_, Moments>) -> Result<(), String> {
    app.opener().open_path(folder(&moments)?.to_string_lossy(), None::<&str>).map_err(err)
}

/// Moves a clip to the recycle bin.
#[tauri::command]
pub async fn moments_delete(moments: State<'_, Moments>, name: String) -> Result<(), String> {
    let path = clip_path(&moments, &name)?;
    #[cfg(windows)]
    return tokio::task::spawn_blocking(move || recycle(&path)).await.map_err(err)?;
    #[cfg(not(windows))]
    std::fs::remove_file(path).map_err(err)
}

#[cfg(windows)]
fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // the list of files ends with two zeros
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: windows::core::PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
    // SAFETY: `from` lives longer than the call
    let code = unsafe { SHFileOperationW(&mut op) };
    if code == 0 && !op.fAnyOperationsAborted.as_bool() { Ok(()) } else { Err(format!("recycle bin: {code}")) }
}

/// Loads the settings and starts the thread that records. It sleeps while recording is off.
pub fn start_moments(app: &AppHandle) {
    let config = load(&app.state::<AppState>().app_dir);
    app.manage(Moments { config: Mutex::new(config), status: Mutex::default() });
    #[cfg(windows)]
    {
        let app = app.clone();
        std::thread::spawn(move || service::run(&app));
    }
}

#[cfg(windows)]
mod service {
    use super::*;
    use crate::game::moments::{marks, Follower, Plan};
    use crate::game::recorder::{find_game, Quality, Recorder, Taken};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use tauri::Emitter;

    const NO_MEMORY: &str = "moments_memory";

    /// `2026-12-23 19-05-22` by the clock of the player.
    pub fn local_time(ms: u64) -> String {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::{Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
        let t = ms * 10_000 + 116_444_736_000_000_000;
        let (mut local, mut s) = (FILETIME::default(), SYSTEMTIME::default());
        // SAFETY: plain conversions between structures on the stack
        unsafe {
            let _ = FileTimeToLocalFileTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut local);
            let _ = FileTimeToSystemTime(&local, &mut s);
        }
        format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond)
    }

    fn save(rec: &Taken, clip: &Clip, folder: &Path) -> Result<(), String> {
        let (Some(first), Some(last)) = (clip.moments.first(), clip.moments.last()) else { return Ok(()) };
        std::fs::create_dir_all(folder).map_err(err)?;
        let path = folder.join(clip_name(clip, &local_time(first.at)));
        // under another name until it is whole, so that a half-written file never looks like a clip
        let part = path.with_extension("part.mp4");
        let r = rec.cut(&part, first.at.saturating_sub(BEFORE), last.at + AFTER).and_then(|_| std::fs::rename(&part, &path).map_err(err));
        if r.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        r
    }

    /// Memory Windows can still give out. When it is over, the first refused request closes the whole app.
    fn free_memory() -> u64 {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: the structure tells its own size
        match unsafe { GlobalMemoryStatusEx(&mut s) } {
            Ok(()) => s.ullAvailPageFile,
            Err(_) => u64::MAX,
        }
    }

    /// The last error, if any: one clip that failed does not stop the others.
    fn save_all(rec: &Taken, clips: Vec<Clip>, folder: &Path) -> Option<String> {
        clips.iter().filter_map(|c| save(rec, c, folder).err()).last()
    }

    pub fn run(app: &AppHandle) {
        let m = app.state::<Moments>();
        let (mut rec, mut log, mut plan): (Option<Recorder>, Option<Follower>, Plan) = (None, None, Plan::default());
        let (mut window, mut short) = (None, false);
        let mut retry = Instant::now();
        let mut since = (Instant::now(), SystemTime::now());
        let mut log_file: Option<PathBuf> = None;
        for n in 0u64.. {
            std::thread::sleep(Duration::from_millis(500));
            let c = lock(&m.config).clone();
            if n % 4 == 0 {
                let game = if c.on { find_game() } else { None };
                // recording stops in time and starts again only with some to spare
                let enough = free_memory() >= if rec.is_some() { 1 << 30 } else { 2 << 30 };
                short = game.is_some() && !enough;
                window = game.filter(|_| enough);
            }
            let folder = c.folder.clone().unwrap_or_default();
            let mut error = None;
            let mut changed = false;

            if let Some(r) = rec.as_ref().filter(|r| window.is_none() || !r.running()) {
                // the game was closed or its window changed: save what there is
                error = save_all(&r.taken(), plan.rest(), &folder).or(r.info().error);
                if error.is_some() {
                    retry = Instant::now() + Duration::from_secs(30);
                }
                rec = None;
            }
            if short && lock(&m.status).error.as_deref() != Some(NO_MEMORY) {
                error = Some(NO_MEMORY.into());
            }
            if rec.is_none() && Instant::now() >= retry {
                if let Some(w) = window {
                    rec = Some(Recorder::start(w, if c.light { Quality::LIGHT } else { Quality::default() }));
                    since = (Instant::now(), SystemTime::now());
                    log_file = app.state::<AppState>().game().ok().flatten().map(|g| g.citadel_dir.join("console.log"));
                    log = log.or_else(|| log_file.clone().map(|p| Follower::new(p, crate::steam::locate::player_name().map(|n| marks(&n)).unwrap_or_default())));
                    lock(&m.status).error = None;
                }
            }
            if !c.on {
                log = None;
            }
            if let (Some(r), Some(l)) = (&rec, &mut log) {
                for x in l.poll().unwrap_or_default().into_iter().filter(|x| c.wants(x.kind)) {
                    plan.add(x);
                }
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                let mut due = vec![];
                while let Some(clip) = plan.due(now) {
                    due.push(clip);
                }
                changed |= !due.is_empty();
                // ten seconds in reserve: frames come in groups and the clip is saved a little later
                let from = due.iter().map(|c| c.moments[0].at.saturating_sub(BEFORE)).chain(plan.from()).min();
                r.keep(from.map_or(0, |f| now.saturating_sub(f) / 1000 + 10));
                if !due.is_empty() {
                    // on its own: while a clip is written the log is read on, so the next kill gets its true time
                    let (taken, app) = (r.taken(), app.clone());
                    std::thread::spawn(move || {
                        if let Some(e) = save_all(&taken, due, &folder) {
                            lock(&app.state::<Moments>().status).error = Some(e);
                        }
                        let _ = app.emit("moments-changed", ());
                    });
                }
            }

            let info = rec.as_ref().map(|r| r.info()).unwrap_or_default();
            let no_log = rec.is_some() && since.0.elapsed() > Duration::from_secs(60) && !log_file.as_ref().and_then(|p| p.metadata().ok()?.modified().ok()).is_some_and(|t| t >= since.1);
            {
                let mut s = lock(&m.status);
                let recording = rec.is_some() && info.size.0 > 0;
                changed |= s.recording != recording || s.waiting != plan.len() || s.no_log != no_log || error.is_some();
                *s = Status { recording, hardware: info.hardware, sound: info.sound, waiting: plan.len(), no_log, error: error.or(s.error.take()) };
            }
            if changed {
                let _ = app.emit("moments-changed", ());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::moments::Moment;

    fn moment(kind: Kind, count: u32) -> Moment {
        Moment { kind, count, clock: "1:00".into(), at: 1 }
    }

    #[test]
    fn a_clip_is_described_by_its_name_alone() {
        let clip = Clip { moments: vec![moment(Kind::Kill, 1), moment(Kind::Kill, 2), moment(Kind::Death, 1)], save_at: 0 };
        let name = clip_name(&clip, "2026-12-23 19-05-22");
        assert_eq!(name, "Deadlock 2026-12-23 19-05-22 kill-3 death-1.mp4");
        assert_eq!(parse_clip(&name), Some(ClipFile { name: name.clone(), date: "2026-12-23 19:05".into(), kills: 3, deaths: 1, assists: 0, size: 0 }));
    }

    #[test]
    fn other_files_and_paths_are_not_clips() {
        for n in ["Deadlock.mp4", "Deadlock 2026-12-23 19-05-22 kill-1.part.mp4", "Deadlock my best game.mp4", "video.mp4", "Deadlock 2026-12-23 19-05-22 kill-1.exe"] {
            assert_eq!(parse_clip(n), None, "{n}");
        }
        let dir = tempfile::tempdir().unwrap();
        let m = Moments { config: Mutex::new(Config { folder: Some(dir.path().join("in")), ..Config::default() }), status: Mutex::default() };
        std::fs::create_dir(dir.path().join("in")).unwrap();
        let name = "Deadlock 2026-12-23 19-05-22 kill-1.mp4";
        std::fs::write(dir.path().join(name), "x").unwrap();
        assert!(clip_path(&m, name).is_err());
        assert!(clip_path(&m, &format!("..\\{name}")).is_err());
        std::fs::write(dir.path().join("in").join(name), "x").unwrap();
        assert!(clip_path(&m, name).is_ok());
        assert_eq!(list(&dir.path().join("in")).len(), 1);
    }

    #[test]
    fn nothing_is_recorded_until_the_player_asks() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!load(dir.path()).on);
        std::fs::write(config_path(dir.path()), "{broken").unwrap();
        assert!(!load(dir.path()).on);
        let c = Config { on: true, deaths: true, folder: Some("D:\\Clips".into()), ..Config::default() };
        store(dir.path(), &c).unwrap();
        assert_eq!(load(dir.path()), c);
    }

    #[test]
    fn the_built_in_mod_is_recognised_only_when_it_is_on() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pak07_dir.vpk.disabled"), MOD).unwrap();
        assert!(our_mods(dir.path()).is_empty());
        std::fs::write(dir.path().join("pak07_dir.vpk"), MOD).unwrap();
        assert_eq!(our_mods(dir.path()), vec![("pak07_dir.vpk".to_string(), true)]);
        // an older version has the same script with other contents
        let old = crate::install::vpk::build_vpk(&[(MOD_SCRIPT, b"old")]);
        std::fs::write(dir.path().join("pak07_dir.vpk"), old).unwrap();
        assert_eq!(our_mods(dir.path()), vec![("pak07_dir.vpk".to_string(), false)]);
    }

    #[cfg(windows)]
    #[test]
    fn the_time_in_a_name_has_the_shape_the_list_reads() {
        let t = service::local_time(1_798_041_922_368);
        assert!(parse_clip(&format!("Deadlock {t} kill-1.mp4")).is_some(), "{t}");
        assert!(t.starts_with("2026-12-2"));
    }
}
