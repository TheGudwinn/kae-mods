//! The configs that come with Kae Mods.
//!
//! Put together from the game itself: every name, its usual value and its marks were read from the
//! game's own libraries. Taken are only settings that
//! - the game does not mark as cheats or as meant for development,
//! - the server does not decide,
//! - the game's video menu does not have, so the two never argue.
//!
//! Left out on purpose: grass, fog, outlines, blood, the view angle, sound and anything about the
//! network. A config must not show a player more than the others see.
//!
//! The usual value stands in a comment. The names and descriptions players read are in
//! `performance.ready.<id>` of the translations.
use super::perf::Preset;

type Set = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const SETS: &[Set] = &[
    (
        "kae-frames",
        "More frames",
        &[
            ("lb_dynamic_shadow_resolution_base", "512"),    // 1024
            ("lb_sun_csm_size_cull_threshold_texels", "20"), // 10
            ("sc_instanced_mesh_lod_bias_shadow", "2.5"),    // 1.75
            ("sc_instanced_mesh_size_cull_bias_shadow", "3"), // 2
            ("r_citadel_distancefield_shadows", "false"),    // true
            ("r_citadel_disable_particle_lights", "true"),   // false
            ("r_hair_shadowtile", "false"),                  // true
            ("lb_ssss_samples", "7"),                        // 11
            ("r_character_decal_resolution", "512"),         // 1024
            ("cl_ragdoll_limit", "10"),                      // 20
            ("panorama_disable_blur", "true"),               // false
        ],
    ),
    (
        "kae-weak",
        "Low-end PC",
        &[
            ("lb_enable_shadow_casting", "false"),            // true
            ("lb_dynamic_shadow_resolution_base", "256"),     // 1024
            ("lb_sun_csm_size_cull_threshold_texels", "30"),  // 10
            ("sc_instanced_mesh_lod_bias", "1.75"),           // 1.25
            ("sc_instanced_mesh_lod_bias_shadow", "3"),       // 1.75
            ("sc_instanced_mesh_size_cull_bias_shadow", "4"), // 2
            ("r_distancefield_enable", "false"),              // true
            ("r_citadel_distancefield_shadows", "false"),     // true
            ("r_citadel_disable_particle_lights", "true"),    // false
            ("cl_particle_sim_fallback_threshold_ms", "4"),   // 6
            ("r_hair_shadowtile", "false"),                   // true
            ("lb_ssss_samples", "5"),                         // 11
            ("r_character_decal_resolution", "256"),          // 1024
            ("cl_ragdoll_limit", "4"),                        // 20
            ("panorama_disable_blur", "true"),                // false
            ("panorama_disable_box_shadow", "true"),          // false
        ],
    ),
    (
        "kae-fights",
        "Steady fights",
        &[
            ("cl_particle_sim_fallback_threshold_ms", "3"),    // 6
            ("cl_particle_sim_fallback_base_multiplier", "8"), // 5
            ("r_citadel_disable_particle_lights", "true"),     // false
            ("cl_ragdoll_limit", "5"),                         // 20
            ("lb_dynamic_shadow_resolution_base", "768"),      // 1024
            ("sc_instanced_mesh_size_cull_bias_shadow", "3"),  // 2
        ],
    ),
    (
        "kae-memory",
        "Little video memory",
        &[
            ("r_texture_pool_size", "1000"),              // 1600
            ("r_max_texture_pool_size", "1400"),          // 0
            ("r_texture_budget_threshold", "0.8"),        // 0.9
            ("r_character_decal_resolution", "512"),      // 1024
            ("lb_dynamic_shadow_resolution_base", "512"), // 1024
        ],
    ),
    (
        "kae-picture",
        "Better picture",
        &[
            ("r_texturefilteringquality", "5"),               // 1
            ("lb_dynamic_shadow_resolution_base", "2048"),    // 1024
            ("lb_sun_csm_size_cull_threshold_texels", "4"),   // 10
            ("sc_instanced_mesh_lod_bias", "1"),              // 1.25
            ("sc_instanced_mesh_lod_bias_shadow", "1.25"),    // 1.75
            ("sc_instanced_mesh_size_cull_bias", "1"),        // 1.5
            ("sc_instanced_mesh_size_cull_bias_shadow", "1.25"), // 2
            ("cl_particle_sim_fallback_threshold_ms", "12"),  // 6
            ("r_character_decal_resolution", "2048"),         // 1024
            ("lb_ssss_samples", "17"),                        // 11
        ],
    ),
];

