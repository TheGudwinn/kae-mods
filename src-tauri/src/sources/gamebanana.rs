//! GameBanana source (public API v11, JSON only; no HTML scraping).
//! Verified against live responses on 2026-11-13: Deadlock game id 20948, `Mod/Index`,
//! `Util/Search/Results`, `Mod/{id}/ProfilePage`, `Mod/Categories`.
//! No rate-limit headers are published, so requests are spaced client-side and 429/5xx are retried.
use super::*;
use crate::error::NetError;
use crate::net::download::{download, DownloadRequest};
use crate::net::NetService;
use md5::{Digest, Md5};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SOURCE_ID: &str = "gamebanana";
pub const DEADLOCK_GAME_ID: i64 = 20948;
const MIN_GAP: Duration = Duration::from_millis(300);

// ---- wire format -------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Meta {
    #[serde(rename = "_nRecordCount", default)]
    count: u64,
    #[serde(rename = "_bIsComplete", default)]
    complete: bool,
}

#[derive(Deserialize)]
struct ListResp {
    #[serde(rename = "_aMetadata")]
    meta: Meta,
    #[serde(rename = "_aRecords", default)]
    records: Vec<Rec>,
}

#[derive(Deserialize)]
struct Name {
    #[serde(rename = "_sName", default)]
    name: String,
}

#[derive(Deserialize)]
struct Img {
    #[serde(rename = "_sBaseUrl", default)]
    base: String,
    #[serde(rename = "_sFile", default)]
    file: String,
    #[serde(rename = "_sFile530")]
    f530: Option<String>,
}

#[derive(Deserialize)]
struct Media {
    #[serde(rename = "_aImages", default)]
    images: Vec<Img>,
    /// Free-form: an object for sounds, sometimes an empty list, so it is read as it comes.
    #[serde(rename = "_aMetadata", default)]
    extra: serde_json::Value,
}

#[derive(Deserialize)]
struct WireFile {
    #[serde(rename = "_idRow")]
    id: i64,
    #[serde(rename = "_sFile", default)]
    name: String,
    #[serde(rename = "_nFilesize", default)]
    size: u64,
    #[serde(rename = "_sDownloadUrl", default)]
    url: String,
    #[serde(rename = "_sMd5Checksum")]
    md5: Option<String>,
    #[serde(rename = "_sAvResult")]
    av: Option<String>,
    #[serde(rename = "_bIsArchived", default)]
    archived: bool,
    #[serde(rename = "_tsDateAdded", default)]
    added: i64,
}

/// Index/search records and the ProfilePage share these fields; the extras default to empty.
#[derive(Deserialize)]
struct Rec {
    #[serde(rename = "_idRow")]
    id: i64,
    #[serde(rename = "_sModelName")]
    model: Option<String>,
    #[serde(rename = "_sName", default)]
    name: String,
    #[serde(rename = "_sProfileUrl", default)]
    url: String,
    #[serde(rename = "_tsDateModified", default)]
    modified: i64,
    #[serde(rename = "_tsDateAdded", default)]
    added: i64,
    #[serde(rename = "_aPreviewMedia")]
    media: Option<Media>,
    #[serde(rename = "_aSubmitter")]
    submitter: Option<Name>,
    #[serde(rename = "_aRootCategory")]
    root_category: Option<Name>,
    #[serde(rename = "_aCategory")]
    category: Option<Name>,
    /// "show" for ordinary mods; "warn" or "hide" when the site covers the pictures.
    #[serde(rename = "_sInitialVisibility")]
    visibility: Option<String>,
    #[serde(rename = "_bHasContentRatings", default)]
    rated: bool,
    #[serde(rename = "_sVersion")]
    version: Option<String>,
    #[serde(rename = "_nLikeCount", default)]
    likes: u64,
    #[serde(rename = "_nViewCount", default)]
    views: u64,
    #[serde(rename = "_nDownloadCount")]
    downloads: Option<u64>,
    #[serde(rename = "_sText")]
    text: Option<String>,
    #[serde(rename = "_aFiles", default)]
    files: Vec<WireFile>,
    #[serde(rename = "_aArchivedFiles", default)]
    old_files: Vec<WireFile>,
    /// Pairs of a name and a link, but anything may be written there.
    #[serde(rename = "_aRequirements", default)]
    requirements: serde_json::Value,
    #[serde(rename = "_aLicenseChecklist", default)]
    license: serde_json::Value,
}

