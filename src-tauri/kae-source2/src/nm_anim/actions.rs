//! What a hero can be shown doing. The game has no list of that, but it names its clips by one habit: what is done,
//! then the part of it (`slide_start`, `slide_loop`, `slide_getup`) and in what state (`_crouch`, `_in_air`, `_ne`).
//! The words below were counted in the clip names of all heroes of the game.
use super::library::clip_name;
use std::collections::{BTreeMap, BTreeSet};

/// An action is never longer than this.
pub const MAX_CLIPS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    Move,
    /// With the name of the ability, when the clips spell one that was asked for.
    Ability(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroAction {
    pub id: String,
    pub about: About,
    /// Paths, played one after another.
    pub clips: Vec<String>,
}

/// Parts of an action in the order they happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Ready,
    Begin,
    Hold,
    Reach,
    Act,
    Finish,
}

fn part(word: &str) -> Option<Part> {
    Some(match word {
        "precast" | "chargeup" | "windup" => Part::Ready,
        "start" | "intro" | "takeoff" | "upwards" | "jump" => Part::Begin,
        "loop" | "idle" | "hold" | "hover" | "casting" | "channel" | "channeling" | "charge" | "charging" | "flight" | "fly" | "diving" | "spinning" => Part::Hold,
        "dash" | "dive" => Part::Reach,
        "cast" | "shoot" | "fire" | "attack" | "hit" | "slam" | "slash" | "kick" | "throw" | "toss" | "grab" | "impact" | "damage" | "explode" | "explosion" | "counterattack" => Part::Act,
        "attached" | "finale" | "end" | "exit" | "release" | "getup" | "land" | "complete" | "castcomplete" => Part::Finish,
        _ => return None,
    })
}

/// Words that tell in what state or to which side something is done, not what is done.
fn is_state(word: &str) -> bool {
    const BODY: [&str; 12] = ["stand", "crouch", "walk", "run", "in", "air", "inair", "ground", "zipline", "mantle", "slide", "turn"];
    const SIDE: [&str; 16] = ["n", "ne", "e", "se", "s", "sw", "w", "nw", "center", "forward", "back", "backward", "left", "right", "up", "down"];
    const KIND: [&str; 5] = ["alt", "base", "swap", "fast", "apex"];
    BODY.contains(&word) || SIDE.contains(&word) || KIND.contains(&word)
}

/// Clips that only bend or shift a pose of another clip and show nothing alone.
fn is_layer(path: &str, name: &str) -> bool {
    path.contains('+') || name.split('_').any(|w| ["aim", "lean", "add", "additive", "null"].contains(&w))
}

/// Movements worth a button. Every line is one try, the first that the hero has is taken; `then` joins several.
/// A name stands for the clip itself or, if there is none, for its numbered or named parts.
struct Move {
    id: &'static str,
    tries: &'static str,
}

const MOVES: &[Move] = &[
    Move { id: "idle", tries: "weapon_stand_idle\nout_of_combat_stand_idle" },
    Move { id: "stand", tries: "out_of_combat_stand_idle" },
    Move { id: "select", tries: "ui_hero_select" },
    Move { id: "run", tries: "out_of_combat_run_n" },
    Move { id: "run_weapon", tries: "weapon_run_n" },
    Move { id: "crouch", tries: "weapon_crouch_idle" },
    Move { id: "crouch_run", tries: "weapon_crouch_run_n" },
    Move { id: "jump", tries: "jump_ground then in_air_loop_apex\njump_ground" },
    Move { id: "dash", tries: "dash_ground" },
    Move { id: "dash_air", tries: "dash_air_forward" },
    Move { id: "slide", tries: "slide" },
    Move { id: "mantle", tries: "mantle_128\nmantle_96" },
    Move { id: "rope", tries: "rope_climb_up" },
    Move { id: "zipline", tries: "zipline_attached" },
    Move { id: "quick_melee", tries: "melee_quick" },
    Move { id: "charged_melee", tries: "melee" },
    Move { id: "parry", tries: "parry" },
    Move { id: "reload", tries: "reload_idle" },
    Move { id: "throw", tries: "throw" },
    Move { id: "lift", tries: "lift" },
    Move { id: "knockdown", tries: "knockdown_large\nknockdown_medium" },
    Move { id: "sleep", tries: "sleep_idle" },
];

