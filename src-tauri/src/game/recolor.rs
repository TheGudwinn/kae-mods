//! Recoloured hero textures. What is kept is the recipe (which texture of which mod, how the colour changes), not
//! the picture: the textures are made from the installed files and put in a package of their own in the folder that
//! `gameinfo.gi` lists before the mods. Mod files stay as their authors made them, no load slot is taken, and a mod
//! that is updated, switched off or moved is followed by building the package again.
use super::compat::COMPAT_DIR;
use crate::install::pak_order::{slot_of, DISABLED_SUFFIX};
use crate::library::scan::ExistingAddon;
use serde::{Deserialize, Serialize};
use source2_model::{vpk_extract::VpkArchive, vtex_write};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// `pak01` of the folder holds the repaired models (see `compat`).
pub const PACKAGE_FILE: &str = "pak02_dir.vpk";
/// Changes when the same recipe starts to give different bytes.
const WRITER: u32 = 1;

pub fn package(citadel: &Path) -> PathBuf {
    citadel.join(COMPAT_DIR).join(PACKAGE_FILE)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tint {
    /// Degrees, -180..=180.
    pub hue: f32,
    /// 1 = as it was, 0..=2.
    pub saturation: f32,
    pub brightness: f32,
}

impl Tint {
    /// Within the limits of the sliders; `None` when it changes nothing.
    pub fn clean(self) -> Option<Tint> {
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let t = Tint { hue: within(self.hue, -180.0, 180.0, 0.0), saturation: within(self.saturation, 0.0, 2.0, 1.0), brightness: within(self.brightness, 0.0, 2.0, 1.0) };
        (t != Tint { hue: 0.0, saturation: 1.0, brightness: 1.0 }).then_some(t)
    }
}

/// Whose texture the recipe is for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Game,
    /// `crc` finds the file whatever the mod is called now; `id` (mods this app installed) also after an update.
    Mod { crc: u32, id: Option<i64> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recolor {
    pub texture: String,
    pub from: Source,
    #[serde(flatten)]
    pub tint: Tint,
}

/// Addon file name (without `.disabled`) -> the mod of this app it belongs to.
pub type Owners = HashMap<String, i64>;

pub fn plain(name: &str) -> &str {
    name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name)
}

fn crc_in(addon: &ExistingAddon, texture: &str) -> Option<u32> {
    addon.entries.as_ref().ok()?.iter().find(|f| f.path.eq_ignore_ascii_case(texture)).map(|f| f.crc)
}

/// Where a texture comes from when this addon is looked at: the addon itself, or the game when it has no such file.
pub fn source_in(addon: Option<&ExistingAddon>, owners: &Owners, texture: &str) -> Source {
    match addon.and_then(|a| crc_in(a, texture).map(|crc| (a, crc))) {
        Some((a, crc)) => Source::Mod { crc, id: owners.get(plain(&a.file_name)).copied() },
        None => Source::Game,
    }
}

pub fn same_source(kept: &Source, now: &Source) -> bool {
    match (kept, now) {
        (Source::Game, Source::Game) => true,
        (Source::Mod { crc, id }, Source::Mod { crc: c, id: i }) => crc == c || (id.is_some() && id == i),
        _ => false,
    }
}

/// The addon whose copy of the texture the game shows, if any mod has one.
fn winner<'a>(addons: &'a [ExistingAddon], texture: &str) -> Option<&'a ExistingAddon> {
    addons.iter().filter(|a| !a.disabled && crc_in(a, texture).is_some()).min_by_key(|a| slot_of(&a.file_name).unwrap_or(u8::MAX))
}

pub struct Job {
    texture: String,
    tint: Tint,
    /// The addon to take the texture from; `None` = the game.
    file: Option<PathBuf>,
    sign: String,
}

impl Job {
    pub fn texture(&self) -> &str {
        &self.texture
    }
}

