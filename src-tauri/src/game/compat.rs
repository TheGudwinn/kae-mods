//! Compatibility scan and repair (camera, movement sounds) for the installed hero mods.
//!
//! The scan is read-only. For every enabled hero model it compares the mod with the game's own model at
//! the same path and looks at two things the camera needs:
//! - the camera list in the model's key-values text (`AttachmentCameraData`): missing or not the list
//!   the current game model has;
//! - the axes the camera points on the root bone are written in (see `rig`): in the turned axes the
//!   camera does not follow the hero.
//!
//! It also looks at the name under which the model lists its movement sounds (steps, landings, reloads): since the
//! update of 16 October 2026 the game reads `TaggedSoundSettings_t` and ignores the earlier
//! `CitadelTaggedSoundSettings_t`. What is inside did not change, so the repair only renames it.
//!
//! It also reports hero models several enabled mods replace, and models this reader cannot look into
//! (scan details only). A finding is a hint, not proof of a defect; the page says so.
use super::kv3::Kv3;
use super::overlay::{self, DataFix};
use super::resource::{add_reference, block, block_table, contains, data_block, key_values, kv3_strings, replace_block_at, with_key_values};
use super::rig::{self, Basis};
use crate::install::journal::content_hash;
use crate::install::vpk::{read_entry, read_vpk_entries, VpkData};
use crate::library::scan::ExistingAddon;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const CAMERA_MARK: &[u8] = b"AttachmentCameraData";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CompatFinding {
    /// `camera_interface_missing` | `camera_interface_outdated` | `camera_basis_rotated` | `camera_skeleton_ik` | `sound_tags_old` | `model_overlap` | `package_inactive`
    pub kind: String,
    pub severity: &'static str,
    pub model: String,
    /// Mod files involved (names as in the addons folder).
    pub mods: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ScanDetails {
    pub mods_scanned: usize,
    pub mods_unreadable: Vec<String>,
    pub hero_models: usize,
    pub models_looked_into: usize,
    /// (mod file, model, reason) for models this reader cannot look into.
    pub skipped: Vec<(String, String, String)>,
}

/// A mod whose hero models needed the camera repair and are now covered by the compatibility package.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FixedMod {
    /// File name as in the addons folder.
    pub file: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Part {
    pub file: String,
    pub part: &'static str,
    pub on: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CompatReport {
    pub findings: Vec<CompatFinding>,
    /// Mods that were repaired; they are not findings any more.
    pub fixed: Vec<FixedMod>,
    /// Mods with models the player keeps as the author made them, though the repair could change them.
    pub kept: Vec<FixedMod>,
    /// Switched-off mods with models the repair can change. The package never takes them: the game does not load them.
    pub off: Vec<FixedMod>,
    /// Mods with models that are out of date and that the repair cannot change: only the author can.
    pub stuck: Vec<FixedMod>,
    /// The fixes each mod's models need, one by one, and whether each is switched on.
    pub parts: Vec<Part>,
    /// Texts, sound lists and layouts the enabled mods carry that are older than the game's.
    pub data: Vec<DataFix>,
    pub details: ScanDetails,
}

/// `models/heroes_staging/mirage_v2/mirage.vmdl_c` → true. Other models of a hero (props, effects,
/// backups, nested folders) are not "the hero model" and are left alone.
pub fn is_hero_model(path: &str) -> bool {
    let p: Vec<&str> = path.split('/').collect();
    if p.len() != 4 || p[0] != "models" || !p[1].starts_with("heroes") {
        return false;
    }
    let Some(stem) = p[3].strip_suffix(".vmdl_c") else { return false };
    stem.len() >= 3 && p[2].starts_with(stem) && (p[2].len() == stem.len() || p[2][stem.len()..].starts_with('_'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cam {
    Ok,
    Missing,
    Outdated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub cam: Cam,
    pub basis: Basis,
    /// IK target bones hung differently from the game's skeleton.
    pub ik_bones: usize,
    /// The movement sounds are listed under the name the game no longer reads.
    pub sound: bool,
    /// The model lists no movement sounds at all, though the game's model does.
    pub silent: bool,
    /// Why the camera points could not be compared, when they could not.
    pub note: Option<String>,
}

impl Analysis {
    pub fn needs_repair(&self) -> bool {
        self.cam != Cam::Ok || self.basis == Basis::Rotated || self.ik_bones > 0 || self.sound || self.silent
    }
}

/// Findings the repair can act on.
pub fn is_repairable(kind: &str) -> bool {
    kind.starts_with("camera_") || kind == SOUND_KIND || kind == SILENT_KIND || kind == "text_old" || kind == "events_old"
}

const SOUND_KIND: &str = "sound_tags_old";
const SILENT_KIND: &str = "sound_tags_missing";
/// The fixes a player can switch off one by one.
pub const PARTS: [&str; 3] = ["camera", "sound", "limbs"];
const SOUND_OLD: &str = "\n\tCitadelTaggedSoundSettings_t =";
const SOUND_NEW: &str = "\n\tTaggedSoundSettings_t =";

/// The sound tables a model lists under the old name. `None` unless the text has that one block, no block of the
/// new name, and nothing in it but table references: anything else is not understood well enough to touch.
fn old_sound_tables(kv: &str) -> Option<Vec<String>> {
    sound_tables(kv, SOUND_OLD)
}

fn sound_tables(kv: &str, mark: &str) -> Option<Vec<String>> {
    if kv.matches("TaggedSoundSettings_t").count() != 1 {
        return None;
    }
    let body = &kv[kv.find(mark)? + mark.len()..];
    let body = body[..body.find("\n\t}")?].trim().strip_prefix('{')?.trim().strip_prefix("m_taggedSounds")?;
    let list = body.trim().strip_prefix('=')?.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut out = Vec::new();
    for item in list.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        let path = item.strip_prefix("resource:\"")?.strip_suffix('"')?;
        if path.is_empty() {
            continue; // an empty slot
        }
        let name = path.strip_prefix("scripts/tagged_sounds/")?.strip_suffix(".vdata")?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return None;
        }
        out.push(path.to_string());
    }
    (!out.is_empty()).then_some(out)
}

/// The tables to rename the block for, when the game's own model already uses the new name and every table is among
/// the resources the model loads.
fn sound_fix(model: &[u8], kv: &str, game_kv: &str) -> Option<Vec<String>> {
    if !game_kv.contains(SOUND_NEW) {
        return None;
    }
    let loaded = block(model, *b"RERL")?;
    old_sound_tables(kv).filter(|t| t.iter().all(|p| contains(loaded, p.as_bytes())))
}

/// The resources a model needs, as its `RERL` block lists them: (id, path).
fn references(res: &[u8]) -> Vec<(u64, String)> {
    let Some(list) = block(res, *b"RERL") else { return vec![] };
    let word = |o: usize| list.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (Some(first), Some(count)) = (word(0), word(4)) else { return vec![] };
    (0..count.min(100_000))
        .filter_map(|i| {
            let e = first + i * 16;
            let id = u64::from_le_bytes(list.get(e..e + 8)?.try_into().ok()?);
            let tail = list.get(e + 8 + word(e + 8)?..)?;
            Some((id, String::from_utf8(tail[..tail.iter().position(|c| *c == 0)?].to_vec()).ok()?))
        })
        .collect()
}

/// The sound block of the game's model, for a model that lists no sounds at all: the block's text and the resources
/// it names.
fn silent_fix(model: &[u8], kv: &str, game: &[u8], game_kv: &str) -> Option<(String, Vec<(u64, String)>)> {
    if kv.contains("TaggedSoundSettings_t") || block(model, *b"RERL").is_none() {
        return None;
    }
    let tables = sound_tables(game_kv, SOUND_NEW)?;
    let from = game_kv.find(SOUND_NEW)? + 1;
    let to = from + game_kv[from..].find("\n\t}")? + 3;
    let known = references(game);
    let refs = tables.iter().map(|t| known.iter().find(|r| r.1 == *t).cloned()).collect::<Option<Vec<_>>>()?;
    Some((format!("{}\n", &game_kv[from..to]), refs))
}

/// Names listed by a camera block.
fn camera_names(block: &str) -> BTreeSet<String> {
    block.split("attachment_name = \"").skip(1).filter_map(|r| r.split('"').next()).map(str::to_string).collect()
}

fn kv_of(res: &[u8]) -> Result<String, String> {
    key_values(data_block(res).ok_or("no data block")?)
}

fn first_rig(res: &[u8]) -> Result<rig::Rig, String> {
    let t = block_table(res).ok_or("resource header")?;
    let (_, start, size) = *t.iter().find(|b| b.0 == *b"MDAT").ok_or("no mesh data")?;
    rig::read_rig(&Kv3::open(&res[start..start + size])?)
}

fn ik_fixes_of(model: &[u8], game: &[u8]) -> Result<Vec<rig::IkFix>, String> {
    let m = Kv3::open(data_block(model).ok_or("no data block")?)?;
    let g = Kv3::open(data_block(game).ok_or("no data block")?)?;
    rig::ik_fixes(&m, &g)
}

/// Compares a model with the game's model at the same path.
pub fn analyze(model: &[u8], game: &[u8]) -> Result<Analysis, String> {
    let (kv, game_kv) = (kv_of(model)?, kv_of(game)?);
    let sound = sound_fix(model, &kv, &game_kv).is_some();
    let game_block = camera_block(&game_kv);
    let cam = match (camera_block(&kv), &game_block) {
        (_, None) => Cam::Ok,
        (None, Some(_)) => Cam::Missing,
        (Some(m), Some(g)) => {
            if camera_names(&m) == camera_names(g) {
                Cam::Ok
            } else {
                Cam::Outdated
            }
        }
    };
    let (basis, note) = match (first_rig(model), first_rig(game)) {
        (Ok(m), Ok(g)) => (rig::basis(&m, &g), None),
        (Err(e), _) => (Basis::Unknown, Some(format!("mesh data: {e}"))),
        (_, Err(e)) => (Basis::Unknown, Some(format!("game mesh data: {e}"))),
    };
    let ik_bones = ik_fixes_of(model, game).map(|f| f.len()).unwrap_or(0);
    let silent = silent_fix(model, &kv, game, &game_kv).is_some();
    Ok(Analysis { cam, basis, ik_bones, sound, silent, note })
}

/// Opens the game's `pak01_dir.vpk` for comparisons.
pub struct GameModels<'a> {
    path: &'a Path,
    data: VpkData,
}

impl<'a> GameModels<'a> {
    pub fn open(path: &'a Path) -> Result<Self, String> {
        Ok(GameModels { path, data: read_vpk_entries(path).map_err(|e| format!("game files: {e}"))? })
    }
    pub fn model(&self, p: &str) -> Option<Vec<u8>> {
        let e = self.data.entries.iter().find(|e| e.path == p)?;
        read_entry(self.path, &self.data, e).ok()
    }

    /// `analyze`, with the sound tables looked up as well: a name that leads nowhere is not worth renaming.
    /// `own`: the mod the model is from.
    fn analyze(&self, model: &[u8], game: &[u8], own: &VpkData) -> Result<Analysis, String> {
        let mut an = analyze(model, game)?;
        if an.sound {
            let tables = old_sound_tables(&kv_of(model)?).unwrap_or_default();
            let there = |p: &String| [own, &self.data].iter().any(|d| d.entries.iter().any(|e| e.path.strip_suffix("_c") == Some(p.as_str())));
            an.sound = tables.iter().all(there);
        }
        Ok(an)
    }
}

/// The game uses the copy of a model from the enabled mod with the lowest slot. When that copy needs no repair (or
/// cannot be checked), a broken copy below it is never used, and repairing it would put it over the good one: such
/// findings are dropped. Returns the models of the package that the winning mod still needs.
fn drop_unused(by_model: &BTreeMap<String, Vec<String>>, found: &mut BTreeMap<(String, &'static str), Vec<String>>, covered: &BTreeSet<(String, String)>) -> BTreeSet<String> {
    let winner = |model: &str| by_model.get(model).and_then(|m| m.iter().min_by_key(|f| slot(f)));
    let broken: BTreeSet<String> = found.iter().filter(|((model, _), mods)| winner(model).is_some_and(|w| mods.contains(w))).map(|((model, _), _)| model.clone()).collect();
    found.retain(|(model, _), _| broken.contains(model));
    by_model.keys().filter(|m| winner(m).is_some_and(|w| covered.contains(&(m.to_string(), w.clone())))).cloned().collect()
}

/// The analysis without the fixes the player switched off for this model. `None`: the whole model stays as it is.
/// The second value lists the parts the model needs and whether each is on.
fn chosen(mut an: Analysis, hash: &str, keep: &Keep) -> (Option<Analysis>, Vec<(&'static str, bool)>) {
    let needs = [an.cam != Cam::Ok || an.basis == Basis::Rotated, an.sound || an.silent, an.ik_bones > 0];
    let all = keep.contains(hash);
    let parts: Vec<(&'static str, bool)> = PARTS.iter().zip(needs).filter(|(_, n)| *n).map(|(p, _)| (*p, !all && !keep.contains(&format!("{hash}#{p}")))).collect();
    for (part, on) in &parts {
        if !on {
            match *part {
                "camera" => (an.cam, an.basis) = (Cam::Ok, Basis::Unknown),
                "sound" => (an.sound, an.silent) = (false, false),
                _ => an.ik_bones = 0,
            }
        }
    }
    let any = parts.iter().any(|p| p.1);
    (any.then_some(an), parts)
}

/// Which models are not to be repaired: SHA-256 of the model as the mod has it. A new version of the mod is a new
/// model, so it is offered the repair again.
pub type Keep = BTreeSet<String>;

/// Fingerprints of the hero models in these addons, for `Keep`.
pub fn model_marks(addons: &[ExistingAddon]) -> Vec<String> {
    let mut out = Vec::new();
    for a in addons {
        let Ok(d) = read_vpk_entries(&a.path) else { continue };
        out.extend(d.entries.iter().filter(|e| is_hero_model(&e.path)).filter_map(|e| read_entry(&a.path, &d, e).ok()).map(|b| content_hash(&b)));
    }
    out
}

pub fn scan(addons: &[ExistingAddon], package: Option<&Path>, game_pak: Option<&Path>, keep: &Keep) -> CompatReport {
    let mut kept: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut stuck: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut off: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut rep = CompatReport::default();
    let game = game_pak.and_then(|p| GameModels::open(p).ok());
    // model path -> mods (in the order scanned) that contain it
    let mut by_model: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut found: BTreeMap<(String, &'static str), Vec<String>> = BTreeMap::new();
    // (model, mod file) pairs whose current model is exactly what our package holds
    let mut covered: BTreeSet<(String, String)> = Default::default();

    // our own repairs. The package is a copy made from a mod at some point; the mod may have been updated, disabled or removed
    // since, and then the copy would still win over the real model in the game. So it counts only for a mod whose
    // model, repaired again now, gives the very same bytes.
    let mut pkg: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if let Some(p) = package.filter(|p| p.exists()) {
        if let Ok(d) = read_vpk_entries(p) {
            for e in &d.entries {
                if let Ok(b) = read_entry(p, &d, e) {
                    pkg.insert(e.path.clone(), b);
                }
            }
        }
    }
    for a in addons.iter().filter(|a| !a.disabled && a.file_name != LEGACY_PACKAGE) {
        let data = match read_vpk_entries(&a.path) {
            Ok(d) => d,
            Err(_) => {
                rep.details.mods_unreadable.push(a.file_name.clone());
                continue;
            }
        };
        rep.details.mods_scanned += 1;
        for e in data.entries.iter().filter(|e| is_hero_model(&e.path)) {
            rep.details.hero_models += 1;
            by_model.entry(e.path.clone()).or_default().push(a.file_name.clone());
            let skip = |rep: &mut CompatReport, why: String| rep.details.skipped.push((a.file_name.clone(), e.path.clone(), why));
            let bytes = match read_entry(&a.path, &data, e) {
                Ok(b) => b,
                Err(why) => {
                    skip(&mut rep, why);
                    continue;
                }
            };
            let Some(block) = data_block(&bytes) else {
                skip(&mut rep, "no data block".into());
                continue;
            };
            let strings = match kv3_strings(block) {
                Ok(s) => s,
                Err(why) => {
                    skip(&mut rep, why.to_string());
                    continue;
                }
            };
            rep.details.models_looked_into += 1;
            // against the game's own model when it is available
            if let Some((games, g)) = game.as_ref().and_then(|g| g.model(&e.path).map(|m| (g, m))) {
                match games.analyze(&bytes, &g, &data) {
                    Ok(an) => {
                        let an = if an.needs_repair() {
                            let (left, parts) = chosen(an.clone(), &content_hash(&bytes), keep);
                            rep.parts.extend(parts.into_iter().map(|(part, on)| Part { file: a.file_name.clone(), part, on }));
                            let Some(left) = left else {
                                kept.entry(a.file_name.clone()).or_default().insert(e.path.clone());
                                continue;
                            };
                            left
                        } else {
                            an
                        };
                        if an.needs_repair() {
                            match patch_model(&bytes, &g, &an) {
                                Ok(b) => {
                                    if pkg.get(&e.path) == Some(&b) {
                                        covered.insert((e.path.clone(), a.file_name.clone()));
                                    }
                                }
                                Err(why) => {
                                    stuck.entry(a.file_name.clone()).or_default().insert(e.path.clone());
                                    skip(&mut rep, why);
                                    continue;
                                }
                            }
                        }
                        if let Some(n) = &an.note {
                            rep.details.skipped.push((a.file_name.clone(), e.path.clone(), n.clone()));
                        }
                        match an.cam {
                            Cam::Missing => found.entry((e.path.clone(), "camera_interface_missing")).or_default().push(a.file_name.clone()),
                            Cam::Outdated => found.entry((e.path.clone(), "camera_interface_outdated")).or_default().push(a.file_name.clone()),
                            Cam::Ok => {}
                        }
                        if an.basis == Basis::Rotated {
                            found.entry((e.path.clone(), "camera_basis_rotated")).or_default().push(a.file_name.clone());
                        }
                        if an.sound {
                            found.entry((e.path.clone(), SOUND_KIND)).or_default().push(a.file_name.clone());
                        }
                        if an.silent {
                            found.entry((e.path.clone(), SILENT_KIND)).or_default().push(a.file_name.clone());
                        }
                        if an.ik_bones > 0 {
                            found.entry((e.path.clone(), "camera_skeleton_ik")).or_default().push(a.file_name.clone());
                        }
                    }
                    Err(why) => skip(&mut rep, why),
                }
            } else if !contains(&strings, CAMERA_MARK) {
                found.entry((e.path.clone(), "camera_interface_missing")).or_default().push(a.file_name.clone());
            }
        }
    }

    let supported = drop_unused(&by_model, &mut found, &covered);
    // as with the findings: only the copy the game loads matters
    stuck.retain(|file, models| {
        models.retain(|m| by_model.get(m).and_then(|all| all.iter().min_by_key(|f| slot(f))) == Some(file));
        !models.is_empty()
    });
    for a in addons.iter().filter(|a| a.disabled && a.file_name != LEGACY_PACKAGE) {
        let Some(games) = game.as_ref() else { break };
        let Ok(data) = read_vpk_entries(&a.path) else { continue };
        for e in data.entries.iter().filter(|e| is_hero_model(&e.path)) {
            let (Ok(bytes), Some(g)) = (read_entry(&a.path, &data, e), games.model(&e.path)) else { continue };
            let Ok(an) = games.analyze(&bytes, &g, &data) else { continue };
            if !an.needs_repair() {
                continue;
            }
            let (left, parts) = chosen(an, &content_hash(&bytes), keep);
            rep.parts.extend(parts.into_iter().map(|(part, on)| Part { file: a.file_name.clone(), part, on }));
            let Some(an) = left else {
                kept.entry(a.file_name.clone()).or_default().insert(e.path.clone());
                continue;
            };
            let list = if patch_model(&bytes, &g, &an).is_ok() {
                &mut off
            } else {
                &mut stuck
            };
            list.entry(a.file_name.clone()).or_default().insert(e.path.clone());
        }
    }
    let listed = |m: BTreeMap<String, BTreeSet<String>>| m.into_iter().map(|(file, models)| FixedMod { file, models: models.into_iter().collect() }).collect();
    rep.off = listed(off);
    rep.stuck = listed(stuck);
    let mut fixed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for ((model, kind), mods) in found {
        // the package holds the winner's model: the mods below it are covered as well, their copies are never used
        let (done, open) = if supported.contains(&model) { (mods, vec![]) } else { (vec![], mods) };
        for m in done {
            fixed.entry(m).or_default().insert(model.clone());
        }
        if !open.is_empty() {
            rep.findings.push(CompatFinding { kind: kind.into(), severity: "warn", model, mods: open });
        }
    }
    // a model in the package that no mod needs any more would replace the real one in the game
    for model in pkg.keys().filter(|m| is_hero_model(m) && !supported.contains(*m)) {
        rep.findings.push(CompatFinding { kind: "compat_stale".into(), severity: "warn", model: model.clone(), mods: vec![] });
    }
    if let Some(gp) = game_pak {
        let (data, want) = overlay::scan(addons, gp, &pkg, keep);
        for path in pkg.keys().filter(|p| !is_hero_model(p) && !want.contains_key(*p)) {
            rep.findings.push(CompatFinding { kind: "compat_stale".into(), severity: "warn", model: path.clone(), mods: vec![] });
        }
        for d in &data {
            match d.state {
                "needs" => rep.findings.push(CompatFinding { kind: d.kind.into(), severity: "warn", model: d.path.clone(), mods: vec![d.file.clone()] }),
                "fixed" => {
                    fixed.entry(d.file.clone()).or_default().insert(d.path.clone());
                }
                _ => {}
            }
        }
        rep.data = data;
    }
    rep.parts.sort();
    rep.parts.dedup();
    rep.kept = kept.into_iter().map(|(file, models)| FixedMod { file, models: models.into_iter().collect() }).collect();
    rep.fixed = fixed.into_iter().map(|(file, models)| FixedMod { file, models: models.into_iter().collect() }).collect();
    for (model, mods) in by_model {
        if mods.len() > 1 {
            rep.findings.push(CompatFinding { kind: "model_overlap".into(), severity: "info", model, mods });
        }
    }
    rep
}

/// Our compatibility package lives in its own folder next to `addons`, listed in `gameinfo.gi` before
/// `citadel/addons`: an earlier search path wins, so it beats every mod whatever the mod's slot is.
pub const COMPAT_DIR: &str = "guddion_compat";
pub const PACKAGE_FILE: &str = "pak01_dir.vpk";
/// The first version put the package into `addons`; it is moved out when a repair runs.
pub const LEGACY_PACKAGE: &str = "00compat_pak00_dir.vpk";
/// Search path as written in `gameinfo.gi`.
pub const SEARCH_PATH: &str = "citadel/guddion_compat";

/// The `AttachmentCameraData` block of a model's key-values text, with its indentation and final newline.
pub fn camera_block(kv: &str) -> Option<String> {
    let start = kv.find("\n\tAttachmentCameraData =")? + 1;
    let open = start + kv[start..].find('[')?;
    let (mut depth, mut in_str) = (0i32, false);
    for (i, c) in kv[open..].char_indices() {
        match c {
            '"' => in_str = !in_str,
            '[' if !in_str => depth += 1,
            ']' if !in_str => {
                depth -= 1;
                if depth == 0 {
                    let mut end = open + i + 1;
                    if kv[end..].starts_with('\n') {
                        end += 1;
                    }
                    let mut b = kv[start..end].to_string();
                    if !b.ends_with('\n') {
                        b.push('\n');
                    }
                    return Some(b);
                }
            }
            _ => {}
        }
    }
    None
}

/// `kv` with `block` added at the end of its top-level section. `None` when the text already has one
/// or has no closing brace.
pub fn with_camera_block(kv: &str, block: &str) -> Option<String> {
    if kv.contains("AttachmentCameraData") {
        return None;
    }
    let close = kv.rfind('}')?;
    let before = &kv[..close];
    let mut out = String::with_capacity(kv.len() + block.len() + 1);
    out.push_str(before);
    if !before.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(block);
    out.push_str(&kv[close..]);
    Some(out)
}

/// `kv` with the camera block of the game's model: the model's own block is replaced, or added at the
/// end of the top-level section when it has none.
pub fn with_game_camera(kv: &str, game_block: &str) -> Option<String> {
    match camera_block(kv) {
        Some(old) => Some(kv.replacen(&old, game_block, 1)),
        None => with_camera_block(kv, game_block),
    }
}

/// The model with the camera list of the game's model and, when its points are written in the root
/// bone's turned axes, with every root point turned back into model axes. Read back and checked.
pub fn patch_model(model: &[u8], game: &[u8], an: &Analysis) -> Result<Vec<u8>, String> {
    let mut out = model.to_vec();
    if an.basis == Basis::Rotated {
        let t = block_table(&out).ok_or("resource header")?;
        let mdats: Vec<usize> = t.iter().enumerate().filter(|(_, b)| b.0 == *b"MDAT").map(|(i, _)| i).collect();
        if mdats.is_empty() {
            return Err("no mesh data".into());
        }
        for i in mdats {
            let (_, start, size) = block_table(&out).ok_or("resource header")?[i];
            let mut k = Kv3::open(&out[start..start + size])?;
            let rg = rig::read_rig(&k)?;
            rig::convert_to_model_axes(&mut k, &rg);
            out = replace_block_at(&out, i, &k.finish())?;
        }
    }
    if an.ik_bones > 0 {
        let blk = data_block(&out).ok_or("no data block")?;
        let mut k = Kv3::open(blk)?;
        let fixes = rig::ik_fixes(&k, &Kv3::open(data_block(game).ok_or("no data block")?)?)?;
        if rig::apply_ik_fixes(&mut k, &fixes) != fixes.len() {
            return Err("the skeleton cannot be rewritten in place".into());
        }
        let idx = block_table(&out).and_then(|t| t.iter().rposition(|b| b.0 == *b"DATA")).ok_or("no data block")?;
        out = replace_block_at(&out, idx, &k.finish())?;
    }
    if an.cam != Cam::Ok {
        let game_block = camera_block(&kv_of(game)?).ok_or("the game's model has no camera data")?;
        let blk = data_block(&out).ok_or("no data block")?;
        let new_kv = with_game_camera(&key_values(blk)?, &game_block).ok_or("text cannot take the camera data")?;
        let new_blk = with_key_values(blk, &new_kv)?;
        let idx = block_table(&out).and_then(|t| t.iter().rposition(|b| b.0 == *b"DATA")).ok_or("no data block")?;
        out = replace_block_at(&out, idx, &new_blk)?;
    }
    if an.sound {
        let blk = data_block(&out).ok_or("no data block")?;
        let new_blk = with_key_values(blk, &key_values(blk)?.replacen(SOUND_OLD, SOUND_NEW, 1))?;
        let idx = block_table(&out).and_then(|t| t.iter().rposition(|b| b.0 == *b"DATA")).ok_or("no data block")?;
        out = replace_block_at(&out, idx, &new_blk)?;
    }
    if an.silent {
        let blk = data_block(&out).ok_or("no data block")?;
        let kv = key_values(blk)?;
        let (text, refs) = silent_fix(model, &kv_of(model)?, game, &kv_of(game)?).ok_or("the game's sounds cannot be taken over")?;
        let close = kv.rfind('}').ok_or("text cannot take the sounds")?;
        let new_blk = with_key_values(blk, &format!("{}{text}{}", &kv[..close], &kv[close..]))?;
        let idx = block_table(&out).and_then(|t| t.iter().rposition(|b| b.0 == *b"DATA")).ok_or("no data block")?;
        out = replace_block_at(&out, idx, &new_blk)?;
        for (id, path) in refs {
            out = add_reference(out, id, &path)?;
        }
    }
    // read it back the way the game will
    let again = analyze(&out, game)?;
    if again.cam != Cam::Ok || again.basis == Basis::Rotated || again.ik_bones > 0 || (an.sound && (again.sound || !kv_of(&out)?.contains(SOUND_NEW))) || (an.silent && (again.silent || !kv_of(&out)?.contains(SOUND_NEW))) {
        return Err(format!("the result does not read back ({again:?})"));
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RepairReport {
    pub fixed: Vec<String>,
    /// (model, why it was left alone)
    pub skipped: Vec<(String, String)>,
}

/// Load-slot number in a file name like `pak34_dir.vpk` or `625513_pak05_dir.vpk`; lower wins by assumption.
fn slot(file_name: &str) -> u32 {
    if crate::install::pak_order::bare(file_name) != file_name {
        return crate::install::pak_order::slot_of(file_name).map_or(198, u32::from);
    }
    file_name.split("_pak").nth(1).or_else(|| file_name.strip_prefix("pak")).and_then(|r| r.get(..2)).and_then(|d| d.parse().ok()).unwrap_or(99)
}

/// Builds the content of the compatibility package from the enabled mods as they are now: one repaired
/// model for every one that needs it. Nothing from an earlier package is kept, because a copy made from a mod
/// that was since updated, disabled or removed would override the real model. Nothing is written here.
/// `only`: the models to look at, when not all (a package rebuilt without being asked takes on nothing new).
pub fn repair_models(game_pak: &Path, addons: &[ExistingAddon], only: Option<&BTreeSet<String>>, keep: &Keep) -> Result<(Vec<(String, Vec<u8>)>, RepairReport), String> {
    let found = scan(addons, None, Some(game_pak), keep);
    let mut rep = RepairReport::default();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    // one entry per model: the mods that need work
    let mut targets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for f in found.findings.iter().filter(|f| is_repairable(&f.kind) && only.is_none_or(|o| o.contains(&f.model))) {
        targets.entry(&f.model).or_default().extend(f.mods.iter().map(String::as_str));
    }
    let game = if targets.is_empty() { None } else { Some(GameModels::open(game_pak)?) };
    for (model, mods) in targets {
        let skip = |rep: &mut RepairReport, why: &str| rep.skipped.push((model.to_string(), why.to_string()));
        // the mod that wins in the game is the one with the lowest slot
        let Some(winner) = mods.iter().min_by_key(|m| slot(m)) else { continue };
        let Some(addon) = addons.iter().find(|a| a.file_name == *winner) else { continue };
        let Some((games, g_bytes)) = game.as_ref().and_then(|g| g.model(model).map(|m| (g, m))) else {
            skip(&mut rep, "the game has no model at this path");
            continue;
        };
        let data = read_vpk_entries(&addon.path)?;
        let Some(m_entry) = data.entries.iter().find(|e| e.path == model) else { continue };
        let m_bytes = match read_entry(&addon.path, &data, m_entry) {
            Ok(b) => b,
            Err(why) => {
                skip(&mut rep, &why);
                continue;
            }
        };
        let result = games.analyze(&m_bytes, &g_bytes, &data).and_then(|an| match chosen(an, &content_hash(&m_bytes), keep).0 {
            Some(an) if an.needs_repair() => patch_model(&m_bytes, &g_bytes, &an),
            _ => Err("nothing to repair".into()),
        });
        match result {
            Ok(bytes) => {
                files.push((model.to_string(), bytes));
                rep.fixed.push(model.to_string());
            }
            Err(why) => skip(&mut rep, &why),
        }
    }
    // completed texts, and the game's sound lists where the player asked for them
    let (_, want) = overlay::scan(addons, game_pak, &BTreeMap::new(), keep);
    for (path, bytes) in want.into_iter().filter(|(p, _)| only.is_none_or(|o| o.contains(p))) {
        rep.fixed.push(path.clone());
        files.push((path, bytes));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((files, rep))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn camera_block_is_cut_out_and_put_back() {
        let vanilla = "<!-- kv3 -->\n{\n\tA = 1\n\tAttachmentCameraData = \n\t[\n\t\t{\n\t\t\tattachment_name = \"near_00\"\n\t\t},\n\t]\n\tB = 2\n}\n";
        let block = camera_block(vanilla).unwrap();
        assert!(block.starts_with("\tAttachmentCameraData ="));
        assert!(block.ends_with("\t]\n"));
        assert!(!block.contains("B = 2"));
        let old = "<!-- kv3 -->\n{\n\tC = 3\n}\n";
        let new = with_camera_block(old, &block).unwrap();
        assert!(new.contains("\tC = 3\n\tAttachmentCameraData"));
        assert!(new.ends_with("\t]\n}\n"));
        assert!(with_camera_block(&new, &block).is_none());
        assert_eq!(camera_block(old), None);
    }

    #[test]
    fn game_camera_replaces_or_adds() {
        let game = "	AttachmentCameraData = 
	[
		{
			attachment_name = \"near_00\"
		},
	]
";
        let old = "{
	AttachmentCameraData = 
	[
		{
			attachment_name = \"standing_pivot\"
		},
	]
	X = 1
}
";
        let new = with_game_camera(old, game).unwrap();
        assert!(new.contains("near_00") && !new.contains("standing_pivot") && new.contains("X = 1"));
        assert_eq!(camera_names(&camera_block(&new).unwrap()), ["near_00".to_string()].into());
        let none = "{
	X = 1
}
";
        assert!(with_game_camera(none, game).unwrap().contains("near_00"));
    }

    #[test]
    fn slots_are_read_from_names() {
        assert_eq!(slot("pak34_dir.vpk"), 34);
        assert_eq!(slot("625513_pak05_dir.vpk"), 5);
        assert_eq!(slot("local-x_dir.vpk"), 99);
    }

    #[test]
    fn hero_models_are_told_from_the_rest() {
        assert!(is_hero_model("models/heroes_staging/mirage_v2/mirage.vmdl_c"));
        assert!(is_hero_model("models/heroes_wip/wraith/wraith.vmdl_c"));
        assert!(!is_hero_model("models/heroes_staging/bebop/bebop_backup.vmdl_c"));
        assert!(!is_hero_model("models/heroes_staging/mirage_v2/shop_hill.vmdl_c"));
        assert!(!is_hero_model("models/heroes_staging/haze/lucy/lucy_select.vmdl_c"));
        assert!(!is_hero_model("models/props/chest.vmdl_c"));
        assert!(!is_hero_model("models/heroes_wip/wraith/wraith.vmat_c"));
    }

    const SOUNDS: &str = "{\n\tA = 1\n\tCitadelTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = \n\t\t[\n\t\t\tresource:\"scripts/tagged_sounds/lash_anim_sounds.vdata\",\n\t\t\tresource:\"\",\n\t\t]\n\t}\n\tB = 2\n}\n";

    #[test]
    fn old_sound_names_are_recognised_only_when_plain() {
        assert_eq!(old_sound_tables(SOUNDS).unwrap(), ["scripts/tagged_sounds/lash_anim_sounds.vdata"]);
        let new = SOUNDS.replacen(SOUND_OLD, SOUND_NEW, 1);
        assert!(new.contains("\tA = 1\n\tTaggedSoundSettings_t = \n\t{") && !new.contains("Citadel") && new.ends_with("\tB = 2\n}\n"));
        assert_eq!(old_sound_tables(&new), None, "already the new name");
        let both = SOUNDS.replace("\tB = 2\n", "\tTaggedSoundSettings_t = \n\t{\n\t}\n");
        assert_eq!(old_sound_tables(&both), None, "the author has the new one too");
        for (from, to) in [
            ("lash_anim_sounds.vdata", "../x.vdata"),
            ("scripts/tagged_sounds/lash_anim_sounds.vdata", ""),
            ("m_taggedSounds", "m_other"),
            ("\t\t]\n", "\t\t]\n\t\tm_more = 1\n"),
        ] {
            assert_eq!(old_sound_tables(&SOUNDS.replace(from, to)), None, "{to}");
        }
        assert_eq!(old_sound_tables("{\n\tA = 1\n}\n"), None);
    }

    #[test]
    fn a_broken_copy_under_a_good_one_is_left_alone() {
        const K: &str = "camera_interface_missing";
        let (good, bad) = ("pak03_dir.vpk".to_string(), "pak07_dir.vpk".to_string());
        let by_model = BTreeMap::from([("a".to_string(), vec![bad.clone(), good.clone()])]);
        // the good mod wins: nothing to repair, and a package made from the broken one is out of place
        let mut found = BTreeMap::from([(("a".to_string(), K), vec![bad.clone()])]);
        let covered = BTreeSet::from([("a".to_string(), bad.clone())]);
        assert!(drop_unused(&by_model, &mut found, &covered).is_empty());
        assert!(found.is_empty());
        // the broken mod wins: it is repaired, and its package is the right one
        let by_model = BTreeMap::from([("a".to_string(), vec![bad.clone(), "pak09_dir.vpk".to_string()])]);
        let mut found = BTreeMap::from([(("a".to_string(), K), vec![bad.clone()])]);
        assert_eq!(drop_unused(&by_model, &mut found, &covered), BTreeSet::from(["a".to_string()]));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn unreadable_models_are_not_findings() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("pak01_dir.vpk");
        std::fs::write(&p, crate::install::vpk::build_vpk(&[("models/heroes_wip/wraith/wraith.vmdl_c", b"not a resource")])).unwrap();
        let addon = ExistingAddon { file_name: "pak01_dir.vpk".into(), path: p, ours: false, disabled: false, size: 0, installed_at: None, entries: Ok(vec![]) };
        let r = scan(&[addon], None, None, &Keep::new());
        assert!(r.findings.is_empty());
        assert_eq!(r.details.hero_models, 1);
        assert_eq!(r.details.skipped.len(), 1);
    }


    #[test]
    fn real_timing() {
        let Ok(dir) = std::env::var("DEADLOCK_ADDONS") else { return };
        let addons_dir = PathBuf::from(dir);
        let game_pak = addons_dir.parent().unwrap().join("pak01_dir.vpk");
        let t = std::time::Instant::now();
        let addons = crate::library::scan::scan_addons(&addons_dir).unwrap();
        eprintln!("scan cold: {:?} ({} addons)", t.elapsed(), addons.len());
        let t = std::time::Instant::now();
        let addons = crate::library::scan::scan_addons(&addons_dir).unwrap();
        eprintln!("scan warm: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        for a in &addons {
            if let Ok(e) = &a.entries {
                let _ = crate::library::describe::describe(e);
            }
        }
        eprintln!("describe: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let pkg = addons_dir.parent().unwrap().join("guddion_compat/pak01_dir.vpk");
        let rep = scan(&addons, Some(&pkg), Some(&game_pak), &Keep::new());
        eprintln!("compat scan: {:?} findings={}", t.elapsed(), rep.findings.len()); for f in &rep.findings { eprintln!("FINDING {f:?}"); } eprintln!("FIXED {:?}", rep.fixed);
    }

    /// Repairs the real mods into a package under `REPAIR_OUT`; the game folder is only read.
    #[test]
    fn real_repair() {
        let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (Ok(dir), Ok(out)) = (std::env::var("DEADLOCK_ADDONS"), std::env::var("REPAIR_OUT")) else { return };
        let addons_dir = PathBuf::from(dir);
        let game_pak = addons_dir.parent().unwrap().join("pak01_dir.vpk");
        let addons = crate::library::scan::scan_addons(&addons_dir).unwrap();
        let pkg = PathBuf::from(&out).join(PACKAGE_FILE);
        let (files, rep) = repair_models(&game_pak, &addons, None, &Keep::new()).unwrap();
        eprintln!("fixed {:?}\nskipped {:?}", rep.fixed, rep.skipped);
        assert!(!files.is_empty());
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        std::fs::write(&pkg, crate::install::vpk::build_vpk(&refs)).unwrap();

        // the package answers every finding, and a renamed sound block is the only change in the text beside the camera
        let r = scan(&addons, Some(&pkg), Some(&game_pak), &Keep::new());
        let left: Vec<_> = r.findings.iter().filter(|f| is_repairable(&f.kind) || f.kind == "compat_stale").collect();
        eprintln!("left {left:?}");
        assert_eq!(left.iter().filter(|f| f.kind == "compat_stale").count(), 0);
        let no_camera = |kv: &str| camera_block(kv).map_or(kv.to_string(), |b| kv.replacen(&b, "", 1));
        let mut renamed = 0;
        let no_sounds = |kv: &str| match kv.find("\n\tTaggedSoundSettings_t") {
            Some(a) => kv[a..].find("\n\t}").map_or(kv.to_string(), |e| format!("{}{}", &kv[..a], &kv[a + e + 3..])),
            None => kv.to_string(),
        };
        for (model, bytes) in files.iter().filter(|(p, _)| is_hero_model(p)) {
            let new = kv_of(bytes).unwrap();
            let same = addons.iter().filter(|a| !a.disabled).filter_map(|a| {
                let d = read_vpk_entries(&a.path).ok()?;
                kv_of(&read_entry(&a.path, &d, d.entries.iter().find(|e| e.path == *model)?).ok()?).ok()
            });
            let same: Vec<String> = same.collect();
            assert!(same.iter().any(|old| no_camera(old) == no_camera(&new) || no_camera(&old.replacen(SOUND_OLD, SOUND_NEW, 1)) == no_camera(&new) || (!old.contains("TaggedSoundSettings_t") && squash(&no_camera(old)) == squash(&no_camera(&no_sounds(&new))))), "{model}");
            if same.iter().any(|old| !old.contains("TaggedSoundSettings_t")) && new.contains(SOUND_NEW) {
                eprintln!("added sounds {model}: {}", &new[new.find("TaggedSoundSettings_t").unwrap_or(0)..]);
            }
            if new.contains(SOUND_NEW) && same.iter().any(|old| old.contains(SOUND_OLD)) {
                renamed += 1;
                eprintln!("sounds {model}");
            }
        }
        eprintln!("renamed {renamed} of {} models", files.len());
        // a model the player keeps is out of the package and out of the findings, the rest stays
        let marks: Keep = addons.iter().filter(|a| !a.disabled && a.file_name == r.fixed[0].file).flat_map(|a| model_marks(std::slice::from_ref(a))).collect();
        assert!(!marks.is_empty());
        let (fewer, _) = repair_models(&game_pak, &addons, None, &marks).unwrap();
        assert_eq!(fewer.len(), files.len() - r.fixed[0].models.len());
        let k = scan(&addons, Some(&pkg), Some(&game_pak), &marks);
        assert_eq!(k.kept, vec![r.fixed[0].clone()]);
        assert!(k.findings.iter().any(|f| f.kind == "compat_stale"), "the package still holds it");
        // brought up to date without being asked: nothing new is added
        let one = BTreeSet::from([files[0].0.clone()]);
        assert_eq!(repair_models(&game_pak, &addons, Some(&one), &Keep::new()).unwrap().0.len(), 1);
    }

    /// Models in zstd (archer) and in the older uncompressed v4 (astro): read, analysed, repaired.
    #[test]
    fn real_zstd_and_v4() {
        let Ok(dir) = std::env::var("DEADLOCK_ADDONS") else { return };
        let addons_dir = PathBuf::from(dir);
        let game_pak = addons_dir.parent().unwrap().join("pak01_dir.vpk");
        let game = GameModels::open(&game_pak).unwrap();
        let mut seen = 0;
        for a in crate::library::scan::scan_addons(&addons_dir).unwrap().iter().filter(|a| !a.disabled) {
            let Ok(data) = read_vpk_entries(&a.path) else { continue };
            for e in data.entries.iter().filter(|e| is_hero_model(&e.path) && (e.path.contains("/archer/") || e.path.contains("/astro/"))) {
                let bytes = read_entry(&a.path, &data, e).unwrap();
                eprintln!("{} {}", a.file_name, e.path);
                for (i, (name, start, size)) in block_table(&bytes).unwrap().into_iter().enumerate() {
                    if &name != b"MDAT" {
                        continue;
                    }
                    let k = Kv3::open(&bytes[start..start + size]);
                    let rg = k.as_ref().map_err(|e| e.clone()).and_then(rig::read_rig);
                    eprintln!("  MDAT #{i}: open {:?} rig {:?}", k.as_ref().err(), rg.as_ref().map(|r| (r.attachments.len(), r.attachments.iter().filter(|a| a.parent == rig::ROOT_BONE).count())));
                }
                let block = data_block(&bytes).unwrap();
                if block.get(..4) == Some(&[0x04, 0x33, 0x56, 0x4B][..]) {
                    // the older layout is rebuilt byte for byte when the text does not change
                    assert_eq!(with_key_values(block, &key_values(block).unwrap()).unwrap(), block);
                }
                let g = game.model(&e.path).expect("game model");
                let an = analyze(&bytes, &g);
                eprintln!("  analysis {an:?}");
                let an = an.unwrap();
                if an.needs_repair() {
                    let fixed = patch_model(&bytes, &g, &an);
                    eprintln!("  repaired: {:?}", fixed.as_ref().map(|b| b.len()));
                    let fixed = fixed.unwrap();
                    assert!(!analyze(&fixed, &g).unwrap().needs_repair());
                }
                seen += 1;
            }
        }
        assert!(seen > 0, "no archer or astro models found");
    }

    /// Against real mods: `DEADLOCK_ADDONS=<addons folder> cargo test … real_addons -- --nocapture`.
    #[test]
    fn real_addons() {
        let Ok(dir) = std::env::var("DEADLOCK_ADDONS") else { return };
        let addons = crate::library::scan::scan_addons(&PathBuf::from(dir)).unwrap();
        let game_pak = PathBuf::from(std::env::var("DEADLOCK_ADDONS").unwrap()).parent().unwrap().join("pak01_dir.vpk");
        let r = scan(&addons, None, Some(&game_pak), &Keep::new());
        eprintln!("{:?}", r.details.mods_scanned);
        eprintln!("hero models {} looked into {}", r.details.hero_models, r.details.models_looked_into);
        for f in &r.findings {
            eprintln!("{} {} {:?}", f.kind, f.model, f.mods);
        }
        for s in &r.details.skipped {
            eprintln!("skipped {s:?}");
        }
        for d in &r.data {
            eprintln!("data {d:?}");
        }
        for x in &r.stuck {
            eprintln!("stuck {x:?}");
        }
        assert!(r.details.models_looked_into > 0);
    }
}
