//! Recoloured hero textures and ability effects. What is kept is the recipe (which texture of which mod, how the colour changes), not
//! the picture: the textures are made from the installed files and put in a package of their own in the folder that
//! `gameinfo.gi` lists before the mods. Mod files stay as their authors made them, no load slot is taken, and a mod
//! that is updated, switched off or moved is followed by building the package again.
use super::compat::COMPAT_DIR;
use crate::install::pak_order::{slot_of, DISABLED_SUFFIX};
use crate::library::scan::ExistingAddon;
use serde::{Deserialize, Serialize};
use kae_source2::{kv3, vpk_extract::VpkArchive, vtex_write, Resource};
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
    /// Only colours around this hue (0..360 degrees); `None` = all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<f32>,
}

/// Changes nothing.
pub const AS_IS: Tint = Tint { hue: 0.0, saturation: 1.0, brightness: 1.0, only: None };

impl Tint {
    /// Within the limits of the sliders; `None` when it changes nothing.
    pub fn clean(self) -> Option<Tint> {
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let t = Tint { hue: within(self.hue, -180.0, 180.0, 0.0), saturation: within(self.saturation, 0.0, 2.0, 1.0), brightness: within(self.brightness, 0.0, 2.0, 1.0), only: self.only.filter(|h| h.is_finite()).map(|h| h.rem_euclid(360.0)) };
        (Tint { only: None, ..t } != AS_IS).then_some(t)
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
    /// The file: a texture (`.vtex_c`) or an effect (`.vpcf_c`).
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
pub fn winner<'a>(addons: &'a [ExistingAddon], texture: &str) -> Option<&'a ExistingAddon> {
    addons.iter().filter(|a| !a.disabled && crc_in(a, texture).is_some()).min_by_key(|a| slot_of(&a.file_name).unwrap_or(u8::MAX))
}

