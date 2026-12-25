//! Taking over the mods of Deadlock Mod Manager (DMM).
//!
//! DMM keeps its list in `state.json` (a JSON string inside JSON) and notes which files belong to which mod
//! in `.dmm.json` in the addons folder. A switched-on mod is a plain `pakNN_dir.vpk`, a switched-off one is
//! `<id>_<original name>.vpk`. Both files are only read here. Everything in them is another program's data:
//! file names are matched against what is really in the addons folder and never used as paths.
use super::foreign_id::is_loaded_name;
use crate::game::crosshair::Crosshair;
use crate::install::error::InstallError;
use crate::install::foreign::has_chunks;
use crate::install::installer::Ctx;
use crate::install::journal::{ensure_within, Op};
use crate::install::pak_order::{addon_name, disabled_name, first_free_slot, slot_of, DISABLED_SUFFIX};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const MANIFEST: &str = ".dmm.json";
/// Mods whose id is not a GameBanana mod number: DMM's own local files and sounds.
pub const SOURCE_OTHER: &str = "dmm";

#[derive(Debug, Clone, Default)]
pub struct DmmMod {
    pub id: String,
    pub name: String,
    pub order: i64,
    vpks: Vec<String>,
    selected: Vec<String>,
    /// GameBanana file the mod came from, when there is exactly one: lets updates be found later.
    pub file_id: Option<String>,
    pub md5: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DmmProfile {
    pub name: String,
    /// Ids of the switched-on mods.
    pub mods: Vec<String>,
}

#[derive(Debug, Default)]
pub struct DmmData {
    pub mods: Vec<DmmMod>,
    pub profiles: Vec<DmmProfile>,
    pub favorites: Vec<String>,
    /// Mods marked for the random skin.
    pub randomizer: Vec<String>,
    pub crosshairs: Vec<Crosshair>,
}

pub fn state_path() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPDATA")?).join("dev.stormix.deadlock-mod-manager").join("state.json");
    p.is_file().then_some(p)
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::to_string)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn base_name(p: &str) -> String {
    p.rsplit(['/', '\\']).next().unwrap_or(p).to_string()
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(base_name)).collect()
}

fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_string()
}

fn parse_mod(m: &Value) -> Option<DmmMod> {
    let id = text(m, "remoteId").filter(|i| valid_id(i))?;
    let name = text(m, "name").map(|n| clean(&n)).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
    let picked = m["selectedDownloads"].as_array().filter(|a| a.len() == 1).map(|a| &a[0]);
    let file_id = picked
        .and_then(|d| d["url"].as_str())
        .and_then(|u| u.strip_prefix("https://gamebanana.com/dl/"))
        .filter(|i| !i.is_empty() && i.len() <= 12 && i.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_string);
    let md5 = file_id.as_ref().and(picked).and_then(|d| text(d, "md5Checksum")).filter(|m| m.len() == 32);
    let selected = m["installedFileTree"]["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["is_selected"].as_bool() == Some(true))
        .filter_map(|f| f["name"].as_str().map(base_name))
        .collect();
    Some(DmmMod { id, name, order: m["installOrder"].as_i64().unwrap_or(i64::MAX), vpks: names(&m["installedVpks"]), selected, file_id, md5 })
}

pub fn parse_state(raw: &str) -> Result<DmmData, String> {
    let outer: Value = serde_json::from_str(raw).map_err(|_| "dmm_unreadable")?;
    let inner: Value = match &outer["local-config"] {
        Value::String(s) => serde_json::from_str(s).map_err(|_| "dmm_unreadable")?,
        v => v.clone(),
    };
    let s = &inner["state"];
    let list = s["localMods"].as_array().ok_or("dmm_unreadable")?;
    let mut seen = HashSet::new();
    let mut mods: Vec<DmmMod> = list.iter().filter_map(parse_mod).filter(|m| seen.insert(m.id.clone())).collect();
    mods.sort_by_key(|m| m.order);

    let mut profiles = Vec::new();
    for p in s["profiles"].as_object().into_iter().flat_map(|o| o.values()) {
        let on: Vec<String> = mods.iter().filter(|m| p["enabledMods"][&m.id]["enabled"].as_bool() == Some(true)).map(|m| m.id.clone()).collect();
        if !on.is_empty() {
            let name = text(p, "name").map(|n| clean(&n).chars().take(80).collect::<String>()).filter(|n| !n.is_empty()).unwrap_or_else(|| "DMM".into());
            profiles.push(DmmProfile { name, mods: on });
        }
    }

    let ids = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|i| valid_id(i)).map(str::to_string).collect() };
    let randomizer = s["randomizerSkins"].as_object().into_iter().flatten().filter(|(id, on)| on.as_bool() == Some(true) && valid_id(id)).map(|(id, _)| id.clone()).collect();
    let mut crosshairs: Vec<Crosshair> = Vec::new();
    for c in std::iter::once(&s["activeCrosshair"]).chain(s["activeCrosshairHistory"].as_array().into_iter().flatten()) {
        if let Some(c) = Crosshair::from_dmm(c).filter(|c| !crosshairs.contains(c)) {
            crosshairs.push(c);
        }
    }
    crosshairs.truncate(20);
    Ok(DmmData { mods, profiles, favorites: ids(&s["favorites"]), randomizer, crosshairs })
}

