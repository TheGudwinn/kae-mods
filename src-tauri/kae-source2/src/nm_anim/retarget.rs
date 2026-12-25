//! Putting a clip's pose on a model whose bones are arranged differently.
use super::clip::NmAnimation;
use crate::math::{Mat4, compose, decompose, inverse, mat_mul, matrix_of, position};
use crate::skeleton::{BoneTransform, Skeleton, in_model_space};
use std::collections::HashMap;

/// Where a model's bone gets its pose from.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// The clip's bone with the same name.
    Clip(usize),
    /// A copy of an earlier model bone (`X_001` of `X`): the clip's bone and that model bone.
    Twin(usize, usize),
    /// Not in the clip: stays as it was made.
    Bind,
}

/// `X` of `X_001` and `X.001`.
fn original(name: &str) -> Option<&str> {
    let (base, tail) = name.split_at_checked(name.len().checked_sub(4)?)?;
    (tail.starts_with(['_', '.']) && tail[1..].bytes().all(|b| b.is_ascii_digit()) && !base.is_empty()).then_some(base)
}

fn sources(clip_bones: &[String], skeleton: &Skeleton) -> Vec<Source> {
    let mut in_clip = HashMap::new();
    for (i, n) in clip_bones.iter().enumerate() {
        in_clip.entry(n.to_ascii_lowercase()).or_insert(i);
    }
    let mut earlier: HashMap<String, usize> = HashMap::new();
    skeleton
        .bones
        .iter()
        .enumerate()
        .map(|(i, bone)| {
            let name = bone.name.to_ascii_lowercase();
            let source = match in_clip.get(&name) {
                Some(c) => Source::Clip(*c),
                None => original(&name).and_then(|x| Some(Source::Twin(*in_clip.get(x)?, *earlier.get(x)?))).unwrap_or(Source::Bind),
            };
            earlier.entry(name).or_insert(i);
            source
        })
        .collect()
}

/// For every bone of the model, whether the clip moves it.
pub fn retargeted_bones(clip_bones: &[String], skeleton: &Skeleton) -> Vec<bool> {
    sources(clip_bones, skeleton).iter().map(|s| *s != Source::Bind).collect()
}

/// The pose of the model's bones, each relative to its parent.
pub fn retarget_nm_pose(animation: &NmAnimation, pose: &[BoneTransform], skeleton: &Skeleton) -> Vec<BoneTransform> {
    let clip = in_model_space(&animation.skeleton.parent_indices, |i| pose.get(i).map_or(crate::math::IDENTITY, matrix_of));
    let sources = sources(&animation.skeleton.bone_names, skeleton);
    let bones = &skeleton.bones;
    let mut placed: Vec<Option<Mat4>> = vec![None; bones.len()];
    let mut out = vec![BoneTransform::IDENTITY; bones.len()];
    for start in 0..bones.len() {
        // parents first, whatever the order in the file
        let mut chain = vec![];
        let mut next = Some(start);
        while let Some(i) = next.filter(|i| placed[*i].is_none()) {
            chain.push(i);
            next = bones[i].parent_index();
        }
        while let Some(i) = chain.pop() {
            let bone = &bones[i];
            let parent = bone.parent_index();
            let above = parent.and_then(|p| placed[p]);
            let under = |local: &Mat4| above.map_or(*local, |p| mat_mul(&p, local));
            let at = match sources[i] {
                Source::Bind => under(&bone.local_bind_matrix),
                Source::Clip(c) => clip[c],
                Source::Twin(c, x) => {
                    let moved = mat_mul(&mat_mul(&clip[c], &skeleton.inverse_bind_matrices[x]), &bone.model_bind_matrix);
                    match parent {
                        Some(p) if matches!(sources[p], Source::Twin(..)) => {
                            let kept = under(&bone.local_bind_matrix);
                            compose(position(&kept), decompose(&moved).rotation, decompose(&kept).scale)
                        }
                        _ => moved,
                    }
                }
            };
            out[i] = decompose(&above.map_or(at, |p| mat_mul(&inverse(&p), &at)));
            placed[i] = Some(at);
        }
    }
    out
}
