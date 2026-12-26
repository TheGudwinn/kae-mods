//! Parts of a hero that are not drawn. Like with colours only the recipe is kept: which model of which mod, and the
//! materials whose pieces are left out. The changed model goes into the package of `recolor`, or into the one of
//! `compat` when the model is repaired there; the mod's own file stays as it is.
use super::recolor::{same_source, source_in, winner, Job, Owners, Source};
use super::resource::{block_table, replace_block_at};
use crate::library::scan::ExistingAddon;
use kae_source2::kv3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    /// The model file (`.vmdl_c`).
    pub model: String,
    pub from: Source,
    /// As `plain_material` writes them.
    pub materials: BTreeSet<String>,
}

/// Model -> the materials it is drawn without.
pub type Wanted = BTreeMap<String, BTreeSet<String>>;

/// One spelling for a material, whoever names it.
pub fn plain_material(path: &str) -> String {
    let p = path.to_ascii_lowercase().replace('\\', "/");
    p.strip_suffix("_c").map(str::to_string).unwrap_or(p)
}

fn meshes(model: &[u8]) -> Result<Vec<usize>, String> {
    Ok(block_table(model).ok_or("resource header")?.iter().enumerate().filter(|(_, b)| b.0 == *b"MDAT").map(|(i, _)| i).collect())
}

fn mesh(model: &[u8], index: usize) -> Result<&[u8], String> {
    let (_, start, size) = *block_table(model).ok_or("resource header")?.get(index).ok_or("resource header")?;
    model.get(start..start + size).ok_or_else(|| "resource header".into())
}

/// The materials a model is drawn with and whether their pieces can be left out.
pub fn parts(model: &[u8]) -> Result<BTreeMap<String, bool>, String> {
    let mut out = BTreeMap::new();
    for i in meshes(model)? {
        for (m, can) in kv3::drawn_materials(mesh(model, i)?).map_err(|e| e.to_string())? {
            *out.entry(plain_material(&m)).or_insert(true) &= can;
        }
    }
    Ok(out)
}

/// The model without the pieces of these materials, in every one of its meshes (they include the distant versions).
pub fn apply(model: &[u8], materials: &BTreeSet<String>) -> Result<Vec<u8>, String> {
    let mut out = model.to_vec();
    let mut done = false;
    for i in meshes(model)? {
        if let Some(new) = kv3::hide(mesh(&out, i)?, |m| materials.contains(&plain_material(m))).map_err(|e| e.to_string())? {
            out = replace_block_at(&out, i, &new)?;
            done = true;
        }
    }
    // read it back the way the game will
    if !done || parts(&out)?.keys().any(|m| materials.contains(m)) {
        return Err("no such parts".into());
    }
    Ok(out)
}

/// The recipes that show right now: those whose own model is the one the game would draw.
fn showing<'a>(list: &'a [Hidden], addons: &'a [ExistingAddon], owners: &'a Owners) -> impl Iterator<Item = (&'a Hidden, Option<&'a ExistingAddon>, Source)> {
    list.iter().filter_map(|h| {
        let top = winner(addons, &h.model);
        let now = source_in(top, owners, &h.model);
        (!h.materials.is_empty() && same_source(&h.from, &now)).then_some((h, top, now))
    })
}

pub fn wanted(list: &[Hidden], addons: &[ExistingAddon], owners: &Owners) -> Wanted {
    showing(list, addons, owners).map(|(h, ..)| (h.model.clone(), h.materials.clone())).collect()
}