#[derive(Debug, Default, Clone)]
pub struct Files {
    current: Vec<String>,
    disabled: Vec<String>,
    /// Switched on in another folder (`addons2`, ...), which is not taken over.
    elsewhere: bool,
}

/// Mod id -> its files, from DMM's own manifest. Missing or unreadable: nothing.
pub fn read_manifest(addons: &Path) -> HashMap<String, Files> {
    let Some(v) = std::fs::read_to_string(addons.join(MANIFEST)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return HashMap::new() };
    v["mods"].as_object().into_iter().flatten().map(|(id, m)| (id.clone(), Files { current: names(&m["currentVpks"]), disabled: names(&m["disabledVpks"]), elsewhere: m["shard"].as_u64().unwrap_or(1) != 1 })).collect()
}

pub fn source_of(id: &str) -> &'static str {
    if id.bytes().all(|b| b.is_ascii_digit()) { "gamebanana" } else { SOURCE_OTHER }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    /// Taken over switched on: its files stay where they are.
    On,
    /// Taken over switched off: its files get this app's name for a switched-off mod.
    Off,
    /// Already in this app's library.
    Already,
    /// Switched on in one of DMM's extra folders (`addons2`, ...), which this app does not manage.
    OtherFolder,
    /// DMM lists it, but its files are not in the game folder.
    NoFiles,
    /// Several versions of the mod are there and nothing tells which one was chosen.
    Variants,
    /// A file is damaged or split into parts.
    Unusable,
    NoSlot,
}

#[derive(Debug, Clone, Serialize)]
pub struct Planned {
    pub id: String,
    pub name: String,
    pub fate: Fate,
    /// (name in the folder now, name kept in the library: always `pakNN_dir.vpk`).
    #[serde(skip)]
    pub files: Vec<(String, String)>,
    #[serde(skip)]
    pub file_id: Option<String>,
    #[serde(skip)]
    pub md5: Option<String>,
}

