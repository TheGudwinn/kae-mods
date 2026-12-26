//! "My city": the player's own pictures on the posters and banners of the main map.
//!
//! Many posters share one texture. A picture is drawn over its own part of it, in every mip level, and everything
//! else stays as the game (or the mod that wins this texture) has it.
use super::recolor::{self, Job};
use crate::library::scan::ExistingAddon;
use image::{imageops, RgbaImage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Place {
    pub id: &'static str,
    pub group: &'static str,
    texture: &'static str,
    /// Size of the texture the numbers below are for.
    of: (u32, u32),
    /// x, y, width, height.
    part: [u32; 4],
    /// Lies on its left side in the texture, the top of the picture is on the left.
    lying: bool,
}

const THEATRE: &str = "materials/overlays/theater_posters_01_color_png_b63142e9.vtex_c";
const BOARDS: &str = "materials/signage/signage_billboards_03_color_psd_86599d86.vtex_c";
const MUSEUM: &str = "materials/signage/museum_banner_01_color_tga_84d5f59.vtex_c";
const CAMPUS_A: &str = "materials/signage/campus_banner_01_color_tga_87f94079.vtex_c";
const CAMPUS_B: &str = "materials/signage/campus_banner_01b_color_tga_b8db6279.vtex_c";

const fn theatre(id: &'static str, part: [u32; 4]) -> Place {
    Place { id, group: "theatre", texture: THEATRE, of: (2048, 2048), part, lying: false }
}
const fn board(id: &'static str, group: &'static str, part: [u32; 4]) -> Place {
    Place { id, group, texture: BOARDS, of: (2048, 2048), part, lying: false }
}
const fn banner(id: &'static str, texture: &'static str, part: [u32; 4]) -> Place {
    Place { id, group: "banners", texture, of: (1024, 4096), part, lying: false }
}

pub const PLACES: [Place; 22] = [
    theatre("theatre-1", [10, 12, 582, 828]),
    theatre("theatre-2", [612, 6, 484, 832]),
    theatre("theatre-3", [1104, 16, 400, 1376]),
    theatre("theatre-4", [1538, 6, 502, 1384]),
    theatre("theatre-5", [8, 858, 684, 520]),
    theatre("theatre-6", [696, 852, 404, 540]),
    theatre("theatre-7", [8, 1402, 1142, 328]),
    Place { lying: true, ..theatre("theatre-8", [8, 1736, 980, 306]) },
    theatre("theatre-9", [1536, 1408, 498, 630]),
    board("board-1", "boards", [18, 32, 346, 560]),
    board("board-2", "boards", [532, 32, 346, 560]),
    board("board-3", "boards", [1044, 32, 346, 560]),
    board("board-4", "boards", [18, 672, 348, 560]),
    board("board-5", "boards", [530, 672, 348, 560]),
    board("board-6", "boards", [1044, 672, 348, 560]),
    board("sign-1", "signs", [14, 1550, 484, 484]),
    board("sign-2", "signs", [526, 1550, 484, 484]),
    board("sign-3", "signs", [1038, 1550, 484, 484]),
    board("sign-4", "signs", [1550, 1550, 484, 484]),
    banner("banner-1", MUSEUM, [72, 88, 880, 3936]),
    banner("banner-2", CAMPUS_A, [0, 0, 1024, 4096]),
    banner("banner-3", CAMPUS_B, [0, 0, 1024, 4096]),
];

pub fn place(id: &str) -> Option<&'static Place> {
    PLACES.iter().find(|p| p.id == id)
}

