//! Graphics configs the player adds: `ConVars` values read from a file or from pasted text.
//!
//! The text comes from anywhere, and what is read ends up in `gameinfo.gi`, so only plain
//! `name -> value` pairs are taken: a name is a word, a value has nothing that could open or close
//! a block or a string. Everything else is counted and left out.
use super::perf::{self, Preset};
use crate::install::gameinfo::write_atomic;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;
const MAX_NAME: usize = 60;

/// Console commands a `.cfg` may hold: they do something once and are not settings.
const COMMANDS: &[&str] = &["alias", "bind", "bindtoggle", "clear", "con_logfile", "connect", "disconnect", "echo", "exec", "exec_async", "host_writeconfig", "incrementvar", "map", "play", "quit", "say", "say_team", "toggle", "unbind", "unbindall", "wait"];

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub entries: Vec<(String, String)>,
    /// Lines that look like something but were not taken.
    pub skipped: usize,
}

fn good_name(s: &str) -> bool {
    s.len() <= 128 && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !COMMANDS.contains(&s.to_ascii_lowercase().as_str())
}

fn good_value(s: &str) -> bool {
    s.len() <= 256 && !s.chars().any(|c| c.is_control() || matches!(c, '"' | '{' | '}' | '\\'))
}

/// The words of a line, quotes taken off. `None` when a quote is not closed.
fn words(code: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut rest = code.trim_start();
    while !rest.is_empty() {
        let end;
        if let Some(q) = rest.strip_prefix('"') {
            end = q.find('"')? + 2;
            out.push(q[..end - 2].to_string());
        } else {
            end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
            out.push(rest[..end].to_string());
        }
        rest = rest[end..].trim_start();
    }
    Some(out)
}

/// A line cut at `;`, `{` and `}` outside quotes; the braces are pieces of their own.
fn pieces(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut from, mut quoted) = (0, false);
    for (i, c) in code.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' | '{' | '}' if !quoted => {
                out.push(&code[from..i]);
                if c != ';' {
                    out.push(&code[i..i + 1]);
                }
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&code[from..]);
    out.into_iter().map(str::trim).filter(|p| !p.is_empty()).collect()
}

/// Reads a whole `gameinfo.gi`, a piece of one or a `.cfg`. With a `ConVars` block only that block counts.
pub fn parse(text: &str) -> Parsed {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().flat_map(|l| pieces(perf::code_part(l))).collect();
    let is_convars = |p: &str| p.trim_matches('"').eq_ignore_ascii_case("ConVars");
    let has_block = lines.windows(2).any(|w| is_convars(w[0]) && w[1] == "{");

    let mut order: Vec<(String, String)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut skipped = 0;
    let mut depth = 0usize;
    let mut block: Option<usize> = None; // depth inside the ConVars block
    let mut last = "";
    for p in lines {
        match p {
            "{" => {
                depth += 1;
                if block.is_none() && is_convars(last) {
                    block = Some(depth);
                }
            }
            "}" => {
                if block == Some(depth) {
                    block = None;
                }
                depth = depth.saturating_sub(1);
            }
            _ if if has_block { block == Some(depth) } else { depth == 0 } => match words(p).as_deref() {
                Some([k, v]) if good_name(k) && good_value(v) && order.len() < MAX_ENTRIES => match at.get(&k.to_ascii_lowercase()) {
                    // as in the game, the last line wins
                    Some(&i) => order[i].1 = v.clone(),
                    None => {
                        at.insert(k.to_ascii_lowercase(), order.len());
                        order.push((k.clone(), v.clone()));
                    }
                },
                Some([_]) if p.starts_with('"') || is_convars(p) => {} // the name of a nested block
                _ => skipped += 1,
            },
            _ => {}
        }
        last = p;
    }
    Parsed { entries: order, skipped }
}

/// A name that is safe in a comment of `gameinfo.gi`.
fn clean_name(name: &str) -> String {
    let one_line: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    one_line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect::<String>().trim().to_string()
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("own-").is_some_and(|n| !n.is_empty() && n.len() <= 20 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn path_of(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if valid_id(id) { Ok(dir.join(format!("{id}.json"))) } else { Err("config_gone".into()) }
}

/// All added configs, the oldest first. A file that cannot be read is passed over.
pub fn list(dir: &Path) -> Vec<Preset> {
    let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Preset> = files
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json").filter(|i| valid_id(i))?;
            get(dir, id).ok()
        })
        .collect();
    out.sort_by_key(|p| p.id[4..].parse::<u64>().unwrap_or(0));
    out
}