/// What would happen to every mod of DMM. `existing`: file names in the addons folder; `ours`: files of this
/// app; `have`: mods already in the library; `usable`: the file is a whole, readable VPK.
pub fn plan(data: &DmmData, manifest: &HashMap<String, Files>, existing: &HashSet<String>, ours: &dyn Fn(&str) -> bool, have: &HashSet<String>, usable: &dyn Fn(&str) -> bool) -> Vec<Planned> {
    let mut used: Vec<u8> = existing.iter().filter(|n| is_loaded_name(n.strip_suffix(DISABLED_SUFFIX).unwrap_or(n)) || ours(n)).filter_map(|n| slot_of(n)).collect();
    let mut claimed: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for m in &data.mods {
        let mut p = Planned { id: m.id.clone(), name: m.name.clone(), fate: Fate::NoFiles, files: vec![], file_id: m.file_id.clone(), md5: m.md5.clone() };
        if have.contains(&m.id) {
            p.fate = Fate::Already;
            out.push(p);
            continue;
        }
        let known = manifest.get(&m.id);
        // its names say nothing about the files of this folder
        if known.is_some_and(|k| k.elsewhere && !k.current.is_empty()) {
            p.fate = Fate::OtherFolder;
            out.push(p);
            continue;
        }
        let free = |f: &String| existing.contains(f) && !ours(f) && !claimed.contains(f);

        let on = known.map(|k| &k.current).filter(|v| !v.is_empty()).unwrap_or(&m.vpks);
        let on: Vec<String> = on.iter().filter(|f| is_loaded_name(f) && slot_of(f).is_some() && free(f)).cloned().collect();
        let prefix = format!("{}_", m.id);
        let mut off: Vec<String> = known.map(|k| k.disabled.clone()).unwrap_or_default();
        off.retain(|f| f.starts_with(&prefix) && f.ends_with(".vpk") && free(f));

        let mut variants = false;
        if on.is_empty() && off.is_empty() {
            off = existing.iter().filter(|f| f.starts_with(&prefix) && f.ends_with(".vpk")).filter(|f| free(f)).cloned().collect();
            off.sort();
            if off.len() > 1 {
                off.retain(|f| m.selected.iter().any(|s| f[prefix.len()..] == *s));
                variants = off.is_empty();
            }
        }
        let files = if on.is_empty() { &off } else { &on };
        if variants {
            p.fate = Fate::Variants;
        } else if files.iter().any(|f| has_chunks(existing, f) || !usable(f)) {
            p.fate = Fate::Unusable;
        } else if !on.is_empty() {
            p.fate = Fate::On;
            p.files = on.iter().map(|f| (f.clone(), f.clone())).collect();
        } else if !off.is_empty() {
            p.fate = Fate::Off;
            p.files = off.iter().map(|f| (f.clone(), String::new())).collect();
        }
        claimed.extend(p.files.iter().map(|f| f.0.clone()));
        out.push(p);
    }
    // the switched-on ones hold their slots already; the rest take their old slot when it is free
    for p in out.iter_mut().filter(|p| p.fate == Fate::Off) {
        let before = used.clone();
        for (now, name) in &mut p.files {
            let old = slot_of(now).filter(|s| *s > 0 && !used.contains(s));
            let Some(slot) = old.or_else(|| first_free_slot(&used, crate::install::pak_order::MAX_SLOTS)) else {
                p.fate = Fate::NoSlot;
                break;
            };
            used.push(slot);
            *name = addon_name(0, slot);
        }
        if p.fate == Fate::NoSlot {
            used = before;
            p.files.clear();
        }
    }
    out
}

