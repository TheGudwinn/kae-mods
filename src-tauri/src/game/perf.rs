//! Performance configs: sets of `ConVars` values for `gameinfo.gi`.
//!
//! The configs are ours (`ready_sets`) or the player's own (`graphics_sets`). Only top level `ConVars` entries are applied:
//! a wrong value in another section can stop the game from starting.
//!
//! What is written is easy to take back. New keys go into one marked block right after `ConVars {`;
//! keys the file already has keep their line and get a `// guddion-perf was <old>` note. Removing the
//! overlay restores the file byte for byte, line endings included.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const BEGIN: &str = "// ==== Guddion · Performance BEGIN";
pub const END: &str = "// ==== Guddion · Performance END ====";
/// Ends the line of the block that names the config.
const NOTE: &str = " [guddion-perf]";
const WAS: &str = " // guddion-perf was ";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// Lines of the source that were not taken.
    #[serde(default)]
    pub skipped: usize,
    pub entries: Vec<(String, String)>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PerfError {
    #[error("gameinfo.gi has no ConVars block; refusing to edit it")]
    NoConVars,
    #[error("config_unsafe")]
    Unsafe,
    #[error("gameinfo.gi already carries a performance config from another manager; turn it off there first")]
    ForeignOverlay,
    #[error("could not take the other manager's config out cleanly ({0} lines left); gameinfo.gi was not changed")]
    ForeignUnrecognized(usize),
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PerfStatus {
    /// Config written into the file, when there is one.
    pub applied: Option<String>,
    /// Its name as written in the file: the config itself may be gone.
    pub name: Option<String>,
    /// Settings the overlay changes (new lines plus edited ones).
    pub settings: usize,
    /// A performance config written by another manager is in the file.
    pub foreign: bool,
}

/// True when another manager's performance overlay is in the file.
pub fn has_foreign(text: &str) -> bool {
    text.contains("dmm-perf") || text.contains("Deadlock Mod Manager · Performance")
}

/// `//` comment removed, ignoring `//` inside quotes. Returns the code part.
pub(crate) fn code_part(line: &str) -> &str {
    let mut in_q = false;
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => in_q = !in_q,
            b'/' if !in_q && b.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Line index of the `{` that opens the top level `ConVars` block, and of its closing `}`.
fn convars_span(lines: &[&str]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < lines.len() {
        let code = code_part(lines[i]).trim();
        if (code == "ConVars" || code.eq_ignore_ascii_case("\"ConVars\"")) {
            // The opening brace is on this line or the next code line.
            let mut j = i + 1;
            while j < lines.len() && code_part(lines[j]).trim().is_empty() {
                j += 1;
            }
            if j < lines.len() && code_part(lines[j]).trim() == "{" {
                let open = j;
                let mut d = 0i32;
                for (k, l) in lines.iter().enumerate().skip(open) {
                    for c in code_part(l).chars() {
                        match c {
                            '{' => d += 1,
                            '}' => {
                                d -= 1;
                                if d == 0 {
                                    return Some((open, k));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                return None;
            }
        }
        i += 1;
    }
    None
}

/// One `"key"  value` line at the top level of ConVars: the key and the byte range of the value token.
struct Kv {
    line: usize,
    key: String,
    value: std::ops::Range<usize>,
}

fn parse_kv(line: &str) -> Option<(String, std::ops::Range<usize>)> {
    let code = code_part(line);
    let t = code.trim_start();
    let start = code.len() - t.len();
    let b = t.as_bytes();
    if b.first() != Some(&b'"') {
        return None;
    }
    let kend = t[1..].find('"')? + 1;
    let key = t[1..kend].to_string();
    let rest = &t[kend + 1..];
    let r2 = rest.trim_start_matches([' ', '\t']);
    if r2.is_empty() || r2.trim().is_empty() {
        return None; // a key that opens a nested block
    }
    let vstart = start + kend + 1 + (rest.len() - r2.len());
    let vlen = if r2.starts_with('"') { r2[1..].find('"')? + 2 } else { r2.find(|c: char| c.is_whitespace()).unwrap_or(r2.len()) };
    if r2[..vlen].starts_with('{') {
        return None;
    }
    Some((key, vstart..vstart + vlen))
}

fn top_level_kvs(lines: &[&str], open: usize, close: usize) -> Vec<Kv> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (i, l) in lines.iter().enumerate().take(close).skip(open) {
        let code = code_part(l);
        if depth == 1 {
            if let Some((key, value)) = parse_kv(l) {
                out.push(Kv { line: i, key, value });
            }
        }
        for c in code.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
    }
    out
}

fn eol_of(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

/// `text` with any earlier overlay of ours taken out.
pub fn remove(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_block = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if !in_block && t.starts_with(BEGIN) {
            in_block = true;
            continue;
        }
        if in_block {
            if t.starts_with(END) {
                in_block = false;
            }
            continue;
        }
        if let Some(pos) = line.find(WAS) {
            // `"key" "new" // guddion-perf was <old>` -> `"key" <old>`
            let eol = eol_of(line);
            let old = line[pos + WAS.len()..].trim_end_matches(['\r', '\n']);
            let head = &line[..pos];
            if let Some((_, range)) = parse_kv(head) {
                out.push_str(&head[..range.start]);
                out.push_str(old);
                out.push_str(&head[range.end..]);
                out.push_str(eol);
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

const F_WAS: &str = " // dmm-perf was ";
const F_ADDED: &str = "// dmm-perf added";
const F_BEGIN: &str = "// ==== Deadlock Mod Manager \u{b7} Performance BEGIN";
const F_END: &str = "// ==== Deadlock Mod Manager \u{b7} Performance END";

/// `text` with the other manager's performance overlay taken out: its marked block is dropped, lines it
/// added are dropped, and values it changed get their old value back. Nothing is returned unless every
/// trace of it is gone, so a half-clean file is never written.
pub fn remove_foreign(text: &str) -> Result<String, PerfError> {
    let mut out = String::with_capacity(text.len());
    let mut in_block = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if !in_block && t.starts_with(F_BEGIN) {
            in_block = true;
            continue;
        }
        if in_block {
            if t.starts_with(F_END) {
                in_block = false;
            }
            continue;
        }
        if line.trim_end().ends_with(F_ADDED) {
            continue;
        }
        if let Some(pos) = line.find(F_WAS) {
            let eol = eol_of(line);
            let old = line[pos + F_WAS.len()..].trim_end_matches(['\r', '\n']);
            let head = &line[..pos];
            if let Some((_, range)) = parse_kv(head).or_else(|| bare_kv(head)) {
                out.push_str(&head[..range.start]);
                out.push_str(old);
                out.push_str(&head[range.end..]);
                out.push_str(eol);
                continue;
            }
        }
        out.push_str(line);
    }
    let left = out.lines().filter(|l| l.contains("dmm-perf")).count() + usize::from(in_block);
    if left > 0 || has_foreign(&out) {
        return Err(PerfError::ForeignUnrecognized(left.max(1)));
    }
    Ok(out)
}

/// `Key value` (key without quotes): the key and the byte range of the value.
fn bare_kv(line: &str) -> Option<(String, std::ops::Range<usize>)> {
    let code = code_part(line);
    let t = code.trim_start();
    let start = code.len() - t.len();
    let kend = t.find([' ', '\t'])?;
    let rest = &t[kend..];
    let r2 = rest.trim_start_matches([' ', '\t']);
    if r2.is_empty() || r2.starts_with('{') {
        return None;
    }
    let vstart = start + kend + (rest.len() - r2.len());
    let vlen = if r2.starts_with('"') { r2[1..].find('"')? + 2 } else { r2.find(|c: char| c.is_whitespace()).unwrap_or(r2.len()) };
    Some((t[..kend].to_string(), vstart..vstart + vlen))
}

pub fn status(text: &str) -> PerfStatus {
    let mut applied = None;
    let mut settings = text.lines().filter(|l| l.contains(WAS)).count();
    let mut name = None;
    let mut in_block = false;
    for l in text.lines() {
        let t = l.trim_start();
        if t.starts_with(BEGIN) {
            in_block = true;
            applied = t.split("config=").nth(1).and_then(|s| s.split(')').next()).map(str::to_string);
        } else if t.starts_with(END) {
            in_block = false;
        } else if let Some(n) = t.strip_prefix("// ").and_then(|n| n.trim_end().strip_suffix(NOTE)).filter(|_| in_block) {
            name = Some(n.to_string());
        } else if in_block && !t.starts_with("//") && !t.is_empty() {
            settings += 1;
        }
    }
    if applied.is_none() && settings > 0 {
        applied = Some(String::new());
    }
    PerfStatus { applied, name, settings, foreign: has_foreign(text) }
}

/// The values the overlay in `text` sets, so a config that is applied can be kept as a file of its own.
pub fn applied_entries(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with(BEGIN) {
            in_block = true;
        } else if t.starts_with(END) {
            in_block = false;
        } else if in_block || line.contains(WAS) {
            if let Some((key, range)) = parse_kv(line) {
                out.push((key, line[range].trim_matches('"').to_string()));
            }
        }
    }
    out
}

/// The file with `preset` applied (any earlier overlay is removed first).
pub fn apply(text: &str, preset: &Preset) -> Result<String, PerfError> {
    if has_foreign(text) {
        return Err(PerfError::ForeignOverlay);
    }
    let clean = remove(text);
    let lines: Vec<&str> = clean.split_inclusive('\n').collect();
    let (open, close) = convars_span(&lines).ok_or(PerfError::NoConVars)?;
    let kvs = top_level_kvs(&lines, open, close);
    let existing: HashSet<&str> = kvs.iter().map(|k| k.key.as_str()).collect();
    let eol = {
        let e = eol_of(lines[open]);
        if e.is_empty() { "\n" } else { e }
    };
    let indent: String = lines.get(open + 1).map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect()).filter(|s: &String| !s.is_empty()).unwrap_or_else(|| "\t\t".into());

    let mut edits: std::collections::HashMap<usize, Vec<(std::ops::Range<usize>, String)>> = std::collections::HashMap::new();
    for (key, value) in &preset.entries {
        for kv in kvs.iter().filter(|k| &k.key == key) {
            let old = &lines[kv.line][kv.value.clone()];
            let new = format!("\"{value}\"");
            if old != new && old.trim_matches('"') != value {
                edits.entry(kv.line).or_default().push((kv.value.clone(), new));
            }
        }
    }
    let added: Vec<&(String, String)> = preset.entries.iter().filter(|(k, _)| !existing.contains(k.as_str())).collect();

    let mut out = String::with_capacity(clean.len() + preset.entries.len() * 40);
    for (i, line) in lines.iter().enumerate() {
        match edits.get(&i) {
            Some(list) if list.len() == 1 => {
                let (range, new) = &list[0];
                let e = eol_of(line);
                let body = line.trim_end_matches(['\r', '\n']);
                out.push_str(&body[..range.start]);
                out.push_str(new);
                out.push_str(&body[range.end..]);
                out.push_str(WAS);
                out.push_str(&body[range.clone()]);
                out.push_str(e);
            }
            _ => out.push_str(line),
        }
        if i == open && !added.is_empty() {
            // The line before might lack its own terminator only at the very end of the file; not here.
            out.push_str(&format!("{indent}{BEGIN} (config={}) ===={eol}", preset.id));
            out.push_str(&format!("{indent}// {}{NOTE}{eol}", preset.name));
            for (k, v) in &added {
                out.push_str(&format!("{indent}\"{k}\"\t\t\"{v}\"{eol}"));
            }
            out.push_str(&format!("{indent}{END}{eol}"));
        }
    }
    // A preset that only edits existing keys still needs its marker so the status knows the config.
    if added.is_empty() && !edits.is_empty() {
        let mut marked = String::with_capacity(out.len() + 120);
        for (i, line) in out.split_inclusive('\n').enumerate() {
            marked.push_str(line);
            if i == open {
                marked.push_str(&format!("{indent}{BEGIN} (config={}) ===={eol}{indent}// {}{NOTE}{eol}{indent}{END}{eol}", preset.id, preset.name));
            }
        }
        out = marked;
    }
    // whatever the config holds, taking it out must give the same file back
    if has_foreign(&out) || remove(&out) != clean {
        return Err(PerfError::Unsafe);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GI: &str = "\"GameInfo\"\r\n{\r\n\tConVars\r\n\t{\t \r\n\t\t\"rate\"\r\n\t\t{\r\n\t\t\t\"max\"\t\"1000000\"\r\n\t\t}\r\n\t\t// Networking\r\n\t\t\"sv_minrate\"\t\"98304\"\r\n\t\t\"fps_max\" 400 // cap\r\n\t}\r\n\tSceneSystem\r\n\t{\r\n\t}\r\n}";

    fn p(entries: &[(&str, &str)]) -> Preset {
        Preset {
            id: "t".into(),
            name: "T".into(),
            skipped: 0,
            entries: entries.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        }
    }

    #[test]
    fn foreign_overlay_comes_out_and_old_values_return() {
        let dirty = "RenderSystem\r\n{\r\n\t\tIndexBufferPoolSizeMB 128 // dmm-perf was 32\r\n\t\t\"VulkanStagingPMBSizeLimitMB\" \"768\" // dmm-perf was \"384\"\r\n\t\t\"MinDXLevel\"\t\t\"80\" // dmm-perf added\r\n}\r\nConVars\r\n{\r\n\t\t// ==== Deadlock Mod Manager \u{b7} Performance BEGIN (config=x) ====\r\n\t\t// note [dmm-perf]\r\n\t\t\"a\" \"1\"\r\n\t\t// ==== Deadlock Mod Manager \u{b7} Performance END ====\r\n\t\t\"keep\" \"1\"\r\n}\r\n";
        assert!(has_foreign(dirty));
        let clean = remove_foreign(dirty).unwrap();
        assert_eq!(clean, "RenderSystem\r\n{\r\n\t\tIndexBufferPoolSizeMB 32\r\n\t\t\"VulkanStagingPMBSizeLimitMB\" \"384\"\r\n}\r\nConVars\r\n{\r\n\t\t\"keep\" \"1\"\r\n}\r\n");
        assert!(!has_foreign(&clean));
    }

    #[test]
    fn real_file_foreign_overlay_cleans_up() {
        let Ok(path) = std::env::var("GI_SAMPLE") else { return };
        let text = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
        if !has_foreign(&text) {
            return;
        }
        let clean = remove_foreign(&text).expect("clean");
        assert!(!has_foreign(&clean) && !clean.contains("dmm-perf"));
        // the 270-line overlay block goes, the rest of the file stays
        assert!(clean.len() < text.len() && clean.len() * 3 > text.len(), "{} -> {}", text.len(), clean.len());
        let lines: Vec<&str> = clean.split_inclusive('\n').collect();
        assert!(convars_span(&lines).is_some());
        // our own overlay can now be applied on top
        assert!(apply(&clean, &p(&[("fps_max", "0"), ("new_key", "1")])).is_ok());
    }

    #[test]
    fn foreign_overlay_with_unknown_marker_is_left_alone() {
        assert!(matches!(remove_foreign("ConVars\n{\n\"a\" \"1\" // dmm-perf something new\n}\n"), Err(PerfError::ForeignUnrecognized(_))));
    }

    #[test]
    fn apply_then_remove_is_byte_identical() {
        let preset = p(&[("sv_minrate", "1"), ("fps_max", "0"), ("new_key", "true")]);
        let applied = apply(GI, &preset).unwrap();
        assert!(applied.contains("\"new_key\"\t\t\"true\""), "{applied}");
        assert!(applied.contains("\"sv_minrate\"\t\"1\" // guddion-perf was \"98304\""), "{applied}");
        assert!(applied.contains("\"fps_max\" \"0\" // cap // guddion-perf was 400") || applied.contains("\"fps_max\" \"0\""), "{applied}");
        assert_eq!(remove(&applied), GI);
        let st = status(&applied);
        assert_eq!(st.applied.as_deref(), Some("t"));
        assert_eq!(st.settings, 3);
        assert_eq!(st.name.as_deref(), Some("T"));
        let mut kept = applied_entries(&applied);
        kept.sort();
        assert_eq!(kept, [("fps_max", "0"), ("new_key", "true"), ("sv_minrate", "1")].map(|(a, b)| (a.to_string(), b.to_string())));
    }

    #[test]
    fn switching_presets_does_not_stack() {
        let a = apply(GI, &p(&[("new_key", "1")])).unwrap();
        let mut second = p(&[("other", "2")]);
        second.id = "u".into();
        let b = apply(&a, &second).unwrap();
        assert!(!b.contains("new_key") && b.contains("other"));
        assert_eq!(remove(&b), GI);
    }

    #[test]
    fn nested_keys_are_not_touched_and_only_edits_still_marked() {
        let applied = apply(GI, &p(&[("max", "5"), ("sv_minrate", "7")])).unwrap();
        assert!(applied.contains("\"max\"\t\"1000000\""), "a key inside `rate` stays: {applied}");
        assert!(applied.contains("config=t"));
        assert_eq!(status(&applied).name.as_deref(), Some("T"));
        assert_eq!(remove(&applied), GI);
    }

    #[test]
    fn no_convars_block_is_an_error() {
        assert_eq!(apply("\"GameInfo\"\n{\n}\n", &p(&[("a", "1")])), Err(PerfError::NoConVars));
    }

    #[test]
    fn a_config_of_an_earlier_version_can_be_kept_and_taken_out() {
        let old = GI.replace("\t{\t \r\n", &format!("\t{{\t \r\n\t\t{BEGIN} (config=sqooky-max-fps) ====\r\n\t\t// Max FPS by Sqooky [guddion-perf]\r\n\t\t\"a\"\t\t\"1\"\r\n\t\t{END}\r\n"));
        let st = status(&old);
        assert_eq!((st.applied.as_deref(), st.name.as_deref(), st.settings), (Some("sqooky-max-fps"), Some("Max FPS by Sqooky"), 1));
        assert_eq!(applied_entries(&old), [("a".to_string(), "1".to_string())]);
        assert_eq!(remove(&old), GI);
    }

    #[test]
    fn a_config_that_cannot_be_taken_out_again_is_refused() {
        let mut bad = p(&[("a", "1")]);
        bad.name = format!("x\n{END}\n\"b\" \"2\"\n");
        assert_eq!(apply(GI, &bad), Err(PerfError::Unsafe));
        let mut foreign = p(&[("a", "1")]);
        foreign.name = "dmm-perf".into();
        assert_eq!(apply(GI, &foreign), Err(PerfError::Unsafe));
    }

    /// Runs on a copy of the real file when `GI_SAMPLE` points at one (skipped otherwise).
    #[test]
    fn real_game_file_round_trip() {
        let Ok(path) = std::env::var("GI_SAMPLE") else { return };
        let text = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
        // a config that is applied now can be kept whole
        let kept = applied_entries(&text);
        assert_eq!(kept.len(), status(&text).settings);
        let lines: String = kept.iter().map(|(k, v)| format!("\"{k}\" \"{v}\"\n")).collect();
        let again = crate::game::graphics_sets::parse(&lines);
        println!("applied {:?}: {} settings, {} kept, {} left out", status(&text).name, kept.len(), again.entries.len(), again.skipped);
        let base = remove(&text);
        let pr = &p(&[("fps_max", "0"), ("kae_new_key", "1")]);
        if has_foreign(&base) {
            assert_eq!(apply(&base, pr), Err(PerfError::ForeignOverlay));
            return;
        }
        {
            let out = apply(&base, pr).unwrap();
            assert_ne!(out, base, "{}", pr.id);
            assert_eq!(remove(&out), base, "{}", pr.id);
            assert_eq!(status(&out).applied.as_deref(), Some(pr.id.as_str()));
            assert!(crate::install::gameinfo::ensure_addons_path(&out) == crate::install::gameinfo::ensure_addons_path(&base), "SearchPaths result must not change: {}", pr.id);
        }
    }
}
