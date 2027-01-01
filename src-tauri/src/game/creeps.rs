//! Colours of the lane troopers, on top of the KaeMods creep mod. A head takes its colour from a short expression
//! in a material (`our team ? friend : enemy`), bodies and weapons from the mod's textures. Three kinds share the
//! head materials, so the melee trooper and the medic get copies of their own that their models are pointed to.
//! Everything goes into the launcher's package, which the game reads before the mods.
use super::{hats, wear};
use super::kv3::Kv3;
use super::recolor::{self, Job};
use super::resource::{block_table, replace_block_at};
use crate::library::scan::ExistingAddon;
use kae_source2::vpk_extract::VpkArchive;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const KINDS: [&str; 3] = ["ranged", "melee", "medic"];

const T: &str = "models/npc_units/troopers";
const WAX: &str = "amber_trooper_01/materials/amber_trooper_01_wax";
const SKIN: &str = "sapphire_trooper_01/materials/sapphire_trooper_01";
const MELEE_HEAD: &str = "sapphire_trooper_01_melee/materials/sapphire_trooper_melee_head";
const SKIN_COLOR: &str = "sapphire_trooper_01/materials/sapphire_trooper_01_color_psd_4287f894";
const SKIN_MASK: &str = "sapphire_trooper_01/materials/sapphire_trooper_01_damage_mask_psd_af8ca4af";

/// Render attribute `$ent_local_team`, then a branch over two `float3` (the game's expression byte code).
const HEAD: [u8; 10] = [0x19, 0xb1, 0xd5, 0xe9, 0xe4, 0x04, 10, 0, 31, 0];
const LENGTH: usize = 50;

/// `#rrggbb` of the two sides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    pub friend: String,
    pub enemy: String,
}

/// The thing a trooper wears. Places are in model units from where the thing sits by default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hat {
    pub id: String,
    /// Forward, to the side, up.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Degrees.
    pub turn: f32,
    pub tilt: f32,
    pub size: f32,
}

impl Hat {
    pub fn sane(&self) -> bool {
        let within = |v: f32, most: f32| v.is_finite() && v.abs() <= most;
        super::hats::model(&self.id).is_some() && [self.x, self.y, self.z].into_iter().all(|v| within(v, 60.0)) && within(self.turn, 180.0) && within(self.tilt, 180.0) && (0.2..=4.0).contains(&self.size)
    }
}

/// What the player chose for one kind; nothing = as the mod has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// The weapon of the melee trooper, the banner of the medic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hat: Option<Hat>,
}

/// Kind -> choice.
pub type Choices = BTreeMap<String, Choice>;

pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let at = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

/// The material takes linear light, a colour picker gives sRGB.
fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0).round() as u8
}

/// Where the expression starts, when the bytes there have its whole shape.
fn places(b: &[u8]) -> Vec<usize> {
    let shape = |e: &[u8]| {
        let color = |from: usize| (0..3).all(|i| e[from + i * 5] == 0x07) && e[from + 15..from + 18] == [0x06, 0x19, 0x00];
        e.starts_with(&HEAD) && color(10) && e[28..31] == [0x02, 49, 0] && color(31) && e[49] == 0
    };
    b.windows(LENGTH).enumerate().filter(|(_, e)| shape(e)).map(|(i, _)| i).collect()
}

/// The colours a material of the mod holds.
pub fn read(material: &[u8]) -> Option<Colors> {
    let at = *places(material).first()?;
    let hex = |from: usize| {
        let c: Vec<String> = (0..3).map(|i| format!("{:02x}", srgb(f32::from_le_bytes(material[from + i * 5 + 1..from + i * 5 + 5].try_into().unwrap())))).collect();
        format!("#{}", c.concat())
    };
    Some(Colors { friend: hex(at + 10), enemy: hex(at + 31) })
}

