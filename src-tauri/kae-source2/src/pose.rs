//! Standing a model up: from the pose it was made in to how the hero stands in the game.
use crate::glb;
use crate::math::{
    IDENTITY, Mat4, Quat, Vec3, add, compose, conjugate, cross, decompose, direction, inverse, length, mat_mul, normalized, position, quat_mul, rotate, scaled, sub,
    turn_between,
};
use crate::model::ModelGlb;
use crate::nm_anim::{clip_stem, folder_of, load_clip, model_clips, retarget_nm_pose};
use crate::resource::Resource;
use crate::skeleton::{BoneTransform, Skeleton, parse_model_skeleton};
use crate::vpk_extract::VpkArchive;
use serde_json::json;
use std::collections::HashMap;

/// The best first.
const STANDS: &[&str] = &["weapon_stand_idle", "weapon_idle", "out_of_combat_stand_idle", "out_of_combat_idle", "stand_idle"];
/// Heroes whose usual clip looks wrong on a still model.
const OTHER_STANDS: &[(&str, &str)] = &[
    ("heroes_wip/drifter", "ooc_to_weapon_idle"),
    ("heroes_wip/geist", "out_of_combat_stand_idle"),
    ("heroes_staging/gigawatt_prisoner", "weapon_to_out_of_combat_idle"),
    ("heroes_wip/vampirebat", "vampirebat_weapon_stand_idle"),
];
/// Poses of the game's menus, for heroes without a stand of their own.
const MENUS: &[&str] = &["ui_hero_select", "ui_hero_info", "ui_main_menu", "ui_pose", "ui_shop", "ui_matchmaking"];

/// Puts the hero in its standing pose. `skin` is where the model came from, `base` the game itself.
/// When no pose is found the model is returned as it was.
pub fn pose_model_still(model: ModelGlb, base: &VpkArchive, skin: &VpkArchive, entry: &str) -> ModelGlb {
    let pose = skin.extract_entry(entry).and_then(Resource::parse).and_then(|r| parse_model_skeleton(&r)).ok().flatten().and_then(|skeleton| {
        let mut pose = find_pose(base, skin, entry, &skeleton)?;
        skeleton.pin_procedural_cloth_roots(&mut pose);
        Some((skeleton, pose))
    });
    let Some(glb) = pose.and_then(|(s, p)| write_pose(&model.glb, &s, &p)) else { return model };
    ModelGlb { glb, ..model }
}

fn find_pose(base: &VpkArchive, skin: &VpkArchive, entry: &str, skeleton: &Skeleton) -> Option<Vec<BoneTransform>> {
    let clips = model_clips(base, entry, base.names());
    let named = |name: &str| clips.iter().find(|c| clip_stem(c) == name);
    let folder = folder_of(entry).to_ascii_lowercase();
    let other = OTHER_STANDS.iter().find(|o| folder.ends_with(o.0)).and_then(|o| named(o.1));
    let first_frame = |clip: &str| {
        let a = load_clip(&[skin, base], clip).ok().filter(|a| !a.clip.additive)?;
        Some(retarget_nm_pose(&a, &a.sample_frame(0).ok()?, skeleton))
    };
    if let Some(clip) = other.or_else(|| STANDS.iter().find_map(|n| named(n))) {
        return first_frame(clip);
    }
    let menu = |name: &str| first_frame(&format!("{folder}/clips/{name}.vnmclip_c"));
    menu_pose(skeleton, folder.contains("deadpack"), menu)
}

/// Changes where the bones' nodes are, by name; everything else stays.
fn write_pose(file: &[u8], skeleton: &Skeleton, pose: &[BoneTransform]) -> Option<Vec<u8>> {
    let (mut doc, bin) = glb::unpack(file)?;
    let mut by_name: HashMap<&str, &BoneTransform> = HashMap::new();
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

/// A pose that can be bent: transforms relative to the parent and in the model.
#[derive(Clone)]
struct Figure<'a> {
    skeleton: &'a Skeleton,
    local: Vec<BoneTransform>,
    placed: Vec<Mat4>,
}

impl<'a> Figure<'a> {
    fn new(skeleton: &'a Skeleton, local: Vec<BoneTransform>) -> Self {
        let placed = skeleton.model_space(&local);
        Self { skeleton, local, placed }
    }