/// The recipes that show right now: those whose own texture is the one the game would draw.
pub fn jobs(recipes: &[Recolor], addons: &[ExistingAddon], owners: &Owners, game_pak: &Path) -> Vec<Job> {
    let stamp = std::fs::metadata(game_pak).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    let mut out: BTreeMap<String, Job> = BTreeMap::new();
    for r in recipes {
        let top = winner(addons, &r.texture);
        let now = source_in(top, owners, &r.texture);
        if !same_source(&r.from, &now) {
            continue;
        }
        let from = match now {
            Source::Game => stamp.clone(),
            Source::Mod { crc, .. } => format!("{crc:08x}"),
        };
        let sign = format!("{WRITER}|{from}|{}|{}|{}", r.tint.hue, r.tint.saturation, r.tint.brightness);
        out.insert(r.texture.clone(), Job { texture: r.texture.clone(), tint: r.tint, file: top.map(|a| a.path.clone()), sign });
    }
    out.into_values().collect()
}

/// What the package was made of, kept next to the recipes.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Built {
    pub size: u64,
    pub signs: BTreeMap<String, String>,
}

pub fn up_to_date(jobs: &[Job], built: &Built, package: &Path) -> bool {
    let size = std::fs::metadata(package).map(|m| m.len()).unwrap_or(0);
    size == built.size && jobs.len() == built.signs.len() && jobs.iter().all(|j| built.signs.get(&j.texture) == Some(&j.sign))
}

