//! Turns the game's clips into keyframes for the 3D view: a few clips in a row, on the bones of one model.
use serde::Serialize;
use source2_model::nm_anim::{MAX_PREVIEW_SEQUENCE_CLIPS, NmAnimation, retarget_nm_pose, retargeted_bones};
use source2_model::skeleton::Skeleton;

const MAX_BONES: usize = 2048;
const MAX_SECONDS: f32 = 30.0;
/// Bones times moments; keeps the answer small enough to send to the window.
const MAX_KEYS: usize = 180_000;
const PER_SECOND: f32 = 30.0;
const PAUSE: f32 = 1.0 / 30.0;
/// How long a clip of a single frame is held when it has no length of its own.
const STILL_SECONDS: f32 = 0.1;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimTracks {
    pub duration: f32,
    pub times: Vec<f32>,
    pub tracks: Vec<BoneTrack>,
}

/// One bone at every moment of `times`, the numbers one after another: 3 per position and scale, 4 per rotation.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoneTrack {
    pub name: String,
    pub positions: Vec<f32>,
    pub rotations: Vec<f32>,
    pub scales: Vec<f32>,
}

pub fn build(skeleton: &Skeleton, clips: &[NmAnimation]) -> Result<AnimTracks, String> {
    if clips.is_empty() || clips.len() > MAX_PREVIEW_SEQUENCE_CLIPS {
        return Err("bad_clips".into());
    }
    if clips.iter().any(|c| c.clip.additive) {
        return Err("additive_clip".into());
    }
    let mut wanted: Vec<bool> = skeleton.bones.iter().map(|b| b.is_procedural_cloth_root()).collect();
    for clip in clips {
        let moved = retargeted_bones(&clip.skeleton.bone_names, skeleton);
        if !moved.contains(&true) {
            return Err("skeleton_mismatch".into());
        }
        wanted.iter_mut().zip(moved).for_each(|(w, m)| *w |= m);
    }
    let bones: Vec<usize> = (0..wanted.len()).filter(|i| wanted[*i]).collect();
    if bones.is_empty() || bones.len() > MAX_BONES {
        return Err("too_many_bones".into());
    }
    let lengths = clips.iter().map(|c| seconds_of(c.clip.frame_count, c.clip.duration_seconds)).collect::<Result<Vec<_>, _>>()?;
    let frames: Vec<usize> = clips.iter().map(|c| c.clip.frame_count).collect();
    let counts = moments(&frames, &lengths, bones.len())?;

    let total: usize = counts.iter().sum();
    let mut times = Vec::with_capacity(total);
    let mut tracks: Vec<BoneTrack> = bones
        .iter()
        .map(|i| BoneTrack {
            name: skeleton.bones[*i].name.clone(),
            positions: Vec::with_capacity(total * 3),
            rotations: Vec::with_capacity(total * 4),
            scales: Vec::with_capacity(total * 3),
        })
        .collect();
    let (mut start, mut duration) = (0.0, 0.0);
    for ((clip, length), count) in clips.iter().zip(lengths).zip(counts) {
        for i in 0..count {
            let at = if i + 1 == count { length } else { length * i as f32 / (count - 1) as f32 };
            let pose = clip.sample_pose(at, false).map_err(|_| "bad_transform")?;
            let mut pose = retarget_nm_pose(clip, &pose, skeleton);
            skeleton.pin_procedural_cloth_roots(&mut pose);
            for (track, bone) in tracks.iter_mut().zip(&bones) {
                let t = &pose[*bone];
                if !t.translation.iter().chain(&t.rotation).chain(&t.scale).all(|v| v.is_finite()) {
                    return Err("bad_transform".into());
                }
                track.positions.extend(t.translation);
                track.rotations.extend(t.rotation);
                track.scales.extend(t.scale);
            }
            times.push(start + at);
        }
        duration = start + length;
        start = duration + PAUSE;
    }
    Ok(AnimTracks { duration, times, tracks })
}

fn seconds_of(frames: usize, seconds: f32) -> Result<f32, String> {
    match frames {
        0 => Err("empty_clip".into()),
        1 if seconds == 0.0 => Ok(STILL_SECONDS),
        _ if seconds.is_finite() && seconds > f32::EPSILON => Ok(seconds),
        _ => Err("bad_duration".into()),
    }
}

