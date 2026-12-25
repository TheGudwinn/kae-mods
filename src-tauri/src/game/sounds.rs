//! Which sound files (`.vsnd_c`) an ability of a hero plays. The ability table names sound events, the hero's event
//! list names the files. The player picks whose copies of them the game plays; they go into the package of
//! `game::recolor`, so no mod is changed and none has to be switched off.
use super::effects::{bound_abilities, Files};
use super::recolor::{same_source, source_in, winner, Job, Owners, Source};
use crate::library::scan::ExistingAddon;
use serde::{Deserialize, Serialize};
use kae_source2::kv3::Kv;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A short silence of the game's own.
pub const SILENCE: &str = "sounds/common/null.vsnd_c";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    Silence,
    File(Source),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    /// The ability the choice was made for; its picks hold together.
    pub ability: String,
    pub sound: String,
    /// The file whose recording it gets: itself, or the game's name for it when a mod calls it its own way.
    pub of: String,
    pub from: From,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ability {
    pub class: String,
    pub files: Vec<String>,
    /// File only a mod's event list names -> what the game plays for the same event.
    pub stands_for: BTreeMap<String, String>,
}

fn strings<'a>(v: &'a Kv, out: &mut Vec<&'a str>) {
    match v {
        Kv::Map(o) => o.values().for_each(|x| strings(x, out)),
        Kv::List(a) => a.iter().for_each(|x| strings(x, out)),
        Kv::Text(s) => out.push(s),
        _ => {}
    }
}

/// `Ability.Abrams.Charge.Step` -> `abrams.charge`: what the events of one ability start with.
fn beginning(event: &str) -> Option<String> {
    let e = event.to_ascii_lowercase();
    let mut words = e.split('.').filter(|w| *w != "ability");
    Some(format!("{}.{}", words.next()?, words.next()?))
}

/// The files of each ability: `events` are all heroes' events, `mine` the abilities with the strings of their table entry.
/// A file is taken only when nothing but this hero's abilities plays it; one that two of them play goes to the first.
fn share(events: &BTreeMap<String, BTreeSet<String>>, mine: &[(String, BTreeSet<String>)]) -> Vec<Ability> {
    let mut starts: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (i, (_, said)) in mine.iter().enumerate() {
        for s in said.iter().filter(|e| events.contains_key(*e)).filter_map(|e| beginning(e)) {
            starts.entry(s).and_modify(|o| *o = o.filter(|n| *n == i)).or_insert(Some(i));
        }
    }
    let owner = |event: &str| {
        // events an animation plays are not in the table; their names tell which ability they are of
        mine.iter().position(|(_, said)| said.contains(event)).or_else(|| beginning(event).and_then(|b| starts.get(&b).copied().flatten()))
    };
    let mut by_file: BTreeMap<&str, Option<usize>> = BTreeMap::new();
    for (event, files) in events {
        let who = owner(event);
        for f in files {
            by_file.entry(f).and_modify(|o| *o = o.zip(who).map(|(a, b)| a.min(b))).or_insert(who);
        }
    }
    let mut out: Vec<Ability> = mine.iter().map(|(c, _)| Ability { class: c.clone(), files: vec![], stands_for: BTreeMap::new() }).collect();
    for (f, who) in by_file {
        // sounds of stuns, sleep and the like are everybody's
        if let Some(i) = who.filter(|_| !["sounds/common/", "sounds/gameplay/", "sounds/abilities/shared/"].iter().any(|p| f.starts_with(p))) {
            out[i].files.push(f.to_string());
        }
    }
    out
}

/// Event -> the files it plays.
fn recordings(list: &Kv) -> BTreeMap<String, Vec<String>> {
    let Kv::Map(list) = list else { return BTreeMap::new() };
    let files = |event| {
        let mut said = Vec::new();
        strings(event, &mut said);
        said.iter().filter(|s| s.ends_with(".vsnd")).map(|s| format!("{}_c", s.to_ascii_lowercase().replace('\\', "/"))).collect()
    };
    list.iter().map(|(name, event)| (name.clone(), files(event))).collect()
}

