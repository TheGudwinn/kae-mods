//! One clip: every frame is a run of 16-bit words, bone after bone, only for what moves.
use super::library::compiled;
use crate::error::{Result, Source2Error};
use crate::kv3::KvValue;
use crate::math::fused::{blend, quat_mul, rotation_to_gltf};
use crate::math::{Quat, Vec3, point_to_gltf, scale_to_gltf};
use crate::resource::Resource;
use crate::skeleton::BoneTransform;
use crate::vpk_extract::VpkArchive;
use std::f32::consts::SQRT_2;

#[derive(Debug, Clone)]
pub struct NmSkeleton {
    pub name: String,
    pub bone_names: Vec<String>,
    pub parent_indices: Vec<i32>,
    /// What an additive clip is added to, in the game's axes.
    reference: Vec<Local>,
}

#[derive(Debug, Clone)]
pub struct NmClip {
    pub frame_count: usize,
    pub duration_seconds: f32,
    /// Holds changes to another pose instead of a pose.
    pub additive: bool,
    pub skeleton_path: String,
    words: Vec<u16>,
    /// The first word of every frame.
    frames: Vec<usize>,
    tracks: Vec<Track>,
}

#[derive(Debug, Clone)]
pub struct NmAnimation {
    pub skeleton: NmSkeleton,
    pub clip: NmClip,
}

/// A bone relative to its parent, in the game's axes.
#[derive(Debug, Clone, Copy)]
struct Local {
    place: Vec3,
    turn: Quat,
    scale: f32,
}

impl Local {
    const IDENTITY: Self = Self { place: [0.; 3], turn: [0., 0., 0., 1.], scale: 1. };
}

/// Start and length of the span a packed number covers.
#[derive(Debug, Clone, Copy)]
struct Span(f32, f32);

impl Span {
    fn read(v: &KvValue) -> Option<Self> {
        Some(Self(v.number("m_flRangeStart")?, v.number("m_flRangeLength")?))
    }

    fn at(self, word: u16) -> f32 {
        (word as f32 / u16::MAX as f32).mul_add(self.1, self.0)
    }
}

/// How one bone is stored. What does not move takes its value from here.
#[derive(Debug, Clone)]
struct Track {
    place: [Span; 3],
    scale: Span,
    turn: Quat,
    turns: bool,
    moves: bool,
    scales: bool,
}

impl Track {
    fn read(v: &KvValue) -> Option<Self> {
        Some(Self {
            place: [Span::read(v.get("m_translationRangeX")?)?, Span::read(v.get("m_translationRangeY")?)?, Span::read(v.get("m_translationRangeZ")?)?],
            scale: Span::read(v.get("m_scaleRange")?)?,
            turn: v.get("m_constantRotation")?.floats()?,
            turns: !v.flag("m_bIsRotationStatic"),
            moves: !v.flag("m_bIsTranslationStatic"),
            scales: !v.flag("m_bIsScaleStatic"),
        })
    }

    fn words(&self) -> usize {
        self.turns as usize * 3 + self.moves as usize * 3 + self.scales as usize
    }

    /// `words` holds at least as many as `Track::words` says.
    fn unpack(&self, words: &mut &[u16]) -> Local {
        let mut take = |n: usize| {
            let (a, b) = words.split_at(n);
            *words = b;
            a
        };
        let turn = if self.turns { unpack_turn(take(3)) } else { self.turn };
        let place = if self.moves {
            let w = take(3);
            std::array::from_fn(|i| self.place[i].at(w[i]))
        } else {
            self.place.map(|s| s.0)
        };
        let scale = if self.scales { self.scale.at(take(1)[0]) } else { self.scale.0 };
        Local { place, turn, scale }
    }
}

/// Three smaller parts of a unit quaternion, 15 bits each; the top bits say which part was left out.
fn unpack_turn(w: &[u16]) -> Quat {
    let part = |v: u16| v as f32 * (SQRT_2 / 0x7fff as f32) - SQRT_2 / 2.0;
    let kept @ [a, b, c] = [part(w[0] & 0x7fff), part(w[1] & 0x7fff), part(w[2])];
    let left = (1.0 - a.mul_add(a, b.mul_add(b, c * c))).max(0.0).sqrt();
    let largest = ((w[0] >> 14 & 2) | w[1] >> 15) as usize;
    let mut kept = kept.into_iter();
    std::array::from_fn(|i| if i == largest { left } else { kept.next().unwrap_or(0.0) })
}

fn bad(m: impl Into<String>) -> Source2Error {
    Source2Error::Animation(m.into())
}

impl NmSkeleton {
    fn read(v: &KvValue) -> Result<Self> {
        let bone_names: Vec<String> = v.list("m_boneIDs").iter().filter_map(|b| b.as_string()).map(str::to_string).collect();
        let parent_indices: Vec<i32> = v.list("m_parentIndices").iter().filter_map(|p| p.as_i64()?.try_into().ok()).collect();
        let pose = v.list("m_parentSpaceReferencePose");
        if bone_names.is_empty() || bone_names.len() != parent_indices.len() || bone_names.len() != pose.len() {
            return Err(bad("the skeleton's lists differ in length"));
        }
        let reference = pose
            .iter()
            .map(|p| p.floats::<8>().map_or(Local::IDENTITY, |[x, y, z, scale, a, b, c, d]| Local { place: [x, y, z], turn: [a, b, c, d], scale }))
            .collect();
        Ok(Self { name: v.text("m_ID").unwrap_or_default().to_string(), bone_names, parent_indices, reference })
    }
}