#[derive(Deserialize)]
struct WireCat {
    #[serde(rename = "_idRow")]
    id: i64,
    #[serde(rename = "_sName", default)]
    name: String,
    #[serde(rename = "_nItemCount", default)]
    items: u64,
    #[serde(rename = "_nCategoryCount", default)]
    children: u64,
    #[serde(rename = "_bIsObsolete", default)]
    obsolete: bool,
    #[serde(rename = "_sIconUrl", default)]
    icon: Option<String>,
}

// ---- mapping (pure, unit-tested on real fixtures) -----------------------------------------------

fn image_url(i: &Img) -> Option<String> {
    let f = i.f530.as_deref().unwrap_or(&i.file);
    (!i.base.is_empty() && !f.is_empty()).then(|| format!("{}/{}", i.base, f))
}

/// Sounds are numbered apart from mods on GameBanana, so a sound's id here carries an `s`: `s81950`.
/// Returns the API model and the bare number.
fn split_id(id: &str) -> Option<(&'static str, &str)> {
    let (model, digits) = match id.strip_prefix('s') {
        Some(rest) => ("Sound", rest),
        None => ("Mod", id),
    };
    (!digits.is_empty() && digits.len() <= 12 && digits.bytes().all(|b| b.is_ascii_digit())).then_some((model, digits))
}

/// The recording of a sound, only from GameBanana's own preview folder.
fn audio_url(m: &Media) -> Option<String> {
    let url = m.extra.get("_sAudioUrl")?.as_str()?;
    url.starts_with("https://files.gamebanana.com/preview/sounds/").then(|| url.to_string())
}

fn summary(r: &Rec) -> ModSummary {
    ModSummary {
        source: SOURCE_ID.into(),
        id: if r.model.as_deref() == Some("Sound") { format!("s{}", r.id) } else { r.id.to_string() },
        name: r.name.clone(),
        author: r.submitter.as_ref().map(|s| s.name.clone()),
        category: r.root_category.as_ref().or(r.category.as_ref()).map(|c| c.name.clone()),
        thumbnail: r.media.as_ref().and_then(|m| m.images.first()).and_then(image_url),
        version: r.version.clone().filter(|v| !v.is_empty()),
        likes: r.likes,
        views: r.views,
        updated_at: r.modified.max(r.added),
        page_url: r.url.clone(),
        nsfw: r.rated || r.visibility.as_deref().is_some_and(|v| v != "show"),
        audio: r.media.as_ref().and_then(audio_url),
    }
}