/// `repaired`: models the package of `compat` holds. They are left out here, that package has them without the parts.
pub fn jobs(list: &[Hidden], addons: &[ExistingAddon], owners: &Owners, game_pak: &Path, repaired: &BTreeSet<String>) -> Vec<Job> {
    let stamp = super::recolor::stamp(game_pak);
    let mut out = BTreeMap::new();
    for (h, top, now) in showing(list, addons, owners).filter(|(h, ..)| !repaired.contains(&h.model)) {
        let from = match now {
            Source::Game => stamp.clone(),
            Source::Mod { crc, .. } => format!("{crc:08x}"),
        };
        let sign = format!("hide|{from}|{}", h.materials.iter().map(String::as_str).collect::<Vec<_>>().join("|"));
        out.insert(h.model.clone(), Job::hide(&h.model, h.materials.clone(), top.map(|a| a.path.clone()), sign));
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::vpk::build_vpk;
    use crate::library::scan::scan_addons;
    use kae_source2::vpk_extract::VpkArchive;

    const M: &str = "models/heroes_wip/a/a.vmdl_c";

    /// A mesh with one piece: `{ m_material = <material> m_nIndexCount = 300 }`.
    fn piece(material: &str) -> Vec<u8> {
        let mut body: Vec<u8> = [3u32, 2, 0, 1, 2, 300].iter().flat_map(|n| n.to_le_bytes()).collect();
        body.extend(format!("m_material\0{material}\0m_nIndexCount\0\x09\x06\x0b").as_bytes());
        body.extend(0xffee_dd00u32.to_le_bytes());
        let mut data = vec![0u8; 72];
        for (at, n) in [(0, 0x4b_5633_04), (32, 6), (40, 29 + material.len() as u32), (48, body.len() as u32)] {
            data[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        data.extend(body);
        data
    }

    fn model(materials: &[&str]) -> Vec<u8> {
        let blocks: Vec<Vec<u8>> = materials.iter().map(|m| piece(m)).collect();
        let table = 16 + 12 * blocks.len();
        let mut out = vec![0u8; 4];
        out.extend([12u8, 0, 1, 0]);
        out.extend(8u32.to_le_bytes());
        out.extend((blocks.len() as u32).to_le_bytes());
        let mut at = table;
        for (i, b) in blocks.iter().enumerate() {
            out.extend(b"MDAT");
            out.extend(((at - (16 + 12 * i + 4)) as u32).to_le_bytes());
            out.extend((b.len() as u32).to_le_bytes());
            at += b.len();
        }
        blocks.iter().for_each(|b| out.extend(b));
        let len = out.len() as u32;
        out[..4].copy_from_slice(&len.to_le_bytes());
        out
    }

    fn set(m: &[&str]) -> BTreeSet<String> {
        m.iter().map(|m| m.to_string()).collect()
    }

    #[test]
    fn only_the_picked_material_goes() {
        let all = model(&["a/Hat.vmat", "a/body.vmat", "a/Hat.vmat"]);
        assert_eq!(parts(&all).unwrap().into_keys().collect::<Vec<_>>(), ["a/body.vmat", "a/hat.vmat"]);
        let bare = apply(&all, &set(&["a/hat.vmat"])).unwrap();
        assert_eq!(parts(&bare).unwrap().into_keys().collect::<Vec<_>>(), ["a/body.vmat"]);
        assert!(apply(&all, &set(&["a/cape.vmat"])).is_err());
    }

    #[test]
    fn a_hidden_part_follows_its_own_mod() {
        let dir = tempfile::tempdir().unwrap();
        let (addons, game, pkg) = (dir.path().join("addons"), dir.path().join("pak01_dir.vpk"), dir.path().join("pak02_dir.vpk"));
        std::fs::create_dir_all(&addons).unwrap();
        std::fs::write(&game, build_vpk(&[(M, &model(&["a/hat.vmat"]))])).unwrap();
        std::fs::write(addons.join("pak05_dir.vpk"), build_vpk(&[(M, &model(&["a/hat.vmat", "a/body.vmat"]))])).unwrap();
        let (owners, none) = (Owners::new(), BTreeSet::new());
        let all = scan_addons(&addons).unwrap();
        let list = [Hidden { model: M.into(), from: source_in(all.first(), &owners, M), materials: set(&["a/hat.vmat"]) }];

        let j = jobs(&list, &all, &owners, &game, &none);
        let (bytes, _, skipped) = super::super::recolor::build(&j, &Default::default(), &pkg, &game).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        std::fs::write(&pkg, bytes).unwrap();
        let made = VpkArchive::open(&pkg).unwrap().read_file(M).unwrap();
        assert_eq!(parts(&made).unwrap().into_keys().collect::<Vec<_>>(), ["a/body.vmat"]);

        // a repaired model lies in the other package
        assert!(jobs(&list, &all, &owners, &game, &set(&[M])).is_empty());
        assert_eq!(wanted(&list, &all, &owners)[M], set(&["a/hat.vmat"]));
        // the mod is off: the game's own hero keeps its hat
        std::fs::rename(addons.join("pak05_dir.vpk"), addons.join("pak05_dir.vpk.disabled")).unwrap();
        let all = scan_addons(&addons).unwrap();
        assert!(jobs(&list, &all, &owners, &game, &none).is_empty() && wanted(&list, &all, &owners).is_empty());
    }
}
