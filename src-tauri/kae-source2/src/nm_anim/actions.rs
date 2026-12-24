//! What a hero can show in the preview: movements everyone has and abilities put together from their phases.
use super::library::clip_stem;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_PREVIEW_SEQUENCE_CLIPS: usize = 8;
const MAX_ACTIONS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewActionKind {
    Movement,
    Ability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewAction {
    pub id: String,
    pub kind: PreviewActionKind,
    /// Played one after another.
    pub clips: Vec<String>,
    /// The name of the ability, when the clips are named after it.
    pub ability: Option<String>,
}

/// Every movement with its variants, the best first; a variant is a chain of clips that needs at least its first one.
const MOVEMENTS: &[(&str, &[&[&str]])] = &[
    ("idle", &[&["out_of_combat_stand_idle"], &["weapon_stand_idle"], &["stand_idle"], &["idle"]]),
    ("heroSelect", &[&["ui_hero_select"], &["hero_select"]]),
    ("run", &[&["out_of_combat_run_n"], &["weapon_run_n"], &["run_n"]]),
    ("weaponRun", &[&["weapon_run_n"]]),
    ("crouch", &[&["weapon_crouch_run_n"], &["out_of_combat_crouch_run_n"]]),
    ("jump", &[&["jump_ground", "in_air_loop_apex", "in_air_loop_down"]]),
    ("slide", &[&["slide_start", "slide_loop", "slide_getup"]]),
    ("dash", &[&["dash_ground"], &["dash_air_forward"]]),
    ("mantle", &[&["mantle_64"], &["mantle_96"], &["mantle_32"]]),
    ("melee", &[&["melee_quick_1", "melee_quick_2"]]),
    ("heavyMelee", &[&["melee_start", "melee_hit"]]),
    ("parry", &[&["parry", "parry_success"]]),
    ("reload", &[&["reload_idle_start", "reload_idle_round", "reload_idle_end"]]),
    ("zipline", &[&["zipline_attached_start", "zipline_attached_loop"]]),
    ("knockdown", &[&["knockdown_large_start", "knockdown_large_loop", "knockdown_large_getup"]]),
];

/// When in an ability this part is played.
fn phase(word: &str) -> Option<u32> {
    Some(match word {
        "precast" => 0,
        "chargeup" => 5,
        "start" | "takeoff" | "upwards" | "casting" | "jump" => 10,
        "hover" | "hold" | "fly" | "charge" | "charging" => 30,
        "intro" => 40,
        "loop" | "idle" | "channeling" => 50,
        "dash" | "dive" => 55,
        "attack" | "hit" | "shoot" | "fire" | "slam" | "cast" => 58,
        "attached" => 59,
        "impact" | "crash" | "land" | "toss" | "explosion" | "explode" | "damage" | "throw" => 60,
        "finale" | "counterattack" => 65,
        "end" | "release" | "castcomplete" | "exit" | "getup" => 70,
        _ => return None,
    })
}
/// The place of a clip named exactly like its ability.
const WHOLE: u32 = 45;

const VARIANTS: &[&str] = &[
    "in", "air", "inair", "ground", "up", "down", "crouch", "alt", "base", "turn", "run", "walk", "zipline", "stand", "add", "additive", "null", "aim", "forward", "backward", "left",
    "right", "n", "e", "s", "w", "ne", "nw", "se", "sw",
];
/// Special cases of a phase that the preview leaves out.
const LEFT_OUT: &[&str] = &["alt", "base", "swap", "turn", "run", "walk", "zipline", "up", "down", "crouch"];
/// The best first.
const DIRECTIONS: &[&str] = &["forward", "n", "e", "s", "w", "right", "left", "backward", "ne", "nw", "se", "sw"];

struct Clip<'a> {
    path: &'a str,
    name: &'a str,
    words: Vec<&'a str>,
}

/// One clip of an ability and the words of its name after the ability's own.
struct Part<'a> {
    clip: &'a Clip<'a>,
    tail: &'a [&'a str],
}

impl Part<'_> {
    fn has(&self, word: &str) -> bool {
        self.tail.contains(&word)
    }

    fn in_air(&self) -> bool {
        // the ability's own name counts too: `inair_stomp`
        let has = |w: &str| self.clip.words.contains(&w);
        has("inair") || has("in") && has("air")
    }

    fn direction(&self) -> Option<&'static str> {
        DIRECTIONS.iter().copied().find(|d| self.has(d))
    }

    /// The first phase in the name, then the second one.
    fn place(&self) -> Option<(u32, u32)> {
        if self.tail.is_empty() {
            return Some((WHOLE, 0));
        }
        let mut phases = self.tail.iter().filter_map(|w| phase(w));
        Some((phases.next()?, phases.next().unwrap_or(0)))
    }
}