/// How many moments to take from each clip. Both ends of a clip always stay, what is between them thins out evenly.
fn moments(frames: &[usize], lengths: &[f32], bones: usize) -> Result<Vec<usize>, String> {
    if lengths.iter().sum::<f32>() + PAUSE * (lengths.len() - 1) as f32 > MAX_SECONDS {
        return Err("too_long".into());
    }
    let counts: Vec<usize> = frames.iter().zip(lengths).map(|(f, s)| if *f == 1 { 2 } else { (s * PER_SECOND).ceil() as usize + 1 }).collect();
    let room = (MAX_KEYS / bones).checked_sub(2 * counts.len()).ok_or("too_complex")?;
    let between: usize = counts.iter().map(|n| n - 2).sum();
    if between <= room {
        return Ok(counts);
    }
    Ok(counts.into_iter().map(|n| 2 + (n - 2) * room / between).collect())
}

/// The builder of small game files the reader's own tests use.
#[cfg(test)]
#[path = "../../kae-source2/tests/common/mod.rs"]
mod files;

#[cfg(test)]
mod tests {
    use super::files::*;
    use super::*;
    use source2_model::Resource;
    use source2_model::kv3::KvValue::{Array, Binary, Bool, Float, Int};
    use source2_model::nm_anim::{PreviewActionKind, load_nm_animation_from_archive, model_clip_paths, preview_actions};
    use source2_model::skeleton::parse_model_skeleton;
    use source2_model::vpk_extract::VpkArchive;

    /// `root` goes from 0 to 10 along X at an even pace; `arm` hangs on it and stands still.
    fn clip(name: &str, bones: [&str; 2], frames: usize, seconds: f32) -> NmAnimation {
        let range = |start: f32, length: f32| object([("m_flRangeStart", Float(start.into())), ("m_flRangeLength", Float(length.into()))]);
        let track = |start: f32, length: f32| {
            object([
                ("m_translationRangeX", range(start, length)),
                ("m_translationRangeY", range(0.0, 0.0)),
                ("m_translationRangeZ", range(0.0, 0.0)),
                ("m_scaleRange", range(1.0, 0.0)),
                ("m_constantRotation", floats(&[0., 0., 0., 1.])),
                ("m_bIsRotationStatic", Bool(true)),
                ("m_bIsTranslationStatic", Bool(length == 0.0)),
                ("m_bIsScaleStatic", Bool(true)),
            ])
        };
        let words = (0..frames).flat_map(|f| [(f * 0xffff / (frames - 1).max(1)) as u16, 0, 0]);
        let clip = object([
            ("m_skeleton", text("a/s.vnmskel")),
            ("m_nNumFrames", Int(frames as i64)),
            ("m_flDuration", Float(seconds.into())),
            ("m_bIsAdditive", Bool(false)),
            ("m_compressedPoseData", Binary(words.flat_map(|w| w.to_le_bytes()).collect())),
            ("m_compressedPoseOffsets", Array((0..frames).map(|f| Int(f as i64 * 3)).collect())),
            ("m_trackCompressionSettings", Array(vec![track(0.0, 10.0), track(5.0, 0.0)])),
        ]);
        let rest = floats(&[0., 0., 0., 1., 0., 0., 0., 1.]);
        let skeleton = object([
            ("m_ID", text("s")),
            ("m_boneIDs", Array(bones.map(text).to_vec())),
            ("m_parentIndices", Array(vec![Int(-1), Int(0)])),
            ("m_parentSpaceReferencePose", Array(vec![rest.clone(), rest])),
        ]);
        let file = |v| resource(&[("DATA", kv3(v))]);
        let archive = Temp::new(&format!("tracks_{name}_dir.vpk"), &vpk(&[("a/c.vnmclip_c", file(&clip)), ("a/s.vnmskel_c", file(&skeleton))]));
        load_nm_animation_from_archive(&VpkArchive::open(archive.path()).unwrap(), "a/c.vnmclip_c").unwrap()
    }

    fn body(name: &str, frames: usize, seconds: f32) -> NmAnimation {
        clip(name, ["root", "arm"], frames, seconds)
    }

    /// Bones as (name, parent, flags, X from the parent).
    fn model(bones: &[(&str, i64, i64, f32)]) -> Skeleton {
        let list = |f: &dyn Fn(&(&str, i64, i64, f32)) -> source2_model::kv3::KvValue| Array(bones.iter().map(f).collect());
        let skeleton = object([
            ("m_boneName", list(&|b| text(b.0))),
            ("m_nParent", list(&|b| Int(b.1))),
            ("m_nFlag", list(&|b| Int(b.2))),
            ("m_bonePosParent", list(&|b| floats(&[b.3, 0., 0.]))),
            ("m_boneRotParent", list(&|_| floats(&[0., 0., 0., 1.]))),
            ("m_boneScaleParent", list(&|_| Float(1.0))),
        ]);
        let file = resource(&[("DATA", kv3(&object([("m_modelSkeleton", skeleton)])))]);
        parse_model_skeleton(&Resource::parse(file).unwrap()).unwrap().unwrap()
    }

