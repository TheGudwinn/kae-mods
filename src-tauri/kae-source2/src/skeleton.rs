//! The bones of a model in the pose it was made in, already in glTF axes.
use crate::error::{Result, Source2Error};
use crate::kv3::KvValue;
use crate::math::{IDENTITY, Mat4, compose, decompose, inverse, mat_mul, matrix_of, point_to_gltf, rotation_to_gltf, scale_to_gltf};
use crate::resource::Resource;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransform {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl BoneTransform {
    pub const IDENTITY: Self = Self { translation: [0.; 3], rotation: [0., 0., 0., 1.], scale: [1.; 3] };
}

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    /// -1 for a root.
    pub parent: i32,
    pub flags: u32,
    pub bind_pos: [f32; 3],
    pub bind_rot: [f32; 4],
    pub bind_scale: [f32; 3],
    pub local_bind_matrix: Mat4,
    pub model_bind_matrix: Mat4,
}

const CLOTH: u32 = 0x8;
const PROCEDURAL: u32 = 0x40_0000;

impl Bone {
    /// A loose piece of cloth the game places by simulation; no clip moves it.
    pub fn is_procedural_cloth_root(&self) -> bool {
        self.parent < 0 && self.flags & CLOTH != 0 && self.flags & PROCEDURAL != 0
    }

    pub(crate) fn parent_index(&self) -> Option<usize> {
        usize::try_from(self.parent).ok()
    }
}

#[derive(Debug, Clone)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    pub inverse_bind_matrices: Vec<Mat4>,
}

impl Skeleton {
    pub(crate) fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name.eq_ignore_ascii_case(name))
    }

    /// Where every bone is in the model; bones without a transform keep their bind pose.
    pub(crate) fn model_space(&self, pose: &[BoneTransform]) -> Vec<Mat4> {
        in_model_space(&self.bones.iter().map(|b| b.parent).collect::<Vec<_>>(), |i| pose.get(i).map_or(self.bones[i].local_bind_matrix, matrix_of))
    }

    /// Keeps loose cloth on the body: each root moves the way the first real cloth bone did.
    pub fn pin_procedural_cloth_roots(&self, pose: &mut [BoneTransform]) {
        let Some(anchor) = self.bones.iter().position(|b| b.flags & CLOTH != 0 && b.flags & PROCEDURAL == 0) else { return };
        if !self.bones.iter().any(Bone::is_procedural_cloth_root) {
            return;
        }
        let mut at = IDENTITY;
        let mut next = Some(anchor);
        // up to the root; the chain is no longer than the skeleton
        for _ in 0..self.bones.len() {
            let Some(i) = next else { break };
            at = mat_mul(&pose.get(i).map_or(self.bones[i].local_bind_matrix, matrix_of), &at);
            next = self.bones[i].parent_index();
        }
        let moved = mat_mul(&at, &self.inverse_bind_matrices[anchor]);
        for (bone, t) in self.bones.iter().zip(pose) {
            if bone.is_procedural_cloth_root() {
                *t = decompose(&mat_mul(&moved, &bone.model_bind_matrix));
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

pub fn parse_model_skeleton(res: &Resource) -> Result<Option<Skeleton>> {
    skeleton_of(&res.kv("DATA")?)
}

pub(crate) fn skeleton_of(model: &KvValue) -> Result<Option<Skeleton>> {
    let Some(s) = model.get("m_modelSkeleton").filter(|s| matches!(s, KvValue::Object(_))) else { return Ok(None) };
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
            let scale = match scales[i].as_f32() {
                Some(v) => [v; 3],
                None => scales[i].floats()?,
            };
            let parent = i32::try_from(parents[i].as_i64()?).ok()?;
            let (bind_pos, bind_rot, bind_scale) = (point_to_gltf(places[i].floats()?), rotation_to_gltf(turns[i].floats()?), scale_to_gltf(scale));
            Some(Bone {
                name: names[i].as_string()?.to_string(),
                parent: if parent < 0 { -1 } else { parent },
                flags: flags.get(i).and_then(|f| f.as_i64()).unwrap_or(0) as u32,
                bind_pos,
                bind_rot,
                bind_scale,
                local_bind_matrix: compose(bind_pos, bind_rot, bind_scale),
                model_bind_matrix: IDENTITY,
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
    let placed = in_model_space(&parents, |i| bones[i].local_bind_matrix);
    let inverse_bind_matrices = placed.iter().map(inverse).collect();
    for (b, m) in bones.iter_mut().zip(placed) {
        b.model_bind_matrix = m;
    }
    Ok(Some(Skeleton { bones, inverse_bind_matrices }))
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