    fn at(&self, bone: &str) -> Option<Vec3> {
        self.skeleton.find(bone).map(|i| position(&self.placed[i]))
    }

    fn parent(&self, bone: usize) -> Mat4 {
        self.skeleton.bones[bone].parent_index().map_or(IDENTITY, |p| self.placed[p])
    }

    /// Moves a bone with everything that hangs on it.
    fn place(&mut self, bone: usize, at: &Mat4) {
        self.local[bone] = decompose(&mat_mul(&inverse(&self.parent(bone)), at));
        self.placed = self.skeleton.model_space(&self.local);
    }

    /// Turns a bone where it is.
    fn turn(&mut self, bone: usize, by: Quat) {
        let now = decompose(&self.placed[bone]);
        self.place(bone, &compose(now.translation, normalized(quat_mul(by, now.rotation)), now.scale));
    }

    /// Both feet are on the ground and the weapon is in a hand.
    fn is_calm(&self) -> bool {
        let lowest = |place: &dyn Fn(usize) -> f32| ["ankle_L", "ankle_R"].iter().filter_map(|n| self.skeleton.find(n)).map(place).min_by(f32::total_cmp);
        let lifted = lowest(&|i| self.placed[i][13]).zip(lowest(&|i| self.skeleton.bones[i].model_bind_matrix[13])).is_some_and(|(now, bind)| now - bind > 8.0);
        let far: Vec<bool> = self.at("weapon").map_or(vec![], |w| ["hand_R", "hand_L"].iter().filter_map(|h| self.at(h)).map(|h| length(sub(h, w)) > 20.0).collect());
        !lifted && (far.is_empty() || far.contains(&false))
    }

    /// The body's own axes: the pelvis, straight up and where the chest looks.
    fn stand(&self) -> Option<Mat4> {
        let chest = self.skeleton.find("spine_3")?;
        let bind = |i: usize| self.skeleton.bones[i].model_bind_matrix;
        // which way the chest's "forward" is shows in the feet of the pose the model was made in
        let feet = ["L", "R"].iter().filter_map(|side| {
            let ankle = self.skeleton.find(&format!("ankle_{side}"))?;
            let tip = ["ball", "toe"].iter().find_map(|t| self.skeleton.find(&format!("{t}_{side}")))?;
            Some(sub(position(&bind(tip)), position(&bind(ankle))))
        });
        let flat = |v: Vec3| direction([v[0], 0.0, v[2]]);
        let toes = flat(feet.fold([0.0; 3], add))?;
        let own = rotate(conjugate(decompose(&bind(chest)).rotation), toes);
        let ahead = flat(rotate(decompose(&self.placed[chest]).rotation, own))?;
        let up = [0., 1., 0.];
        let side = cross(up, ahead);
        let o = self.at("pelvis")?;
        Some([side[0], side[1], side[2], 0., up[0], up[1], up[2], 0., ahead[0], ahead[1], ahead[2], 0., o[0], o[1], o[2], 1.])
    }
}

/// Bones of one arm and the two points that must meet.
struct Arm {
    upper: usize,
    lower: usize,
    hand: usize,
    /// On the hand.
    palm: usize,
    /// On the weapon.
    grip: usize,
}

impl Arm {
    fn find(s: &Skeleton, side: &str) -> Option<Self> {
        let bone = |name: &str| s.find(&format!("{name}_{side}"));
        Some(Self { upper: bone("arm_upper")?, lower: bone("arm_lower")?, hand: bone("hand")?, palm: bone("attachHand")?, grip: bone("weaponAttachHand")? })
    }

    fn length(&self, f: &Figure) -> f32 {
        let p = |i: usize| position(&f.placed[i]);
        length(sub(p(self.lower), p(self.upper))) + length(sub(p(self.hand), p(self.lower)))
    }

    /// Where the hand has to be to hold the grip.
    fn target(&self, f: &Figure) -> Mat4 {
        mat_mul(&f.placed[self.grip], &mat_mul(&inverse(&f.placed[self.palm]), &f.placed[self.hand]))
    }

