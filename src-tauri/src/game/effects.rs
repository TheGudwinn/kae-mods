//! Which effect files (`.vpcf_c`) an ability of a hero draws. The game's ability table names the effects an ability
//! starts, those name their children. Effects shared with other heroes (stuns, slows, item effects) are left out:
//! changing them would change everybody.
use super::recolor::winner;
use crate::library::scan::ExistingAddon;
use kae_source2::kv3::{self, Kv};
use kae_source2::{vpk_extract::VpkArchive, Resource};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

pub const EXT: &str = ".vpcf_c";
const SLOTS: [&str; 4] = ["ESlot_Signature_1", "ESlot_Signature_2", "ESlot_Signature_3", "ESlot_Signature_4"];

/// Files the way the game sees them: the winning mod's copy, otherwise its own.
pub struct Files<'a> {
    game: &'a VpkArchive,
    addons: &'a [ExistingAddon],
    open: RefCell<HashMap<PathBuf, Option<VpkArchive>>>,
}

impl<'a> Files<'a> {
    pub fn new(game: &'a VpkArchive, addons: &'a [ExistingAddon]) -> Self {
        Self { game, addons, open: RefCell::default() }
    }

    pub fn game(&self) -> &VpkArchive {
        self.game
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let Some(top) = winner(self.addons, path) else { return self.game.read_file(path).ok() };
        self.open.borrow_mut().entry(top.path.clone()).or_insert_with(|| VpkArchive::open(&top.path).ok()).as_ref()?.read_file(path).ok()
    }

    pub fn tree(&self, path: &str) -> Option<Kv> {
        tree(self.read(path)?)
    }

    /// The game's own copy, whatever the mods bring; `None` when no mod has another one.
    pub fn own_tree(&self, path: &str) -> Option<Kv> {
        winner(self.addons, path)?;
        tree(self.game.read_file(path).ok()?)
    }

    /// The colours written in an effect, greys left out.
    pub fn colours(&self, path: &str) -> Vec<[u8; 3]> {
        let seen = RefCell::new(Vec::new());
        let _ = self.read(path).and_then(|b| Resource::parse(b).ok()).and_then(|r| {
            kv3::recolour(r.section_bytes("DATA")?, |c| {
                if c.iter().max().unwrap_or(&0) - c.iter().min().unwrap_or(&0) > 24 {
                    seen.borrow_mut().push(c);
                }
                c
            })
            .ok()
        });
        seen.into_inner()
    }
}

fn tree(file: Vec<u8>) -> Option<Kv> {
    kv3::parse(Resource::parse(file).ok()?.section_bytes("DATA")?).ok()
}

/// The classes of the four abilities of `hero_<code>`.
pub fn bound_abilities(files: &Files, code: &str) -> Result<Vec<String>, String> {
    let heroes = files.tree("scripts/heroes.vdata_c").ok_or("no_hero_table")?;
    let bound = heroes.get(&format!("hero_{code}")).and_then(|h| h.get("m_mapBoundAbilities")).ok_or("bad_hero")?;
    Ok(SLOTS.iter().filter_map(|s| bound.get(s)?.string().map(str::to_string)).collect())
}

fn effects_in(v: &Kv, out: &mut Vec<String>) {
    match v {
        Kv::Map(o) => o.values().for_each(|x| effects_in(x, out)),
        Kv::List(a) => a.iter().for_each(|x| effects_in(x, out)),
        Kv::Text(s) if s.ends_with(".vpcf") => out.push(format!("{}_c", s.to_ascii_lowercase().replace('\\', "/"))),
        _ => {}
    }
}

/// The names a file may belong to: its folder (`particles/abilities/<name>/…`) or the words its own name starts with.
fn belongs(path: &str, families: &BTreeSet<String>) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts[..] {
        ["particles", "abilities" | "weapon_fx" | "heroes" | "reloads", folder, _, ..] => families.contains(folder),
        ["particles", _, file] => {
            let stem = file.strip_prefix("status_fx_").unwrap_or(file);
            families.iter().any(|f| stem.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with('_')))
        }
        _ => false,
    }
}

