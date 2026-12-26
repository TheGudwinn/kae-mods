//! The player's own entrance: a picture that flies onto the screen when their hero's ultimate is used.
//!
//! The package holds the pictures, one panel script of ours (`entrance.js`) and the ability bar's layout with a line
//! that loads the script. It lies in the folder `gameinfo.gi` lists before the mods, so it takes no load slot and no
//! other mod can push it out; a mod that changes the same layout has its copy taken as the base, so both work.
use super::compat::COMPAT_DIR;
use super::kv3_tree::{self, Node};
use super::resource::block_table;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const PACKAGE_FILE: &str = "pak03_dir.vpk";
/// The layout the script rides on.
pub const LAYOUT: &str = "panorama/layout/hud_abilities.vxml_c";
const SCRIPT: &str = "panorama/scripts/kae_entrance.vjs_c";
const SCRIPT_SOURCE: &str = include_str!("entrance.js");
const PICTURES: &str = "panorama/images/kae";
/// The game's own interface sounds that can go with an entrance: the event and the recording it plays first.
pub const SOUNDS: [(&str, &str); 6] = [
    ("UI.RevealRank", "sounds/ui/ui_ranked_rankup_01.vsnd_c"),
    ("UI.Ranked.Calibration.Complete", "sounds/ui/ui_calibration_complete_01.vsnd_c"),
    ("UI.MatchIntro.Transition", "sounds/ui/ui_match_intro_transition_01.vsnd_c"),
    ("UI.SeasonalAchievement", "sounds/ui/ui_achievement_toast_seasonal.vsnd_c"),
    ("UI.Ranked.WinStreak.Appear", "sounds/ui/ui_ranked_win_streak_appear_01.vsnd_c"),
    ("UI.PostGame.HeroXPReward_LevelUp", "sounds/ui/ui_draft_item_appear_enhanced.vsnd_c"),
];
pub const MOTIONS: [&str; 4] = ["fly", "slam", "rise", "fade"];
const MAX_SIDE: u32 = 4096;

pub fn package(citadel: &Path) -> PathBuf {
    citadel.join(COMPAT_DIR).join(PACKAGE_FILE)
}

/// One hero's entrance, ready to be written.
pub struct Show<'a> {
    pub hero: &'a str,
    /// The number the game knows the hero by.
    pub hero_id: i64,
    pub motion: &'a str,
    pub sound: Option<&'a str>,
    pub seconds: f32,
    /// PNG layers of one size: the background with its frame, the hero, the words.
    pub back: &'a [u8],
    pub figure: &'a [u8],
    pub title: &'a [u8],
}

#[derive(Serialize)]
struct Told<'a> {
    motion: &'a str,
    seconds: f32,
    sound: Option<&'a str>,
    images: BTreeMap<&'static str, String>,
}

/// Width and height of a PNG.
pub fn png_size(png: &[u8]) -> Result<(u16, u16), String> {
    let head = png.get(..24).filter(|h| h.starts_with(b"\x89PNG\r\n\x1a\n") && &h[12..16] == b"IHDR").ok_or("not_a_picture")?;
    let side = |at: usize| Some(u32::from_be_bytes(head[at..at + 4].try_into().ok()?)).filter(|n| (1..=MAX_SIDE).contains(n)).and_then(|n| u16::try_from(n).ok());
    Ok((side(16).ok_or("picture_too_large")?, side(20).ok_or("picture_too_large")?))
}

