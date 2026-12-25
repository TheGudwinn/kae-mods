//! Archives, resources, textures and clips: what is written comes back, damage never panics.
mod common;
use common::*;
use source2_model::kv3::KvValue::{self, *};
use source2_model::nm_anim::{load_nm_animation_from_archive, retarget_nm_pose, retargeted_bones};
use source2_model::skeleton::parse_model_skeleton;
use source2_model::{Resource, Source2Error, VtexHeader, vpk_extract::VpkArchive};
use std::sync::Arc;

#[test]
fn archive_finds_files_whatever_the_case_and_asks_the_fallback() {
    let first = Temp::new("a_dir.vpk", &vpk(&[("maps/One.txt", b"one".to_vec())]));
    let second = Temp::new("b_dir.vpk", &vpk(&[("maps/one.txt", b"other".to_vec()), ("maps/two.txt", b"two".to_vec())]));
    let a = VpkArchive::open(first.path()).unwrap().with_fallbacks(vec![Arc::new(VpkArchive::open(second.path()).unwrap())]);
    assert_eq!(a.list_entries(), ["maps/One.txt"]);
    assert_eq!(a.extract_entry("MAPS\\one.TXT").unwrap(), b"one");
    assert_eq!(a.extract_entry("maps/two.txt").unwrap(), b"two");
    assert!(a.contains_entry("maps/one.txt") && !a.contains_entry("maps/two.txt"));
    assert!(matches!(a.extract_entry("maps/three.txt"), Err(Source2Error::NotFound(_))));
}

#[test]
fn damaged_archives_do_not_panic() {
    let good = vpk(&[("maps/one.txt", vec![7; 90]), ("a/b.c", vec![1; 40])]);
    for (i, b) in damaged(&good, good.len(), 1500).enumerate() {
        let file = Temp::new("damaged_dir.vpk", &b);
        if let Ok(a) = VpkArchive::open(file.path()) {
            assert!(i > 0);
            a.list_entries().iter().for_each(|e| drop(a.extract_entry(e)));
        }
    }
}

#[test]
fn resource_blocks_are_found_and_damage_is_an_error() {
    let good = resource(&[("DATA", vec![1, 2, 3]), ("RERL", vec![9; 20])]);
    let r = Resource::parse(good.clone()).unwrap();
    assert_eq!(r.block_bytes("DATA"), Some(&[1, 2, 3][..]));
    assert_eq!(r.block_bytes("RERL").unwrap().len(), 20);
    assert!(r.block("ABCD").is_none());
    for n in 0..good.len() {
        assert!(Resource::parse(good[..n].to_vec()).is_err(), "cut at {n}");
    }
    for b in damaged(&good, 1, 5000) {
        if let Ok(r) = Resource::parse(b) {
            r.blocks.iter().for_each(|b| assert!(b.offset + b.size <= r.data.len()));
        }
    }
}

/// 8 by 4 pixels as they are, three levels, the smallest first.
fn texture() -> Vec<u8> {
    let mut head = vec![0u8; 40];
    head[0] = 1;
    head[20] = 8;
    head[22] = 4;
    head[24] = 1;
    head[26] = 4;
    head[27] = 3;
    let mut file = resource(&[("DATA", head)]);
    for (pixels, value) in [(2, 30), (8, 20), (32, 10)] {
        file.extend([value, 0, 0, 255].repeat(pixels));
    }
    file
}

#[test]
fn texture_levels() {
    let r = Resource::parse(texture()).unwrap();
    let h = VtexHeader::parse(&r).unwrap();
    assert_eq!((h.width, h.height, h.num_mip_levels), (8, 4, 3));
    for (level, size, red) in [(0, (8, 4), 10), (1, (4, 2), 20), (2, (2, 1), 30)] {
        let t = h.decode_level(&r.data, level).unwrap();
        assert_eq!((t.width, t.height), size);
        assert!(t.rgba.as_chunks::<4>().0.iter().all(|p| *p == [red, 0, 0, 255]), "level {level}");
    }
    assert_eq!(h.decode_preview(&r.data, 5).unwrap().width, 4);
    assert!(h.decode_level(&r.data, 3).is_err());
}

#[test]
fn damaged_textures_do_not_panic() {
    let good = texture();
    for b in damaged(&good, good.len(), 4000) {
        let Ok(r) = Resource::parse(b) else { continue };
        let Ok(h) = VtexHeader::parse(&r) else { continue };
        // a changed header may ask for a picture of any size
        if h.width as u32 * h.height as u32 <= 1 << 16 {
            h.decode_preview(&r.data, 256).ok();
        }
    }
}

