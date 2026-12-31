//! Player builds on kaemods.cc: browsing, publishing and installing. Only mod ids travel, never files.
//! The site account is a token stored next to the app's data; the page never sees it.
use super::{err, AppState};
use crate::library::store;
use crate::profiles::{self, store as profile_store, ProfileEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

const SOURCE: &str = "gamebanana";

/// Always the real site. A dev build can be pointed at a local copy: `KAE_SITE=http://127.0.0.1:4321`.
fn site() -> String {
    if cfg!(debug_assertions) {
        std::env::var("KAE_SITE").unwrap_or_else(|_| "https://kaemods.cc".into())
    } else {
        "https://kaemods.cc".into()
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SiteAuthor {
    pub id: i64,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Account {
    token: String,
    author: SiteAuthor,
    /// The player switched off sending the list of installed mods to the site.
    #[serde(default)]
    no_sync: bool,
}

fn save_account(state: &AppState, account: &Account) -> Result<(), String> {
    std::fs::write(account_file(state), serde_json::to_vec(account).map_err(err)?).map_err(err)
}

fn account_file(state: &AppState) -> std::path::PathBuf {
    state.app_dir.join("account.json")
}

fn account(state: &AppState) -> Option<Account> {
    serde_json::from_slice(&std::fs::read(account_file(state)).ok()?).ok()
}

/// One request to the site. Refusals come back as `site:<code>`, the interface words them.
async fn send(state: &AppState, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(err)?;
    let mut req = state.net.client().request(method, format!("{}{path}", site())).timeout(std::time::Duration::from_secs(60));
    if let Some(a) = account(state) {
        req = req.bearer_auth(a.token);
    }
    if let Some(b) = body {
        req = req.json(&b);
    }
    let res = req.send().await.map_err(|_| "site:offline".to_string())?;
    let status = res.status();
    let value: Value = res.json().await.map_err(|_| "site:offline".to_string())?;
    if status.is_success() {
        return Ok(value);
    }
    if status.as_u16() == 401 {
        let _ = std::fs::remove_file(account_file(state)); // the session ran out or was closed
    }
    Err(format!("site:{}", value.get("error").and_then(Value::as_str).unwrap_or("server")))
}

/// The builds API only: the page cannot use this to send the token anywhere else.
fn pack_path(path: &str) -> bool {
    path.starts_with("/api/packs/") && !path.contains("..") && !path.contains('#') && path.len() < 600
}

#[tauri::command]
pub async fn pack_api(state: State<'_, AppState>, method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    if !pack_path(&path) || !["GET", "POST", "PUT", "DELETE"].contains(&method.as_str()) {
        return Err("site:not_allowed".into());
    }
    send(&state, &method, &path, body).await
}

/// A friend's page and the invitations into squads: `/api/friends/<number>/`, `…/invite/`, `…/invites/`.
fn friend_path(path: &str) -> bool {
    path.strip_prefix("/api/friends/")
        .and_then(|r| r.strip_suffix('/'))
        .is_some_and(|r| r == "invite" || r == "invites" || (!r.is_empty() && r.len() < 16 && r.bytes().all(|b| b.is_ascii_digit())))
}

#[tauri::command]
pub async fn friends_api(state: State<'_, AppState>, method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    if !friend_path(&path) || !["GET", "POST"].contains(&method.as_str()) {
        return Err("site:not_allowed".into());
    }
    send(&state, &method, &path, body).await
}

/// `/api/squads/…` of the squads API (see `memory/squad-api.md`), with a trailing slash and at most `?rev=12`.
fn squad_path(path: &str) -> bool {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    // `rev=` of the squad, `after=` of its chat
    if path == "/api/health/" {
        // which mods the current game build breaks
        return query.is_empty() || query.strip_prefix("build=").is_some_and(|b| !b.is_empty() && b.len() < 16 && b.bytes().all(|c| c.is_ascii_digit()));
    }
    let number = |n: &str| !n.is_empty() && n.len() < 16 && n.bytes().all(|b| b.is_ascii_digit());
    let rev = query.is_empty() || query.strip_prefix("rev=").or_else(|| query.strip_prefix("after=")).is_some_and(number);
    let rest = path.strip_prefix("/api/squads/").filter(|r| r.is_empty() || r.ends_with('/'));
    rev && rest.is_some_and(|r| r.len() < 80 && r.trim_end_matches('/').split('/').all(|p| p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')))
}

/// A look of somebody else, checked like one from a code. `false`: it did not pass and must be left out.
fn check_look(at: &mut Value, parcel: bool) -> bool {
    let good = serde_json::from_value(at["look"].take()).ok().and_then(|look| crate::game::looks::received(look).ok()).map(|mut look| {
        if parcel {
            crate::game::looks::no_silence(&mut look);
        }
        look
    });
    good.and_then(|look| serde_json::to_value(look).ok()).map(|look| at["look"] = look).is_some()
}

/// Looks of a squad come from other people: those that do not pass the check are left out, wherever they are.
fn check_squad(mut squad: Value) -> Value {
    fn keep(list: Option<&mut Value>, parcel: bool) {
        if let Some(list) = list.and_then(Value::as_array_mut) {
            list.retain_mut(|l| l.is_object() && check_look(l, parcel));
        }
    }
    for member in squad.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
        keep(member.get_mut("looks"), false);
    }
    keep(squad.get_mut("parcels"), true);
    if let Some(week) = squad.get_mut("week").filter(|w| w.is_object()) {
        keep(week.get_mut("entries"), false);
        for past in week.get_mut("past").and_then(Value::as_array_mut).into_iter().flatten() {
            keep(past.get_mut("winners"), false);
        }
        let mut mine = json!({ "look": week["mine"].take() });
        if check_look(&mut mine, false) {
            week["mine"] = mine["look"].take();
        }
    }
    squad
}

/// Squads: the players of a group and the looks they share.
#[tauri::command]
pub async fn squad_api(state: State<'_, AppState>, method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    if !squad_path(&path) || !["GET", "POST", "PUT", "DELETE"].contains(&method.as_str()) {
        return Err("site:not_allowed".into());
    }
    let mut squad = check_squad(send(&state, &method, &path, body).await?);
    if squad.get("invite").is_some_and(Value::is_object) {
        squad["site"] = json!(site());
    }
    Ok(squad)
}

#[tauri::command]
pub fn account_status(state: State<'_, AppState>) -> Option<SiteAuthor> {
    account(&state).map(|a| a.author)
}

#[derive(Serialize)]
pub struct Link {
    pub secret: String,
    pub code: String,
}

/// Starts signing in: asks the site for a code and opens the page where the player confirms it.
#[tauri::command]
pub async fn account_link(app: AppHandle, state: State<'_, AppState>, lang: String) -> Result<Link, String> {
    let v = send(&state, "POST", "/api/launcher/start/", Some(json!({}))).await?;
    let secret = v["secret"].as_str().ok_or("site:server")?.to_string();
    let code = v["code"].as_str().filter(|c| c.len() <= 12 && c.bytes().all(|b| b.is_ascii_alphanumeric())).ok_or("site:server")?.to_string();
    let lang = if lang.starts_with("ru") { "ru" } else { "en" };
    app.opener().open_url(format!("{}/{lang}/link/?code={code}", site()), None::<&str>).map_err(err)?;
    Ok(Link { secret, code })
}

/// The author once the player confirmed on the site, `None` while still waiting.
#[tauri::command]
pub async fn account_poll(state: State<'_, AppState>, secret: String) -> Result<Option<SiteAuthor>, String> {
    let v = send(&state, "POST", "/api/launcher/poll/", Some(json!({ "secret": secret }))).await?;
    let Some(token) = v["token"].as_str() else { return Ok(None) };
    let author: SiteAuthor = serde_json::from_value(v["author"].clone()).map_err(err)?;
    save_account(&state, &Account { token: token.into(), author: author.clone(), no_sync: false })?;
    Ok(Some(author))
}

#[tauri::command]
pub async fn account_logout(state: State<'_, AppState>) -> Result<(), String> {
    // signing out takes the mod list off the site too
    let _ = send(&state, "DELETE", "/api/me/library/", None).await;
    let _ = send(&state, "POST", "/api/launcher/logout/", Some(json!({}))).await;
    let _ = std::fs::remove_file(account_file(&state));
    Ok(())
}

/// Whether friends can find this player on the site, and he them.
#[tauri::command]
pub async fn friends_on(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(send(&state, "GET", "/api/friends/", None).await?["on"] == true)
}

#[tauri::command]
pub async fn set_friends_on(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    send(&state, "PUT", "/api/friends/", Some(json!({ "on": on }))).await.map(|_| ())
}

/// A Steam friend who is not found in Kae Mods. His name stays on this computer.
#[derive(Serialize)]
pub struct Other {
    id: u32,
    name: String,
    avatar: Option<String>,
}

#[derive(Serialize)]
pub struct Friends {
    /// Those who use Kae Mods and turned friend search on, as the site describes them.
    found: Value,
    others: Vec<Other>,
}

/// Compares the Steam friends of the signed-in account with the players of the site: only numbers are sent.
#[tauri::command]
pub async fn friends_find(state: State<'_, AppState>) -> Result<Friends, String> {
    let me = account(&state).ok_or("site:auth")?.author.id;
    let list = u32::try_from(me).ok().and_then(crate::steam::friends::of).ok_or("site:no_friends_file")?;
    let ids: Vec<u32> = list.iter().map(|f| f.id).take(2000).collect();
    let mut answer = send(&state, "POST", "/api/friends/match/", Some(json!({ "ids": ids }))).await?;
    let found = answer["friends"].take();
    let known: Vec<u64> = found.as_array().into_iter().flatten().filter_map(|f| f["id"].as_u64()).collect();
    let mut others: Vec<Other> = list.into_iter().filter(|f| !known.contains(&u64::from(f.id))).map(|f| Other { id: f.id, name: f.name, avatar: f.avatar }).collect();
    others.sort_by_key(|f| f.name.to_lowercase());
    Ok(Friends { found, others })
}

/// Opens the Steam chat with one friend, to send him the link by hand.
#[tauri::command]
pub fn friend_chat(app: AppHandle, id: u32) -> Result<(), String> {
    let steam64 = 76_561_197_960_265_728 + u64::from(id);
    app.opener().open_url(format!("steam://friends/message/{steam64}"), None::<&str>).map_err(err)
}

/// Catalog numbers of the installed mods and sounds (`s123`): the only thing about them the site is told.
#[derive(Serialize, Deserialize)]
pub struct SyncList {
    on: Vec<String>,
    off: Vec<String>,
    update: Vec<String>,
}

fn catalog_ids(mut ids: Vec<String>) -> Vec<String> {
    ids.retain(|i| {
        let digits = i.strip_prefix('s').unwrap_or(i);
        (1..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    });
    ids.truncate(1000);
    ids
}

#[tauri::command]
pub fn account_sync(state: State<'_, AppState>) -> bool {
    account(&state).is_some_and(|a| !a.no_sync)
}

/// Turning syncing off also removes the list the site already has.
#[tauri::command]
pub async fn set_account_sync(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let Some(mut a) = account(&state) else { return Ok(()) };
    if !enabled {
        send(&state, "DELETE", "/api/me/library/", None).await?;
    }
    a.no_sync = !enabled;
    save_account(&state, &a)
}

/// Does nothing without a signed-in account or with syncing off.
#[tauri::command]
pub async fn sync_library(state: State<'_, AppState>, list: SyncList) -> Result<(), String> {
    if !account(&state).is_some_and(|a| !a.no_sync) {
        return Ok(());
    }
    let list = SyncList { on: catalog_ids(list.on), off: catalog_ids(list.off), update: catalog_ids(list.update) };
    send(&state, "PUT", "/api/me/library/", Some(serde_json::to_value(list).map_err(err)?)).await.map(|_| ())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackMod {
    pub id: String,
    pub file_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
}

/// What publishing a local build would send: its catalog mods and, where known, the exact file installed.
#[tauri::command]
pub async fn pack_draft(state: State<'_, AppState>, profile_id: i64) -> Result<Vec<PackMod>, String> {
    let pool = &state.db().await?.pool;
    let mut out = Vec::new();
    for e in profile_store::entries_of(pool, profile_id).await.map_err(err)? {
        if e.source != SOURCE || !e.enabled {
            continue;
        }
        let file_id = match store::find_by_remote(pool, SOURCE, &e.remote_id).await.map_err(err)? {
            Some(m) => store::install_meta(pool, m.id).await.map_err(err)?.file_id,
            None => None,
        };
        out.push(PackMod { id: e.remote_id, file_id, name: e.name, version: e.version });
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct PackInstall {
    pub profile: String,
    pub queued: usize,
    pub already: usize,
    /// Mods that could not be queued (removed from GameBanana, unsupported archive).
    pub failed: Vec<String>,
}

/// The catalog mods behind these installed ones, with the exact files, to be shared with the squad.
#[tauri::command]
pub async fn shared_mods(state: State<'_, AppState>, ids: Vec<i64>) -> Result<Vec<PackMod>, String> {
    let pool = &state.db().await?.pool;
    let mut out = Vec::new();
    for m in store::list_mods(pool).await.map_err(err)? {
        let (Some(source), Some(remote_id)) = (m.source, m.remote_id) else { continue };
        if source != SOURCE || !ids.contains(&m.id) || out.len() >= 200 {
            continue;
        }
        let file_id = store::install_meta(pool, m.id).await.map_err(err)?.file_id;
        out.push(PackMod { id: remote_id, file_id, name: m.name, version: m.version });
    }
    Ok(out)
}

/// Saves the build as a local one and queues the mods that are not installed, with the author's file choice.
#[tauri::command]
pub async fn pack_install(app: AppHandle, state: State<'_, AppState>, name: String, mods: Vec<PackMod>) -> Result<PackInstall, String> {
    // the same checks as an imported profile file: this came from a stranger
    let entries: Vec<ProfileEntry> = mods
        .iter()
        .enumerate()
        .map(|(i, m)| ProfileEntry { source: SOURCE.into(), remote_id: m.id.clone(), name: m.name.clone(), version: m.version.clone(), enabled: true, position: i as i32 })
        .collect();
    let title: String = name.chars().filter(|c| !c.is_control()).take(90).collect();
    let file = profiles::parse_profile_file(&serde_json::to_vec(&profiles::to_file(&title, entries)).map_err(err)?)?;

    let pool = &state.db().await?.pool;
    let mut profile = None;
    for n in 1..=50 {
        let candidate = if n == 1 { file.name.clone() } else { format!("{} ({n})", file.name) };
        match profile_store::create(pool, &candidate, &file.mods).await {
            Ok(_) => {
                profile = Some(candidate);
                break;
            }
            Err(e) if profile_store::is_unique_violation(&e) => continue,
            Err(e) => return Err(err(e)),
        }
    }
    let mut out = PackInstall { profile: profile.ok_or("name_taken")?, queued: 0, already: 0, failed: vec![] };
    for m in mods {
        match super::queue::enqueue(app.clone(), app_state(&app), m.id.clone(), m.file_id.clone(), false).await {
            Ok(_) => out.queued += 1,
            Err(e) if e == "already_installed" || e == "already_queued" => out.already += 1,
            // the chosen file is gone from the page: take the page's current one
            Err(e) if e == "no_files" && m.file_id.is_some() => match super::queue::enqueue(app.clone(), app_state(&app), m.id.clone(), None, false).await {
                Ok(_) => out.queued += 1,
                Err(_) => out.failed.push(m.name),
            },
            Err(_) => out.failed.push(m.name),
        }
    }
    Ok(out)
}

fn app_state(app: &AppHandle) -> State<'_, AppState> {
    use tauri::Manager;
    app.state::<AppState>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_builds_api_is_reachable_from_the_page() {
        assert!(pack_path("/api/packs/?sort=new"));
        assert!(pack_path("/api/packs/abc_12/like/"));
        for bad in ["/api/launcher/approve/", "/api/packs/../me/", "https://evil.example/", "@evil.example/api/packs/", "/api/packs/#x"] {
            assert!(!pack_path(bad), "{bad}");
        }
    }

    #[test]
    fn only_the_squads_api_is_reachable_from_the_page() {
        for good in ["/api/squads/", "/api/squads/WWWDtMjy/", "/api/squads/a-b_c/?rev=12", "/api/squads/invite/mHoDaz35PUjm/", "/api/squads/WWWDtMjy/looks/", "/api/squads/WWWDtMjy/album/viper_2/"] {
            assert!(squad_path(good), "{good}");
        }
        for bad in ["/api/squads", "/api/squads/../me/", "/api/squads/x", "/api/squads//evil.example/", "/api/squads/x/?rev=", "/api/squads/x/?rev=1&a=2", "/api/squads/x/#/", "/api/squads/%2e%2e/", "/api/packs/"] {
            assert!(!squad_path(bad), "{bad}");
        }
    }

    #[test]
    fn a_bad_look_of_a_friend_is_left_out() {
        let look = |hero: &str, id: &str| json!({ "at": 5, "look": { "format": "kae-look", "version": 1, "name": "n", "hero": hero, "mods": [{ "id": id, "file": "2", "name": "m" }], "skin": 0, "colors": [], "hidden": [], "abilities": [] } });
        let squad = check_squad(json!({ "id": "x", "members": [{ "id": 1, "looks": [look("haze", "600001"), look("haze", "../x"), { "at": 1 }, look("a/b", "600001")] }, { "id": 2, "looks": [] }] }));
        let looks = squad["members"][0]["looks"].as_array().unwrap();
        assert_eq!(looks.len(), 1);
        assert_eq!((looks[0]["at"].as_i64(), looks[0]["look"]["hero"].as_str()), (Some(5), Some("haze")));
        let good = look("haze", "600001")["look"].clone();
        let mut quiet = good.clone();
        quiet["abilities"] = json!([{ "class": "ability_a", "sound": "silence" }]);
        let more = check_squad(json!({
            "parcels": [{ "id": "a", "look": quiet }, { "id": "b", "look": { "hero": "x" } }, 5],
            "week": { "mine": { "bad": 1 }, "entries": [look("haze", "../x"), { "id": "e", "look": good }], "past": [{ "winners": [{ "name": "n", "look": 1 }] }] },
        }));
        assert_eq!(more["parcels"].as_array().unwrap().len(), 1);
        assert!(!more["parcels"][0].to_string().contains("silence"), "a parcel silences nothing");
        assert_eq!((more["week"]["entries"].as_array().unwrap().len(), &more["week"]["entries"][0]["id"]), (1, &json!("e")));
        assert!(more["week"]["mine"].is_null() && more["week"]["past"][0]["winners"].as_array().unwrap().is_empty());
        assert_eq!(check_squad(json!({ "rev": 3, "same": true })), json!({ "rev": 3, "same": true }));
    }

    #[test]
    fn only_catalog_numbers_are_synced() {
        let ids = ["12345", "s81950", "", "s", "ss1", "snd-12", "S12", "1234567890", "my mod.vpk", "C:\\x", "-1"].map(String::from).to_vec();
        assert_eq!(catalog_ids(ids), vec!["12345".to_string(), "s81950".to_string()]);
    }

    #[test]
    fn an_account_saved_by_an_older_version_syncs() {
        let a: Account = serde_json::from_str(r#"{"token":"t","author":{"id":1,"name":"n","avatar":null}}"#).unwrap();
        assert!(!a.no_sync);
    }
}

#[cfg(test)]
mod friend_tests {
    #[test]
    fn only_the_pages_about_friends_pass() {
        for good in ["/api/friends/12/", "/api/friends/invite/", "/api/friends/invites/"] {
            assert!(super::friend_path(good), "{good}");
        }
        for bad in ["/api/friends/", "/api/friends/match/", "/api/friends/12", "/api/friends/../packs/", "/api/friends/12/x/", "/api/packs/12/"] {
            assert!(!super::friend_path(bad), "{bad}");
        }
    }
}
