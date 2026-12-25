//! The bones of a model in the pose it was made in, already in glTF axes.
use crate::error::{Result, Source2Error};
use crate::kv3::Kv;
use crate::math::{IDENTITY, Mat4, Quat, Vec3, compose, decompose, inverse, mat_mul, matrix_of, point_to_gltf, rotation_to_gltf, scale_to_gltf};
use crate::resource::Resource;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Placement {
    pub const IDENTITY: Self = Self { translation: [0.; 3], rotation: [0., 0., 0., 1.], scale: [1.; 3] };
}

#[derive(Debug, Clone)]
pub struct Bone {
    /// -1 for a root.
    pub parent: i32,
    pub name: String,
    /// Where the model was made, relative to the parent: as one matrix and as its three parts.
    pub from_parent: Mat4,
    pub place: Vec3,
    pub turn: Quat,
    pub size: Vec3,
    /// The same relative to the whole model.
    pub in_model: Mat4,
    pub flags: u32,
}

const CLOTH: u32 = 0x8;
const PROCEDURAL: u32 = 0x40_0000;

impl Bone {
    /// A loose piece of cloth the game places by simulation; no clip moves it.
    pub fn is_loose_cloth(&self) -> bool {
        self.parent < 0 && self.flags & CLOTH != 0 && self.flags & PROCEDURAL != 0
    }

    pub(crate) fn parent_index(&self) -> Option<usize> {
        usize::try_from(self.parent).ok()
    }
}

#[derive(Debug, Clone)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    pub to_bone: Vec<Mat4>,
}

impl Skeleton {
    /// Keeps loose cloth on the body: each root moves the way the first real cloth bone did.
    pub fn hold_loose_cloth(&self, pose: &mut [Placement]) {
        let Some(anchor) = self.bones.iter().position(|b| b.flags & CLOTH != 0 && b.flags & PROCEDURAL == 0) else { return };
        if !self.bones.iter().any(Bone::is_loose_cloth) {
            return;
        }
        let mut at = IDENTITY;
        let mut next = Some(anchor);
        // up to the root; the chain is no longer than the skeleton
        for _ in 0..self.bones.len() {
            let Some(i) = next else { break };
            at = mat_mul(&pose.get(i).map_or(self.bones[i].from_parent, matrix_of), &at);
            next = self.bones[i].parent_index();
        }
        let moved = mat_mul(&at, &self.to_bone[anchor]);
        for (bone, t) in self.bones.iter().zip(pose) {
            if bone.is_loose_cloth() {
                *t = decompose(&mat_mul(&moved, &bone.in_model));
            }
        }
    }
}

/// Multiplies the transforms down the tree, whatever order the bones are listed in.
pub(crate) fn in_model_space(parents: &[i32], local: impl Fn(usize) -> Mat4) -> Vec<Mat4> {
    let mut out: Vec<Option<Mat4>> = vec![None; parents.len()];
    let mut chain = vec![];
    for i in 0..parents.len() {
        let mut next = i;
        while out[next].is_none() && chain.len() <= parents.len() {
            chain.push(next);
            match usize::try_from(parents[next]) {
                Ok(p) if p < parents.len() => next = p,
                _ => break,
            }
        }
        while let Some(b) = chain.pop() {
            let above = usize::try_from(parents[b]).ok().and_then(|p| *out.get(p)?);
            let own = local(b);
            out[b] = Some(above.map_or(own, |p| mat_mul(&p, &own)));
        }
    }
    out.into_iter().map(|m| m.unwrap_or(IDENTITY)).collect()
}

pub fn read_skeleton(res: &Resource) -> Result<Option<Skeleton>> {
    skeleton_of(&res.kv("DATA")?)
}

pub(crate) fn skeleton_of(model: &Kv) -> Result<Option<Skeleton>> {
    let Some(s) = model.get("m_modelSkeleton").filter(|s| matches!(s, Kv::Map(_))) else { return Ok(None) };
    let bad = |m: String| Source2Error::Model(format!("skeleton: {m}"));
    let (names, parents) = (s.list("m_boneName"), s.list("m_nParent"));
    let (places, turns, scales, flags) = (s.list("m_bonePosParent"), s.list("m_boneRotParent"), s.list("m_boneScaleParent"), s.list("m_nFlag"));
    let n = names.len();
    if [parents.len(), places.len(), turns.len(), scales.len()].iter().any(|l| *l != n) {
        return Err(bad("lists of different length".into()));
    }
    let mut bones = Vec::with_capacity(n);
    for i in 0..n {
        let read = || {
            let scale = match scales[i].real() {
                Some(v) => [v; 3],
                None => scales[i].floats()?,
            };
            let parent = i32::try_from(parents[i].whole()?).ok()?;
            let (place, turn, size) = (point_to_gltf(places[i].floats()?), rotation_to_gltf(turns[i].floats()?), scale_to_gltf(scale));
            Some(Bone {
                name: names[i].string()?.to_string(),
                parent: if parent < 0 { -1 } else { parent },
                flags: flags.get(i).and_then(|f| f.whole()).unwrap_or(0) as u32,
                place,
                turn,
                size,
                from_parent: compose(place, turn, size),
                in_model: IDENTITY,
            })
        };
        let bone = read().ok_or_else(|| bad(format!("bone {i} is unreadable")))?;
        if bone.parent >= n as i32 || bone.parent == i as i32 {
            return Err(bad(format!("bone {i} hangs on a missing one")));
        }
        bones.push(bone);
    }
    if has_loop(&bones) {
        return Err(bad("bones hang on each other in a circle".into()));
    }
    let parents: Vec<i32> = bones.iter().map(|b| b.parent).collect();
    let placed = in_model_space(&parents, |i| bones[i].from_parent);
    let to_bone = placed.iter().map(inverse).collect();
    for (b, m) in bones.iter_mut().zip(placed) {
        b.in_model = m;
    }
    Ok(Some(Skeleton { bones, to_bone }))
}

fn has_loop(bones: &[Bone]) -> bool {
    (0..bones.len()).any(|i| {
        let mut at = Some(i);
        for _ in 0..=bones.len() {
            match at {
                Some(b) => at = bones[b].parent_index(),
                None => return false,
            }
        }
        true
    })
}
