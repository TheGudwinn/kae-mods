//! Mod descriptions in the player's language, through the public address of Google Translate.
//! Only the text of the catalog's page is sent: nothing about the player or their computer.

use super::*;

/// Longer descriptions are cut: the address takes a few thousand characters.
const MAX_CHARS: usize = 5000;

/// The first address answers `[["text","en"]]`.
fn join(answer: &serde_json::Value) -> Option<String> {
    let text = answer.get(0)?.get(0)?.as_str()?;
    (!text.is_empty()).then(|| text.to_string())
}

#[tauri::command]
pub async fn translate(state: State<'_, AppState>, text: String, lang: String) -> Result<String, String> {
    let to = if lang == "en" { "en" } else { "ru" };
    let text: String = text.chars().take(MAX_CHARS).collect();
    let form = reqwest::Url::parse_with_params("http://form.invalid/", [("q", text.as_str())]).map_err(err)?;
    let answer = state
        .net
        .client()
        .post(format!("https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl={to}"))
        .header("content-type", "application/x-www-form-urlencoded;charset=UTF-8")
        .body(form.query().unwrap_or_default().to_string())
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(err)?
        .json::<serde_json::Value>()
        .await
        .map_err(err)?;
    join(&answer).ok_or_else(|| "translate:empty".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_of_the_answer_are_joined() {
        let v = serde_json::json!([["Привет. Мир", "en"]]);
        assert_eq!(join(&v).as_deref(), Some("Привет. Мир"));
        assert_eq!(join(&serde_json::json!({"error": 1})), None);
    }
}
