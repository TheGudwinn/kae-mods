//! Inspect what is already in `addons/`, including files installed by other managers.
use crate::install::pak_order::{is_ours, DISABLED_SUFFIX};
use crate::install::vpk::{read_vpk_index, VpkFile};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

type Index = Result<Vec<VpkFile>, String>;

/// Parsed VPK directories by path, valid while the file's size and modification time are unchanged. The
/// library, its statistics and the contents view all scan the folder; without this each scan re-read
/// the directory part of every VPK (tens to hundreds of files).
static INDEX_CACHE: LazyLock<Mutex<HashMap<PathBuf, (u64, Option<SystemTime>, Index)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn read_index_cached(path: &Path, size: u64, modified: Option<SystemTime>) -> Index {
    let mut cache = INDEX_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, m, idx)) = cache.get(path) {
        if *s == size && *m == modified {
            return idx.clone();
        }
    }
    let idx = read_vpk_index(path).map(|i| i.files);
    cache.insert(path.to_path_buf(), (size, modified, idx.clone()));
    idx
}

#[derive(Debug, Clone)]
pub struct ExistingAddon {
    pub file_name: String,
    pub path: PathBuf,
    /// Installed by this app (as opposed to another manager or by hand).
    pub ours: bool,
    /// The game does not load this file: switched off with our `.disabled` suffix, or another manager's
    /// file that is not named `pak##_dir.vpk` (that is how they switch a mod off).
    pub disabled: bool,
    pub size: u64,
    /// When the file was put here (creation time, unix seconds); a copy keeps the mtime of the original, this does not.
    pub installed_at: Option<i64>,
    /// Parsed VPK directory, or the reason it could not be read.
    pub entries: Result<Vec<VpkFile>, String>,
}

/// List every addon VPK directory file (`*_dir.vpk`), including switched-off ones (`*.disabled`), in `addons` and
/// then in our second folder.
pub fn scan_addons(addons_dir: &Path) -> std::io::Result<Vec<ExistingAddon>> {
    let mut all = scan_folder(addons_dir)?;
    all.extend(scan_folder(&crate::install::pak_order::extra_dir(addons_dir))?);
    Ok(all)
}

fn scan_folder(addons_dir: &Path) -> std::io::Result<Vec<ExistingAddon>> {
    let mut out = Vec::new();
    let rd = match std::fs::read_dir(addons_dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for ent in rd {
        let ent = ent?;
        if !ent.file_type()?.is_file() {
            continue;
        }
        let file_name = crate::install::pak_order::recorded_name(&ent.path());
        let base = file_name.strip_suffix(DISABLED_SUFFIX).unwrap_or(&file_name);
        if !base.ends_with("_dir.vpk") {
            continue; // .dmm.json, chunk files, etc.
        }
        let ours = is_ours(&file_name);
        let disabled = file_name.ends_with(DISABLED_SUFFIX) || (!ours && !crate::library::foreign_id::is_loaded_name(&file_name));
        let path = ent.path();
        let meta = ent.metadata()?;
        out.push(ExistingAddon {
            entries: read_index_cached(&path, meta.len(), meta.modified().ok()),
            size: meta.len(),
            installed_at: meta.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64),
            file_name,
            path,
            ours,
            disabled,
        });
    }
    out.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    Ok(out)
}

fn fingerprint(files: &[VpkFile]) -> BTreeSet<(&str, u32)> {
    files.iter().map(|f| (f.path.as_str(), f.crc)).collect()
}

/// An existing addon with exactly the same files and CRCs as `new` (same mod, possibly renamed).
pub fn find_duplicate<'a>(new: &[VpkFile], existing: &'a [ExistingAddon]) -> Option<&'a ExistingAddon> {
    if new.is_empty() {
        return None;
    }
    let fp = fingerprint(new);
    existing.iter().find(|a| a.entries.as_ref().is_ok_and(|e| fingerprint(e) == fp))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Overlap {
    pub path: String,
    pub with_addon: String,
    /// Same CRC: the copies are identical, so the overlap is harmless.
    pub identical: bool,
    /// The other addon is currently disabled.
    pub other_disabled: bool,
}