    const CLOTH: i64 = 0x8;
    const LOOSE: i64 = 0x40_0008;

    fn hero() -> Skeleton {
        model(&[("root", -1, 0, 0.), ("hat", 0, 0, 1.), ("ARM", 0, 0, 5.)])
    }

    fn near(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
    }

    #[test]
    fn a_clip_becomes_tracks_in_the_order_of_the_skeleton() {
        let out = build(&hero(), &[body("one", 7, 0.2)]).unwrap();
        // the hat is not in the clip
        assert_eq!(out.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["root", "ARM"]);
        assert!(near(&out.times, &[0., 0.2 / 6., 0.4 / 6., 0.1, 0.8 / 6., 1. / 6., 0.2]), "{:?}", out.times);
        assert_eq!((out.duration, *out.times.last().unwrap()), (0.2, 0.2));
        for t in &out.tracks {
            assert_eq!((t.positions.len(), t.rotations.len(), t.scales.len()), (21, 28, 21));
        }
        let x: Vec<f32> = out.tracks[0].positions.iter().step_by(3).copied().collect();
        assert!(near(&x, &[0., 10. / 6., 20. / 6., 5., 40. / 6., 50. / 6., 10.]), "{x:?}");
        assert!(near(&out.tracks[1].positions[18..], &[5., 0., 0.]));
    }

    #[test]
    fn the_window_gets_the_names_it_reads() {
        let json = serde_json::to_value(build(&hero(), &[body("json", 1, 0.0)]).unwrap()).unwrap();
        let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(keys(&json), ["duration", "times", "tracks"].map(String::from).into());
        assert_eq!(keys(&json["tracks"][0]), ["name", "positions", "rotations", "scales"].map(String::from).into());
    }

    #[test]
    fn clips_follow_each_other_after_a_pause() {
        let out = build(&hero(), &[body("still", 1, 0.0), body("then", 4, 0.1)]).unwrap();
        let second = 0.1 + 1. / 30.;
        assert!(near(&out.times, &[0., 0.1, second, second + 0.1 / 3., second + 0.2 / 3., second + 0.1]), "{:?}", out.times);
        assert_eq!(out.duration, *out.times.last().unwrap());
        assert!(out.times.is_sorted_by(|a, b| a < b));
        let x: Vec<f32> = out.tracks[0].positions.iter().step_by(3).copied().collect();
        assert!(near(&x, &[0., 0., 0., 10. / 3., 20. / 3., 10.]), "{x:?}");
    }

    #[test]
    fn loose_cloth_goes_with_the_body() {
        let skeleton = model(&[("root", -1, 0, 0.), ("arm", 0, 0, 5.), ("cape", 0, CLOTH, 2.), ("piece", -1, LOOSE, 3.)]);
        let out = build(&skeleton, &[body("cloth", 2, 1.0)]).unwrap();
        assert_eq!(out.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["root", "arm", "piece"]);
        let piece = &out.tracks[2].positions;
        assert!(near(&piece[..3], &[3., 0., 0.]) && near(&piece[piece.len() - 3..], &[13., 0., 0.]), "{piece:?}");
    }

    #[test]
    fn every_refusal() {
        let (hero, good) = (hero(), body("good", 2, 1.0));
        let with = |change: &dyn Fn(&mut NmAnimation)| {
            let mut a = good.clone();
            change(&mut a);
            a
        };
        let error = |s: &Skeleton, clips: &[NmAnimation]| build(s, clips).unwrap_err();
        assert_eq!(error(&hero, &[]), "bad_clips");
        assert_eq!(error(&hero, &vec![good.clone(); 9]), "bad_clips");
        assert!(build(&hero, &vec![good.clone(); 8]).is_ok());
        assert_eq!(error(&hero, &[good.clone(), with(&|a| a.clip.additive = true)]), "additive_clip");
        // one stranger among good clips is enough
        assert_eq!(error(&hero, &[good.clone(), clip("other", ["wheel", "door"], 2, 1.0)]), "skeleton_mismatch");
        assert_eq!(error(&hero, &[with(&|a| a.clip.frame_count = 0)]), "empty_clip");
        for seconds in [0.0, -1.0, f32::EPSILON, f32::NAN, f32::INFINITY] {
            assert_eq!(error(&hero, &[with(&|a| a.clip.duration_seconds = seconds)]), "bad_duration", "{seconds}");
        }
        assert_eq!(error(&hero, &[with(&|a| a.clip.duration_seconds = 30.1)]), "too_long");
        assert!(build(&hero, &[with(&|a| a.clip.duration_seconds = 30.0)]).is_ok());
        // the pause counts as well
        assert_eq!(error(&hero, &vec![with(&|a| a.clip.duration_seconds = 15.0); 2]), "too_long");

        let mut broken = hero.clone();
        broken.bones[1].local_bind_matrix[12] = f32::NAN;
        assert!(build(&broken, &[good.clone()]).is_ok(), "a bone without a track does not matter");
        let mut broken = model(&[("root", -1, 0, 0.), ("cape", 0, CLOTH, 2.), ("piece", -1, LOOSE, 3.)]);
        broken.bones[2].model_bind_matrix[12] = f32::NAN;
        assert_eq!(error(&broken, &[good.clone()]), "bad_transform");

        let names: Vec<String> = (0..2048).map(|i| format!("piece{i}")).collect();
        let mut many = vec![("root", -1, 0, 0.)];
        many.extend(names.iter().map(|n| (n.as_str(), -1, LOOSE, 0.)));
        assert_eq!(error(&model(&many), &[good.clone()]), "too_many_bones");
        many.pop();
        assert_eq!(build(&model(&many), &[good]).unwrap().tracks.len(), 2048);
    }

