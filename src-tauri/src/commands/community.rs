//! Player builds on keamods.ru: browsing, publishing and installing. Only mod ids travel, never files.
//! The site account is a token stored next to the app's data; the page never sees it.
use super::{err, AppState};
use crate::library::store;
use crate::profiles::{self, store as profile_store, ProfileEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

const SOURCE: &str = "gamebanana";

/// A release always talks to the site; a dev build talks to the local one unless told otherwise.
fn site() -> String {
    if cfg!(debug_assertions) {
        std::env::var("KAE_SITE").unwrap_or_else(|_| "http://127.0.0.1:4321".into())
    } else {
        "https://keamods.ru".into()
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
    let file = serde_json::to_vec(&Account { token: token.into(), author: author.clone() }).map_err(err)?;
    std::fs::write(account_file(&state), file).map_err(err)?;
    Ok(Some(author))
}

#[tauri::command]
pub async fn account_logout(state: State<'_, AppState>) -> Result<(), String> {
    let _ = send(&state, "POST", "/api/launcher/logout/", Some(json!({}))).await;
    let _ = std::fs::remove_file(account_file(&state));
    Ok(())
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
        match super::enqueue_install(app.clone(), app_state(&app), m.id.clone(), m.file_id.clone()).await {
            Ok(_) => out.queued += 1,
            Err(e) if e == "already_installed" || e == "already_queued" => out.already += 1,
            // the chosen file is gone from the page: take the page's current one
            Err(e) if e == "no_files" && m.file_id.is_some() => match super::enqueue_install(app.clone(), app_state(&app), m.id.clone(), None).await {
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
}