fn set_colors(mut material: Vec<u8>, colors: &Colors) -> Result<Vec<u8>, String> {
    let (friend, enemy) = (rgb(&colors.friend).ok_or("bad_color")?, rgb(&colors.enemy).ok_or("bad_color")?);
    let found = places(&material);
    if found.is_empty() {
        return Err("no_team_colors".into());
    }
    for at in found {
        for (from, color) in [(at + 10, friend), (at + 31, enemy)] {
            for (i, c) in color.into_iter().enumerate() {
                material[from + i * 5 + 1..from + i * 5 + 5].copy_from_slice(&linear(c).to_le_bytes());
            }
        }
    }
    Ok(material)
}

/// The number Source 2 knows a resource path by (MurmurHash64B of the lower case path).
pub(crate) fn resource_id(path: &str) -> u64 {
    const M: u32 = 0x5bd1_e995;
    let d = path.to_ascii_lowercase().into_bytes();
    let (mut h1, mut h2) = (0xEDAB_CDEFu32 ^ d.len() as u32, 0u32);
    let mut words = d.chunks_exact(4);
    for (i, w) in words.by_ref().enumerate() {
        let mut k = u32::from_le_bytes(w.try_into().unwrap()).wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        // whole pairs go to the two halves in turn, a single word left over goes to the first
        let paired = i / 2 < d.len() / 8;
        let h = if paired && i % 2 == 1 { &mut h2 } else { &mut h1 };
        *h = h.wrapping_mul(M) ^ k;
    }
    let rest = words.remainder();
    if !rest.is_empty() {
        for (i, b) in rest.iter().enumerate() {
            h2 ^= (*b as u32) << (8 * i);
        }
        h2 = h2.wrapping_mul(M);
    }
    h1 = (h1 ^ (h2 >> 18)).wrapping_mul(M);
    h2 = (h2 ^ (h1 >> 22)).wrapping_mul(M);
    h1 = (h1 ^ (h2 >> 17)).wrapping_mul(M);
    h2 = (h2 ^ (h1 >> 19)).wrapping_mul(M);
    (h1 as u64) << 32 | h2 as u64
}

fn replace_all(bytes: &mut [u8], from: &[u8], to: &[u8]) {
    let found: Vec<usize> = bytes.windows(from.len()).enumerate().filter(|(_, w)| *w == from).map(|(i, _)| i).collect();
    for at in found {
        bytes[at..at + to.len()].copy_from_slice(to);
    }
}

/// Points every reference of a compiled resource from one path to another of the same length.
fn rename(mut res: Vec<u8>, from: &str, to: &str) -> Result<Vec<u8>, String> {
    assert_eq!(from.len(), to.len());
    let count = block_table(&res).ok_or("resource header")?.len();
    // strings of packed blocks first, then the plain list of references
    for i in 0..count {
        let (_, start, size) = block_table(&res).ok_or("resource header")?[i];
        let Ok(mut doc) = Kv3::open(&res[start..start + size]) else { continue };
        if doc.rename(from, to) > 0 {
            let new = doc.finish();
            res = replace_block_at(&res, i, &new)?;
        }
    }
    let (old, new) = (resource_id(from).to_le_bytes(), resource_id(to).to_le_bytes());
    for (name, start, size) in block_table(&res).ok_or("resource header")? {
        let end = start + size;
        if name == *b"RERL" {
            replace_all(&mut res[start..end], &old, &new);
        }
        // the list of references, and a material of the mod, which is not packed
        if name == *b"RERL" || (name == *b"DATA" && Kv3::open(&res[start..end]).is_err()) {
            replace_all(&mut res[start..end], from.as_bytes(), to.as_bytes());
        }
    }
    Ok(res)
}

