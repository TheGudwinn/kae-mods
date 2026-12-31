//! Files a mod carries as whole copies of the game's own: texts, sound event lists, interface layouts. A copy made
//! before a game update hides what the update added. Texts are completed (only missing lines are added), a sound
//! list can be swapped for the game's on request, a layout can only be switched off. The mods are never changed.
use super::resource::{data_block, kv3_strings};
use crate::install::vpk::{read_entry, read_vpk_entries};
use crate::library::scan::ExistingAddon;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DataFix {
    /// Mod file name as in the addons folder.
    pub file: String,
    pub path: String,
    /// `text_old` | `events_old` | `hud_old`
    pub kind: &'static str,
    /// How many lines, events or panels of the game the copy lacks.
    pub missing: usize,
    /// `needs`: to be repaired (or, for a layout, only the author can). `fixed`: covered by our package.
    /// `offered`: a sound list that changes only when the player asks.
    pub state: &'static str,
}

/// The mark in the keep list that says: use the game's sound list instead of this copy.
pub fn game_mark(content_hash: &str) -> String {
    format!("game:{content_hash}")
}

/// `"key"` of a `"key" "value"` line of a game text file.
fn line_key(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('"')?;
    let (key, tail) = rest.split_once('"')?;
    tail.trim_start().starts_with('"').then_some(key)
}

/// The mod's text file with the lines of the game it lacks added at the end of its token list. `None` when it lacks
/// nothing or either file is not UTF-8 text of the expected shape.
pub fn merge_text(mine: &[u8], game: &[u8]) -> Option<(Vec<u8>, usize)> {
    let (mine, game) = (std::str::from_utf8(mine).ok()?, std::str::from_utf8(game).ok()?);
    let have: BTreeSet<String> = mine.lines().filter_map(line_key).map(str::to_lowercase).collect();
    let add: Vec<&str> = game.lines().filter(|l| line_key(l).is_some_and(|k| k != "Language" && !have.contains(&k.to_lowercase()))).collect();
    if add.is_empty() || have.is_empty() {
        return None;
    }
    // the file ends with the brace of the token list and then the brace of the file
    let outer = mine.rfind('}')?;
    let tokens = mine[..outer].rfind('}')?;
    let nl = if mine.contains("\r\n") { "\r\n" } else { "\n" };
    let start = mine[..tokens].rfind('\n').map_or(tokens, |i| i + 1);
    let mut out = String::with_capacity(mine.len() + add.iter().map(|l| l.len() + 2).sum::<usize>());
    out.push_str(&mine[..start]);
    for l in &add {
        out.push_str(l);
        out.push_str(nl);
    }
    out.push_str(&mine[start..]);
    Some((out.into_bytes(), add.len()))
}

/// Event names of a compiled sound list: the dotted strings of its data.
fn event_names(res: &[u8]) -> Option<BTreeSet<Vec<u8>>> {
    let strings = kv3_strings(data_block(res)?).ok()?;
    Some(strings.split(|c| *c == 0).filter(|s| s.contains(&b'.') && !s.contains(&b'/') && !s.contains(&b' ')).map(<[u8]>::to_vec).collect())
}

/// Panel ids written in a compiled layout (the source text is kept inside it).
fn panel_ids(res: &[u8]) -> BTreeSet<Vec<u8>> {
    const MARK: &[u8] = b"id=\"";
    let mut out = BTreeSet::new();
    let mut i = 0;
    while let Some(at) = res[i..].windows(MARK.len()).position(|w| w == MARK) {
        let from = i + at + MARK.len();
        let Some(len) = res[from..].iter().position(|c| *c == b'"') else { break };
        // `class="…"` and the like end in other letters before `id="`
        if at + i == 0 || res[i + at - 1].is_ascii_whitespace() {
            out.insert(res[from..from + len].to_vec());
        }
        i = from + len;
    }
    out
}

fn slot(f: &str) -> u32 {
    crate::install::pak_order::slot_of(f).map_or(u32::MAX, u32::from)
}