/// The four abilities of `hero_<code>` with the sounds only this hero's abilities play.
pub fn abilities(files: &Files, code: &str) -> Result<Vec<Ability>, String> {
    let table = files.tree("scripts/abilities.vdata_c").ok_or("no_ability_table")?;
    let mine: Vec<(String, BTreeSet<String>)> = bound_abilities(files, code)?
        .into_iter()
        .map(|class| {
            let mut said = Vec::new();
            table.get(&class).into_iter().for_each(|a| strings(a, &mut said));
            let said = said.into_iter().map(str::to_string).collect();
            (class, said)
        })
        .collect();
    let mut events: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut stands: BTreeMap<String, String> = BTreeMap::new();
    for path in files.game().file_names().into_iter().filter(|p| p.starts_with("soundevents/hero/") && p.ends_with(".vsndevts_c")) {
        // a mod may name other files in its own list; the game's names count too, other mods replace those
        let own = files.own_tree(&path).map(|t| recordings(&t)).unwrap_or_default();
        for (event, names) in files.tree(&path).map(|t| recordings(&t)).unwrap_or_default() {
            if let Some(usual) = own.get(&event).filter(|u| !u.is_empty()) {
                stands.extend(names.iter().enumerate().filter(|(_, n)| !usual.contains(n)).map(|(i, n)| (n.clone(), usual[i % usual.len()].clone())));
            }
            events.entry(event).or_default().extend(names);
        }
        for (event, names) in own {
            events.entry(event).or_default().extend(names);
        }
    }
    let mut out = share(&events, &mine);
    for a in &mut out {
        a.stands_for = a.files.iter().filter_map(|f| Some((f.clone(), stands.get(f)?.clone()))).collect();
    }
    Ok(out)
}

fn has(addon: &ExistingAddon, sound: &str) -> bool {
    addon.entries.as_ref().is_ok_and(|e| e.iter().any(|f| f.path.eq_ignore_ascii_case(sound)))
}

/// The addons that are on and have some of these sounds, the one the game plays first.
pub fn bringing(files: &[String], addons: &[ExistingAddon]) -> Vec<String> {
    let mut found: Vec<&ExistingAddon> = addons.iter().filter(|a| !a.disabled && files.iter().any(|f| has(a, f))).collect();
    found.sort_by_key(|a| crate::install::pak_order::slot_of(&a.file_name).unwrap_or(u8::MAX));
    found.into_iter().map(|a| a.file_name.clone()).collect()
}

/// The addon a pick means, as long as it is on.
fn addon_of<'a>(p: &Pick, addons: &'a [ExistingAddon], owners: &Owners) -> Option<&'a ExistingAddon> {
    let From::File(want @ Source::Mod { .. }) = &p.from else { return None };
    addons.iter().find(|a| !a.disabled && has(a, &p.of) && same_source(want, &source_in(Some(a), owners, &p.of)))
}

/// What the player chose for an ability: `silence`, `game`, or the file of the mod.
pub fn chosen(files: &[String], picks: &[Pick], addons: &[ExistingAddon], owners: &Owners) -> Option<String> {
    let mine: Vec<&Pick> = picks.iter().filter(|p| files.contains(&p.sound)).collect();
    if let Some(a) = mine.iter().find_map(|p| addon_of(p, addons, owners)) {
        return Some(a.file_name.clone());
    }
    match mine.first()?.from {
        From::Silence => Some("silence".into()),
        // files the chosen mod does not have are picked from the game: without the mod that is no choice
        From::File(Source::Game) if mine.iter().all(|p| p.from == From::File(Source::Game)) => Some("game".into()),
        _ => None,
    }
}

/// The picks for one ability. `want`: as in `chosen`; `None` = whatever the order of the mods gives.
pub fn pick(a: &Ability, want: Option<&str>, addons: &[ExistingAddon], owners: &Owners, in_game: impl Fn(&str) -> bool) -> Result<Vec<Pick>, String> {
    let addon = match want {
        None => return Ok(vec![]),
        Some("silence" | "game") => None,
        Some(name) => Some(addons.iter().find(|a| a.file_name == name && !a.disabled).ok_or("addon_missing")?),
    };
    let one = |s: &String| {
        let made = |of: &str, from| Some(Pick { ability: a.class.clone(), sound: s.clone(), of: of.into(), from });
        if want == Some("silence") {
            return made(SILENCE, From::Silence);
        }
        let names = || std::iter::once(s).chain(a.stands_for.get(s));
        if let Some((m, of)) = addon.and_then(|m| Some((m, names().find(|n| has(m, n))?))) {
            return made(of, From::File(source_in(Some(m), owners, of)));
        }
        made(names().find(|n| in_game(n))?, From::File(Source::Game))
    };
    Ok(a.files.iter().filter_map(one).collect())
}