/// Paints an uncompressed texture of the mod in one colour, its drawing kept as brightness. Texels the mask marks
/// (the head of the Sapphire skin) stay.
fn paint(mut tex: Vec<u8>, color: [u8; 3], mask: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let shape = |t: &[u8]| -> Result<(usize, usize, usize, usize), String> {
        let (_, start, size) = block_table(t).ok_or("resource header")?.into_iter().find(|b| b.0 == *b"DATA").ok_or("no DATA block")?;
        let head = t.get(start..start + 40).ok_or("short texture")?;
        let side = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]) as usize;
        if size != 40 || head[26] != 4 {
            return Err("not_a_plain_texture".into());
        }
        Ok((side(20), side(22), head[27] as usize, start + 40))
    };
    let (w, h, mips, pixels) = shape(&tex)?;
    let mask = match mask {
        Some(m) => {
            let (mw, mh, ..) = shape(m)?;
            // the largest mip is the last one in the file
            Some((m.get(m.len().checked_sub(mw * mh * 4).ok_or("short mask")?..).ok_or("short mask")?, mw, mh))
        }
        None => None,
    };
    let mut at = pixels;
    for level in (0..mips).rev() {
        let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
        let part = tex.get_mut(at..at + lw * lh * 4).ok_or("short texture")?;
        for (i, p) in part.chunks_exact_mut(4).enumerate() {
            if let Some((m, mw, mh)) = mask {
                let (x, y) = ((i % lw) * mw / lw, (i / lw) * mh / lh);
                if m[(y * mw + x) * 4] > 127 {
                    continue;
                }
            }
            // the same curve as `bodyShade` of the page
            let luma = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
            let k = 0.25 + 0.75 * (luma / 118.0).min(1.0);
            for c in 0..3 {
                p[c] = (color[c] as f32 * k).round() as u8;
            }
        }
        at += lw * lh * 4;
    }
    Ok(tex)
}

/// How one file of the package is made from the file it stands for.
#[derive(Debug, Clone, Default)]
pub struct Recipe {
    pub colors: Option<Colors>,
    pub paint: Option<[u8; 3]>,
    pub mask: Option<String>,
    pub renames: Vec<(String, String)>,
    pub hat: Option<Hat>,
}

pub fn make(mut bytes: Vec<u8>, recipe: &Recipe, mask: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    if let Some(c) = &recipe.colors {
        bytes = set_colors(bytes, c)?;
    }
    if let Some(c) = recipe.paint {
        bytes = paint(bytes, c, mask.as_deref())?;
    }
    for (from, to) in &recipe.renames {
        bytes = rename(bytes, from, to)?;
    }
    if let Some(hat) = &recipe.hat {
        // a thing that left the catalogue is not worn
        if let (Some(model), Some(place)) = (hats::model(&hat.id), hats::place(&hat.id)) {
            bytes = wear::wear(bytes, model, hat, &place)?;
        }
    }
    Ok(bytes)
}

/// The texture of a part of a kind, both sides of the map. The Sapphire skin is one for all kinds and listed apart.
fn textures(kind: &str, part: &str) -> &'static [&'static str] {
    match (kind, part) {
        ("ranged", "body") => &["amber_trooper_01/materials/amber_trooper_01_body_color_png_6c05e08"],
        ("melee", "body") => &["amber_trooper_01_melee/materials/amber_trooper_01_melee_color_png_d3046051"],
        ("medic", "body") => &["amber_medic_01/materials/amber_medic_01_body_color_png_8618077a"],
        ("melee", "extra") => &[
            "amber_trooper_01_melee/materials/amber_trooper_01_melee_weapon_color_png_5db4f208",
            "sapphire_trooper_01_melee/materials/sapphire_trooper_01_melee_weapon_color_png_331c7ced",
        ],
        ("medic", "extra") => &[
            "amber_medic_01/materials/amber_medic_01_banner_color_png_55f65f8b",
            "sapphire_medic_01/materials/sapphire_medic_01_banner_color_png_15544026",
        ],
        _ => &[],
    }
}

fn models(kind: &str) -> [String; 2] {
    let name = match kind {
        "melee" => "trooper_01_melee",
        "medic" => "medic_01",
        _ => "trooper_01",
    };
    ["amber", "sapphire"].map(|side| format!("{T}/{side}_{name}/{side}_{name}.vmdl_c"))
}

/// One file of the package: where it goes, what it is made of, and how.
pub struct Made {
    pub to: String,
    pub of: String,
    pub recipe: Recipe,
}

