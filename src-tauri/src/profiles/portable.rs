//! Builds of other managers: the open `mod-profile` format of Grimoire and Shiv, as a `.modprofile.json` file or an `mp1:` code.
//! Specification: https://github.com/Slush97/grimoire/blob/main/docs/profile-spec.md
use super::{to_file, ProfileEntry, ProfileFile, MAX_FILE_BYTES, MAX_MODS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;

pub const FORMAT: &str = "mod-profile";
pub const CODE_PREFIX: &str = "mp1:";
/// The limit the specification sets for an unpacked code.
const MAX_UNPACKED: usize = 256 * 1024;
const STEAM_APP: u64 = 1_422_450;
const GAMEBANANA_GAME: u64 = 20_948;

/// The file of each mod the author of a build had, by mod id.
pub type Files = BTreeMap<String, String>;

#[derive(Debug)]
pub struct Portable {
    pub file: ProfileFile,
    pub files: Files,
    pub left_out: LeftOut,
}

/// What a build held and Kae Mods does not take over.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct LeftOut {
    /// Mods that are not on GameBanana, or whose entry is broken.
    pub skipped: Vec<String>,
    /// Mods with several files in use at once; one of them is kept.
    pub variants: Vec<String>,
    /// The build also holds a crosshair, console commands or other settings.
    pub settings: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    format: String,
    schema_version: String,
    game: Game,
    profile: Meta,
    mods: Vec<Value>,
    #[serde(default)]
    extensions: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    steam_app_id: Option<u64>,
    game_banana_game_id: Option<u64>,
}

#[derive(Deserialize)]
struct Meta {
    name: String,
}

/// Whether the bytes of a file are a build in this format; the rest is checked by `parse`.
pub fn is_portable(bytes: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Head {
        format: String,
    }
    serde_json::from_slice::<Head>(bytes).is_ok_and(|h| h.format == FORMAT)
}

pub fn from_code(code: &str) -> Result<Portable, String> {
    use base64::Engine;
    let bad = || "not_a_profile:bad code".to_string();
    // a chat may break a long line
    let body: String = code.trim().strip_prefix(CODE_PREFIX).ok_or_else(bad)?.chars().filter(|c| !c.is_whitespace()).collect();
    if body.len() > MAX_FILE_BYTES {
        return Err("file_too_large".into());
    }
    let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).map_err(|_| bad())?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(packed.as_slice()).take(MAX_UNPACKED as u64 + 1).read_to_end(&mut json).map_err(|_| bad())?;
    if json.len() > MAX_UNPACKED {
        return Err("file_too_large".into());
    }
    parse(&json)
}

fn text(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

struct Entry {
    id: String,
    file: Option<String>,
    enabled: bool,
}

/// The mod an entry points at; `None` for other sources, other sections of GameBanana and broken entries.
fn entry(m: &Value) -> Option<Entry> {
    if m["source"] != "gamebanana" {
        return None;
    }
    let number = |v: &Value| v.as_u64().filter(|n| (1..1_000_000_000_000).contains(n));
    let id = number(&m["ref"]["submissionId"])?;
    let id = match m["ref"]["section"].as_str().unwrap_or("Mod") {
        "Mod" => id.to_string(),
        "Sound" => format!("s{id}"),
        _ => return None,
    };
    Some(Entry { id, file: number(&m["ref"]["fileId"]).map(|n| n.to_string()), enabled: m["enabled"].as_bool()? })
}

/// Seconds of Unix time as `2026-12-25T10:20:30Z`.
fn iso(at: i64) -> String {
    let (day, sec) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // days since 1970 to a date, counted in years that start in March
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", sec / 3_600, sec / 60 % 60, sec % 60)
}

/// Writes a build in this format. Every mod needs its file there, so the ones without a known file are left
/// out; their names are returned.
pub fn write(name: &str, mods: &[ProfileEntry], files: &Files, at: i64) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut out: Vec<Value> = Vec::new();
    let mut without = Vec::new();
    for m in mods {
        let (section, id) = m.remote_id.strip_prefix('s').map_or(("Mod", m.remote_id.as_str()), |id| ("Sound", id));
        let file = files.get(&m.remote_id).and_then(|f| f.parse::<u64>().ok());
        let (Some(file), Ok(id), "gamebanana") = (file, id.parse::<u64>(), m.source.as_str()) else {
            without.push(m.name.clone());
            continue;
        };
        out.push(serde_json::json!({
            "source": "gamebanana",
            "ref": { "submissionId": id, "fileId": file, "section": section },
            "enabled": m.enabled,
            "priority": out.len() + 1,
            "hint": { "name": text(&m.name, 300) },
        }));
    }
    if out.is_empty() {
        return Err("no_mods_here".into());
    }
    let doc = serde_json::json!({
        "format": FORMAT,
        "schemaVersion": "1.0",
        "game": { "steamAppId": STEAM_APP, "gameBananaGameId": GAMEBANANA_GAME },
        "exportedAt": iso(at),
        "exportedBy": { "tool": "kae-mods", "version": env!("CARGO_PKG_VERSION") },
        "profile": { "name": text(name, 64) },
        "mods": out,
    });
    Ok((serde_json::to_vec(&doc).map_err(|e| e.to_string())?, without))
}