/// Files in `new` that an already installed addon also provides.
pub fn overlaps(new: &[VpkFile], existing: &[ExistingAddon]) -> Vec<Overlap> {
    let mine: HashMap<&str, u32> = new.iter().map(|f| (f.path.as_str(), f.crc)).collect();
    let mut out = Vec::new();
    for a in existing {
        let Ok(files) = &a.entries else { continue };
        for f in files {
            if let Some(&crc) = mine.get(f.path.as_str()) {
                out.push(Overlap {
                    path: f.path.clone(),
                    with_addon: a.file_name.clone(),
                    identical: crc == f.crc,
                    other_disabled: a.disabled,
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.with_addon, &a.path).cmp(&(&b.with_addon, &b.path)));
    out
}

/// Two addons the game loads that ship different versions of the same files. `winner` and `loser` are file names.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConflictPair {
    pub winner: String,
    pub loser: String,
    /// How many files the winner takes over.
    pub count: usize,
    /// The first of them by name, at most `CONFLICT_SAMPLE`.
    pub files: Vec<String>,
}

pub const CONFLICT_SAMPLE: usize = 200;

/// Files not worth a warning: notes and pictures authors pack along, which the game does not read, and what the
/// mod tools leave in every build (placeholder textures, the image compiler's own list).
fn is_leftover(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.starts_with("materials/default/default_")
        || p == "panorama/image_compiler.vdata_c"
        || matches!(p.rsplit('.').next().unwrap_or(""), "txt" | "md" | "url" | "png" | "jpg" | "jpeg")
}

/// Which addon overrides which. The game takes a file from the lowest slot that has it, so for every path the
/// lowest slot wins over each addon with a different copy. Identical copies, switched-off addons, unreadable
/// ones and files without a slot are left out.
pub fn conflict_pairs(addons: &[ExistingAddon]) -> Vec<ConflictPair> {
    use crate::install::pak_order::slot_of;
    let mut loaded: Vec<(u8, &str, &Vec<VpkFile>)> = addons
        .iter()
        .filter(|a| !a.disabled)
        .filter_map(|a| Some((slot_of(&a.file_name)?, a.file_name.as_str(), a.entries.as_ref().ok()?)))
        .collect();
    loaded.sort_by_key(|(slot, name, _)| (*slot, *name));
    let mut first: HashMap<&str, (usize, u32)> = HashMap::new();
    let mut pairs: std::collections::BTreeMap<(usize, usize), Vec<&str>> = Default::default();
    for (i, (_, _, files)) in loaded.iter().enumerate() {
        for f in files.iter().filter(|f| !is_leftover(&f.path)) {
            match first.get(f.path.as_str()) {
                None => {
                    first.insert(&f.path, (i, f.crc));
                }
                Some(&(w, crc)) if w != i && crc != f.crc => pairs.entry((w, i)).or_default().push(&f.path),
                Some(_) => {}
            }
        }
    }
    pairs
        .into_iter()
        .map(|((w, l), mut files)| {
            files.sort_unstable();
            ConflictPair {
                winner: loaded[w].1.to_string(),
                loser: loaded[l].1.to_string(),
                count: files.len(),
                files: files.into_iter().take(CONFLICT_SAMPLE).map(str::to_string).collect(),
            }
        })
        .collect()
}

/// Files provided by two or more addons the game loads whose contents differ (same path, different CRC).
/// Identical copies are harmless and disabled addons do not count. Unreadable addons are skipped.
pub fn real_conflicts(addons: &[ExistingAddon]) -> usize {
    use crate::library::conflicts::{find_conflicts, ModFiles};
    let mods: Vec<ModFiles> = addons
        .iter()
        .enumerate()
        // Only files the game actually loads can conflict (switched-off mods are marked `disabled`).
        .filter(|(_, a)| !a.disabled)
        .filter_map(|(i, a)| a.entries.as_ref().ok().map(|e| ModFiles { mod_id: i as i64, files: e.iter().map(|f| (f.path.clone(), f.crc)).collect() }))
        .collect();
    find_conflicts(&mods).iter().filter(|c| !c.identical).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addon(name: &str, disabled: bool, files: &[(&str, u32)]) -> ExistingAddon {
        ExistingAddon {
            file_name: name.into(),
            path: PathBuf::from(name),
            ours: true,
            disabled,
            size: 0,
            installed_at: None,
            entries: Ok(files.iter().map(|(p, crc)| VpkFile { path: p.to_string(), crc: *crc, size: 0 }).collect()),
        }
    }

    #[test]
    fn the_lowest_slot_wins_every_shared_file() {
        // given out of order on purpose: the slot decides, not the place in the list
        let all = [
            addon("pak07_dir.vpk", false, &[("a", 3), ("b", 1), ("readme.txt", 7), ("materials/default/default_ao_tga_1.vtex_c", 1)]),
            addon("pak02_dir.vpk", false, &[("a", 1), ("b", 1), ("readme.txt", 8), ("materials/default/default_ao_tga_1.vtex_c", 2)]),
            addon("pak05_dir.vpk", false, &[("a", 2), ("c", 1)]),
            addon("pak01_dir.vpk.disabled", true, &[("a", 9), ("c", 9)]),
        ];
        let p = conflict_pairs(&all);
        let short: Vec<_> = p.iter().map(|x| (x.winner.as_str(), x.loser.as_str(), x.count, x.files.join(","))).collect();
        assert_eq!(short, [("pak02_dir.vpk", "pak05_dir.vpk", 1, "a".to_string()), ("pak02_dir.vpk", "pak07_dir.vpk", 1, "a".to_string())]);
    }

    #[test]
    fn an_unreadable_addon_is_skipped_and_long_lists_are_cut() {
        let many: Vec<(String, u32)> = (0..300).map(|i| (format!("f{i:03}"), 1)).collect();
        let a: Vec<(&str, u32)> = many.iter().map(|(p, _)| (p.as_str(), 1)).collect();
        let b: Vec<(&str, u32)> = many.iter().map(|(p, _)| (p.as_str(), 2)).collect();
        let mut broken = addon("pak01_dir.vpk", false, &[]);
        broken.entries = Err("bad".into());
        let p = conflict_pairs(&[broken, addon("pak03_dir.vpk", false, &a), addon("pak04_dir.vpk", false, &b)]);
        assert_eq!((p.len(), p[0].count, p[0].files.len()), (1, 300, CONFLICT_SAMPLE));
    }

    /// Reads a real addons folder and the `gameinfo.gi` two levels up; changes nothing.
    /// DEADLOCK_ADDONS=<path> cargo test --lib real_addons_conflicts -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_addons_conflicts() {
        let dir = PathBuf::from(std::env::var("DEADLOCK_ADDONS").unwrap());
        let all = scan_addons(&dir).unwrap();
        let at = std::time::Instant::now();
        let p = conflict_pairs(&all);
        println!("{} addons, {} pairs, {:?}", all.len(), p.len(), at.elapsed());
        for x in &p {
            println!("{} > {}: {} e.g. {:?}", x.winner, x.loser, x.count, &x.files[..x.files.len().min(3)]);
        }
        let text = std::fs::read_to_string(dir.parent().unwrap().join("gameinfo.gi")).unwrap();
        let crate::install::gameinfo::PatchResult::Patched(clean) = crate::install::gameinfo::without_mod_folders(&text) else { panic!("nothing to take out") };
        for l in text.lines().filter(|l| !clean.contains(*l)) {
            println!("out: {}", l.trim());
        }
        for l in clean.lines().filter(|l| l.trim_start().starts_with("Game") || l.trim_start().starts_with("Mod") || l.trim_start().starts_with("Write")) {
            println!("left: {}", l.trim());
        }
    }
}