/// The files the choices need. `original` are the colours the mod has; nothing chosen = no files.
pub fn plan(choices: &Choices, original: &Colors) -> Vec<Made> {
    let none = Choice::default();
    let of_kind = |k: &str| choices.get(k).unwrap_or(&none);
    if KINDS.iter().all(|k| *of_kind(k) == none) {
        return Vec::new();
    }
    let colors = |c: &Choice| Colors { friend: c.friend.clone().unwrap_or_else(|| original.friend.clone()), enemy: c.enemy.clone().unwrap_or_else(|| original.enemy.clone()) };
    let mut out = Vec::new();
    let mut add = |to: String, of: String, recipe: Recipe| out.push(Made { to, of, recipe });
    let vmat = |p: &str| format!("{T}/{p}.vmat_c");
    let vtex = |p: &str| format!("{T}/{p}.vtex_c");
    for kind in KINDS {
        let choice = of_kind(kind);
        let body = choice.body.as_deref().and_then(rgb);
        // names of the same length as the shared ones
        let (wax, skin, skin_color) = match kind {
            "melee" => (WAX.replace("_wax", "_wm1"), SKIN.replace("sapphire_trooper_01/materials/sapphire_trooper_01", "sapphire_trooper_01/materials/sapphire_trooper_m1"), SKIN_COLOR.replace("materials/sapphire_trooper_01", "materials/sapphire_trooper_m1")),
            "medic" => (WAX.replace("_wax", "_wd1"), SKIN.replace("sapphire_trooper_01/materials/sapphire_trooper_01", "sapphire_trooper_01/materials/sapphire_trooper_d1"), SKIN_COLOR.replace("materials/sapphire_trooper_01", "materials/sapphire_trooper_d1")),
            _ => (WAX.to_string(), SKIN.to_string(), SKIN_COLOR.to_string()),
        };
        let own = kind != "ranged";
        let refs = |from: &str, to: &str, ext: &str| if own { vec![(format!("{T}/{from}.{ext}"), format!("{T}/{to}.{ext}"))] } else { Vec::new() };
        add(vmat(&wax), vmat(WAX), Recipe { colors: Some(colors(choice)), renames: refs(WAX, &wax, "vmat"), ..Default::default() });
        let mut skin_refs = refs(SKIN, &skin, "vmat");
        skin_refs.extend(refs(SKIN_COLOR, &skin_color, "vtex"));
        add(vmat(&skin), vmat(SKIN), Recipe { colors: Some(colors(choice)), renames: skin_refs, ..Default::default() });
        if own || body.is_some() {
            add(vtex(&skin_color), vtex(SKIN_COLOR), Recipe { paint: body, mask: body.map(|_| vtex(SKIN_MASK)), renames: refs(SKIN_COLOR, &skin_color, "vtex"), ..Default::default() });
        }
        if own || choice.hat.is_some() {
            let [amber, sapphire] = models(kind);
            add(amber.clone(), amber, Recipe { renames: refs(WAX, &wax, "vmat"), hat: choice.hat.clone(), ..Default::default() });
            add(sapphire.clone(), sapphire, Recipe { renames: refs(SKIN, &skin, "vmat"), hat: choice.hat.clone(), ..Default::default() });
        }
        if kind == "melee" {
            add(vmat(MELEE_HEAD), vmat(MELEE_HEAD), Recipe { colors: Some(colors(choice)), ..Default::default() });
        }
        for (part, color) in [("body", body), ("extra", choice.extra.as_deref().and_then(rgb))] {
            if color.is_some() {
                for t in textures(kind, part) {
                    add(vtex(t), vtex(t), Recipe { paint: color, ..Default::default() });
                }
            }
        }
    }
    out
}

/// The file of the creep mod that is switched off, to offer switching it on.
pub fn switched_off(addons: &[ExistingAddon]) -> Option<&ExistingAddon> {
    let file = format!("{T}/{WAX}.vmat_c");
    addons.iter().filter(|a| a.disabled).find(|a| VpkArchive::open(&a.path).ok().and_then(|v| v.read_file(&file).ok()).is_some_and(|b| read(&b).is_some()))
}

/// The colours of the mod as the game would draw it now, and the addon it is in. `None`: not installed or off.
pub fn found(addons: &[ExistingAddon]) -> Option<(&ExistingAddon, Colors)> {
    let file = format!("{T}/{WAX}.vmat_c");
    let top = recolor::winner(addons, &file)?;
    let bytes = VpkArchive::open(&top.path).ok()?.read_file(&file).ok()?;
    Some((top, read(&bytes)?))
}

