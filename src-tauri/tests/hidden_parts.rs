//! Leaves parts out of real hero models, in memory only. Runs with `KAE_CITADEL` set; the game folder is only read.
use deadlock_mm_lib::game::{compat, hidden, resource};
use deadlock_mm_lib::library::scan::scan_addons;
use kae_source2::vpk_extract::VpkArchive;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[test]
fn every_part_of_real_models_can_be_left_out() {
    let Ok(citadel) = std::env::var("KAE_CITADEL").map(PathBuf::from) else { return };
    let mut paths: Vec<PathBuf> = scan_addons(&citadel.join("addons")).unwrap().into_iter().map(|a| a.path).collect();
    paths.push(citadel.join("pak01_dir.vpk"));
    let (mut models, mut all, mut stuck) = (0, 0, Vec::new());
    for path in &paths {
        let Ok(archive) = VpkArchive::open(path) else { continue };
        for m in archive.file_names().into_iter().filter(|p| compat::is_hero_model(p)) {
            let Ok(bytes) = archive.read_file(&m) else { continue };
            let parts = match hidden::parts(&bytes) {
                Ok(p) => p,
                Err(e) => {
                    stuck.push(format!("{m}: {e}"));
                    continue;
                }
            };
            models += 1;
            all += parts.len();
            stuck.extend(parts.iter().filter(|(_, can)| !**can).map(|(p, _)| format!("{m}: {p}")));
            let Some(first) = parts.iter().find(|(_, can)| **can).map(|(p, _)| p.clone()) else { continue };
            let new = hidden::apply(&bytes, &BTreeSet::from([first.clone()])).unwrap();
            let left = hidden::parts(&new).unwrap();
            assert_eq!(left.len(), parts.len() - 1, "{m}");
            // nothing but the mesh descriptions differs
            let (a, b) = (resource::block_table(&bytes).unwrap(), resource::block_table(&new).unwrap());
            for (x, y) in a.iter().zip(&b) {
                assert!(x.0 == y.0 && (x.0 == *b"MDAT" || bytes[x.1..x.1 + x.2] == new[y.1..y.1 + y.2]), "{m}");
            }
        }
    }
    println!("{models} models, {all} parts, cannot: {stuck:#?}");
    assert!(models > 0);
}

/// A model that is repaired and has a part hidden: the package holds both changes and counts as up to date.
#[test]
fn a_repaired_model_keeps_its_hidden_part() {
    let Ok(citadel) = std::env::var("KAE_CITADEL").map(PathBuf::from) else { return };
    let (game, addons) = (citadel.join("pak01_dir.vpk"), scan_addons(&citadel.join("addons")).unwrap());
    let keep = compat::Keep::new();
    let (plain, _) = compat::repair_models(&game, &addons, None, &keep, &Default::default()).unwrap();
    let Some((model, bytes)) = plain.iter().find(|(_, b)| hidden::parts(b).is_ok_and(|p| p.len() > 1)) else {
        println!("no installed mod needs a repair, nothing to check");
        return;
    };
    let part = hidden::parts(bytes).unwrap().into_keys().next().unwrap();
    let wanted = hidden::Wanted::from([(model.clone(), BTreeSet::from([part.clone()]))]);
    let (files, _) = compat::repair_models(&game, &addons, None, &keep, &wanted).unwrap();
    let made = &files.iter().find(|(m, _)| m == model).unwrap().1;
    assert!(!hidden::parts(made).unwrap().contains_key(&part));

    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join("pak01_dir.vpk");
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    std::fs::write(&package, deadlock_mm_lib::install::vpk::build_vpk(&refs)).unwrap();
    let stale = |w: &hidden::Wanted| compat::scan(&addons, Some(&package), Some(&game), &keep, w).findings.iter().any(|f| f.kind == "compat_stale" && f.model == *model);
    assert!(!stale(&wanted), "as made");
    assert!(stale(&Default::default()), "shown again: the package has to be made anew");
    println!("checked on {model}");
}
