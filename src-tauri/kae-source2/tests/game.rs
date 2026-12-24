//! Real models, damaged. Needs the game: KAE_PAK is the path to its `pak01_dir.vpk`. Without it the test says so and passes.
mod common;
use common::*;
use source2_model::{decode_model_glb_from_archive, pose_model_still, vpk_extract::VpkArchive};
use std::sync::Arc;

#[test]
fn damaged_models_do_not_panic() {
    let Ok(pak) = std::env::var("KAE_PAK") else { return eprintln!("skipped: KAE_PAK is not set") };
    let game = Arc::new(VpkArchive::open(pak.as_ref()).unwrap());
    let path = "models/heroes_staging/astro/astro.vmdl_c";
    let good = game.extract_entry(path).unwrap();
    let decode = |bytes: Vec<u8>, name: &str| {
        // materials are left out: they are the slow part and stay intact here
        let file = Temp::new(name, &vpk(&[(path, bytes)]));
        let skin = VpkArchive::open(file.path()).unwrap();
        decode_model_glb_from_archive(&skin, path).map(|m| pose_model_still(m, &game, &skin, path))
    };
    assert!(decode(good.clone(), "whole_dir.vpk").is_ok());
    let all: Vec<_> = damaged(&good, 30, 170).collect();
    let results: Vec<bool> = std::thread::scope(|s| {
        let work: Vec<_> = all.chunks(all.len().div_ceil(4)).enumerate().map(|(i, part)| s.spawn(move || part.iter().map(|b| decode(b.clone(), &format!("model{i}_dir.vpk")).is_ok()).collect::<Vec<_>>())).collect();
        work.into_iter().flat_map(|w| w.join().expect("a damaged model made the reader panic")).collect()
    });
    let survived = results.iter().filter(|r| **r).count();
    eprintln!("{} damaged models, {survived} still readable", results.len());
}
