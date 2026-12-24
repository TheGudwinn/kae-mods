//! Recolours real skins into a package outside the game folder, the way the colour editor does.
//! Runs only with `DEADLOCK_ADDONS` and `PROBE_OUT` set; the game folder is only read.
use deadlock_mm_lib::game::recolor::{self, Built, Owners, Recolor, Tint};
use deadlock_mm_lib::library::scan::scan_addons;
use source2_model::vpk_extract::VpkArchive;
use std::path::PathBuf;

#[test]
fn recolor_probe() {
    let (Ok(addons), Ok(out)) = (std::env::var("DEADLOCK_ADDONS"), std::env::var("PROBE_OUT")) else { return };
    let (addons, out) = (PathBuf::from(addons), PathBuf::from(out));
    std::fs::create_dir_all(&out).unwrap();
    let game = addons.parent().unwrap().join("pak01_dir.vpk");
    let all = scan_addons(&addons).unwrap();
    let owners = Owners::new();
    let base = std::sync::Arc::new(VpkArchive::open(&game).unwrap());
    let tint = Tint { hue: 150.0, saturation: 1.3, brightness: 1.0 };
    let mut recipes = Vec::new();
    let mut mods = 0;
    for a in all.iter().filter(|a| !a.disabled) {
        let Ok(own) = VpkArchive::open(&a.path) else { continue };
        let own = own.with_fallbacks(vec![base.clone()]);
        let models: Vec<String> = a.entries.iter().flatten().map(|f| f.path.clone()).filter(|p| deadlock_mm_lib::game::compat::is_hero_model(p)).collect();
        let mut seen = std::collections::BTreeSet::new();
        for m in &models {
            for mat in source2_model::model_materials(&own, m).unwrap_or_default() {
                seen.extend(source2_model::material_color_texture(&own, &mat));
            }
        }
        if seen.is_empty() || mods == 4 {
            continue;
        }
        mods += 1;
        println!("{}: {} models, {} colour textures", a.file_name, models.len(), seen.len());
        recipes.extend(seen.into_iter().map(|t| Recolor { from: recolor::source_in(Some(a), &owners, &t), texture: t, tint }));
    }
    let jobs = recolor::jobs(&recipes, &all, &owners, &game);
    let package = out.join("probe_dir.vpk");
    let _ = std::fs::remove_file(&package);
    let at = std::time::Instant::now();
    let (bytes, built, skipped) = recolor::build(&jobs, &Built::default(), &package, &game).unwrap();
    println!("recipes {}, show now {}, skipped {skipped:?}, {} MB in {:.1?}", recipes.len(), jobs.len(), bytes.len() / 1_048_576, at.elapsed());
    std::fs::write(&package, &bytes).unwrap();
    let made = VpkArchive::open(&package).unwrap();
    for j in jobs.iter().filter(|j| !skipped.iter().any(|(t, _)| t == j.texture())) {
        source2_model::decode_texture_png_bytes(made.extract_entry(j.texture()).unwrap(), true).unwrap();
    }
    let at = std::time::Instant::now();
    assert_eq!(recolor::build(&jobs, &built, &package, &game).unwrap().0, bytes);
    println!("again from the package: {:.1?}", at.elapsed());
    std::fs::remove_file(&package).unwrap();
}