/// What the enabled mods carry that is out of date, and the files our package should hold for it.
pub fn scan(addons: &[ExistingAddon], game_pak: &Path, package: &BTreeMap<String, Vec<u8>>, keep: &BTreeSet<String>) -> (Vec<DataFix>, BTreeMap<String, Vec<u8>>) {
    let (mut found, mut want) = (Vec::new(), BTreeMap::new());
    let (Some(citadel), Ok(game)) = (game_pak.parent(), read_vpk_entries(game_pak)) else { return (found, want) };
    let in_game: BTreeMap<&str, usize> = game.entries.iter().enumerate().map(|(i, e)| (e.path.as_str(), i)).collect();
    // the game's copy: texts lie beside the archives, the rest inside
    let theirs = |p: &str| std::fs::read(citadel.join(p)).ok().or_else(|| in_game.get(p).and_then(|i| read_entry(game_pak, &game, &game.entries[*i]).ok()));
    let mut order: Vec<&ExistingAddon> = addons.iter().filter(|a| !a.disabled).collect();
    order.sort_by_key(|a| slot(&a.file_name));
    let mut seen = BTreeSet::new();
    for a in order {
        let Ok(data) = read_vpk_entries(&a.path) else { continue };
        for e in &data.entries {
            let text = e.path.starts_with("resource/localization/") && e.path.ends_with(".txt");
            let events = e.path.ends_with(".vsndevts_c");
            let hud = e.path.starts_with("panorama/layout/") && e.path.ends_with(".vxml_c");
            // the game loads the copy of the highest mod only
            if !(text || events || hud) || !seen.insert(e.path.clone()) {
                continue;
            }
            let (Ok(mine), Some(game_copy)) = (read_entry(&a.path, &data, e), theirs(&e.path)) else { continue };
            let held = package.get(&e.path);
            let fix = |kind, missing, state| DataFix { file: a.file_name.clone(), path: e.path.clone(), kind, missing, state };
            if text {
                let Some((merged, missing)) = merge_text(&mine, &game_copy) else { continue };
                found.push(fix("text_old", missing, if held == Some(&merged) { "fixed" } else { "needs" }));
                want.insert(e.path.clone(), merged);
            } else if events {
                let (Some(m), Some(g)) = (event_names(&mine), event_names(&game_copy)) else { continue };
                let missing = g.difference(&m).count();
                if missing == 0 {
                    continue;
                }
                if keep.contains(&game_mark(&crate::install::journal::content_hash(&mine))) {
                    found.push(fix("events_old", missing, if held == Some(&game_copy) { "fixed" } else { "needs" }));
                    want.insert(e.path.clone(), game_copy);
                } else {
                    found.push(fix("events_old", missing, "offered"));
                }
            } else {
                let missing = panel_ids(&game_copy).difference(&panel_ids(&mine)).count();
                if missing > 0 {
                    found.push(fix("hud_old", missing, "needs"));
                }
            }
        }
    }
    (found, want)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "\"lang\"\r\n{\r\n\t\"Language\" \"english\"\r\n\t\"Tokens\"\r\n\t{\r\n\t\t\"a\"\t\"A\"\r\n\t\t\"new\"\t\"New \\\"hero\\\"\"\r\n\t}\r\n}\r\n";

    #[test]
    fn missing_lines_are_added_inside_the_token_list_and_nothing_else_changes() {
        let mine = "\"lang\"\r\n{\r\n\t\"Language\" \"english\"\r\n\t\"Tokens\"\r\n\t{\r\n\t\t\"A\"\t\"Mine\"\r\n\t}\r\n}\r\n";
        let (out, n) = merge_text(mine.as_bytes(), GAME.as_bytes()).unwrap();
        assert_eq!(n, 1);
        assert_eq!(String::from_utf8(out.clone()).unwrap(), mine.replace("\t\"Mine\"\r\n", "\t\"Mine\"\r\n\t\t\"new\"\t\"New \\\"hero\\\"\"\r\n"));
        assert!(merge_text(&out, GAME.as_bytes()).is_none());
        assert!(merge_text(b"not a text file", GAME.as_bytes()).is_none());
    }

    #[test]
    fn panel_ids_are_read_from_a_layout() {
        let ids = panel_ids(b"<Panel id=\"Top\" class=\"x\"><Label  id=\"Name\" dialogid=\"no\"/>");
        assert_eq!(ids, [b"Name".to_vec(), b"Top".to_vec()].into());
    }
}