/// `abrams_anim_leap_inair` -> `abrams_leap`: what the files of one ability start with.
fn beginning(path: &str) -> Option<String> {
    let stem = path.rsplit('/').next()?.strip_suffix(EXT)?;
    let words: Vec<&str> = stem.split('_').filter(|w| !matches!(*w, "anim" | "status" | "fx")).take(2).collect();
    (words.len() == 2).then(|| words.join("_"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ability {
    pub class: String,
    pub files: Vec<String>,
}

/// The four abilities of `hero_<code>` with the effects only this hero has. An effect two of them use goes to the first.
pub fn abilities(files: &Files, code: &str) -> Result<Vec<Ability>, String> {
    let heroes = files.tree("scripts/heroes.vdata_c").ok_or("no_hero_table")?;
    let table = files.tree("scripts/abilities.vdata_c").ok_or("no_ability_table")?;
    let Kv::Map(heroes) = &heroes else { return Err("no_hero_table".into()) };
    let key = format!("hero_{code}");
    let mut mine = Vec::new();
    // folder of effects -> how many times the abilities of each hero name it: it belongs to the one that does most
    let mut named: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    for (name, hero) in heroes.iter().filter(|(n, h)| **n == key || h.get("m_bDisabled").and_then(Kv::truth) == Some(false)) {
        for slot in SLOTS {
            let Some(class) = hero.get("m_mapBoundAbilities").and_then(|b| b.get(slot)).and_then(Kv::string) else { continue };
            let mut roots = Vec::new();
            table.get(class).into_iter().for_each(|a| effects_in(a, &mut roots));
            for r in &roots {
                if let ["particles", "abilities", folder, _] = r.split('/').collect::<Vec<_>>()[..] {
                    *named.entry(folder.to_string()).or_default().entry(name).or_default() += 1;
                }
            }
            if *name == key {
                mine.push((class.to_string(), roots));
            }
        }
    }
    if mine.is_empty() {
        return Err("bad_hero".into());
    }
    let mut families: BTreeSet<String> = named
        .into_iter()
        .filter(|(_, by)| by.iter().max_by_key(|(n, c)| (**c, **n == key)).is_some_and(|(n, _)| *n == key))
        .map(|(f, _)| f)
        .collect();
    families.insert(code.to_string());

    let mut taken = BTreeSet::new();
    let mut out: Vec<Ability> = Vec::new();
    for (class, mut todo) in mine {
        let mut list = Vec::new();
        while let Some(path) = todo.pop() {
            if !belongs(&path, &families) || taken.contains(&path) {
                continue;
            }
            let Some(tree) = files.tree(&path) else { continue };
            for child in tree.get("m_Children").and_then(Kv::items).unwrap_or_default() {
                effects_in(child, &mut todo);
            }
            taken.insert(path.clone());
            list.push(path);
        }
        out.push(Ability { class, files: list });
    }
    // effects started by an animation are not in the table; their names tell which ability they are of
    let mut starts: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (i, a) in out.iter().enumerate() {
        for s in a.files.iter().filter_map(|f| beginning(f)) {
            starts.entry(s).and_modify(|o| *o = o.filter(|n| *n == i)).or_insert(Some(i));
        }
    }
    for path in files.game.file_names() {
        if !path.starts_with("particles/abilities/") || !path.ends_with(EXT) || taken.contains(&path) || !belongs(&path, &families) {
            continue;
        }
        if let Some(Some(i)) = beginning(&path).and_then(|b| starts.get(&b)) {
            out[*i].files.push(path);
        }
    }
    out.iter_mut().for_each(|a| a.files.sort());
    Ok(out)
}

/// The few colours that tell an ability apart, the most common first.
pub fn main_colours(all: &[[u8; 3]]) -> Vec<[u8; 3]> {
    let hue = |[r, g, b]: [u8; 3]| {
        let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let h = if hi == r { (g - b) / (hi - lo) } else if hi == g { (b - r) / (hi - lo) + 2.0 } else { (r - g) / (hi - lo) + 4.0 };
        (h.rem_euclid(6.0) * 2.0).round() as u8 % 12
    };
    // a twelfth of the colour circle each, shown by its brightest and purest member
    let mut groups: BTreeMap<u8, (usize, [u8; 3])> = BTreeMap::new();
    let weight = |c: [u8; 3]| u32::from(c[0].max(c[1]).max(c[2])) * 2 - u32::from(c[0].min(c[1]).min(c[2]));
    for c in all {
        let g = groups.entry(hue(*c)).or_insert((0, *c));
        g.0 += 1;
        if weight(*c) > weight(g.1) {
            g.1 = *c;
        }
    }
    let mut out: Vec<_> = groups.into_values().collect();
    out.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    out.into_iter().take(5).map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_effects_belong_to_nobody() {
        let f = BTreeSet::from(["abrams".to_string(), "bull".to_string()]);
        assert!(belongs("particles/abilities/abrams/abrams_charge.vpcf_c", &f));
        assert!(belongs("particles/status_fx/status_fx_bull_charge.vpcf_c", &f));
        assert!(belongs("particles/abilities/bull_heal.vpcf_c", &f));
        assert!(!belongs("particles/generic/generic_arc.vpcf_c", &f));
        assert!(!belongs("particles/abilities/bullet.vpcf_c", &f));
        assert!(!belongs("particles/abilities/haze/abrams_x.vpcf_c", &f));
        assert_eq!(beginning("particles/abilities/abrams/abrams_anim_leap_inair.vpcf_c").as_deref(), Some("abrams_leap"));
    }

    #[test]
    fn main_colours_are_grouped_by_hue() {
        assert_eq!(main_colours(&[[0, 0, 200], [250, 0, 0], [10, 10, 255], [0, 0, 90]]), [[10, 10, 255], [250, 0, 0]]);
        assert!(main_colours(&[]).is_empty());
    }

    /// `KAE_CITADEL`: prints what every hero gets. The game folder is only read.
    #[test]
    #[ignore]
    fn live_every_hero() {
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let all = crate::library::scan::scan_addons(&citadel.join("addons")).unwrap();
        for addons in [&[][..], &all[..]] {
            let files = Files::new(&game, addons);
            let Some(Kv::Map(heroes)) = files.tree("scripts/heroes.vdata_c") else { panic!() };
            for (k, h) in &heroes {
                if h.get("m_bDisabled").and_then(Kv::truth) != Some(false) || matches!(k.as_str(), "hero_base" | "hero_genericperson") {
                    continue;
                }
                for a in abilities(&files, &k[5..]).unwrap() {
                    let c: Vec<_> = a.files.iter().flat_map(|f| files.colours(f)).collect();
                    println!("FX {} {k} {} files {} colours {} {:?}", addons.len(), a.class, a.files.len(), c.len(), main_colours(&c));
                }
            }
        }
    }
}