/// Makes the package; textures that did not change since the last one are taken from it. Empty bytes: nothing to
/// show, no package is needed. Textures that could not be repainted are named with the reason and stay as they were.
pub fn build(jobs: &[Job], built: &Built, package: &Path, game_pak: &Path) -> Result<(Vec<u8>, Built, Vec<(String, String)>), String> {
    let old = std::fs::metadata(package).is_ok_and(|m| m.len() == built.size).then(|| VpkArchive::open(package).ok()).flatten();
    let mut open: HashMap<&Path, VpkArchive> = HashMap::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut skipped = Vec::new();
    for j in jobs {
        if built.signs.get(&j.texture) == Some(&j.sign) {
            if let Some(b) = old.as_ref().and_then(|o| o.extract_entry(&j.texture).ok()) {
                files.push((j.texture.clone(), b));
                continue;
            }
        }
        let from = j.file.as_deref().unwrap_or(game_pak);
        if !open.contains_key(from) {
            open.insert(from, VpkArchive::open(from).map_err(|e| e.to_string())?);
        }
        let t = j.tint;
        match open[from].extract_entry(&j.texture).and_then(|b| vtex_write::repaint(b, |p| vtex_write::shift(p, t.hue, t.saturation, t.brightness))) {
            Ok(b) => files.push((j.texture.clone(), b)),
            Err(e) => skipped.push((j.texture.clone(), e.to_string())),
        }
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let bytes = if refs.is_empty() { Vec::new() } else { crate::install::vpk::build_vpk(&refs) };
    let now = Built { size: bytes.len() as u64, signs: jobs.iter().map(|j| (j.texture.clone(), j.sign.clone())).collect() };
    Ok((bytes, now, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::vpk::build_vpk;
    use crate::library::scan::scan_addons;

    const T: &str = "models/heroes_wip/a/materials/a_color.vtex_c";
    const RED: Tint = Tint { hue: 120.0, saturation: 1.0, brightness: 1.0 };

    /// A 4x4 RGBA texture of one colour.
    fn texture(px: [u8; 4]) -> Vec<u8> {
        let mut data = vec![0u8; 40];
        data[0] = 1;
        for at in [20, 22, 24] {
            data[at] = if at == 24 { 1 } else { 4 };
        }
        data[26] = 4;
        data[27] = 1;
        let mut out = Vec::new();
        out.extend(68u32.to_le_bytes());
        out.extend(12u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(8u32.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(b"DATA");
        out.extend(8u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(data);
        out.extend(px.repeat(16));
        out
    }

    fn shown(package: &Path) -> Vec<u8> {
        let b = VpkArchive::open(package).unwrap().extract_entry(T).unwrap();
        b[b.len() - 4..].to_vec()
    }

    #[test]
    fn a_recolour_follows_its_own_mod() {
        let dir = tempfile::tempdir().unwrap();
        let (addons, game, pkg) = (dir.path().join("addons"), dir.path().join("pak01_dir.vpk"), dir.path().join("pak02_dir.vpk"));
        std::fs::create_dir_all(&addons).unwrap();
        std::fs::write(&game, build_vpk(&[(T, &texture([10, 20, 30, 255]))])).unwrap();
        std::fs::write(addons.join("pak05_dir.vpk"), build_vpk(&[(T, &texture([255, 0, 0, 255]))])).unwrap();
        let mut owners = Owners::from([("pak05_dir.vpk".to_string(), 7)]);
        let all = scan_addons(&addons).unwrap();
        let recipes = [Recolor { texture: T.into(), from: source_in(all.first(), &owners, T), tint: RED }];
        assert_eq!(recipes[0].from, Source::Mod { crc: crc32fast::hash(&texture([255, 0, 0, 255])), id: Some(7) });

        let j = jobs(&recipes, &all, &owners, &game);
        let (bytes, built, skipped) = build(&j, &Built::default(), &pkg, &game).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        std::fs::write(&pkg, bytes).unwrap();
        assert_eq!(shown(&pkg), [0, 255, 0, 255]);
        assert!(up_to_date(&j, &built, &pkg));

        // another mod in front of it shows its own texture: the recolour steps aside
        std::fs::write(addons.join("pak02_dir.vpk"), build_vpk(&[(T, &texture([1, 2, 3, 255]))])).unwrap();
        assert!(jobs(&recipes, &scan_addons(&addons).unwrap(), &owners, &game).is_empty());
        std::fs::remove_file(addons.join("pak02_dir.vpk")).unwrap();

        // moved to another slot: found by its content; updated: found by the mod
        std::fs::rename(addons.join("pak05_dir.vpk"), addons.join("pak09_dir.vpk")).unwrap();
        assert_eq!(jobs(&recipes, &scan_addons(&addons).unwrap(), &Owners::new(), &game).len(), 1);
        std::fs::write(addons.join("pak09_dir.vpk"), build_vpk(&[(T, &texture([0, 255, 0, 255]))])).unwrap();
        owners = Owners::from([("pak09_dir.vpk".to_string(), 7)]);
        let j = jobs(&recipes, &scan_addons(&addons).unwrap(), &owners, &game);
        assert!(!up_to_date(&j, &built, &pkg));
        let (bytes, _, _) = build(&j, &built, &pkg, &game).unwrap();
        std::fs::write(&pkg, bytes).unwrap();
        assert_eq!(shown(&pkg), [0, 0, 255, 255]);

        // switched off: the game's own texture shows and stays as it is
        std::fs::rename(addons.join("pak09_dir.vpk"), addons.join("pak09_dir.vpk.disabled")).unwrap();
        let all = scan_addons(&addons).unwrap();
        let none = jobs(&recipes, &all, &owners, &game);
        assert!(none.is_empty() && build(&none, &built, &pkg, &game).unwrap().0.is_empty());
        // a recipe for the game's hero does show then
        let own = [Recolor { texture: T.into(), from: Source::Game, tint: RED }];
        assert_eq!(jobs(&own, &all, &owners, &game).len(), 1);
    }

    #[test]
    fn a_tint_that_changes_nothing_is_no_recipe() {
        assert_eq!(Tint { hue: 0.0, saturation: 1.0, brightness: 1.0 }.clean(), None);
        assert_eq!(Tint { hue: 500.0, saturation: f32::NAN, brightness: 9.0 }.clean(), Some(Tint { hue: 180.0, saturation: 1.0, brightness: 2.0 }));
    }
}