impl Place {
    pub fn texture(&self) -> &'static str {
        self.texture
    }

    /// Width and height of the picture as the player sees it.
    pub fn size(&self) -> (u32, u32) {
        let [_, _, w, h] = self.part;
        if self.lying { (h, w) } else { (w, h) }
    }

    /// Its part of a level of this size; nothing in the smallest ones.
    fn within(&self, w: u32, h: u32) -> Option<[u32; 4]> {
        let on = |v: u32, side: u32, of: u32| ((v as f32) * side as f32 / of as f32).round() as u32;
        let [x, y, pw, ph] = self.part;
        let (l, t, r, b) = (on(x, w, self.of.0), on(y, h, self.of.1), on(x + pw, w, self.of.0).min(w), on(y + ph, h, self.of.1).min(h));
        (r > l && b > t).then(|| [l, t, r - l, b - t])
    }

    /// Cuts the picture out of a level, upright.
    pub fn cut(&self, level: &RgbaImage) -> Option<RgbaImage> {
        let [x, y, w, h] = self.within(level.width(), level.height())?;
        let cut = imageops::crop_imm(level, x, y, w, h).to_image();
        Some(if self.lying { imageops::rotate90(&cut) } else { cut })
    }

    fn draw(&self, level: &mut RgbaImage, picture: &RgbaImage) {
        let Some([x, y, w, h]) = self.within(level.width(), level.height()) else { return };
        let small = imageops::resize(picture, w, h, imageops::FilterType::Triangle);
        for (px, py, p) in small.enumerate_pixels() {
            let to = level.get_pixel_mut(x + px, y + py);
            // the last channel is not transparency for every material: it stays
            to.0[..3].copy_from_slice(&p.0[..3]);
        }
    }
}

pub fn file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.jpg"))
}

/// Checks a picture from the window and makes what is kept: the size of its place at most, no transparency.
pub fn accept(place: &Place, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let bad = |_| "not_a_picture".to_string();
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| "not_a_picture")?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(4096), Some(4096));
    reader.limits(limits);
    let (w, h) = place.size();
    let picture = reader.decode().map_err(bad)?.resize_exact(w, h, imageops::FilterType::Triangle).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 93).encode_image(&picture).map_err(bad)?;
    Ok(out)
}

