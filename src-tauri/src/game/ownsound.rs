//! The player's own recordings for a few moments of a match, and own pictures behind the heroes in the menu. A sound file of the game keeps its settings in the
//! resource and the MP3 after it: the recording is swapped and the numbers that describe it are written over.
//! The package of `game::recolor` carries the result, so no mod is changed.
use super::recolor::{self, Job};
use super::resource;
use crate::library::scan::ExistingAddon;
use std::path::{Path, PathBuf};

/// The moments that can be given a recording, and the game file of each.
pub const SLOTS: [(&str, &str); 3] = [
    ("death", "sounds/music/music_stinger_player_death.vsnd_c"),
    ("enemy", "sounds/ui/ui_player_death_opponent.vsnd_c"),
    ("ally", "sounds/ui/ui_player_death_team.vsnd_c"),
];

pub const MAX_SECONDS: f64 = 20.0;
pub const MAX_BYTES: usize = 2 << 20;

#[derive(Debug, PartialEq)]
pub struct Mp3 {
    /// Whole frames only: tags are left out.
    pub frames: Vec<u8>,
    pub rate: u32,
    pub channels: u32,
    pub samples: u64,
}

fn frame(b: &[u8]) -> Option<(usize, u32, u32, u64)> {
    let [a, b1, b2, b3] = *b.get(..4)?.first_chunk::<4>()?;
    // layer III of MPEG 1 or 2
    if a != 0xff || b1 & 0xe0 != 0xe0 || (b1 >> 1) & 3 != 1 {
        return None;
    }
    let mpeg1 = match (b1 >> 3) & 3 {
        3 => true,
        2 => false,
        _ => return None,
    };
    let table: [usize; 16] = if mpeg1 { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0] };
    let kbit = table[(b2 >> 4) as usize];
    let rate = *[44100, 48000, 32000].get(((b2 >> 2) & 3) as usize)? / if mpeg1 { 1 } else { 2 };
    if kbit == 0 {
        return None;
    }
    let samples = if mpeg1 { 1152 } else { 576 };
    let size = samples as usize / 8 * kbit * 1000 / rate as usize + ((b2 >> 1) & 1) as usize;
    Some((size, rate, if b3 >> 6 == 3 { 1 } else { 2 }, samples))
}

/// Reads an MP3 the player picked: an ID3 tag at the start is skipped, anything after the last frame is left.
pub fn mp3(file: &[u8]) -> Result<Mp3, String> {
    if file.len() > MAX_BYTES {
        return Err("sound_too_long".into());
    }
    let mut at = 0;
    if file.starts_with(b"ID3") && file.len() > 10 {
        at = 10 + file[6..10].iter().fold(0usize, |n, b| n << 7 | (*b & 0x7f) as usize);
    }
    let mut out = Mp3 { frames: Vec::new(), rate: 0, channels: 0, samples: 0 };
    while let Some((size, rate, channels, samples)) = file.get(at..).and_then(frame) {
        let Some(part) = file.get(at..at + size) else { break };
        if out.samples == 0 {
            (out.rate, out.channels) = (rate, channels);
        } else if (rate, channels) != (out.rate, out.channels) {
            break;
        }
        out.frames.extend_from_slice(part);
        out.samples += samples;
        at += size;
    }
    if out.samples == 0 {
        return Err("not_an_mp3".into());
    }
    if out.samples as f64 / out.rate as f64 > MAX_SECONDS {
        return Err("sound_too_long".into());
    }
    Ok(out)
}

/// The game's sound file playing this recording instead of its own.
pub fn put(file: &[u8], sound: &Mp3) -> Result<Vec<u8>, String> {
    let bad = || "unknown_sound_file".to_string();
    let size = u32::from_le_bytes(file.get(..4).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
    let res = file.get(..size).ok_or_else(bad)?;
    let table = resource::block_table(res).ok_or_else(bad)?;
    let (idx, (_, start, len)) = table.iter().enumerate().find(|(_, b)| &b.0 == b"CTRL").ok_or_else(bad)?;
    let changes = [
        ("m_nRate", sound.rate as f64),
        ("m_nChannels", sound.channels as f64),
        ("m_flDuration", sound.samples as f64 / sound.rate as f64),
        ("m_nSampleCount", sound.samples as f64),
        ("m_nStreamingSize", sound.frames.len() as f64),
    ];
    let settings = kae_source2::kv3::set_numbers(res.get(*start..start + len).ok_or_else(bad)?, &changes).map_err(|e| format!("unknown_sound_file: {e}"))?;
    let mut out = resource::replace_block_at(res, idx, &settings)?;
    out.extend_from_slice(&sound.frames);
    Ok(out)
}

/// The pictures behind a hero in the menu and on the pick screen: the hero is drawn over them.
const BACKGROUNDS: &str = "panorama/images/heroes/backgrounds/";

pub fn background(name: &str) -> Option<String> {
    (!name.is_empty() && name.len() < 40 && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')).then(|| format!("{BACKGROUNDS}{name}_bg_psd.vtex_c"))
}

/// The names the game has a background for.
pub fn backgrounds<'a>(files: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = files.filter_map(|f| f.strip_prefix(BACKGROUNDS)?.strip_suffix("_bg_psd.vtex_c")).map(str::to_string).collect();
    out.sort();
    out
}

fn picture_dir(dir: &Path) -> PathBuf {
    dir.join("backgrounds")
}

pub fn picture_file(dir: &Path, name: &str) -> PathBuf {
    picture_dir(dir).join(format!("{name}.jpg"))
}

/// Checks a picture from the window and makes what is kept.
pub fn accept_picture(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| "not_a_picture")?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(8192), Some(8192));
    reader.limits(limits);
    let picture = reader.decode().map_err(|_| "not_a_picture")?;
    let picture = picture.resize(2048, 2048, image::imageops::FilterType::Triangle).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode_image(&picture).map_err(|_| "not_a_picture")?;
    Ok(out)
}

