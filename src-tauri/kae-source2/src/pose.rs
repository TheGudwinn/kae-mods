//! Standing a model up: from the pose it was made in to how the hero stands in the game.
use crate::glb;
use crate::model::HeroGlb;
use crate::nm_anim::{clip_name, folder, load_clip, clips_among, put_on_model};
use crate::resource::Resource;
use crate::skeleton::{Placement, Skeleton, read_skeleton};
use crate::vpk_extract::VpkArchive;
use serde_json::json;
use std::collections::HashMap;

/// How the names of standing clips end, the best first. Every hero of the game has one of these (checked on all of them);
/// some put their own name in front.
const STANDS: [&str; 3] = ["weapon_stand_idle", "out_of_combat_stand_idle", "stand_idle"];
/// Heroes whose usual clip looks wrong on a still model.
const OTHER_STANDS: &[(&str, &str)] = &[
    ("heroes_wip/drifter", "ooc_to_weapon_idle"),
    ("heroes_wip/geist", "out_of_combat_stand_idle"),
    ("heroes_staging/gigawatt_prisoner", "weapon_to_out_of_combat_idle"),
    ("heroes_wip/vampirebat", "vampirebat_weapon_stand_idle"),
];
/// Puts the hero in its standing pose. `skin` is where the model came from, `base` the game itself.
/// When no pose is found the model is returned as it was.
pub fn stand_still(model: HeroGlb, base: &VpkArchive, skin: &VpkArchive, entry: &str) -> HeroGlb {
    let pose = skin.read_file(entry).and_then(Resource::parse).and_then(|r| read_skeleton(&r)).ok().flatten().and_then(|skeleton| {
        let mut pose = find_pose(base, skin, entry, &skeleton)?;
        skeleton.hold_loose_cloth(&mut pose);
        Some((skeleton, pose))
    });
    let Some(glb) = pose.and_then(|(s, p)| write_pose(&model.glb, &s, &p)) else { return model };
    HeroGlb { glb, ..model }
}

/// Puts a model in the first frame of the clip named, for models whose clips are not found by the heroes' names
/// (the troopers). As it was when the clip cannot be read.
pub fn stand_in(model: HeroGlb, base: &VpkArchive, skin: &VpkArchive, entry: &str, clip: &str) -> HeroGlb {
    let posed = (|| {
        let skeleton = skin.read_file(entry).and_then(Resource::parse).and_then(|r| read_skeleton(&r)).ok().flatten()?;
        let a = load_clip(&[skin, base], clip).ok()?;
        let pose = put_on_model(&a, &a.sample_frame(0).ok()?, &skeleton);
        write_pose(&model.glb, &skeleton, &pose)
    })();
    match posed {
        Some(glb) => HeroGlb { glb, ..model },
        None => model,
    }
}

fn find_pose(base: &VpkArchive, skin: &VpkArchive, entry: &str, skeleton: &Skeleton) -> Option<Vec<Placement>> {
    let clips = clips_among(base, entry, base.names());
    // of several endings the same way the plain one is the shortest
    let ending = |end: &str| clips.iter().filter(|c| clip_name(c).ends_with(end)).min_by_key(|c| c.len());
    let folder = folder(entry).to_ascii_lowercase();
    let own = OTHER_STANDS.iter().find(|o| folder.ends_with(o.0)).and_then(|o| clips.iter().find(|c| clip_name(c) == o.1));
    let clip = own.or_else(|| STANDS.iter().find_map(|end| ending(end)))?;
    let a = load_clip(&[skin, base], clip).ok().filter(|a| !a.clip.additive)?;
    Some(put_on_model(&a, &a.sample_frame(0).ok()?, skeleton))
}

/// Changes where the bones' nodes are, by name; everything else stays.
fn write_pose(file: &[u8], skeleton: &Skeleton, pose: &[Placement]) -> Option<Vec<u8>> {
    let (mut doc, bin) = glb::unpack(file)?;
    let mut by_name: HashMap<&str, &Placement> = HashMap::new();
    for (b, t) in skeleton.bones.iter().zip(pose) {
        if t.translation.iter().chain(&t.rotation).chain(&t.scale).any(|v| !v.is_finite()) {
            return None;
        }
        by_name.entry(&b.name).or_insert(t);
    }
    for node in doc.get_mut("nodes")?.as_array_mut()?.iter_mut().skip(1) {
        if let Some(t) = node["name"].as_str().and_then(|n| by_name.get(n)) {
            node["translation"] = json!(t.translation);
            node["rotation"] = json!(t.rotation);
            node["scale"] = json!(t.scale);
        }
    }
    glb::pack(&doc, bin).ok()
}