impl NmClip {
    fn read(v: &KvValue) -> Result<Self> {
        let frame_count = v.index("m_nNumFrames").filter(|n| *n > 0).ok_or_else(|| bad("the clip has no frames"))?;
        let duration_seconds = v.number("m_flDuration").filter(|d| d.is_finite() && *d >= 0.0).ok_or_else(|| bad("the clip has no duration"))?;
        let words = match v.get("m_compressedPoseData") {
            Some(KvValue::Binary(b)) => b.as_chunks::<2>().0.iter().map(|w| u16::from_le_bytes(*w)).collect(),
            Some(KvValue::Array(a)) => {
                let bytes: Vec<u8> = a.iter().filter_map(|b| b.as_u64()).map(|b| b as u8).collect();
                bytes.as_chunks::<2>().0.iter().map(|w| u16::from_le_bytes(*w)).collect()
            }
            _ => vec![],
        };
        let frames: Vec<usize> = v.list("m_compressedPoseOffsets").iter().filter_map(|o| Some(o.as_u32()? as usize)).collect();
        if frames.len() != frame_count {
            return Err(bad("frames are missing"));
        }
        let tracks = v.list("m_trackCompressionSettings").iter().map(Track::read).collect::<Option<Vec<_>>>().ok_or_else(|| bad("a bone's settings are unreadable"))?;
        let clip = Self {
            frame_count,
            duration_seconds,
            additive: v.flag("m_bIsAdditive"),
            skeleton_path: v.text("m_skeleton").ok_or_else(|| bad("the clip names no skeleton"))?.to_string(),
            words,
            frames,
            tracks,
        };
        let len: usize = clip.tracks.iter().map(Track::words).sum();
        if clip.frames.iter().any(|f| f + len > clip.words.len()) {
            return Err(bad("the poses are cut"));
        }
        Ok(clip)
    }
}

impl NmAnimation {
    fn raw_frame(&self, index: usize) -> impl Iterator<Item = Local> + '_ {
        let mut words = &self.clip.words[self.clip.frames[index]..];
        self.clip.tracks.iter().zip(&self.skeleton.reference).map(move |(track, rest)| {
            let l = track.unpack(&mut words);
            if !self.clip.additive {
                return l;
            }
            Local { place: std::array::from_fn(|i| rest.place[i] + l.place[i]), turn: quat_mul(rest.turn, l.turn), scale: rest.scale + l.scale }
        })
    }

    /// Every bone relative to its parent, in glTF axes.
    pub fn sample_frame(&self, index: usize) -> Result<Vec<BoneTransform>> {
        if index >= self.clip.frame_count {
            return Err(bad(format!("no frame {index}")));
        }
        Ok(self.raw_frame(index).map(to_gltf).collect())
    }

    /// The pose at a moment, between two frames if need be. Outside the clip: its end, or the next round when `looping`.
    pub fn sample_pose(&self, seconds: f32, looping: bool) -> Result<Vec<BoneTransform>> {
        let (last, length) = (self.clip.frame_count - 1, self.clip.duration_seconds);
        if !seconds.is_finite() {
            return Err(bad("not a moment in time"));
        }
        if last == 0 || length <= 0.0 {
            return self.sample_frame(0);
        }
        let seconds = if looping { seconds.rem_euclid(length) } else { seconds.clamp(0.0, length) };
        let at = (seconds * (last as f32 / length)).clamp(0.0, last as f32);
        let from = (at as usize).min(last);
        let t = at - from as f32;
        if t <= f32::EPSILON || from == last {
            return self.sample_frame(from);
        }
        let mix = |a: f32, b: f32| (b - a).mul_add(t, a);
        Ok(self
            .raw_frame(from)
            .zip(self.raw_frame(from + 1))
            .map(|(a, b)| {
                let (a, b) = (to_gltf(a), to_gltf(b));
                BoneTransform {
                    translation: std::array::from_fn(|i| mix(a.translation[i], b.translation[i])),
                    rotation: blend(a.rotation, b.rotation, t),
                    scale: std::array::from_fn(|i| mix(a.scale[i], b.scale[i])),
                }
            })
            .collect())
    }
}

fn to_gltf(l: Local) -> BoneTransform {
    BoneTransform { translation: point_to_gltf(l.place), rotation: rotation_to_gltf(l.turn), scale: scale_to_gltf([l.scale; 3]) }
}

/// Reads a clip and the skeleton it was made for.
pub fn load_nm_animation_from_archive(archive: &VpkArchive, path: &str) -> Result<NmAnimation> {
    load_clip(&[archive], path)
}

/// The same, asking several archives in turn.
pub(crate) fn load_clip(archives: &[&VpkArchive], path: &str) -> Result<NmAnimation> {
    let kv = |path: &str| {
        let mut last = Err(Source2Error::NotFound(path.into()));
        for a in archives {
            last = a.extract_entry(path);
            if !matches!(last, Err(Source2Error::NotFound(_))) {
                break;
            }
        }
        Resource::parse(last?)?.kv("DATA")
    };
    let clip = NmClip::read(&kv(&compiled(path))?)?;
    let skeleton = NmSkeleton::read(&kv(&compiled(&clip.skeleton_path))?)?;
    if clip.tracks.len() != skeleton.bone_names.len() {
        return Err(bad("the clip and its skeleton have different bones"));
    }
    Ok(NmAnimation { skeleton, clip })
}