/// The texture showing the picture, cut to its shape.
pub fn paint(texture: Vec<u8>, picture: &Path) -> Result<Vec<u8>, String> {
    let own = image::open(picture).map_err(|e| e.to_string())?;
    kae_source2::vtex_write::redraw(texture, |w, h, rgba| {
        *rgba = own.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgba8().into_raw();
    })
    .map_err(|e| e.to_string())
}

fn pictures(dir: &Path) -> Vec<String> {
    let Ok(all) = std::fs::read_dir(picture_dir(dir)) else { return Vec::new() };
    all.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".jpg").map(str::to_string)).collect()
}

/// The recording kept for a moment; there is one when the file is there.
pub fn file(dir: &Path, slot: &str) -> PathBuf {
    dir.join(format!("{slot}.mp3"))
}

pub fn jobs(dir: &Path, addons: &[ExistingAddon], game_pak: &Path) -> Vec<Job> {
    let stamp = recolor::stamp(game_pak);
    let sounds = SLOTS.iter().map(|(slot, target)| (target.to_string(), file(dir, slot), false));
    let pictures = pictures(dir).into_iter().filter_map(|n| Some((background(&n)?, picture_file(dir, &n), true)));
    sounds
        .chain(pictures)
        .filter_map(|(target, own, picture)| {
            let bytes = std::fs::read(&own).ok()?;
            let top = recolor::winner(addons, &target);
            let from = match recolor::source_in(top, &recolor::Owners::new(), &target) {
                recolor::Source::Game => stamp.clone(),
                recolor::Source::Mod { crc, .. } => format!("{crc:08x}"),
            };
            let (addon, sign) = (top.map(|a| a.path.clone()), format!("own1|{from}|{:08x}", crc32fast::hash(&bytes)));
            Some(if picture { Job::picture(&target, own, addon, sign) } else { Job::sound(&target, own, addon, sign) })
        })
        .collect()
}

pub fn any(dir: &Path) -> bool {
    SLOTS.iter().any(|(slot, _)| file(dir, slot).is_file()) || !pictures(dir).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(n: usize) -> Vec<u8> {
        // MPEG1 layer III, 128 kbit/s, 44100 Hz, stereo: 417 bytes a frame
        let mut one = vec![0xff, 0xfb, 0x90, 0x00];
        one.resize(417, 0);
        one.repeat(n)
    }

    #[test]
    fn an_mp3_is_measured_and_its_tags_left_out() {
        let mut file = b"ID3\x04\x00\x00\x00\x00\x00\x05hello".to_vec();
        file.extend(frames(3));
        file.extend(b"TAG and the rest");
        let got = mp3(&file).unwrap();
        assert_eq!((got.rate, got.channels, got.samples, got.frames.len()), (44100, 2, 3456, 1251));
        assert_eq!(mp3(b"RIFF....WAVE").unwrap_err(), "not_an_mp3");
        assert_eq!(mp3(&frames(900)).unwrap_err(), "sound_too_long");
    }

    /// `KAE_CITADEL`: every hero background takes a picture. The game folder is only read.
    #[test]
    #[ignore]
    fn live_backgrounds_take_a_picture() {
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = kae_source2::vpk_extract::VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("p.jpg");
        image::RgbImage::from_pixel(64, 32, image::Rgb([200, 30, 30])).save(&own).unwrap();
        let all = game.file_names();
        let names = backgrounds(all.iter().map(String::as_str));
        assert!(names.len() > 20, "{}", names.len());
        let failed: Vec<String> = names.iter().filter_map(|n| paint(game.read_file(&background(n).unwrap()).unwrap(), &own).err().map(|e| format!("{n}: {e}"))).collect();
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// `KAE_CITADEL`: every moment's game file takes a recording and reads back. The game folder is only read.
    #[test]
    #[ignore]
    fn live_game_sounds_take_a_recording() {
        let citadel = PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = kae_source2::vpk_extract::VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let sound = mp3(&frames(10)).unwrap();
        for (slot, path) in SLOTS {
            let made = put(&game.read_file(path).unwrap(), &sound).unwrap_or_else(|e| panic!("{slot}: {e}"));
            assert_eq!(super::super::sounds::recording(&made), Some(&sound.frames[..]), "{slot}");
            let size = u32::from_le_bytes(made[..4].try_into().unwrap()) as usize;
            let ctrl = resource::block(&made[..size], *b"CTRL").unwrap();
            let kv = kae_source2::kv3::parse(ctrl).unwrap();
            let v = kv.get("m_vSound").unwrap();
            assert_eq!(v.get("m_nSampleCount").unwrap().unsigned(), Some(sound.samples), "{slot}");
            assert_eq!(v.get("m_nStreamingSize").unwrap().unsigned(), Some(sound.frames.len() as u64), "{slot}");
        }
    }
}