fn parse_list(body: &[u8], page: u32) -> Result<SearchPage, SourceError> {
    let r: ListResp = serde_json::from_slice(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    Ok(SearchPage { items: r.records.iter().map(summary).collect(), total: r.meta.count, page, has_more: !r.meta.complete, cached_at: None })
}

/// The requirements that lead to a mod or a sound of this catalog; the game itself and other sites are left out.
fn needs(v: &serde_json::Value, own: &str) -> Vec<NeededMod> {
    let mut out: Vec<NeededMod> = Vec::new();
    for r in v.as_array().into_iter().flatten() {
        let (Some(name), Some(url)) = (r.get(0).and_then(|n| n.as_str()), r.get(1).and_then(|u| u.as_str())) else { continue };
        let Some(path) = url.trim().split_once("://").map(|(_, p)| p.trim_start_matches("www.")).and_then(|p| p.strip_prefix("gamebanana.com/")) else { continue };
        let (prefix, rest) = if let Some(r) = path.strip_prefix("mods/") { ("", r) } else if let Some(r) = path.strip_prefix("sounds/") { ("s", r) } else { continue };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let id = format!("{prefix}{digits}");
        if split_id(&id).is_some() && id != own && !out.iter().any(|n| n.id == id) {
            out.push(NeededMod { id, name: name.trim().to_string() });
        }
    }
    out
}

/// The author's answer on changed versions. "Ask first" and a ban on other sites only are no ban here: what the
/// launcher changes stays on the player's computer.
fn bans_changes(license: &serde_json::Value) -> bool {
    let no = license.get("no").and_then(|n| n.as_array());
    no.into_iter().flatten().filter_map(|l| l.as_str()).any(|l| l.starts_with("Modify this ") && l.ends_with(" on GameBanana"))
}

fn parse_details(body: &[u8]) -> Result<ModDetails, SourceError> {
    let r: Rec = serde_json::from_slice(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let file = |f: &WireFile| ModFile {
        id: f.id.to_string(),
        name: f.name.clone(),
        size: f.size,
        url: f.url.clone(),
        md5: f.md5.clone().filter(|m| m.len() == 32),
        av_clean: f.av.as_deref() == Some("clean"),
        added: f.added,
    };
    let files = r.files.iter().filter(|f| !f.archived).map(file).collect();
    let old_files = r.files.iter().filter(|f| f.archived).chain(&r.old_files).map(file).collect();
    let images = r.media.as_ref().map(|m| m.images.iter().filter_map(image_url).collect()).unwrap_or_default();
    let summary = summary(&r);
    let needs = needs(&r.requirements, &summary.id);
    Ok(ModDetails { summary, description_html: r.text.clone(), downloads: r.downloads, images, files, old_files, needs, no_changes: bans_changes(&r.license), cached_at: None })
}

fn parse_categories(body: &[u8]) -> Result<Vec<Category>, SourceError> {
    let v: Vec<WireCat> = serde_json::from_slice(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    Ok(v.into_iter().filter(|c| !c.obsolete).map(|c| Category { id: c.id, name: c.name, item_count: c.items, has_children: c.children > 0, icon: c.icon }).collect())
}

fn sort_param(s: Sort) -> Option<&'static str> {
    match s {
        Sort::Default => None,
        Sort::Newest => Some("Generic_Newest"),
        Sort::LatestModified => Some("Generic_LatestModified"),
        Sort::MostLiked => Some("Generic_MostLiked"),
        Sort::MostViewed => Some("Generic_MostViewed"),
        Sort::MostDownloaded => Some("Generic_MostDownloaded"),
    }
}

fn encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// `https://gamebanana.com/mods/650634` (also with trailing path/query) -> `650634`.
pub fn parse_mod_link(link: &str) -> Option<String> {
    let u = url::Url::parse(link.trim()).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    if host != "gamebanana.com" && host != "www.gamebanana.com" {
        return None;
    }
    let mut seg = u.path_segments()?;
    (seg.next()? == "mods").then_some(())?;
    let id = seg.next()?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
}

// ---- source -------------------------------------------------------------------------------------

pub struct GameBanana {
    net: Arc<NetService>,
    last: tokio::sync::Mutex<Option<Instant>>,
}

impl GameBanana {
    pub fn new(net: Arc<NetService>) -> Self {
        Self { net, last: tokio::sync::Mutex::new(None) }
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        // Hold the lock while sleeping so concurrent callers are spaced out too.
        let mut last = self.last.lock().await;
        if let Some(t) = *last {
            let el = t.elapsed();
            if el < MIN_GAP {
                tokio::time::sleep(MIN_GAP - el).await;
            }
        }
        *last = Some(Instant::now());
        drop(last);
        self.get_now(path).await
    }

    /// A request the user is waiting on (an opened mod): it does not queue behind the background lists on the home page.
    async fn get_now(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        self.net.get_bytes(SOURCE_ID, path).await.map_err(|e| match e {
            NetError::Status(404) => SourceError::NotFound,
            e => SourceError::Net(e),
        })
    }

    /// Primary download URL first, then the same path on every configured mirror.
    fn download_urls(&self, primary: &str) -> Vec<String> {
        let mut urls = vec![primary.to_string()];
        if let Ok(u) = url::Url::parse(primary) {
            let tail = u.path().to_string();
            let cfg = self.net.config();
            for base in cfg.mirrors.get(SOURCE_ID).into_iter().flatten() {
                let m = format!("{}{}", base.trim_end_matches('/'), tail);
                if !urls.contains(&m) {
                    urls.push(m);
                }
            }
        }
        urls
    }
}

#[async_trait]
impl ModSource for GameBanana {
    fn id(&self) -> &'static str {
        SOURCE_ID
    }

    async fn search(&self, q: &SearchQuery) -> Result<SearchPage, SourceError> {
        let page = q.page.max(1);
        let per = q.per_page.clamp(1, 50);
        let model = if q.sounds { "Sound" } else { "Mod" };
        let path = match q.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => format!(
                "apiv11/Util/Search/Results?_sSearchString={}&_idGameRow={DEADLOCK_GAME_ID}&_sModelName={model}&_nPage={page}&_nPerpage={per}",
                encode(t)
            ),
            None => {
                let mut p = format!("apiv11/{model}/Index?_nPage={page}&_nPerpage={per}&_aFilters%5BGeneric_Game%5D={DEADLOCK_GAME_ID}");
                if let Some(c) = q.category {
                    p.push_str(&format!("&_aFilters%5BGeneric_Category%5D={c}"));
                }
                if let Some(s) = sort_param(q.sort) {
                    p.push_str(&format!("&_sSort={s}"));
                }
                p
            }
        };
        parse_list(&self.get(&path).await?, page)
    }

    async fn get_mod_details(&self, id: &str) -> Result<ModDetails, SourceError> {
        let (model, digits) = split_id(id).ok_or(SourceError::NotFound)?;
        let mut details = parse_details(&self.get_now(&format!("apiv11/{model}/{digits}/ProfilePage")).await?)?;
        details.summary.id = id.to_string();
        Ok(details)
    }

    async fn categories(&self, parent: Option<i64>, sounds: bool) -> Result<Vec<Category>, SourceError> {
        let model = if sounds { "Sound" } else { "Mod" };
        let path = match parent {
            Some(p) => format!("apiv11/{model}/Categories?_idCategoryRow={p}&_sSort=a_to_z"),
            None => format!("apiv11/{model}/Categories?_idGameRow={DEADLOCK_GAME_ID}&_sSort=a_to_z"),
        };
        parse_categories(&self.get(&path).await?)
    }

    async fn download(
        &self,
        file: &ModFile,
        dest: &Path,
        pause: &AtomicBool,
        on_progress: &(dyn Fn(Progress) + Send + Sync),
    ) -> Result<(), SourceError> {
        let urls = self.download_urls(&file.url);
        let cfg = self.net.config();
        let client = self.net.client();
        download(&client, &cfg, DownloadRequest { urls: &urls, dest, expected_sha256: None }, pause, |p| on_progress(p)).await?;

        // GameBanana only publishes MD5; verify it when present and never keep a corrupt file.
        if let Some(expected) = &file.md5 {
            let actual = md5_file(dest).await.map_err(NetError::from)?;
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(dest).await;
                return Err(NetError::HashMismatch { expected: expected.clone(), actual }.into());
            }
        }
        Ok(())
    }
}