enum Make {
    Paint(Tint),
    /// The bytes of this file as they are.
    Copy(String),
    /// Pictures of the player on places of "My city".
    City(Vec<(&'static str, PathBuf)>),
    /// A file of the creep mod or of the game remade with the player's colours: what it is made of, and how.
    Creep(String, super::creeps::Recipe),
    Sound(PathBuf),
    Picture(PathBuf),
}

pub struct Job {
    texture: String,
    make: Make,
    /// The addon to take the texture from; `None` = the game.
    file: Option<PathBuf>,
    sign: String,
}

impl Job {
    /// `to` in the package is the file `of` of an addon or, without one, of the game.
    pub fn copy(to: &str, of: &str, addon: Option<PathBuf>, sign: String) -> Job {
        Job { texture: to.into(), make: Make::Copy(of.into()), file: addon, sign }
    }

    /// The game's sound file `to` with the player's recording in it.
    pub fn sound(to: &str, recording: PathBuf, addon: Option<PathBuf>, sign: String) -> Job {
        Job { texture: to.into(), make: Make::Sound(recording), file: addon, sign }
    }

    /// The texture `to` with the player's picture on the whole of it.
    pub fn picture(to: &str, picture: PathBuf, addon: Option<PathBuf>, sign: String) -> Job {
        Job { texture: to.into(), make: Make::Picture(picture), file: addon, sign }
    }

    pub fn city(texture: &str, pictures: Vec<(&'static str, PathBuf)>, addon: Option<PathBuf>, sign: String) -> Job {
        Job { texture: texture.into(), make: Make::City(pictures), file: addon, sign }
    }

    pub fn creep(to: &str, of: &str, recipe: super::creeps::Recipe, addon: Option<PathBuf>, sign: String) -> Job {
        Job { texture: to.into(), make: Make::Creep(of.into(), recipe), file: addon, sign }
    }

    pub fn texture(&self) -> &str {
        &self.texture
    }
}

/// Changes with every update of the game.
pub fn stamp(game_pak: &Path) -> String {
    std::fs::metadata(game_pak).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default()
}

/// The recipes that show right now: those whose own texture is the one the game would draw.
pub fn jobs(recipes: &[Recolor], addons: &[ExistingAddon], owners: &Owners, game_pak: &Path) -> Vec<Job> {
    let stamp = stamp(game_pak);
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
        let sign = format!("{WRITER}|{from}|{}|{}|{}", r.tint.hue, r.tint.saturation, r.tint.brightness) + &r.tint.only.map(|h| format!("|{h}")).unwrap_or_default();
        out.insert(r.texture.clone(), Job { texture: r.texture.clone(), make: Make::Paint(r.tint), file: top.map(|a| a.path.clone()), sign });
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

/// The file with its colours changed.
fn paint(path: &str, bytes: Vec<u8>, t: Tint) -> Result<Vec<u8>, String> {
    let shift = |p| vtex_write::shift_only(p, t.only, t.hue, t.saturation, t.brightness);
    if !path.ends_with(super::effects::EXT) {
        return vtex_write::repaint(bytes, shift).map_err(|e| e.to_string());
    }
    let res = Resource::parse(bytes).map_err(|e| e.to_string())?;
    let data = res.section_bytes("DATA").ok_or("no DATA block")?;
    let changed = kv3::recolour(data, |[r, g, b]| {
        let [r, g, b, _] = shift([r, g, b, 255]);
        [r, g, b]
    });
    match changed.map_err(|e| e.to_string())? {
        Some((new, ..)) => super::resource::replace_data_block(&res.data, &new),
        None => Ok(res.data),
    }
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
            if let Some(b) = old.as_ref().and_then(|o| o.read_file(&j.texture).ok()) {
                files.push((j.texture.clone(), b));
                continue;
            }
        }
        let from = j.file.as_deref().unwrap_or(game_pak);
        if !open.contains_key(from) {
            open.insert(from, VpkArchive::open(from).map_err(|e| e.to_string())?);
        }
        let read = |path: &str| open[from].read_file(path).map_err(|e| e.to_string());
        let made = match &j.make {
            Make::Paint(tint) => read(&j.texture).and_then(|b| paint(&j.texture, b, *tint)),
            Make::Copy(of) => read(of),
            Make::City(pictures) => read(&j.texture).and_then(|b| super::city::apply(b, pictures)),
            Make::Sound(own) => read(&j.texture).and_then(|b| super::ownsound::put(&b, &super::ownsound::mp3(&std::fs::read(own).map_err(|e| e.to_string())?)?)),
            Make::Picture(own) => read(&j.texture).and_then(|b| super::ownsound::paint(b, own)),
            Make::Creep(of, recipe) => read(of).and_then(|b| {
                let mask = recipe.mask.as_deref().map(read).transpose()?;
                super::creeps::make(b, recipe, mask)
            }),
        };
        match made {
            Ok(b) => files.push((j.texture.clone(), b)),
            Err(e) => skipped.push((j.texture.clone(), e)),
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
    const RED: Tint = Tint { hue: 120.0, ..AS_IS };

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
        let b = VpkArchive::open(package).unwrap().read_file(T).unwrap();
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

    /// An effect with the one colour (10, 20, 30): `{ m_ConstantColor = [10, 20, 30] }`.
    fn effect() -> Vec<u8> {
        let mut body = vec![3u8, 10, 20, 30];
        [1u32, 1, 0].iter().for_each(|n| body.extend(n.to_le_bytes()));
        body.extend(b"m_ConstantColor\0\x09\x18\x17");
        body.extend(0xffee_dd00u32.to_le_bytes());
        let mut data = vec![0u8; 72];
        for (at, n) in [(0, 0x4b_5633_04), (28, 4), (32, 3), (40, 19), (48, body.len() as u32)] {
            data[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        data.extend(body);
        let mut out = Vec::new();
        out.extend((28 + data.len() as u32).to_le_bytes());
        out.extend([12u8, 0, 1, 0]);
        out.extend(8u32.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(b"DATA");
        out.extend(8u32.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn an_effect_is_recoloured_like_a_texture() {
        const FX: &str = "particles/abilities/a/a_cast.vpcf_c";
        let dir = tempfile::tempdir().unwrap();
        let (addons, game, pkg) = (dir.path().join("addons"), dir.path().join("pak01_dir.vpk"), dir.path().join("pak02_dir.vpk"));
        std::fs::create_dir_all(&addons).unwrap();
        std::fs::write(&game, build_vpk(&[(FX, &effect())])).unwrap();
        let recipe = [Recolor { texture: FX.into(), from: Source::Game, tint: RED }];
        let all = scan_addons(&addons).unwrap();
        let (bytes, _, skipped) = build(&jobs(&recipe, &all, &Owners::new(), &game), &Built::default(), &pkg, &game).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        std::fs::write(&pkg, bytes).unwrap();
        let made = VpkArchive::open(&pkg).unwrap();
        assert_eq!(super::super::effects::Files::new(&made, &all).colours(FX), Vec::<[u8; 3]>::new(), "too grey to count");
        let res = Resource::parse(made.read_file(FX).unwrap()).unwrap();
        let colour: Vec<_> = kv3::parse(res.section_bytes("DATA").unwrap()).unwrap().get("m_ConstantColor").unwrap().items().unwrap().iter().map(|v| v.whole().unwrap()).collect();
        assert_eq!(colour, [30, 10, 20]);
    }

    /// `KAE_CITADEL`: recolours every ability of every hero, mods included, into a temporary package.
    #[test]
    #[ignore]
    fn live_every_ability() {
        use super::super::effects::{abilities, Files};
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = citadel.join("pak01_dir.vpk");
        let base = VpkArchive::open(&game).unwrap();
        let all = scan_addons(&citadel.join("addons")).unwrap();
        let owners = Owners::new();
        let files = Files::new(&base, &all);
        let mut recipes = Vec::new();
        for hero in std::env::var("KAE_HEROES").unwrap().split(',') {
            for f in abilities(&files, hero).unwrap().into_iter().flat_map(|a| a.files) {
                if !files.colours(&f).is_empty() {
                    recipes.push(Recolor { from: source_in(winner(&all, &f), &owners, &f), texture: f, tint: RED });
                }
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("pak02_dir.vpk");
        let jobs = jobs(&recipes, &all, &owners, &game);
        let from_mods = jobs.iter().filter(|j| j.file.is_some()).count();
        let (bytes, _, skipped) = build(&jobs, &Built::default(), &pkg, &game).unwrap();
        println!("LIVE {} effects, {from_mods} from mods, skipped {skipped:?}, {} KB", jobs.len(), bytes.len() / 1024);
        std::fs::write(&pkg, bytes).unwrap();
        let made = VpkArchive::open(&pkg).unwrap();
        for r in &recipes {
            let res = Resource::parse(made.read_file(&r.texture).unwrap()).unwrap();
            kv3::parse(res.section_bytes("DATA").unwrap()).unwrap();
            assert_ne!(files.colours(&r.texture), Files::new(&made, &[]).colours(&r.texture), "{}", r.texture);
        }
    }

    #[test]
    fn a_tint_that_changes_nothing_is_no_recipe() {
        assert_eq!(AS_IS.clean(), None);
        assert_eq!(Tint { only: Some(200.0), ..AS_IS }.clean(), None);
        assert_eq!(Tint { hue: 5.0, only: Some(-10.0), ..AS_IS }.clean(), Some(Tint { hue: 5.0, only: Some(350.0), ..AS_IS }));
        assert_eq!(Tint { hue: 500.0, saturation: f32::NAN, brightness: 9.0, only: None }.clean(), Some(Tint { hue: 180.0, brightness: 2.0, ..AS_IS }));
    }
}
