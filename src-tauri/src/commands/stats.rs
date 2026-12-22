//! Player statistics: the match history of one account from deadlock-api.com.
//! The page cannot reach the network itself (CSP), so it asks here; everything is computed in the interface.
use super::AppState;
use serde_json::Value;
use tauri::State;

const API: &str = "https://api.deadlock-api.com";

/// Players found by their Steam name.
#[tauri::command]
pub async fn player_search(state: State<'_, AppState>, query: String) -> Result<Value, String> {
    let query = query.trim();
    if query.chars().count() < 2 || query.chars().count() > 64 {
        return Ok(Value::Array(vec![]));
    }
    let res = state
        .net
        .client()
        .get(format!("{API}/v1/players/steam-search"))
        .query(&[("search_query", query), ("limit", "8")])
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "stats:offline".to_string())?;
    let status = res.status();
    if !status.is_success() {
        return Err(if status.as_u16() == 429 { "stats:busy" } else { "stats:server" }.into());
    }
    let value: Value = res.json().await.map_err(|_| "stats:server".to_string())?;
    if value.is_array() { Ok(value) } else { Err("stats:server".into()) }
}

/// Match history of a Deadlock account (the 32-bit account id, the same one the site uses).
#[tauri::command]
pub async fn player_matches(state: State<'_, AppState>, account_id: i64) -> Result<Value, String> {
    if !(1..=u32::MAX as i64).contains(&account_id) {
        return Err("stats:bad_id".into());
    }
    let res = state
        .net
        .client()
        .get(format!("{API}/v1/players/{account_id}/match-history"))
        .timeout(std::time::Duration::from_secs(40))
        .send()
        .await
        .map_err(|_| "stats:offline".to_string())?;
    let status = res.status();
    if !status.is_success() {
        return Err(if status.as_u16() == 429 { "stats:busy" } else { "stats:server" }.into());
    }
    let value: Value = res.json().await.map_err(|_| "stats:server".to_string())?;
    if value.is_array() { Ok(value) } else { Err("stats:server".into()) }
}