/// Clips by name. Some heroes have a word of their own in front: `shotgun_melee_start`.
struct Clips<'a>(BTreeMap<&'a str, &'a str>);

impl<'a> Clips<'a> {
    fn named(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).copied()
    }

    /// The clip `stem`, or everything called `stem_<number or part>` in playing order.
    fn stem(&self, stem: &str) -> Vec<&'a str> {
        if let Some(whole) = self.named(stem) {
            return vec![whole];
        }
        let after = |name: &str| -> Option<(Option<Part>, u32)> {
            let rest = name.strip_prefix(stem)?.strip_prefix('_')?;
            match rest.parse() {
                Ok(n) => Some((None, n)),
                Err(_) => Some((Some(part(rest)?), 0)),
            }
        };
        let mut found: Vec<_> = self.0.iter().filter_map(|(name, path)| Some((after(name)?, *path))).collect();
        found.sort();
        found.into_iter().map(|f| f.1).collect()
    }

    fn chain(&self, line: &str) -> Option<Vec<String>> {
        let steps: Vec<Vec<&str>> = line.split(" then ").map(|s| self.stem(s)).collect();
        (!steps.iter().any(Vec::is_empty)).then(|| steps.concat().into_iter().take(MAX_CLIPS).map(str::to_string).collect())
    }
}

/// `paths` are the clips of a hero, `abilities` the English names of the hero's abilities, if known.
pub fn hero_actions(paths: &[String], abilities: &[String]) -> Vec<HeroAction> {
    let clips = Clips(paths.iter().map(|p| (clip_name(p), p.as_str())).filter(|(name, path)| !is_layer(path, name)).collect());
    let mut shown = BTreeSet::new();
    let mut out: Vec<HeroAction> = MOVES
        .iter()
        .filter_map(|m| Some(HeroAction { id: m.id.into(), about: About::Move, clips: m.tries.lines().find_map(|l| clips.chain(l))? }))
        .filter(|a| shown.insert(a.clips.clone()))
        .collect();
    out.extend(ability_actions(&clips, abilities));
    out
}

/// One clip of an ability: its parts and the state words left after the ability's name.
struct Piece<'a> {
    path: &'a str,
    parts: Vec<Part>,
    states: Vec<&'a str>,
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn ability_actions(clips: &Clips, abilities: &[String]) -> Vec<HeroAction> {
    // a short name would be found inside other words
    let known: BTreeMap<String, &String> = abilities.iter().map(|a| (plain(a), a)).filter(|(p, _)| p.len() > 3).collect();
    let mut by_name: BTreeMap<String, (Option<String>, Vec<Piece>)> = BTreeMap::new();
    for (name, path) in &clips.0 {
        let words: Vec<&str> = name.split('_').collect();
        let marked = words.iter().position(|w| *w == "ability").map(|at| &words[at + 1..]);
        let words = marked.unwrap_or(&words);
        // the longest beginning that spells an ability of this hero; without the mark it needs something after it
        let longest = if marked.is_some() { words.len() } else { words.len() - 1 };
        let spelled = (1..=longest).rev().find_map(|n| Some((n, known.get(&plain(&words[..n].concat()))?.to_string())));
        let (len, ability) = match spelled {
            Some((n, a)) => (n, Some(a)),
            None if marked.is_none() || words.is_empty() => continue,
            None => {
                // `inair_stomp`: a state in front is a part of the name
                let front = words.iter().take_while(|w| is_state(w)).count() % words.len();
                (front + 1 + words[front + 1..].iter().take_while(|w| part(w).is_none() && !is_state(w)).count(), None)
            }
        };
        let rest = &words[len..];
        let entry = by_name.entry(words[..len].join("_")).or_default();
        entry.0 = entry.0.take().or(ability);
        entry.1.push(Piece { path, parts: rest.iter().filter_map(|w| part(w)).collect(), states: rest.iter().copied().filter(|w| is_state(w)).collect() });
    }
    by_name
        .into_iter()
        .filter_map(|(name, (ability, pieces))| {
            let clips = in_order(pieces);
            (!clips.is_empty()).then(|| HeroAction { id: format!("ability:{name}"), about: About::Ability(ability), clips })
        })
        .collect()
}