/// Two bones; the second turns by 90 degrees around the game's vertical axis and the first moves by 10.
fn clip_files() -> Vec<(&'static str, Vec<u8>)> {
    let range = |start: f32, length: f32| object([("m_flRangeStart", Float(start.into())), ("m_flRangeLength", Float(length.into()))]);
    let track = |x: (f32, f32), turn: [f32; 4], moves: bool| {
        object([
            ("m_translationRangeX", range(x.0, x.1)),
            ("m_translationRangeY", range(0.0, 0.0)),
            ("m_translationRangeZ", range(0.0, 0.0)),
            ("m_scaleRange", range(1.0, 0.0)),
            ("m_constantRotation", floats(&turn)),
            ("m_bIsRotationStatic", Bool(true)),
            ("m_bIsTranslationStatic", Bool(!moves)),
            ("m_bIsScaleStatic", Bool(true)),
        ])
    };
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let words: [u16; 6] = [0, 0, 0, 0xffff, 0, 0];
    let clip = object([
        ("m_skeleton", text("a/s.vnmskel")),
        ("m_nNumFrames", Int(2)),
        ("m_flDuration", Float(1.0)),
        ("m_bIsAdditive", Bool(false)),
        ("m_compressedPoseData", Binary(words.iter().flat_map(|w| w.to_le_bytes()).collect())),
        ("m_compressedPoseOffsets", Array(vec![Int(0), Int(3)])),
        ("m_trackCompressionSettings", Array(vec![track((0.0, 10.0), [0., 0., 0., 1.], true), track((5.0, 0.0), [0., 0., h, h], false)])),
    ]);
    let rest = floats(&[0., 0., 0., 1., 0., 0., 0., 1.]);
    let skeleton = object([
        ("m_ID", text("s")),
        ("m_boneIDs", Array(vec![text("root"), text("arm")])),
        ("m_parentIndices", Array(vec![Int(-1), Int(0)])),
        ("m_parentSpaceReferencePose", Array(vec![rest.clone(), rest])),
    ]);
    let file = |v: &KvValue| resource(&[("DATA", kv3(v))]);
    vec![("a/c.vnmclip_c", file(&clip)), ("a/s.vnmskel_c", file(&skeleton))]
}

fn model() -> Vec<u8> {
    let turn = floats(&[0., 0., 0., 1.]);
    let skeleton = object([
        ("m_boneName", Array(vec![text("root"), text("ARM"), text("hat"), text("arm_001")])),
        ("m_nParent", Array(vec![Int(-1), Int(0), Int(1), Int(0)])),
        ("m_nFlag", Array(vec![Int(0); 4])),
        ("m_bonePosParent", Array(vec![floats(&[0.; 3]), floats(&[5., 0., 0.]), floats(&[1., 0., 0.]), floats(&[5., 0., 0.])])),
        ("m_boneRotParent", Array(vec![turn; 4])),
        ("m_boneScaleParent", floats(&[1.; 4])),
    ]);
    resource(&[("DATA", kv3(&object([("m_modelSkeleton", skeleton)])))])
}

fn near(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
}

#[test]
fn a_clip_moves_the_bones_of_a_model() {
    let file = Temp::new("clip_dir.vpk", &vpk(&clip_files()));
    let archive = VpkArchive::open(file.path()).unwrap();
    // the path comes without the ending of compiled files too
    let a = load_nm_animation_from_archive(&archive, "a/c.vnmclip").unwrap();
    assert_eq!((a.clip.frame_count, a.skeleton.bone_names.len()), (2, 2));
    let half = a.sample_pose(0.5, false).unwrap();
    assert!(near(&half[0].translation, &[5., 0., 0.]), "{half:?}");
    assert!(near(&a.sample_pose(9.0, false).unwrap()[0].translation, &[10., 0., 0.]));
    assert!(near(&a.sample_pose(1.25, true).unwrap()[0].translation, &[2.5, 0., 0.]));
    assert!(a.sample_frame(2).is_err() && a.sample_pose(f32::NAN, true).is_err());

    let skeleton = parse_model_skeleton(&Resource::parse(model()).unwrap()).unwrap().unwrap();
    assert_eq!(retargeted_bones(&a.skeleton.bone_names, &skeleton), [true, true, false, true]);
    let pose = retarget_nm_pose(&a, &half, &skeleton);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    assert!(near(&pose[0].translation, &[5., 0., 0.]));
    // up is Y now
    assert!(near(&pose[1].translation, &[5., 0., 0.]) && near(&pose[1].rotation, &[0., h, 0., h]), "{pose:?}");
    // not in the clip: goes along with its parent
    assert!(near(&pose[2].translation, &[1., 0., 0.]) && near(&pose[2].rotation, &[0., 0., 0., 1.]));
    // a copy of the arm turns with it
    assert!(near(&pose[3].rotation, &pose[1].rotation));
}

#[test]
fn damaged_clips_and_skeletons_do_not_panic() {
    let files = clip_files();
    let skeleton = parse_model_skeleton(&Resource::parse(model()).unwrap()).unwrap().unwrap();
    for which in 0..2 {
        for b in damaged(&files[which].1, 150, 700) {
            let mut files = files.clone();
            files[which].1 = b;
            let file = Temp::new("damaged_clip_dir.vpk", &vpk(&files));
            let archive = VpkArchive::open(file.path()).unwrap();
            let Ok(a) = load_nm_animation_from_archive(&archive, "a/c.vnmclip_c") else { continue };
            if let Ok(pose) = a.sample_pose(0.3, true) {
                let mut pose = retarget_nm_pose(&a, &pose, &skeleton);
                skeleton.pin_procedural_cloth_roots(&mut pose);
            }
        }
    }
    let good = model();
    for b in damaged(&good, good.len(), 5000) {
        if let Ok(r) = Resource::parse(b) {
            parse_model_skeleton(&r).ok();
        }
    }
}
