//! News from the site and the mod collections, which live in the project's repository as a plain JSON file.
use super::{err, AppState};
use tauri::State;

/// Where the collections live. Nothing the UI sends becomes part of an address.
const BASE: &str = "https://raw.githubusercontent.com/TheGudwinn/kae-mods/main/content";
const SITE: &str = "https://kaemods.cc";
const MAX_BYTES: usize = 256 * 1024;

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let rest = &s[s.find(open)? + open.len()..];
    Some(&rest[..rest.find(close)?])
}

fn plain(s: &str) -> String {
    let s = s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#34;", "\"").replace("&#39;", "'").replace("&#x27;", "'");
    s.replace("&amp;", "&").trim().to_string()
}

/// `.../minor-update-11-30-2026/` -> `2026-11-30`: patch cards carry their date only in the address.
fn date_in(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.trim_end_matches('/').rsplit('-').take(3).collect();
    let [y, d, m] = parts[..] else { return None };
    let ok = y.len() == 4 && [y, d, m].iter().all(|x| !x.is_empty() && x.len() <= 4 && x.bytes().all(|b| b.is_ascii_digit()));
    ok.then(|| format!("{y}-{m:0>2}-{d:0>2}"))
}

/// The picture of a card. The site marks it `news-art` and may move the files, so its folder does not matter;
/// cards without the mark are searched by the known folders, to skip small icons.
fn cover(card: &str) -> Option<&str> {
    let pictures = || card.split("<img ").skip(1).filter_map(|x| x.split('>').next()).filter_map(|tag| Some((tag, between(tag, "src=\"", "\"")?)));
    let safe = |x: &str| x.starts_with('/') || x.starts_with("https://clan.");
    let marked = pictures().find(|(tag, x)| tag.contains("news-art") && safe(x));
    marked.or_else(|| pictures().find(|(_, x)| x.starts_with("/news/") || x.starts_with("https://clan."))).map(|(_, x)| x)
}

/// The cards of the site's news page as the JSON list the interface expects.
fn parse_news(html: &str, lang: &str) -> Vec<serde_json::Value> {
    let Some(start) = html.find("class=\"news-posters\"") else { return Vec::new() };
    html[start..]
        .split("<a href=\"")
        .skip(1)
        .filter_map(|card| {
            let path = &card[..card.find('"')?];
            if !path.starts_with(&format!("/{lang}/news/")) {
                return None;
            }
            let card = &card[..card.find("</a>").unwrap_or(card.len())];
            let image = cover(card);
            let tag = between(card, "<small>", "</small>").map(|x| x.split(['<', '·']).next().unwrap_or(""));
            Some(serde_json::json!({
                "id": path.trim_end_matches('/').rsplit('/').next(),
                "title": plain(between(card, "<h2>", "</h2>")?),
                "text": plain(between(card, "<p>", "</p>").unwrap_or("")),
                "tag": plain(tag.unwrap_or("")),
                "date": between(card, "datetime=\"", "\"").and_then(|d| d.get(..10)).map(String::from).or_else(|| date_in(path)),
                "url": format!("{SITE}{path}"),
                "image": image.map(|x| if x.starts_with('/') { format!("{SITE}{x}") } else { x.to_string() }),
            }))
        })
        .take(12)
        .collect()
}

/// Returns the JSON text of `news`, `partner`, `collections` or `worlds` (the universe album). The last good copy is kept on disk and used when
/// there is no connection, so the blocks do not go empty offline. The text is untrusted: the interface validates it.
#[tauri::command]
pub async fn fetch_content(state: State<'_, AppState>, kind: String, lang: Option<String>) -> Result<String, String> {
    let lang = if lang.as_deref() == Some("en") { "en" } else { "ru" };
    let (name, url) = match kind.as_str() {
        "news" => (format!("news-{lang}.json"), format!("{SITE}/{lang}/news/")),
        "partner" => (format!("partner-{lang}.json"), format!("{SITE}/{lang}/partner.json")),
        "collections" => ("collections.json".to_string(), format!("{BASE}/collections.json")),
        "worlds" => ("worlds.json".to_string(), format!("{BASE}/worlds.json")),
        _ => return Err("unknown_content".into()),
    };
    let cache = state.app_dir.join(format!("content-{name}"));
    let client = state.net.client();
    let fetched = async {
        let r = client.get(url).timeout(std::time::Duration::from_secs(8)).send().await.map_err(err)?;
        if r.status().as_u16() != 200 {
            return Err(format!("status {}", r.status().as_u16()));
        }
        let bytes = r.bytes().await.map_err(err)?;
        if bytes.len() > MAX_BYTES {
            return Err("content_too_big".to_string());
        }
        let text = String::from_utf8(bytes.to_vec()).map_err(err)?;
        if kind != "news" {
            return Ok(text);
        }
        let items = parse_news(&text, lang);
        if items.is_empty() { Err("news_unreadable".to_string()) } else { serde_json::to_string(&items).map_err(err) }
    }
    .await;
    match fetched {
        Ok(text) => {
            let _ = std::fs::write(&cache, &text);
            Ok(text)
        }
        Err(e) => std::fs::read_to_string(&cache).map_err(|_| e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_news_cards_of_the_site() {
        let html = r#"<a href="/ru/news/">x</a><div class="news-posters"><a href="/ru/news/deadlock/minor-update-11-04-2026/" class="is-patch drawn"><span class="pst"><small>Патч<span>Deadlock</span></small><img class="pst-art" src="/news/poster/a.webp" alt=""></span><span class="news-cap"><h2>Обновление &quot;A&quot; &amp; B</h2><p>Героев: 6</p></span></a><a href="/ru/news/kae/"><img class="news-art" src="javascript:x"><small>Kae Mods · <time datetime="2026-11-22T00:00:00.000Z">22 ноября</time></small><h2>Kae</h2></a><a href="https://evil.example/"><h2>no</h2></a></div>"#;
        let n = parse_news(html, "ru");
        assert_eq!(n.len(), 2);
        assert_eq!(n[0]["title"], "Обновление \"A\" & B");
        assert_eq!(n[0]["date"], "2026-11-04");
        assert_eq!(n[0]["tag"], "Патч");
        assert_eq!(n[0]["image"], "https://kaemods.cc/news/poster/a.webp");
        assert_eq!(n[1]["date"], "2026-11-22");
        assert_eq!(n[1]["tag"], "Kae Mods");
        assert!(n[1]["image"].is_null());
        assert!(parse_news("<html></html>", "ru").is_empty());
    }

    #[test]
    fn a_cover_is_found_in_any_folder_of_the_site() {
        let card = |img: &str| format!(r#"<img src="/heroes/apollo-cutout.webp">{img}<h2>x</h2>"#);
        assert_eq!(cover(&card(r#"<img class="news-art" src="/img/covers/remove.ru.jpg?v=3">"#)), Some("/img/covers/remove.ru.jpg?v=3"));
        assert_eq!(cover(&card(r#"<img src="/news/poster/a.webp">"#)), Some("/news/poster/a.webp"));
        assert_eq!(cover(&card(r#"<img class="news-art" src="https://evil.example/a.jpg">"#)), None);
        assert_eq!(cover(&card("")), None);
    }
}