/// The bytes of a build as one line of text.
pub fn to_code(json: &[u8]) -> Result<String, String> {
    use base64::Engine;
    use std::io::Write;
    if json.len() > MAX_UNPACKED {
        return Err("file_too_large".into());
    }
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = z.write_all(json).and_then(|()| z.finish()).map_err(|e| e.to_string())?;
    Ok(format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed)))
}

/// Reads a build. Untrusted input: only ids, names and the on/off state are taken from it.
pub fn parse(bytes: &[u8]) -> Result<Portable, String> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err("file_too_large".into());
    }
    let mut doc: Doc = serde_json::from_slice(bytes).map_err(|e| format!("not_a_profile:{e}"))?;
    if doc.format != FORMAT {
        return Err("not_a_profile:wrong format".into());
    }
    if doc.schema_version.split('.').next() != Some("1") {
        return Err(format!("unsupported_version:{}", doc.schema_version));
    }
    let ours = |id: Option<u64>, want: u64| id.is_none_or(|n| n == want);
    let named = doc.game.steam_app_id.is_some() || doc.game.game_banana_game_id.is_some();
    if !named || !ours(doc.game.steam_app_id, STEAM_APP) || !ours(doc.game.game_banana_game_id, GAMEBANANA_GAME) {
        return Err("other_game".into());
    }
    if doc.mods.len() > MAX_MODS {
        return Err("too_many_mods".into());
    }

    // the lower number is read first by the game, as in our own order
    let priority = |m: &Value| m["priority"].as_f64().unwrap_or(f64::MAX);
    doc.mods.sort_by(|a, b| priority(a).total_cmp(&priority(b)));

    let mut mods: Vec<ProfileEntry> = Vec::new();
    let mut files = Files::new();
    let mut left_out = LeftOut { settings: doc.extensions.as_object().is_some_and(|o| !o.is_empty()), ..Default::default() };
    for m in &doc.mods {
        let hint = text(m["hint"]["name"].as_str().unwrap_or_default(), 300);
        let Some(e) = entry(m) else {
            left_out.skipped.push(if hint.is_empty() { "?".into() } else { hint });
            continue;
        };
        // One mod can stand here several times: once for each package of an archive, or for each file in use.
        // A build of ours holds a mod once; a file that is switched on goes before one that is not.
        let Some(seen) = mods.iter_mut().find(|x| x.remote_id == e.id) else {
            files.extend(e.file.map(|f| (e.id.clone(), f)));
            let name = if hint.is_empty() { format!("#{}", e.id) } else { hint };
            let position = mods.len() as i32;
            mods.push(ProfileEntry { source: "gamebanana".into(), remote_id: e.id, name, version: None, enabled: e.enabled, position });
            continue;
        };
        if files.get(&e.id) != e.file.as_ref() {
            if e.enabled && seen.enabled && !left_out.variants.contains(&seen.name) {
                left_out.variants.push(seen.name.clone());
            }
            if e.enabled && !seen.enabled {
                if !hint.is_empty() {
                    seen.name = hint;
                }
                files.extend(e.file.map(|f| (e.id.clone(), f)));
            }
        }
        seen.enabled |= e.enabled;
    }
    if mods.is_empty() {
        return Err("no_mods_here".into());
    }
    let name = text(&doc.profile.name, 90);
    Ok(Portable { file: to_file(if name.is_empty() { "Grimoire" } else { &name }, mods), files, left_out })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Made with the same calls as Grimoire's `encodeShareCode` (gzipSync, then base64url).
    const CODE: &str = "mp1:H4sIAAAAAAAACs2VTW7bMBCF9zrFgGvboGjJjbWLE-Rn0S6SoIsWQUFL44SwSAoklboIfJOue7CepKD-DTiuYaBoAK1mHmfe9whQrwEAWWkjuSMJEKmzcWH0SuRIRr5l02eU_DMaK7TyinAS1p0nLpEk8BoAeJ1DLs-L4jYjCYQRY1FMR3XLCxdcccWvucRKwOg8Omvaqp5DLpFnuU7XJADYVhtwU2jjMDuvrDHKZuOQjVn8ENKE-m9CKf1CdrSLH70np3XuTz4ZIbUwNREAeRnSTGcT2q9s2bsZrbs7rtaYwe-fv3qx1JklCXytlLXeJ6FLk1ZnPPiyAm82AxCDq254LS-XUljvp0ompnTUN72XthwO6hZT1xB81BkZdF6K9b1D6TucNOVttx0VX-boBzpTYlcujNBGOB_dtCs-C-V2rbZZPHzX4J3ZbkEwWPP-glieEkT0XoKY7g9iejCIA8Arntu9xOERxHeYgV0L9X-A2UnAb90wO4J3kZf4z4HPwnm8F3n-5h3f61KdBB0fAX0jHNidBX-BVrgp7QFe4R19OMHt7Ai3V0ZL-FQ52LUbADw2_waHyqdt-3e9-yf0MwkvncYNphdaSq4Gb3t9K4X9JvkGWETbRY_dom2w_QOenPjfSgcAAA";

    fn doc() -> Value {
        json!({ "format": "mod-profile", "schemaVersion": "1.0", "game": { "steamAppId": 1422450 }, "profile": { "name": "x" },
            "mods": [{ "source": "gamebanana", "ref": { "submissionId": 1, "fileId": 2 }, "enabled": true, "priority": 1 }] })
    }
    fn fails(change: impl Fn(&mut Value)) -> String {
        let mut d = doc();
        change(&mut d);
        parse(&serde_json::to_vec(&d).unwrap()).unwrap_err()
    }

    #[test]
    fn reads_a_code_of_grimoire() {
        let p = from_code(&format!("  {}\n{} ", &CODE[..100], &CODE[100..])).unwrap();
        assert_eq!(p.file.name, "Ranked ✦");
        let got: Vec<_> = p.file.mods.iter().map(|m| (m.remote_id.as_str(), m.name.as_str(), m.enabled, m.position)).collect();
        assert_eq!(got, [("300", "Blue skin", true, 0), ("500", "Two files", true, 1), ("s81950", "Hit sound", true, 2)]);
        // the file that was switched on wins over the one that was not
        assert_eq!(p.files, Files::from([("300".into(), "3002".into()), ("500".into(), "5001".into()), ("s81950".into(), "9001".into())]));
        assert_eq!(p.left_out, LeftOut { skipped: vec!["From Nexus".into()], variants: vec![], settings: true });
        // it passes the checks of our own files too
        assert!(super::super::parse_profile_file(&serde_json::to_vec(&p.file).unwrap()).is_ok());
    }

    #[test]
    fn a_code_of_ours_reads_back_the_same() {
        let p = from_code(CODE).unwrap();
        let (json, without) = write(&p.file.name, &p.file.mods, &p.files, 0).unwrap();
        assert!(without.is_empty());
        let back = from_code(&to_code(&json).unwrap()).unwrap();
        assert_eq!((back.file.name, back.file.mods, back.files, back.left_out), (p.file.name, p.file.mods, p.files, LeftOut::default()));
    }

    #[test]
    fn writes_what_the_format_asks_for() {
        let mods = from_code(CODE).unwrap().file.mods;
        let files = Files::from([("s81950".into(), "9001".into())]);
        let (json, without) = write("x", &mods, &files, 1_798_194_030).unwrap();
        let v: Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(v["exportedAt"], "2026-12-25T10:20:30Z");
        assert_eq!(v["mods"], json!([{ "source": "gamebanana", "ref": { "submissionId": 81950, "fileId": 9001, "section": "Sound" }, "enabled": true, "priority": 1, "hint": { "name": "Hit sound" } }]));
        assert_eq!(without, ["Blue skin", "Two files"]);
        assert_eq!(write("x", &mods, &Files::new(), 0).unwrap_err(), "no_mods_here");
        assert_eq!((iso(0), iso(951_782_400)), ("1970-01-01T00:00:00Z".into(), "2000-02-29T00:00:00Z".into()));
    }

    #[test]
    fn tells_about_files_in_use_together() {
        let mut d = doc();
        d["mods"].as_array_mut().unwrap().push(json!({ "source": "gamebanana", "ref": { "submissionId": 1, "fileId": 3 }, "enabled": true, "priority": 2, "hint": { "name": "b" } }));
        let p = parse(&serde_json::to_vec(&d).unwrap()).unwrap();
        assert_eq!((p.file.mods.len(), p.files["1"].as_str(), p.left_out.variants), (1, "2", vec!["#1".to_string()]));
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert_eq!(fails(|d| d["game"] = json!({ "steamAppId": 730 })), "other_game");
        assert_eq!(fails(|d| d["game"] = json!({})), "other_game");
        assert_eq!(fails(|d| d["schemaVersion"] = json!("2.0")), "unsupported_version:2.0");
        assert_eq!(fails(|d| d["mods"] = json!([])), "no_mods_here");
        assert_eq!(fails(|d| d["mods"][0]["ref"]["submissionId"] = json!("../x")), "no_mods_here");
        assert_eq!(fails(|d| d["mods"][0]["ref"]["section"] = json!("Wip")), "no_mods_here");
        assert_eq!(fails(|d| d["mods"] = json!(vec![0; MAX_MODS + 1])), "too_many_mods");
        assert!(fails(|d| d["format"] = json!("deadlock-mm-profile")).starts_with("not_a_profile"));
        for bad in ["mp1:", "mp1:%%%", "mp1:AAAA", "kae1:AAAA"] {
            assert!(from_code(bad).unwrap_err().starts_with("not_a_profile"), "{bad}");
        }
    }

    #[test]
    fn a_code_that_unpacks_into_a_lot_is_refused() {
        use base64::Engine;
        use std::io::Write;
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&vec![b' '; 20 * 1024 * 1024]).unwrap();
        let code = format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(z.finish().unwrap()));
        assert_eq!(from_code(&code).unwrap_err(), "file_too_large");
    }
}