pub fn kept(path: &Path) -> Choices {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Nothing without the mod: switched off or removed, its colours leave the package too.
pub fn jobs(path: &Path, addons: &[ExistingAddon], game_pak: &Path) -> Vec<Job> {
    let choices = kept(path);
    let Some((_, original)) = found(addons) else { return Vec::new() };
    let stamp = recolor::stamp(game_pak);
    let chosen = serde_json::to_string(&choices).unwrap_or_default();
    plan(&choices, &original)
        .into_iter()
        .map(|m| {
            let top = recolor::winner(addons, &m.of);
            let from = match recolor::source_in(top, &recolor::Owners::new(), &m.of) {
                recolor::Source::Mod { crc, .. } => format!("{crc:08x}"),
                recolor::Source::Game => stamp.clone(),
            };
            Job::creep(&m.to, &m.of, m.recipe, top.map(|a| a.path.clone()), format!("creeps12|{from}|{chosen}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(friend: [f32; 3], enemy: [f32; 3]) -> Vec<u8> {
        let color = |c: [f32; 3]| c.iter().flat_map(|v| [&[0x07u8][..], &v.to_le_bytes()].concat()).chain([0x06, 0x19, 0x00]).collect::<Vec<u8>>();
        [b"before".as_slice(), &HEAD, &color(friend), &[0x02, 49, 0], &color(enemy), &[0x00], b"after"].concat()
    }

    fn original() -> Colors {
        Colors { friend: "#b345ff".into(), enemy: "#ff3027".into() }
    }

    #[test]
    fn the_two_colors_are_replaced_and_nothing_else() {
        let was = material([0.45, 0.06, 1.0], [1.0, 0.03, 0.02]);
        assert_eq!(read(&was).unwrap(), original());
        let want = Colors { friend: "#00ff80".into(), enemy: "#102030".into() };
        let now = set_colors(was.clone(), &want).unwrap();
        assert_eq!(read(&now).unwrap(), want);
        assert_eq!(now.len(), was.len());
        assert!(now.starts_with(b"before") && now.ends_with(b"after"));
        assert_eq!(set_colors(b"a plain material".to_vec(), &want).unwrap_err(), "no_team_colors");
    }

    #[test]
    fn nothing_chosen_needs_no_files_and_copies_keep_the_length_of_names() {
        assert!(plan(&Choices::new(), &original()).is_empty());
        let one = Choices::from([("medic".to_string(), Choice { friend: Some("#00ff00".into()), ..Default::default() })]);
        let made = plan(&one, &original());
        for m in &made {
            for (from, to) in &m.recipe.renames {
                assert_eq!(from.len(), to.len(), "{from} -> {to}");
                assert_ne!(from, to);
            }
        }
        let to: std::collections::HashSet<&str> = made.iter().map(|m| m.to.as_str()).collect();
        assert_eq!(to.len(), made.len(), "one file per path");
    }

    /// `KAE_CREEPS` = the built mod, `KAE_CITADEL` = the game. Builds every file and draws every model with them.
    #[test]
    fn the_real_files_are_built_and_the_models_still_open() {
        let (Ok(creeps), Ok(citadel)) = (std::env::var("KAE_CREEPS"), std::env::var("KAE_CITADEL")) else { return };
        let game = std::sync::Arc::new(VpkArchive::open(&Path::new(&citadel).join("pak01_dir.vpk")).unwrap());
        let own = VpkArchive::open(Path::new(&creeps)).unwrap().then_look_in(vec![game.clone()]);
        let colors = read(&own.read_file(&format!("{T}/{WAX}.vmat_c")).unwrap()).unwrap();
        assert_eq!(colors, original());
        let all = Choice { friend: Some("#00c8ff".into()), enemy: Some("#ffd000".into()), body: Some("#406040".into()), extra: Some("#808080".into()), hat: None };
        let choices: Choices = KINDS.iter().map(|k| (k.to_string(), all.clone())).collect();
        let mut files = Vec::new();
        for m in plan(&choices, &colors) {
            let mask = m.recipe.mask.as_ref().map(|p| own.read_file(p).unwrap());
            let bytes = make(own.read_file(&m.of).unwrap(), &m.recipe, mask).unwrap_or_else(|e| panic!("{}: {e}", m.to));
            for (from, to) in &m.recipe.renames {
                let has = |b: &[u8], s: &str| crate::game::resource::contains(b, s.as_bytes());
                if m.to.ends_with(".vmdl_c") {
                    let texts: Vec<Vec<u8>> = block_table(&bytes).unwrap().into_iter().map(|(_, start, size)| crate::game::resource::kv3_strings(&bytes[start..start + size]).unwrap_or_else(|_| bytes[start..start + size].to_vec())).collect();
                    assert!(texts.iter().all(|t| !has(t, from)), "{} still names {from}", m.to);
                    assert!(texts.iter().any(|t| has(t, to)), "{} never names {to}", m.to);
                } else if m.to.ends_with(".vmat_c") {
                    assert!(!has(&bytes, from) && has(&bytes, to), "{} {from}", m.to);
                }
            }
            files.push((m.to, bytes));
        }
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pak02_dir.vpk"), crate::install::vpk::build_vpk(&refs)).unwrap();
        let built = VpkArchive::open(&dir.path().join("pak02_dir.vpk")).unwrap().then_look_in(vec![std::sync::Arc::new(own)]);
        for kind in KINDS {
            for model in models(kind) {
                let glb = kae_source2::model_as_glb(&built, &model).unwrap().glb;
                let text = String::from_utf8_lossy(&glb);
                assert!(glb.len() > 10_000, "{model}");
                assert!(!text.contains("fallback"), "{model}");
            }
        }
    }

    /// What "Apply" does, into a folder of its own. `KAE_CREEPS`, `KAE_CITADEL` as above.
    #[test]
    fn the_jobs_of_kept_choices_make_the_whole_package() {
        let (Ok(creeps), Ok(citadel)) = (std::env::var("KAE_CREEPS"), std::env::var("KAE_CITADEL")) else { return };
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(&creeps, dir.path().join("pak07_dir.vpk")).unwrap();
        let choice = Choice { friend: Some("#00ff00".into()), body: Some("#8a5a2a".into()), ..Default::default() };
        let choices = Choices::from([("medic".to_string(), choice)]);
        std::fs::write(dir.path().join("creeps.json"), serde_json::to_vec(&choices).unwrap()).unwrap();
        let addons = crate::library::scan::scan_addons(dir.path()).unwrap();
        let game = Path::new(&citadel).join("pak01_dir.vpk");
        let jobs = jobs(&dir.path().join("creeps.json"), &addons, &game);
        let (bytes, built, skipped) = recolor::build(&jobs, &Default::default(), &dir.path().join("pak02_dir.vpk"), &game).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(built.signs.len(), jobs.len());
        assert!(!jobs.is_empty() && !bytes.is_empty());
    }

    #[test]
    fn a_switched_off_creep_mod_is_noticed() {
        let Ok(creeps) = std::env::var("KAE_CREEPS") else { return };
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(&creeps, dir.path().join("pak07_dir.vpk.disabled")).unwrap();
        let addons = crate::library::scan::scan_addons(dir.path()).unwrap();
        assert!(found(&addons).is_none());
        assert_eq!(switched_off(&addons).map(|a| a.disabled), Some(true));
    }

    /// The hash agrees with the game's own list of references.
    #[test]
    fn a_resource_is_known_by_the_same_number_as_in_the_game() {
        let Ok(citadel) = std::env::var("KAE_CITADEL") else { return };
        let game = VpkArchive::open(&Path::new(&citadel).join("pak01_dir.vpk")).unwrap();
        let model = game.read_file(&models("medic")[0]).unwrap();
        let path = format!("{T}/{WAX}.vmat");
        assert!(crate::game::resource::contains(&model, &resource_id(&path).to_le_bytes()));
    }
}