/// `clips` are the hero's clips, `abilities` the names of the hero's abilities if known.
pub fn preview_actions(mut clips: Vec<String>, abilities: &[String]) -> Vec<PreviewAction> {
    clips.sort();
    clips.dedup();
    let clips: Vec<Clip> = clips
        .iter()
        .filter(|p| !p.contains(".vnmclip+"))
        .map(|path| {
            let name = clip_stem(path);
            Clip { path, name, words: name.split('_').collect() }
        })
        .filter(|c| !c.words.iter().any(|w| matches!(*w, "aim" | "add" | "additive" | "null")))
        .collect();
    let mut out = movements(&clips);
    out.extend(ability_actions(&clips, abilities));
    out.truncate(MAX_ACTIONS);
    out
}

fn movements(clips: &[Clip]) -> Vec<PreviewAction> {
    let find = |wanted: &str| {
        let ending = |c: &&Clip| !c.words.contains(&"ability") && c.name.strip_suffix(wanted).is_some_and(|before| before.ends_with('_'));
        clips.iter().find(|c| c.name == wanted).or_else(|| clips.iter().find(ending)).map(|c| c.path.to_string())
    };
    let mut seen = BTreeSet::new();
    let mut out = vec![];
    for (id, variants) in MOVEMENTS {
        let chain = variants.iter().find_map(|v| Some(std::iter::once(find(v[0])?).chain(v[1..].iter().filter_map(|n| find(n))).collect::<Vec<_>>()));
        if let Some(clips) = chain.filter(|c| seen.insert(c.clone())) {
            out.push(PreviewAction { id: id.to_string(), kind: PreviewActionKind::Movement, clips, ability: None });
        }
    }
    out
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The ability a clip belongs to, how many words of the clip's name that takes and the ability's own name.
fn family<'n>(words: &[&str], names: &'n [(String, &'n String)]) -> Option<(String, usize, Option<&'n String>)> {
    let mark = words.iter().position(|w| *w == "ability");
    let start = mark.map_or(0, |m| m + 1);
    let mark_text = if mark.is_some() { "ability_" } else { "" };
    for end in (start + 1..=start + 3).rev() {
        // without the mark there must be something after the name: a bare word may mean anything
        if end > words.len() || mark.is_none() && end == words.len() {
            continue;
        }
        let joined = letters(&words[start..end].concat());
        if let Some((_, name)) = names.iter().find(|(n, _)| *n == joined) {
            return Some((format!("{mark_text}{}", words[start..end].join("_")), end, Some(name)));
        }
    }
    if mark.is_none() || start == words.len() {
        return None;
    }
    let end = start + 1 + words[start + 1..].iter().take_while(|w| phase(w).is_none() && !VARIANTS.contains(w)).count();
    Some((format!("{mark_text}{}", words[start..end].join("_")), end, None))
}

fn ability_actions(clips: &[Clip], abilities: &[String]) -> Vec<PreviewAction> {
    let names: Vec<(String, &String)> = abilities.iter().map(|a| (letters(a), a)).filter(|(l, _)| l.chars().count() >= 4).collect();
    let mut families: BTreeMap<String, (Option<&String>, Vec<Part>)> = BTreeMap::new();
    for clip in clips {
        if let Some((key, used, name)) = family(&clip.words, &names) {
            let f = families.entry(key).or_default();
            f.0 = f.0.or(name);
            f.1.push(Part { clip, tail: &clip.words[used..] });
        }
    }
    families
        .into_iter()
        .filter_map(|(key, (name, parts))| {
            let clips = sequence(parts)?;
            Some(PreviewAction { id: format!("ability:{}", key.trim_start_matches("ability_")), kind: PreviewActionKind::Ability, clips, ability: name.cloned() })
        })
        .collect()
}

/// The parts of one ability in the order they are played.
fn sequence(mut parts: Vec<Part>) -> Option<Vec<String>> {
    parts.retain(|p| !p.in_air() && !p.tail.iter().any(|w| LEFT_OUT.contains(w)));
    let steady = parts.iter().any(|p| !p.has("stand") && (p.has("loop") || p.has("idle")));
    if steady {
        parts.retain(|p| !p.has("stand"));
    }
    // parts made for several directions: one direction is enough
    let best = DIRECTIONS
        .iter()
        .rev()
        .filter(|d| parts.iter().any(|p| p.direction() == Some(d)))
        .max_by_key(|d| {
            let with: Vec<_> = parts.iter().filter(|p| p.direction().is_none_or(|x| x == **d)).filter_map(Part::place).collect();
            (with.iter().collect::<BTreeSet<_>>().len(), with.len())
        });
    parts.retain(|p| p.direction().is_none_or(|d| Some(&d) == best));
    let mut placed: Vec<_> = parts.iter().filter_map(|p| Some((p.place()?, p.clip.words.len(), p.clip.path))).collect();
    placed.sort();
    placed.dedup_by_key(|p| p.0);
    placed.truncate(MAX_PREVIEW_SEQUENCE_CLIPS);
    (!placed.is_empty()).then(|| placed.into_iter().map(|p| p.2.to_string()).collect())
}