async fn md5_file(path: &Path) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut f = tokio::fs::File::open(path).await?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_index_response() {
        let p = parse_list(include_bytes!("../../tests/fixtures/gb_index.json"), 1).unwrap();
        assert_eq!(p.items.len(), 3);
        assert!(p.total > 1000 && p.has_more);
        let m = &p.items[0];
        assert_eq!(m.source, "gamebanana");
        assert!(m.id.chars().all(|c| c.is_ascii_digit()) && !m.name.is_empty());
        assert!(m.thumbnail.as_deref().is_some_and(|t| t.starts_with("https://images.gamebanana.com/")));
        assert!(m.category.is_some() && m.author.is_some());
    }

    #[test]
    fn parses_real_search_response() {
        let p = parse_list(include_bytes!("../../tests/fixtures/gb_search.json"), 1).unwrap();
        assert!(!p.items.is_empty());
    }

    #[test]
    fn parses_real_profile_with_files_and_md5() {
        let d = parse_details(include_bytes!("../../tests/fixtures/gb_profile.json")).unwrap();
        assert!(!d.files.is_empty());
        let f = &d.files[0];
        assert!(f.url.starts_with("https://gamebanana.com/dl/"));
        assert_eq!(f.md5.as_deref().map(str::len), Some(32));
        assert!(f.av_clean && f.size > 0);
        assert!(d.summary.updated_at > 0);
    }

    #[test]
    fn only_a_plain_no_bans_changes() {
        assert!(!parse_details(include_bytes!("../../tests/fixtures/gb_profile.json")).unwrap().no_changes, "the author wants to be asked");
        let page = |no: &str| parse_details(format!(r#"{{"_idRow":1,"_sName":"x","_aLicenseChecklist":{{"yes":[],"no":[{no:?}]}}}}"#).as_bytes()).unwrap().no_changes;
        assert!(page("Modify this Mod and distribute the modified Mod on GameBanana"));
        assert!(page("Modify this Sound and distribute the modified Sound on GameBanana"));
        assert!(!page("Modify this Mod and distribute the modified Mod on another site"));
        assert!(!page("Use this Mod or components of this Mod commercially"));
        assert!(!parse_details(br#"{"_idRow":1,"_sName":"x","_aLicenseChecklist":[]}"#).unwrap().no_changes);
    }

    #[test]
    fn archived_files_are_kept_apart() {
        let body = br#"{"_idRow":1,"_sName":"x","_aFiles":[{"_idRow":3,"_sFile":"new.zip","_sAvResult":"clean"}],
            "_aArchivedFiles":[{"_idRow":2,"_sFile":"old.zip","_bIsArchived":true,"_sAvResult":"clean"}]}"#;
        let d = parse_details(body).unwrap();
        assert_eq!(d.files.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["3"]);
        assert_eq!(d.old_files.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["2"]);
        assert!(d.needs.is_empty());
        let r = serde_json::json!([["Deadlock", "https://www.playdeadlock.com/"], ["Base", "https://gamebanana.com/mods/123"], ["Again", "https://gamebanana.com/mods/123/"], ["Hit", "https://gamebanana.com/sounds/7"], ["Self", "https://gamebanana.com/mods/1"], "text"]);
        assert_eq!(needs(&r, "1").into_iter().map(|n| n.id).collect::<Vec<_>>(), ["123", "s7"]);
        assert!(parse_details(br#"{"_idRow":1,"_sName":"x"}"#).unwrap().old_files.is_empty());
    }

    #[test]
    fn parses_real_sound_without_pictures() {
        let d = parse_details(include_bytes!("../../tests/fixtures/gb_sound.json")).unwrap();
        assert!(d.summary.page_url.contains("/sounds/") && d.summary.thumbnail.is_none() && d.images.is_empty());
        assert_eq!(d.summary.category.as_deref(), Some("Killsounds"));
        assert!(d.files.iter().any(|f| f.id == "1516534" && f.av_clean));
    }

    #[test]
    fn a_list_of_sounds_has_prefixed_ids_and_recordings() {
        let p = parse_list(include_bytes!("../../tests/fixtures/gb_sounds_index.json"), 1).unwrap();
        assert_eq!(p.items.len(), 3);
        assert!(p.items.iter().all(|m| split_id(&m.id).is_some_and(|(model, _)| model == "Sound")));
        assert!(p.items.iter().all(|m| m.audio.as_deref().is_some_and(|a| a.ends_with(".mp3"))));
    }

    #[test]
    fn a_recording_from_another_site_is_ignored() {
        let media = |json: &str| serde_json::from_str::<Media>(json).unwrap();
        assert_eq!(audio_url(&media(r#"{"_aMetadata":{"_sAudioUrl":"https://evil.example/a.mp3"}}"#)), None);
        assert_eq!(audio_url(&media(r#"{"_aMetadata":[]}"#)), None);
        assert_eq!(audio_url(&media("{}")), None);
    }

    #[test]
    fn sounds_and_mods_with_one_number_stay_apart() {
        assert_eq!(split_id("81950"), Some(("Mod", "81950")));
        assert_eq!(split_id("s81950"), Some(("Sound", "81950")));
        for bad in ["", "s", "ss1", "S1", "s1/../2", "1s", "s-1", "1234567890123"] {
            assert_eq!(split_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn parses_real_categories() {
        let c = parse_categories(include_bytes!("../../tests/fixtures/gb_categories.json")).unwrap();
        assert!(c.iter().any(|c| c.name == "HUD" && c.has_children));
    }

    #[test]
    fn malformed_json_is_a_parse_error_not_a_panic() {
        assert!(matches!(parse_list(b"<html>blocked</html>", 1), Err(SourceError::Parse(_))));
    }

    #[test]
    fn recognises_gamebanana_links() {
        assert_eq!(parse_mod_link("https://gamebanana.com/mods/650634"), Some("650634".into()));
        assert_eq!(parse_mod_link("https://www.gamebanana.com/mods/650634?x=1#c"), Some("650634".into()));
        assert_eq!(parse_mod_link("https://gamebanana.com/mods/cats/46154"), None);
        assert_eq!(parse_mod_link("https://evil.example/mods/1"), None);
        assert_eq!(parse_mod_link("https://gamebanana.com.evil.example/mods/1"), None);
        assert_eq!(parse_mod_link("not a url"), None);
    }
}