    #[test]
    fn moments_are_shared_out_when_there_are_too_many() {
        assert_eq!(moments(&[1, 2, 40], &[0.1, 0.01, 1.0], 100).unwrap(), [2, 2, 31]);
        assert_eq!(moments(&[2], &[1.01], 1).unwrap(), [32]);
        // 180 000 / 1000 = 180 moments, 6 of them are ends; 174 for the 598 + 0 + 149 between
        assert_eq!(moments(&[900, 1, 200], &[599. / 30., 0.1, 5.0], 1000).unwrap(), [2 + 598 * 174 / 747, 2, 2 + 149 * 174 / 747]);
        let full = moments(&[2; 8], &[3.7; 8], 2048).unwrap();
        assert!(full.iter().all(|n| *n >= 2) && full.iter().sum::<usize>() * 2048 <= MAX_KEYS, "{full:?}");
        // room for the ends alone, and not even for them
        assert_eq!(moments(&[9, 9], &[1.0, 1.0], 45_000).unwrap(), [2, 2]);
        assert_eq!(moments(&[9, 9], &[1.0, 1.0], 60_000).unwrap_err(), "too_complex");
    }

    /// Needs the game: found through Steam, or `KAE_PAK` is the path to its `pak01_dir.vpk`.
    #[test]
    fn a_real_hero_moves() {
        let pak = std::env::var("KAE_PAK").map(Into::into).ok().or_else(|| Some(crate::steam::locate::auto_detect()?.citadel_dir.join("pak01_dir.vpk")));
        let Some(pak) = pak.filter(|p: &std::path::PathBuf| p.is_file()) else { return eprintln!("skipped: the game is not here") };
        let game = VpkArchive::open(&pak).unwrap();
        let model = "models/heroes_staging/astro/astro.vmdl_c";
        let skeleton = parse_model_skeleton(&Resource::parse(game.extract_entry(model).unwrap()).unwrap()).unwrap().unwrap();
        let actions = preview_actions(model_clip_paths(&game, model, &game.list_entries()), &[]);
        let mut built = 0;
        for action in actions.iter().filter(|a| a.id == "run" || a.id == "jump" || a.kind == PreviewActionKind::Ability) {
            let clips: Vec<_> = action.clips.iter().map(|c| load_nm_animation_from_archive(&game, c).unwrap()).collect();
            let out = match build(&skeleton, &clips) {
                Ok(out) => out,
                Err(e) => {
                    assert!(e == "additive_clip" || e == "skeleton_mismatch", "{}: {e}", action.id);
                    continue;
                }
            };
            built += 1;
            assert!(out.times.is_sorted_by(|a, b| a < b) && out.times[0] == 0.0 && *out.times.last().unwrap() == out.duration);
            assert!(out.tracks.len() * out.times.len() <= MAX_KEYS);
            for t in &out.tracks {
                assert_eq!((t.positions.len(), t.rotations.len(), t.scales.len()), (out.times.len() * 3, out.times.len() * 4, out.times.len() * 3));
                assert!(t.rotations.as_chunks::<4>().0.iter().all(|q| (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-3), "{} {}", action.id, t.name);
            }
            let moves = out.tracks.iter().any(|t| t.rotations.as_chunks::<4>().0.iter().any(|q| q != &t.rotations[..4]));
            assert!(moves || out.times.len() == 2, "{} stands still", action.id);
            eprintln!("{}: {} clips, {:.2} s, {} bones, {} moments", action.id, clips.len(), out.duration, out.tracks.len(), out.times.len());
        }
        assert!(built > 1);
    }
}