    /// How far the weapon must come to be within easy reach.
    fn missing(&self, f: &Figure) -> Vec3 {
        let to_shoulder = sub(position(&f.placed[self.upper]), position(&self.target(f)));
        let over = length(to_shoulder) - self.length(f) * 0.92;
        direction(to_shoulder).filter(|_| over > 0.0).map_or([0.0; 3], |d| scaled(d, over))
    }

    fn reach(&self, f: &mut Figure, limit: f32) {
        let gap = length(sub(position(&f.placed[self.palm]), position(&f.placed[self.grip])));
        if !(0.5..=limit).contains(&gap) {
            return;
        }
        let target = self.target(f);
        let p = |f: &Figure, i: usize| position(&f.placed[i]);
        let (shoulder, elbow, hand, goal) = (p(f, self.upper), p(f, self.lower), p(f, self.hand), position(&target));
        let (a, b) = (length(sub(elbow, shoulder)), length(sub(hand, elbow)));
        let Some(ahead) = direction(sub(goal, shoulder)) else { return };
        let far = length(sub(goal, shoulder)).clamp((a - b).abs() + 1e-3, a + b - 1e-3);
        // the elbow stays on the side it was on
        let bend = sub(elbow, shoulder);
        let aside = sub(bend, scaled(ahead, crate::math::dot(bend, ahead)));
        let along = (a * a + far * far - b * b) / (2.0 * far);
        let out = (a * a - along * along).max(0.0).sqrt();
        let new_elbow = add(shoulder, add(scaled(ahead, along), scaled(direction(aside).unwrap_or([0.0; 3]), out)));
        f.turn(self.upper, turn_between(bend, sub(new_elbow, shoulder)));
        let (elbow, hand) = (p(f, self.lower), p(f, self.hand));
        f.turn(self.lower, turn_between(sub(hand, elbow), sub(goal, elbow)));
        let now = decompose(&f.placed[self.hand]);
        f.place(self.hand, &compose(now.translation, decompose(&target).rotation, now.scale));
    }
}

fn menu_pose(skeleton: &Skeleton, worn_weapon: bool, menu: impl Fn(&str) -> Option<Vec<BoneTransform>>) -> Option<Vec<BoneTransform>> {
    let mut first = None;
    let mut calm = None;
    for pose in MENUS.iter().filter_map(|n| menu(n)) {
        let f = Figure::new(skeleton, pose);
        if f.is_calm() {
            calm = Some(f);
            break;
        }
        first.get_or_insert(f);
    }
    let mut f = calm.or(first)?;
    let arms: Vec<Arm> = ["R", "L"].iter().filter_map(|s| Arm::find(skeleton, s)).collect();
    if worn_weapon && let Some(shop) = menu("ui_shop") {
        borrow_weapon(&mut f, &Figure::new(skeleton, shop), &arms);
    }
    for arm in &arms {
        arm.reach(&mut f, if worn_weapon { f32::INFINITY } else { 30.0 });
    }
    Some(f.local)
}

/// The weapon as another pose holds it, moved to where the hands can take it.
fn borrow_weapon(f: &mut Figure, donor: &Figure, arms: &[Arm]) -> Option<()> {
    let s = f.skeleton;
    let mut top = s.find("weapon")?;
    while let Some(p) = s.bones[top].parent_index().filter(|p| s.bones[*p].parent >= 0) {
        top = p;
    }
    let under = |mut i: usize| loop {
        if i == top {
            return true;
        }
        match s.bones[i].parent_index() {
            Some(p) => i = p,
            None => return false,
        }
    };
    let at = mat_mul(&mat_mul(&f.stand()?, &inverse(&donor.stand()?)), &donor.placed[top]);
    for i in (0..s.bones.len()).filter(|i| under(*i)) {
        f.local[i] = donor.local[i];
    }
    f.place(top, &at);
    for _ in 0..8 {
        let missing = arms.iter().map(|a| a.missing(f)).fold([0.0; 3], add);
        if length(missing) < 1e-3 {
            break;
        }
        let mut at = f.placed[top];
        let step = scaled(missing, 1.0 / arms.len() as f32);
        (0..3).for_each(|i| at[12 + i] += step[i]);
        f.place(top, &at);
    }
    Some(())
}