fn preset((id, name, entries): &Set) -> Preset {
    Preset { id: id.to_string(), name: name.to_string(), skipped: 0, entries: entries.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
}

pub fn list() -> Vec<Preset> {
    SETS.iter().map(preset).collect()
}

pub fn get(id: &str) -> Option<Preset> {
    SETS.iter().find(|s| s.0 == id).map(preset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{graphics_sets, perf};

    #[test]
    fn every_set_is_clean_and_has_a_translation() {
        let texts = [include_str!("../../../src/i18n/ru.json"), include_str!("../../../src/i18n/en.json")].map(|t| serde_json::from_str::<serde_json::Value>(t).unwrap());
        for p in list() {
            // the same check a player's own config goes through, repeated names included
            let lines: String = p.entries.iter().map(|(k, v)| format!("\"{k}\" \"{v}\"\n")).collect();
            let again = graphics_sets::parse(&lines);
            assert_eq!((again.entries, again.skipped), (p.entries.clone(), 0), "{}", p.id);
            for t in &texts {
                for part in ["name", "text"] {
                    assert!(t["performance"]["ready"][&p.id][part].is_string(), "{} {part}", p.id);
                }
            }
        }
        assert!(get("kae-frames").is_some() && get("own-1").is_none());
    }

    /// On a copy of the real file when `GI_SAMPLE` points at one.
    #[test]
    fn every_set_comes_off_without_a_trace() {
        let plain = "\"GameInfo\"\r\n{\r\n\tConVars\r\n\t{\r\n\t\t\"fps_max\" \"400\"\r\n\t\t\"cl_ragdoll_limit\" \"20\" // x\r\n\t}\r\n}\r\n".to_string();
        let real = std::env::var("GI_SAMPLE").ok().map(|p| perf::remove(&std::fs::read_to_string(p).unwrap()));
        for text in std::iter::once(plain).chain(real).filter(|t| !perf::has_foreign(t)) {
            for p in list() {
                let on = perf::apply(&text, &p).unwrap();
                let st = perf::status(&on);
                assert_eq!((st.applied.as_deref(), st.settings), (Some(p.id.as_str()), p.entries.len()));
                assert_eq!(perf::remove(&on), text, "{}", p.id);
            }
        }
    }

    /// A game update may drop a setting. Reads the libraries of the game when `KAE_CITADEL` is set.
    #[test]
    fn the_game_still_knows_every_setting() {
        let Ok(citadel) = std::env::var("KAE_CITADEL") else { return };
        let citadel = std::path::PathBuf::from(citadel);
        let engine = citadel.parent().unwrap().join("bin/win64");
        let mut left: Vec<String> = list().into_iter().flat_map(|p| p.entries).map(|(k, _)| k).collect();
        left.sort();
        left.dedup();
        for lib in [citadel.join("bin/win64/client.dll"), engine.join("scenesystem.dll"), engine.join("rendersystemdx11.dll"), engine.join("particles.dll"), engine.join("panorama.dll")] {
            let bytes = std::fs::read(lib).unwrap();
            let names: std::collections::HashSet<&[u8]> = bytes.split(|b| *b == 0).filter(|w| w.len() > 5 && w.len() < 90).collect();
            left.retain(|k| !names.contains(k.as_bytes()));
        }
        assert!(left.is_empty(), "not in the game: {left:?}");
    }
}