/// The texture with the pictures on it.
pub fn apply(bytes: Vec<u8>, pictures: &[(&'static str, PathBuf)]) -> Result<Vec<u8>, String> {
    let mut ready = Vec::new();
    for (id, path) in pictures {
        let place = place(id).ok_or("bad_place")?;
        let picture = image::load_from_memory(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?.to_rgba8();
        ready.push((place, if place.lying { imageops::rotate270(&picture) } else { picture }));
    }
    kae_source2::vtex_write::redraw(bytes, |w, h, rgba| {
        let Some(mut level) = RgbaImage::from_raw(w, h, std::mem::take(rgba)) else { return };
        ready.iter().for_each(|(place, picture)| place.draw(&mut level, picture));
        *rgba = level.into_raw();
    })
    .map_err(|e| e.to_string())
}

/// The pictures that are kept, by texture. A place has a picture when its file is there.
fn kept(dir: &Path) -> BTreeMap<&'static str, Vec<(&'static str, PathBuf)>> {
    let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for p in &PLACES {
        let path = file(dir, p.id);
        if path.is_file() {
            out.entry(p.texture).or_default().push((p.id, path));
        }
    }
    out
}

pub fn any(dir: &Path) -> bool {
    !kept(dir).is_empty()
}

pub fn jobs(dir: &Path, addons: &[ExistingAddon], game_pak: &Path) -> Vec<Job> {
    let stamp = recolor::stamp(game_pak);
    kept(dir)
        .into_iter()
        .map(|(texture, pictures)| {
            let top = recolor::winner(addons, texture);
            let from = match recolor::source_in(top, &recolor::Owners::new(), texture) {
                recolor::Source::Game => stamp.clone(),
                recolor::Source::Mod { crc, .. } => format!("{crc:08x}"),
            };
            let what: Vec<String> = pictures.iter().map(|(id, path)| format!("{id}:{:08x}", crc32fast::hash(&std::fs::read(path).unwrap_or_default()))).collect();
            Job::city(texture, pictures, top.map(|a| a.path.clone()), format!("city1|{from}|{}", what.join("|")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpg(w: u32, h: u32, top: [u8; 3], bottom: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let picture = image::RgbImage::from_fn(w, h, |_, y| image::Rgb(if y < h / 2 { top } else { bottom }));
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(&picture).unwrap();
        out
    }

    #[test]
    fn places_fit_their_textures_and_do_not_overlap() {
        for (i, a) in PLACES.iter().enumerate() {
            let [x, y, w, h] = a.part;
            assert!(x + w <= a.of.0 && y + h <= a.of.1, "{}", a.id);
            for b in &PLACES[i + 1..] {
                assert_ne!(a.id, b.id);
                let [bx, by, bw, bh] = b.part;
                assert!(a.texture != b.texture || x + w <= bx || bx + bw <= x || y + h <= by || by + bh <= y, "{} and {}", a.id, b.id);
            }
        }
    }

    #[test]
    fn a_picture_lands_on_its_place_the_right_way_up() {
        for id in ["theatre-1", "theatre-8"] {
            let p = place(id).unwrap();
            let kept = image::load_from_memory(&accept(p, &jpg(300, 300, [250, 0, 0], [0, 0, 250])).unwrap()).unwrap().to_rgba8();
            assert_eq!((kept.width(), kept.height()), p.size());
            let mut level = RgbaImage::from_pixel(512, 512, image::Rgba([9, 9, 9, 77]));
            p.draw(&mut level, &if p.lying { imageops::rotate270(&kept) } else { kept });
            let seen = p.cut(&level).unwrap();
            let (w, h) = seen.dimensions();
            assert!(seen.get_pixel(w / 2, h / 8).0[0] > 200 && seen.get_pixel(w / 2, h * 7 / 8).0[2] > 200, "{id}");
            assert_eq!(seen.get_pixel(1, 1).0[3], 77, "the last channel stays");
            assert_eq!(level.get_pixel(511, 255).0, [9, 9, 9, 77], "the neighbours stay");
        }
        // too small to have the place at all
        place("theatre-1").unwrap().draw(&mut RgbaImage::new(1, 1), &RgbaImage::new(4, 4));
        assert!(accept(place("board-1").unwrap(), b"GIF89a").is_err());
    }

    /// `KAE_CITADEL`, and `KAE_PROBE` for a folder: pictures on every place of the real textures. The game is only read.
    #[test]
    #[ignore]
    fn live_every_place() {
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = citadel.join("pak01_dir.vpk");
        let dir = tempfile::tempdir().unwrap();
        for p in &PLACES {
            std::fs::write(file(dir.path(), p.id), accept(p, &jpg(400, 600, [240, 60, 160], [40, 200, 220])).unwrap()).unwrap();
        }
        let jobs = jobs(dir.path(), &[], &game);
        let package = dir.path().join("pak02_dir.vpk");
        let at = std::time::Instant::now();
        let (bytes, _, skipped) = recolor::build(&jobs, &recolor::Built::default(), &package, &game).unwrap();
        println!("LIVE {} textures, {} MB, {:.1?}, skipped {skipped:?}", jobs.len(), bytes.len() >> 20, at.elapsed());
        assert!(skipped.is_empty());
        std::fs::write(&package, &bytes).unwrap();
        let made = kae_source2::vpk_extract::VpkArchive::open(&package).unwrap();
        for p in &PLACES {
            let level = level_of(made.read_file(p.texture).unwrap(), 512).unwrap();
            let seen = p.cut(&level).unwrap();
            let (w, h) = seen.dimensions();
            let (top, low) = (seen.get_pixel(w / 2, h / 4).0, seen.get_pixel(w / 2, h * 3 / 4).0);
            assert!(top[0] > 200 && top[1] < 100 && low[0] < 80 && low[1] > 160, "{}: {top:?} {low:?}", p.id);
        }
        if let Ok(out) = std::env::var("KAE_PROBE") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(Path::new(&out).join("pak91_dir.vpk"), &bytes).unwrap();
        }
    }
}

/// The largest level of a texture whose longer side is at most `side`.
pub fn level_of(bytes: Vec<u8>, side: u32) -> Result<RgbaImage, String> {
    let res = kae_source2::Resource::parse(bytes).map_err(|e| e.to_string())?;
    let d = kae_source2::VtexHeader::parse(&res).and_then(|h| h.decode_preview(&res.data, side)).map_err(|e| e.to_string())?;
    RgbaImage::from_raw(d.width, d.height, d.rgba).ok_or_else(|| "no_picture".into())
}