/// The sounds that have to go into the package: those the game would not play by itself.
pub fn jobs(picks: &[Pick], addons: &[ExistingAddon], owners: &Owners, game_pak: &Path) -> Vec<Job> {
    let stamp = super::recolor::stamp(game_pak);
    // a mod that is off or gone takes the whole choice with it, also the files it did not have
    let of_mod = |p: &&Pick| matches!(p.from, From::File(Source::Mod { .. }));
    let here: BTreeSet<&str> = picks.iter().filter(|p| addon_of(p, addons, owners).is_some()).map(|p| p.ability.as_str()).collect();
    let gone: BTreeSet<&str> = picks.iter().filter(of_mod).map(|p| p.ability.as_str()).filter(|a| !here.contains(a)).collect();
    picks
        .iter()
        .filter(|p| !gone.contains(p.ability.as_str()))
        .filter_map(|p| {
            let top = winner(addons, &p.sound);
            match &p.from {
                From::Silence => Some(Job::copy(&p.sound, SILENCE, None, format!("silence|{stamp}"))),
                From::File(Source::Game) => top.map(|_| Job::copy(&p.sound, &p.of, None, format!("copy|{}|{stamp}", p.of))),
                From::File(Source::Mod { .. }) => {
                    let a = addon_of(p, addons, owners)?;
                    let Source::Mod { crc, .. } = source_in(Some(a), owners, &p.of) else { return None };
                    let by_itself = p.of == p.sound && top.map(|t| &t.path) == Some(&a.path);
                    (!by_itself).then(|| Job::copy(&p.sound, &p.of, Some(a.path.clone()), format!("copy|{crc:08x}")))
                }
            }
        })
        .collect()
}

