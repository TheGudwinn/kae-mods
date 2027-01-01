//! The things troopers can wear, shipped with the launcher (`assets/hats`, made by `tests/zz_hatpack.rs`).
//! A model is: vertex count, index count, positions, normals, RGBA colours, 16-bit indices; one unit wide,
//! standing on z = 0, facing +x.

/// The list the page shows: names, authors, licences.
pub const CATALOGUE: &str = include_str!("../../assets/hats/hats.json");

/// Where a thing sits before the player moves it: how big, how far forward and up from the top of the head.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Place {
    pub size: f32,
    pub x: f32,
    pub z: f32,
}

pub fn place(id: &str) -> Option<Place> {
    #[derive(serde::Deserialize)]
    struct Entry {
        id: String,
        place: Place,
    }
    let list: Vec<Entry> = serde_json::from_str(CATALOGUE).ok()?;
    list.into_iter().find(|e| e.id == id).map(|e| e.place)
}

macro_rules! models {
    ($($id:literal),*) => {
        pub fn model(id: &str) -> Option<&'static [u8]> {
            match id {
                $($id => Some(include_bytes!(concat!("../../assets/hats/", $id, ".bin")).as_slice()),)*
                _ => None,
            }
        }
    };
}
models!("free_crown", "frog_hat_for_tiktok_effect_house", "headphones_sony_low", "lowpoly_cartoony_crown", "low_poly_cartoon_cowboy_hat_free", "low_poly_sun_glasses", "mr_lunts_elf_hat", "mustache", "plastic_bucket", "police_hat", "propeller_cap", "rabbit_headband", "rubber_duck", "santa_hat", "stylized_low_poly_fried_egg_sunny_side_up", "toilet_plunger", "traffic_cone_low_poly");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_hat_has_a_whole_model_and_an_author() {
        let list: Vec<serde_json::Value> = serde_json::from_str(CATALOGUE).unwrap();
        assert!(!list.is_empty());
        for hat in list {
            let id = hat["id"].as_str().unwrap();
            assert!(!hat["author"].as_str().unwrap().is_empty() && hat["license"].as_str().unwrap().starts_with("CC"), "{id}");
            let b = model(id).unwrap_or_else(|| panic!("{id} has no model"));
            let n = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
            let (vertices, indices) = (n(0), n(4));
            assert_eq!(b.len(), 8 + vertices * 28 + indices * 2, "{id}");
            assert!(b[8 + vertices * 28..].chunks_exact(2).all(|i| (u16::from_le_bytes([i[0], i[1]]) as usize) < vertices), "{id}");
        }
    }
}
