//! What an import from the Deadlock Mod Manager of this computer would do. Reads only, changes nothing.
//! Run: cargo test --test live_dmm -- --ignored --nocapture
use deadlock_mm_lib::game::crosshair;
use deadlock_mm_lib::install::vpk::read_vpk_index;
use deadlock_mm_lib::library::dmm::{parse_state, plan, read_manifest, state_path, tally, Fate};
use deadlock_mm_lib::steam::locate::auto_detect;
use std::collections::HashSet;

#[test]
#[ignore = "needs Deadlock and Deadlock Mod Manager"]
fn preview_of_this_computer() {
    let game = auto_detect().expect("Deadlock");
    let data = parse_state(&std::fs::read_to_string(state_path().expect("DMM")).unwrap()).unwrap();
    let dir = &game.addons_dir;
    let existing: HashSet<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let usable = |f: &str| read_vpk_index(&dir.join(f)).is_ok_and(|i| !i.external_archives);
    let planned = plan(&data, &read_manifest(dir), &existing, &|_| false, &HashSet::new(), &usable);
    println!("{:?}; builds {}, favourites {}, crosshairs {}", tally(&planned), data.profiles.len(), data.favorites.len(), data.crosshairs.len());
    for p in planned.iter().filter(|p| !matches!(p.fate, Fate::On | Fate::Off)) {
        println!("  {:?}: {} {}", p.fate, p.id, p.name);
    }
    let names: Vec<&String> = planned.iter().flat_map(|p| p.files.iter().map(|f| &f.1)).collect();
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len(), "no slot is given twice");
    assert!(planned.iter().flat_map(|p| &p.files).all(|f| existing.contains(&f.0)));
    println!("crosshair {:?}; cloud copy {}", crosshair::load(&crosshair::settings_path(&game)).unwrap(), crosshair::cloud_copy().is_some());
}