/// One config. The file may have been edited by hand, so its values are checked again.
pub fn get(dir: &Path, id: &str) -> Result<Preset, String> {
    let bytes = std::fs::read(path_of(dir, id)?).map_err(|_| "config_gone".to_string())?;
    let mut p: Preset = serde_json::from_slice(&bytes).map_err(|_| "config_gone".to_string())?;
    p.id = id.to_string();
    p.name = clean_name(&p.name);
    p.entries.retain(|(k, v)| good_name(k) && good_value(v));
    Ok(p)
}

pub fn add(dir: &Path, name: &str, parsed: Parsed) -> Result<Preset, String> {
    if parsed.entries.is_empty() {
        return Err("config_empty".into());
    }
    let base = clean_name(name);
    if base.is_empty() {
        return Err("empty_name".into());
    }
    let have = list(dir);
    let taken = |n: &str| have.iter().any(|p| p.name.to_lowercase() == n.to_lowercase());
    let mut name = base.clone();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base} ({n})");
        n += 1;
    }
    let mut stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1);
    while dir.join(format!("own-{stamp}.json")).exists() {
        stamp += 1;
    }
    let p = Preset { id: format!("own-{stamp}"), name, skipped: parsed.skipped, entries: parsed.entries };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_atomic(&path_of(dir, &p.id)?, &serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(p)
}

pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    std::fs::remove_file(path_of(dir, id)?).map_err(|_| "config_gone".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(p: &Parsed) -> Vec<(&str, &str)> {
        p.entries.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }

    #[test]
    fn a_whole_gameinfo_gives_only_its_convars() {
        let p = parse("\u{feff}\"GameInfo\"\r\n{\r\n\tgame \"citadel\"\r\n\tConVars\r\n\t{\t \r\n\t\t\"rate\"\r\n\t\t{\r\n\t\t\t\"max\"\t\"1000000\"\r\n\t\t}\r\n\t\t// off: \"no\" \"1\"\r\n\t\t\"fps_max\" 400 // cap\r\n\t\tr_shadows \"0\"\r\n\t}\r\n\tRenderSystem\r\n\t{\r\n\t\t\"x\" \"1\"\r\n\t}\r\n}");
        assert_eq!(pairs(&p), [("fps_max", "400"), ("r_shadows", "0")]);
        assert_eq!(p.skipped, 0);
    }

    #[test]
    fn the_brace_may_be_on_the_same_line() {
        assert_eq!(pairs(&parse("ConVars {\n\"a\" \"1\"\n}\nb 2\n")), [("a", "1")]);
    }

    #[test]
    fn a_cfg_gives_settings_and_no_commands() {
        let p = parse("// mine\nfps_max 0; r_a \"1 2\"\nbind \"x\" \"say hi\"\nexec other\n\"r_b\" \"\"\nFPS_MAX 240\n+attack\n-high\nr_c 1 2\n");
        assert_eq!(pairs(&p), [("fps_max", "240"), ("r_a", "1 2"), ("r_b", "")]);
        assert_eq!(p.skipped, 5);
    }

    #[test]
    fn nothing_that_could_break_the_game_file_gets_in() {
        let p = parse("\"a\" \"1}\"\n\"b\" \"x\\\"\n\"c d\" \"1\"\n\"/e\" \"1\"\n\"f\" \"1\n\"ok\" \"1\"\n");
        assert_eq!(pairs(&p), [("ok", "1")]);
        assert!(parse("just some words here\n<html>\n").entries.is_empty());
    }

    #[test]
    fn configs_are_kept_named_and_deleted() {
        let dir = std::env::temp_dir().join(format!("kae-graphics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let one = || parse("fps_max 0");
        assert_eq!(add(&dir, "x", parse("")).unwrap_err(), "config_empty");
        assert_eq!(add(&dir, " \n ", one()).unwrap_err(), "empty_name");
        let a = add(&dir, "My\nset", one()).unwrap();
        let b = add(&dir, "my set", one()).unwrap();
        assert_eq!((a.name.as_str(), b.name.as_str()), ("My set", "my set (2)"));
        std::fs::write(dir.join("own-1.json"), "broken").unwrap();
        assert_eq!(list(&dir).iter().map(|p| p.id.clone()).collect::<Vec<_>>(), [a.id.clone(), b.id.clone()]);
        assert!(get(&dir, "../game_prefs").is_err() && remove(&dir, "own-1/../x").is_err());
        remove(&dir, &a.id).unwrap();
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