/// The recording inside a sound file: an MP3 kept after the resource.
pub fn recording(file: &[u8]) -> Option<&[u8]> {
    let size = u32::from_le_bytes(file.get(..4)?.try_into().ok()?) as usize;
    let tail = file.get(size..)?;
    (tail.len() > 4 && tail[0] == 0xff && tail[1] & 0xe0 == 0xe0).then_some(tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::recolor::{build, Built};
    use crate::install::vpk::build_vpk;
    use crate::library::scan::scan_addons;
    use kae_source2::vpk_extract::VpkArchive;

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sounds_are_shared_out_by_event() {
        let events = BTreeMap::from([
            ("Abrams.Charge.Cast".to_string(), set(&["sounds/a/cast.vsnd_c", "sounds/a/both.vsnd_c"])),
            ("Ability.Abrams.Charge.Step".to_string(), set(&["sounds/a/step.vsnd_c"])),
            ("Abrams.Leap.Cast".to_string(), set(&["sounds/a/both.vsnd_c", "sounds/a/gun.vsnd_c", "sounds/gameplay/stun.vsnd_c"])),
            ("Abrams.Wpn.Fire".to_string(), set(&["sounds/a/gun.vsnd_c"])),
        ]);
        let got = share(&events, &[("charge".into(), set(&["Abrams.Charge.Cast"])), ("leap".into(), set(&["Abrams.Leap.Cast", "x"]))]);
        assert_eq!(got[0].files, ["sounds/a/both.vsnd_c", "sounds/a/cast.vsnd_c", "sounds/a/step.vsnd_c"]);
        assert!(got[1].files.is_empty(), "the gun also plays one, the other is everybody's");
    }

    #[test]
    fn the_picked_mod_is_played_while_it_is_on() {
        const S: &str = "sounds/abilities/a/cast.vsnd_c";
        const T: &str = "sounds/abilities/a/hit.vsnd_c";
        let dir = tempfile::tempdir().unwrap();
        let (dirp, game) = (dir.path().join("addons"), dir.path().join("pak01_dir.vpk"));
        std::fs::create_dir_all(&dirp).unwrap();
        std::fs::write(&game, build_vpk(&[(S, b"game"), (T, b"game hit"), (SILENCE, b"quiet")])).unwrap();
        std::fs::write(dirp.join("pak01_dir.vpk"), build_vpk(&[(S, b"first"), (T, b"first hit")])).unwrap();
        std::fs::write(dirp.join("pak02_dir.vpk"), build_vpk(&[(S, b"second")])).unwrap();
        let own = Owners::new();
        let files = [S.to_string(), T.to_string()];
        let ability = Ability { class: "a".into(), files: files.to_vec(), stands_for: BTreeMap::new() };
        let pkg = dir.path().join("out_dir.vpk");
        let play = |want: Option<&str>| -> Vec<(String, Vec<u8>)> {
            let all = scan_addons(&dirp).unwrap();
            let picks = pick(&ability, want, &all, &own, |_| true).unwrap();
            assert_eq!(chosen(&files, &picks, &all, &own).as_deref(), want);
            let (bytes, _, skipped) = build(&jobs(&picks, &all, &own, &game), &Built::default(), &pkg, &game).unwrap();
            assert!(skipped.is_empty());
            if bytes.is_empty() {
                return vec![];
            }
            std::fs::write(&pkg, bytes).unwrap();
            let v = VpkArchive::open(&pkg).unwrap();
            files.iter().filter_map(|f| Some((f.clone(), v.read_file(f).ok()?))).collect()
        };
        assert_eq!(play(Some("pak02_dir.vpk")), [(S.to_string(), b"second".to_vec()), (T.to_string(), b"game hit".to_vec())]);
        assert_eq!(play(Some("game")), [(S.to_string(), b"game".to_vec()), (T.to_string(), b"game hit".to_vec())]);
        assert_eq!(play(Some("silence")), [(S.to_string(), b"quiet".to_vec()), (T.to_string(), b"quiet".to_vec())]);
        assert!(play(Some("pak01_dir.vpk")).is_empty() && play(None).is_empty(), "the game plays it by itself");

        // a file only the mod knows gets what the game plays for the same event
        let odd = Ability { class: "a".into(), files: vec!["sounds/abilities/a/mine.vsnd_c".into()], stands_for: BTreeMap::from([("sounds/abilities/a/mine.vsnd_c".into(), S.into())]) };
        let all = scan_addons(&dirp).unwrap();
        assert_eq!(pick(&odd, Some("game"), &all, &own, |f| f == S).unwrap()[0].of, S);
        assert_eq!(pick(&odd, Some("pak02_dir.vpk"), &all, &own, |f| f == S).unwrap()[0].from, From::File(source_in(all.iter().find(|a| a.file_name == "pak02_dir.vpk"), &own, S)));

        let picks = pick(&ability, Some("pak02_dir.vpk"), &scan_addons(&dirp).unwrap(), &own, |_| true).unwrap();
        std::fs::rename(dirp.join("pak02_dir.vpk"), dirp.join("pak02_dir.vpk.disabled")).unwrap();
        let all = scan_addons(&dirp).unwrap();
        assert_eq!(chosen(&files, &picks, &all, &own), None);
        assert!(jobs(&picks, &all, &own, &game).is_empty());
    }

    #[test]
    fn a_recording_is_what_follows_the_resource() {
        let mut f = 8u32.to_le_bytes().to_vec();
        f.extend([0; 4]);
        assert_eq!(recording(&f), None);
        f.extend([0xff, 0xfb, 0x90, 0x64, 1]);
        assert_eq!(recording(&f), Some(&[0xff, 0xfb, 0x90, 0x64, 1][..]));
    }

    /// `KAE_CITADEL`: prints what every hero gets. The game folder is only read.
    #[test]
    #[ignore]
    fn live_every_hero_sounds() {
        let citadel = std::path::PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let all = scan_addons(&citadel.join("addons")).unwrap();
        let files = Files::new(&game, &all);
        let Some(Kv::Map(heroes)) = files.tree("scripts/heroes.vdata_c") else { panic!() };
        for (k, h) in &heroes {
            if h.get("m_bDisabled").and_then(Kv::truth) != Some(false) || matches!(k.as_str(), "hero_base" | "hero_genericperson") {
                continue;
            }
            for a in abilities(&files, &k[5..]).unwrap() {
                let mods: Vec<_> = all.iter().filter(|m| !m.disabled && a.files.iter().any(|f| has(m, f))).map(|m| &m.file_name).collect();
                let play = a.files.iter().filter(|f| files.read(f).is_some_and(|b| recording(&b).is_some())).count();
                println!("SND {k} {} files {} play {play} mods {mods:?}", a.class, a.files.len());
            }
        }
    }
}