/// One clip for every part of the ability. The plainest ones win: a hero who just stands and does it.
fn in_order(mut pieces: Vec<Piece>) -> Vec<String> {
    let trouble = |p: &Piece| p.states.iter().map(|w| if ["stand", "ground", "n", "forward", "center"].contains(w) { 1 } else { 4 }).sum::<u32>();
    pieces.sort_by_key(|p| (trouble(p), p.path.len(), p.path));
    // what is done in a run or in the air is shown only when there is nothing else
    let calm = pieces.first().map_or(0, |p| trouble(p).max(3));
    let mut chosen: BTreeMap<Vec<Part>, &str> = BTreeMap::new();
    for p in pieces.iter().filter(|p| trouble(p) <= calm) {
        // a clip named just like the ability is the ability itself
        let when = if p.parts.is_empty() { vec![Part::Hold, Part::Act] } else { p.parts.clone() };
        chosen.entry(when).or_insert(p.path);
    }
    chosen.into_values().take(MAX_CLIPS).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actions(names: &[&str], abilities: &[&str]) -> Vec<(String, String)> {
        let paths: Vec<String> = names.iter().map(|n| format!("models/h/clips/{n}.vnmclip_c")).collect();
        let abilities: Vec<String> = abilities.iter().map(|a| a.to_string()).collect();
        hero_actions(&paths, &abilities).into_iter().map(|a| (a.id, a.clips.iter().map(|c| clip_name(c)).collect::<Vec<_>>().join(" "))).collect()
    }
    fn is(id: &str, clips: &str) -> (String, String) {
        (id.into(), clips.into())
    }

    #[test]
    fn parts_of_a_movement_are_found_and_put_in_order() {
        let got = actions(&["slide_getup", "slide_loop", "slide_start", "melee_quick_2", "melee_quick_1", "slide_aim_up", "melee_hit", "melee_start", "melee_hit_down"], &[]);
        assert_eq!(got, [is("slide", "slide_start slide_loop slide_getup"), is("quick_melee", "melee_quick_1 melee_quick_2"), is("charged_melee", "melee_start melee_hit")]);
    }

    #[test]
    fn the_same_clip_is_not_shown_twice() {
        assert_eq!(actions(&["out_of_combat_stand_idle"], &[]), [is("idle", "out_of_combat_stand_idle")]);
    }

    #[test]
    fn an_ability_is_shown_standing_when_it_can_be() {
        let got = actions(&["ability_queen_start", "ability_queen_crouch_idle", "ability_queen_stand_idle", "ability_queen_end", "ability_stomp_in_air_start"], &[]);
        assert_eq!(got, [is("ability:queen", "ability_queen_start ability_queen_stand_idle ability_queen_end"), is("ability:stomp", "ability_stomp_in_air_start")]);
    }

    #[test]
    fn a_known_ability_needs_no_mark() {
        let paths = ["models/h/clips/power_slash_start.vnmclip_c".to_string(), "models/h/clips/other_start.vnmclip_c".to_string()];
        let got = hero_actions(&paths, &["Power Slash".into()]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), &got[0].about), ("ability:power_slash", &About::Ability(Some("Power Slash".into()))));
    }
}