/// Renames the switched-off files in one journal batch; on failure the folder is as it was.
pub fn take_over(ctx: &Ctx, batch: &str, planned: &[Planned]) -> Result<(), InstallError> {
    let dir = &ctx.game.addons_dir;
    // The files of switched-on mods do not move. This harmless entry (the folder is only ever removed when
    // empty) makes the import undoable even when nothing was renamed.
    ctx.journal.record(batch, Op::CreateDir { path: dir.clone() })?;
    let result = (|| {
        for (now, name) in planned.iter().filter(|p| p.fate == Fate::Off).flat_map(|p| &p.files) {
            let (from, to) = (dir.join(now), dir.join(disabled_name(name)));
            ensure_within(dir, &from)?;
            ensure_within(dir, &to)?;
            if to.exists() || dir.join(name).exists() {
                return Err(InstallError::AlreadyExists(to));
            }
            ctx.journal.record(batch, Op::Rename { from: from.clone(), to: to.clone() })?;
            std::fs::rename(&from, &to)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = ctx.journal.rollback_batch(batch);
    }
    result
}

/// Number of mods per outcome, for tests and the log.
pub fn tally(planned: &[Planned]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for p in planned {
        *out.entry(format!("{:?}", p.fate)).or_insert(0) += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::extract::Limits;
    use crate::install::journal::Journal;
    use serde_json::json;

    fn state() -> String {
        let m = |id: &str, order: i64, vpks: Value, sel: Value| {
            json!({"remoteId": id, "name": format!("Mod {id}"), "installOrder": order, "installedVpks": vpks,
                "selectedDownloads": [{"url": format!("https://gamebanana.com/dl/9{id}"), "md5Checksum": "0123456789abcdef0123456789abcdef"}],
                "installedFileTree": {"files": sel}})
        };
        let inner = json!({"version": 1, "state": {
            "localMods": [
                m("20", 2, json!([]), json!([])),
                m("10", 1, json!(["pak01_dir.vpk"]), json!([])),
                m("30", 3, json!([]), json!([{"name": "b.vpk", "is_selected": true}, {"name": "a.vpk", "is_selected": false}])),
                m("40", 4, json!([]), json!([])),
                m("50", 5, json!([]), json!([])),
                m("local-ab", 6, json!([]), json!([])),
                m("../x", 7, json!([]), json!([])),
            ],
            "profiles": {"default": {"name": "Default", "enabledMods": {"10": {"enabled": true}, "20": {"enabled": false}, "99": {"enabled": true}}}, "e": {"name": "Empty", "enabledMods": {}}},
            "favorites": ["7", 5], "randomizerSkins": {"10": true, "20": false},
            "activeCrosshair": {"gap": -7, "width": 2, "height": 4, "pipOpacity": 1, "dotOpacity": 0, "dotOutlineOpacity": 0, "color": {"r": 0, "g": 255, "b": 10}, "pipBorder": false, "pipGapStatic": true},
        }});
        json!({"local-config": inner.to_string()}).to_string()
    }

    #[test]
    fn reads_the_state() {
        let d = parse_state(&state()).unwrap();
        assert_eq!(d.mods.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["10", "20", "30", "40", "50", "local-ab"], "sorted, bad ids dropped");
        assert_eq!(d.mods[0].file_id.as_deref(), Some("910"));
        assert_eq!(d.profiles.len(), 1);
        assert_eq!(d.profiles[0].mods, ["10"]);
        assert_eq!(d.favorites, ["7"]);
        assert_eq!(d.randomizer, ["10"]);
        assert_eq!((d.crosshairs[0].gap, d.crosshairs[0].color), (-7.0, [0, 255, 10]));
        assert!(parse_state("{}").is_err());
        assert!(parse_state("nope").is_err());
    }

    fn set(v: &[&str]) -> HashSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plans_every_kind() {
        let d = parse_state(&state()).unwrap();
        let mut manifest = HashMap::new();
        manifest.insert("20".to_string(), Files { current: vec![], disabled: vec!["20_pak01_dir.vpk".into(), "20_pak09_dir.vpk".into()], elsewhere: false });
        // 20_pak09 is taken, 20_extra is not in the manifest and must stay out
        let ex = set(&["pak01_dir.vpk", "20_pak01_dir.vpk", "20_pak09_dir.vpk", "20_extra.vpk", "pak09_dir.vpk.disabled", "30_a.vpk", "30_b.vpk", "40_x.vpk", "40_y.vpk", "local-ab_my skin.vpk"]);
        let ours = |n: &str| n.starts_with("pak09");
        let p = plan(&d, &manifest, &ex, &ours, &HashSet::new(), &|_| true);
        let by = |id: &str| p.iter().find(|x| x.id == id).unwrap();
        assert_eq!((by("10").fate, by("10").files.clone()), (Fate::On, vec![("pak01_dir.vpk".into(), "pak01_dir.vpk".into())]));
        assert_eq!(by("20").fate, Fate::Off);
        assert_eq!(by("20").files, [("20_pak01_dir.vpk".to_string(), "pak02_dir.vpk".to_string()), ("20_pak09_dir.vpk".into(), "pak03_dir.vpk".into())]);
        assert_eq!(by("30").files, [("30_b.vpk".to_string(), "pak04_dir.vpk".to_string())], "only the chosen variant");
        assert_eq!(by("40").fate, Fate::Variants);
        assert_eq!(by("50").fate, Fate::NoFiles);
        assert_eq!(by("local-ab").fate, Fate::Off);
        assert_eq!(source_of("local-ab"), SOURCE_OTHER);

        let p = plan(&d, &manifest, &ex, &ours, &set(&["10"]), &|f| !f.starts_with("local"));
        assert_eq!(p[0].fate, Fate::Already);
        assert_eq!(p.last().unwrap().fate, Fate::Unusable);
    }

    #[test]
    fn a_mod_of_another_folder_does_not_claim_a_file_here() {
        let tmp = tempfile::tempdir().unwrap();
        // mod 10 is in addons2; pak01 of this folder is mod 20's
        std::fs::write(tmp.path().join(MANIFEST), r#"{"version":2,"mods":{"10":{"shard":2,"currentVpks":["pak01_dir.vpk"]},"20":{"shard":1,"currentVpks":["pak01_dir.vpk"]}}}"#).unwrap();
        let p = plan(&parse_state(&state()).unwrap(), &read_manifest(tmp.path()), &set(&["pak01_dir.vpk"]), &|_| false, &HashSet::new(), &|_| true);
        let by = |id: &str| p.iter().find(|x| x.id == id).unwrap();
        assert_eq!((by("10").fate, by("10").files.len()), (Fate::OtherFolder, 0));
        assert_eq!((by("20").fate, by("20").files[0].0.as_str()), (Fate::On, "pak01_dir.vpk"));
    }

    #[test]
    fn a_full_folder_leaves_the_mod_alone() {
        let d = parse_state(&state()).unwrap();
        let mut ex: HashSet<String> = (1..=98).map(|n| format!("pak{n:02}_dir.vpk")).collect();
        ex.extend(set(&["20_pak01_dir.vpk", "20_pak09_dir.vpk", "local-ab_s.vpk"]));
        let mut manifest = HashMap::new();
        manifest.insert("20".to_string(), Files { current: vec![], disabled: vec!["20_pak01_dir.vpk".into(), "20_pak09_dir.vpk".into()], elsewhere: false });
        let p = plan(&d, &manifest, &ex, &|_| false, &HashSet::new(), &|_| true);
        assert_eq!(p.iter().find(|x| x.id == "20").unwrap().fate, Fate::NoSlot, "needs two slots, one is left");
        assert_eq!(p.iter().find(|x| x.id == "local-ab").unwrap().files[0].1, "pak99_dir.vpk", "the slot it did not get is still free");
    }

    #[test]
    fn take_over_and_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let citadel = tmp.path().join("game/citadel");
        let addons = citadel.join("addons");
        std::fs::create_dir_all(&addons).unwrap();
        std::fs::write(citadel.join("gameinfo.gi"), "x").unwrap();
        for f in ["pak01_dir.vpk", "local-ab_s.vpk"] {
            std::fs::write(addons.join(f), f).unwrap();
        }
        let game = crate::steam::locate::validate_game_dir(tmp.path()).unwrap();
        let journal = Journal::open(tmp.path().join("j.jsonl"));
        let (staging, backups) = (tmp.path().join("s"), tmp.path().join("b"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        let d = parse_state(&state()).unwrap();
        let ex = set(&["pak01_dir.vpk", "local-ab_s.vpk"]);
        let p = plan(&d, &HashMap::new(), &ex, &|_| false, &HashSet::new(), &|_| true);
        assert_eq!(tally(&p)["On"], 1);
        take_over(&ctx, "dmm-1", &p).unwrap();
        assert!(addons.join("pak01_dir.vpk").is_file());
        assert_eq!(std::fs::read_to_string(addons.join("pak02_dir.vpk.disabled")).unwrap(), "local-ab_s.vpk");
        journal.rollback_batch("dmm-1").unwrap();
        assert!(addons.join("local-ab_s.vpk").is_file() && addons.join("pak01_dir.vpk").is_file());
        assert!(!addons.join("pak02_dir.vpk.disabled").exists());
    }
}