/// A compiled resource: the header, the table of blocks and the blocks on 16-byte boundaries.
fn resource(version: u16, blocks: &[([u8; 4], &[u8])]) -> Vec<u8> {
    let mut out = vec![0u8; 16 + blocks.len() * 12];
    for (i, (name, data)) in blocks.iter().enumerate() {
        out.resize(out.len().next_multiple_of(16), 0);
        let (entry, at) = (16 + i * 12, out.len());
        out[entry..entry + 4].copy_from_slice(name);
        out[entry + 4..entry + 8].copy_from_slice(&((at - entry - 4) as u32).to_le_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    let total = out.len() as u32;
    out[0..4].copy_from_slice(&total.to_le_bytes());
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[6..8].copy_from_slice(&version.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&(blocks.len() as u32).to_le_bytes());
    out
}

/// What a compiled file says it was made from. The game does not check it; an empty answer to every question.
fn edits(source: &str, compiler: &str) -> Vec<u8> {
    let empty = || Node::list(vec![]);
    let input = Node::map(vec![("m_RelativeFilename", Node::text(source)), ("m_SearchPath", Node::text("citadel"))]);
    kv3_tree::write(&Node::map(vec![
        ("m_InputDependencies", Node::list(vec![input])),
        ("m_AdditionalInputDependencies", empty()),
        ("m_ArgumentDependencies", empty()),
        ("m_SpecialDependencies", Node::list(vec![Node::map(vec![("m_String", Node::text("Kae Mods")), ("m_CompilerIdentifier", Node::text(compiler))])])),
        ("m_SpecialInputDependencies", empty()),
        ("m_AdditionalRelatedFiles", empty()),
        ("m_ChildResourceList", empty()),
        ("m_WeakReferenceList", empty()),
        ("m_SearchableUserData", Node::map(vec![])),
    ]))
}

/// A texture that keeps the PNG as it is, the way the game's own interface pictures do: the header, then the file.
pub fn texture(path: &str, png: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = png_size(png)?;
    let mut data = Vec::with_capacity(40);
    data.extend(1u16.to_le_bytes());
    data.extend(0x88u16.to_le_bytes()); // the flags of the game's interface pictures
    data.extend([0u8; 16]); // reflectivity, used by lighting only
    data.extend(w.to_le_bytes());
    data.extend(h.to_le_bytes());
    data.extend(1u16.to_le_bytes());
    data.extend([16, 1]); // PNG_RGBA, one mip
    data.extend([0u8; 4]);
    data.extend(8u32.to_le_bytes());
    data.extend(0u32.to_le_bytes()); // no extra data
    let red = edits(&path.replace("_png.vtex_c", ".png"), "CompileTexture");
    let mut out = resource(1, &[(*b"RED2", &red), (*b"DATA", &data)]);
    out.extend_from_slice(png);
    Ok(out)
}

/// The script with the heroes it has pictures for.
fn script(shows: &[Show]) -> Result<Vec<u8>, String> {
    let told: BTreeMap<i64, Told> = shows
        .iter()
        .map(|s| {
            let images = ["back", "figure", "title"].into_iter().map(|layer| (layer, format!("{}_{layer}", s.hero))).collect();
            (s.hero_id, Told { motion: s.motion, seconds: s.seconds.clamp(0.8, 5.0), sound: s.sound, images })
        })
        .collect();
    let source = SCRIPT_SOURCE.replacen("/*SHOWS*/{}", &serde_json::to_string(&told).map_err(|e| e.to_string())?, 1);
    let red = edits("panorama/scripts/kae_entrance.vjs", "CompileJavaScript");
    Ok(resource(4, &[(*b"RED2", &red), (*b"DATA", source.as_bytes())]))
}

/// The layout with a line that loads our script.
pub fn with_script(layout: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "layout_unknown".to_string();
    let blocks = block_table(layout).ok_or_else(bad)?;
    let part = |name: &[u8; 4]| blocks.iter().position(|b| b.0 == *name).ok_or_else(bad);
    let (laco, data) = (part(b"LaCo")?, part(b"DATA")?);
    let mut doc = kv3_tree::read(&layout[blocks[laco].1..blocks[laco].1 + blocks[laco].2])?;
    let file = SCRIPT.trim_end_matches("_c");
    if !doc.has_text(SCRIPT) && !doc.has_text(file) {
        let name = SCRIPT.trim_end_matches("_c").to_string() + "_c";
        let at = || Node::pair(1, 1);
        let reference = Node::map(vec![("eType", Node::text("REFERENCE_COMPILED")), ("name", Node::text(&name))]);
        let include = Node::map(vec![("eType", Node::text("INCLUDE")), ("child", reference), ("sourceLineColumn", at())]);
        let children = doc
            .get_mut("m_AST")
            .and_then(|n| n.get_mut("m_pRoot"))
            .and_then(|n| n.get_mut("vecChildren"))
            .ok_or_else(bad)?;
        let kinds: Vec<String> = children.items().iter().map(|c| c.field("eType").and_then(Node::string).unwrap_or_default().to_string()).collect();
        // one scripts section per layout: a mod that already has one gets our line added to it
        let added = match kinds.iter().position(|k| k == "SCRIPTS") {
            Some(i) => children.child_mut(i).is_some_and(|scripts| add_include(scripts, include)),
            None => {
                let section = Node::map(vec![("eType", Node::text("SCRIPTS")), ("child", include), ("sourceLineColumn", at())]);
                let after = kinds.iter().position(|k| k == "STYLES").map_or(0, |i| i + 1);
                children.insert(after, section)
            }
        };
        if !added {
            return Err(bad());
        }
    }
    let code = kv3_tree::write(&doc);
    let mut sum = crc32fast::hash(&code).to_le_bytes().to_vec();
    sum.extend([0, 0]);
    let out = super::resource::replace_block_at(layout, laco, &code)?;
    super::resource::replace_block_at(&out, data, &sum)
}

/// A section holds one child or a list of them.
fn add_include(section: &mut super::kv3_tree::Node, include: Node) -> bool {
    if let Some(list) = section.get_mut("vecChildren") {
        let end = list.items().len();
        return list.insert(end, include);
    }
    let Some(first) = section.get("child").cloned() else { return section.set("child", include) };
    section.remove("child");
    section.set("vecChildren", Node::list(vec![first, include]))
}

/// The whole package. `layout` is the ability bar as the game would load it without us.
pub fn build(shows: &[Show], layout: &[u8]) -> Result<Vec<u8>, String> {
    let mut files: Vec<(String, Vec<u8>)> = vec![(LAYOUT.into(), with_script(layout)?), (SCRIPT.into(), script(shows)?)];
    for s in shows {
        for (layer, png) in [("back", s.back), ("figure", s.figure), ("title", s.title)] {
            let path = format!("{PICTURES}/{}_{layer}_png.vtex_c", s.hero);
            let bytes = texture(&path, png)?;
            files.push((path, bytes));
        }
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    Ok(crate::install::vpk::build_vpk(&refs))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1x1 transparent PNG.
    pub const DOT: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0, 1, 0,
        0, 5, 0, 1, 0x0d, 0x0a, 0x2d, 0xb4, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn layout(sections: Vec<Node>) -> Vec<u8> {
        let doc = Node::map(vec![("m_AST", Node::map(vec![("m_pRoot", Node::map(vec![("eType", Node::text("ROOT")), ("vecChildren", Node::list(sections))]))]))]);
        resource(0, &[(*b"RED2", b"x"), (*b"DATA", &[0; 6]), (*b"LaCo", &kv3_tree::write(&doc))])
    }

    fn section(kind: &str, extra: Vec<(&str, Node)>) -> Node {
        let mut fields = vec![("eType", Node::text(kind))];
        fields.extend(extra);
        Node::map(fields)
    }

    fn code_of(file: &[u8]) -> Node {
        kv3_tree::read(crate::game::resource::block(file, *b"LaCo").unwrap()).unwrap()
    }

    #[test]
    fn the_script_is_added_once() {
        let other = || section("INCLUDE", vec![("name", Node::text("other.vjs_c"))]);
        for sections in [vec![section("STYLES", vec![])], vec![section("SCRIPTS", vec![("child", other())])], vec![section("SCRIPTS", vec![("vecChildren", Node::list(vec![other()]))])]] {
            let had_script = sections.iter().any(|s| s.get("child").is_some() || s.get("vecChildren").is_some());
            let once = with_script(&layout(sections)).unwrap();
            let code = code_of(&once);
            assert!(code.has_text(SCRIPT));
            assert_eq!(code.has_text("other.vjs_c"), had_script);
            let sum = crate::game::resource::data_block(&once).unwrap();
            assert_eq!(sum[..4], crc32fast::hash(crate::game::resource::block(&once, *b"LaCo").unwrap()).to_le_bytes());
            assert_eq!(with_script(&once).unwrap(), once, "a second time changes nothing");
        }
        assert!(with_script(b"not a layout").is_err());
    }

    #[test]
    fn the_package_holds_the_pictures_the_script_names() {
        let show = Show { hero: "atlas", hero_id: 6, motion: "slam", sound: Some("UI.RevealRank"), seconds: 90.0, back: DOT, figure: DOT, title: DOT };
        let package = build(&[show], &layout(vec![section("STYLES", vec![])])).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pak03_dir.vpk");
        std::fs::write(&file, &package).unwrap();
        let read = kae_source2::vpk_extract::VpkArchive::open(&file).unwrap();
        let picture = read.read_file("panorama/images/kae/atlas_figure_png.vtex_c").unwrap();
        let header = u32::from_le_bytes(picture[..4].try_into().unwrap()) as usize;
        assert_eq!(&picture[header..], DOT);
        assert_eq!(crate::game::resource::data_block(&picture).unwrap().len(), 40);
        let js = read.read_file(SCRIPT).unwrap();
        let js = String::from_utf8_lossy(crate::game::resource::data_block(&js).unwrap()).into_owned();
        assert!(js.contains(r#""6":{"motion":"slam","seconds":5.0,"sound":"UI.RevealRank""#) && js.contains(r#""figure":"atlas_figure""#));
        assert!(read.has_file(LAYOUT));
    }

    #[test]
    fn only_a_picture_is_taken() {
        assert_eq!(png_size(DOT).unwrap(), (1, 1));
        assert!(png_size(b"GIF89a").is_err());
        assert!(texture("a_png.vtex_c", &DOT[..10]).is_err());
    }
}
