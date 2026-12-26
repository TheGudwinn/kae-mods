//! Looks of heroes. A look is a recipe: which mod dresses the hero, how its colours change, which parts are left out
//! and whose sounds the abilities have. It never holds files of mods, only links to them, so it can be sent to a friend
//! as a short code. Putting a look on writes the same recipes the editor writes (`recolor`, `hidden`, `sounds`).
use super::effects;
use super::hidden::{self, Hidden};
use super::recolor::{same_source, source_in, winner, Owners, Recolor, Tint};
use super::sounds::{self, Pick};
use crate::install::pak_order::slot_of;
use crate::library::scan::ExistingAddon;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

pub const FORMAT: &str = "kae-look";
pub const VERSION: u32 = 1;
pub const CODE_PREFIX: &str = "kael1:";
/// Limits of a code as text and of what is inside it.
pub const MAX_CODE: usize = 24 * 1024;
pub const MAX_UNPACKED: usize = 64 * 1024;
pub const MAX_NAME: usize = 60;
const MAX_AUTHOR: usize = 40;
const MAX_MODS: usize = 12;
const MAX_PARTS: usize = 128;
const MAX_ABILITIES: usize = 8;
const MAX_PATH: usize = 260;

/// A mod a look is made with: a link to its page and what is needed to recognise the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModRef {
    /// Number on GameBanana, `s123` for sounds; none = the mod came from a file and can be used on this computer only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Number of the downloaded file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// See `print`: tells whether the very same files are installed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub print: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub texture: String,
    #[serde(flatten)]
    pub tint: Tint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    Silence,
    Game,
    /// Place in `Look::mods`.
    Mod(usize),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityLook {
    pub class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<Tint>,
    /// Whose effects were recoloured (place in `Look::mods`); none = the game's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound>,
}

/// The look another one was made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub name: String,
    #[serde(default)]
    pub author: String,
    /// Its number on the site, once looks can be published there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub author: String,
    /// Key of the game's hero table without `hero_`.
    pub hero: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub based_on: Option<Origin>,
    #[serde(default)]
    pub mods: Vec<ModRef>,
    /// Place in `mods` of the one that dresses the hero; none = the game's own model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<usize>,
    #[serde(default)]
    pub colors: Vec<Color>,
    /// Materials whose pieces are not drawn.
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    #[serde(default)]
    pub abilities: Vec<AbilityLook>,
}

fn text(s: &str, max: usize) -> String {
    // direction marks could make a name read as another one
    let odd = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    s.chars().filter(|c| !odd(*c)).collect::<String>().trim().chars().take(max).collect::<String>().trim_end().to_string()
}

fn word(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn number(s: &str) -> bool {
    (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn mod_number(s: &str) -> bool {
    number(s.strip_prefix('s').unwrap_or(s))
}

/// A file inside the game's archives, not a way out of them.
fn game_path(s: &str, ending: &str) -> bool {
    s.len() <= MAX_PATH
        && s.ends_with(ending)
        && (s.starts_with("models/") || s.starts_with("materials/"))
        && s.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
        && s.chars().all(|c| c.is_ascii_graphic() || c == ' ')
        && !s.contains(['\\', ':', '"', '<', '>', '|', '?', '*'])
}

impl Look {
    /// Checks a look that may come from anybody and brings it within the limits.
    pub fn clean(mut self) -> Result<Look, String> {
        let bad = |what: &str| Err(format!("look_bad:{what}"));
        if self.format != FORMAT {
            return Err("not_a_look".into());
        }
        if self.version > VERSION {
            return Err("look_newer".into());
        }
        if self.version != VERSION {
            return bad("version");
        }
        self.name = text(&self.name, MAX_NAME);
        self.author = text(&self.author, MAX_AUTHOR);
        if self.name.is_empty() {
            return bad("name");
        }
        if !word(&self.hero, 40) {
            return bad("hero");
        }
        if let Some(o) = &mut self.based_on {
            o.name = text(&o.name, MAX_NAME);
            o.author = text(&o.author, MAX_AUTHOR);
            if o.id.as_ref().is_some_and(|i| i.is_empty() || i.len() > 40 || !i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
                return bad("based_on");
            }
        }
        self.based_on = self.based_on.filter(|o| !o.name.is_empty());
        if self.mods.len() > MAX_MODS || self.colors.len() > MAX_PARTS || self.hidden.len() > MAX_PARTS || self.abilities.len() > MAX_ABILITIES {
            return bad("size");
        }
        for m in &mut self.mods {
            m.name = text(&m.name, 160);
            m.version = m.version.take().map(|v| text(&v, 40)).filter(|v| !v.is_empty());
            let print = m.print.is_empty() || (m.print.len() == 16 && m.print.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
            if !m.id.as_deref().is_none_or(mod_number) || !m.file.as_deref().is_none_or(number) || !print || (m.id.is_none() && m.print.is_empty()) {
                return bad("mods");
            }
        }
        let known = |i: Option<usize>| i.is_none_or(|i| i < self.mods.len());
        if !known(self.skin) {
            return bad("mods");
        }
        let mut seen = BTreeSet::new();
        for a in &mut self.abilities {
            let sound = match a.sound {
                Some(Sound::Mod(i)) => Some(i),
                _ => None,
            };
            if !word(&a.class, 80) || !seen.insert(a.class.clone()) || a.over.is_some_and(|i| i >= self.mods.len()) || sound.is_some_and(|i| i >= self.mods.len()) {
                return bad("abilities");
            }
            a.tint = a.tint.and_then(Tint::clean);
        }
        self.abilities.retain(|a| a.tint.is_some() || a.sound.is_some());
        let mut seen = BTreeSet::new();
        if self.colors.iter().any(|c| !game_path(&c.texture, ".vtex_c") || !seen.insert(c.texture.clone())) {
            return bad("colors");
        }
        self.colors = self.colors.into_iter().filter_map(|c| Some(Color { tint: c.tint.clean()?, ..c })).collect();
        if self.hidden.iter().any(|m| !game_path(m, ".vmat")) {
            return bad("hidden");
        }
        Ok(self)
    }

    /// Something of the mods' work is changed, not only put on.
    pub fn changes_hero(&self) -> bool {
        !self.colors.is_empty() || !self.hidden.is_empty()
    }

    pub fn changes_effects(&self) -> bool {
        self.abilities.iter().any(|a| a.tint.is_some())
    }

    /// The mods whose authors have to allow the changes this look makes.
    pub fn changed_mods(&self) -> BTreeSet<usize> {
        let skin = self.skin.filter(|_| self.changes_hero());
        skin.into_iter().chain(self.abilities.iter().filter(|a| a.tint.is_some()).filter_map(|a| a.over)).collect()
    }

    /// The same mods with nothing changed in them.
    pub fn without_changes(mut self) -> Look {
        self.colors.clear();
        self.hidden.clear();
        self.abilities.iter_mut().for_each(|a| {
            a.tint = None;
            a.over = None;
        });
        self.abilities.retain(|a| a.sound.is_some());
        self
    }

    fn sound_mods(&self) -> BTreeSet<usize> {
        self.abilities.iter().filter_map(|a| if let Some(Sound::Mod(i)) = a.sound { Some(i) } else { None }).collect()
    }

    /// Whether both dress the hero the same way, whatever they are called.
    pub fn same_as(&self, other: &Look) -> bool {
        fn body(l: &Look) -> (&str, Option<&ModRef>, BTreeMap<&str, String>, &BTreeSet<String>, BTreeMap<&str, String>) {
            let m = |i: usize| l.mods.get(i).map_or("", |m| m.print.as_str());
            let sound = |s: &Sound| if let Sound::Mod(i) = s { m(*i).to_string() } else { format!("{s:?}") };
            let abilities = l.abilities.iter().map(|a| (a.class.as_str(), format!("{:?}|{}|{}", a.tint, a.over.map_or("", m), a.sound.as_ref().map(sound).unwrap_or_default()))).collect();
            (&l.hero, l.skin.and_then(|i| l.mods.get(i)), l.colors.iter().map(|c| (c.texture.as_str(), format!("{:?}", c.tint))).collect(), &l.hidden, abilities)
        }
        let (a, b) = (body(self), body(other));
        a.0 == b.0 && a.1.map(|m| &m.print) == b.1.map(|m| &m.print) && a.2 == b.2 && a.3 == b.3 && a.4 == b.4
    }
}

/// What travels in a code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    /// The one who gets it is not told what is inside before putting it on.
    #[serde(default)]
    pub parcel: bool,
    pub look: Look,
}

/// A prefix and base64url of: CRC-32 of the rest (little endian), then the JSON packed with deflate. `room`: how many
/// looks it has to have space for.
fn seal(prefix: &str, what: &impl Serialize, room: usize) -> Result<String, String> {
    use base64::Engine;
    let json = serde_json::to_vec(what).map_err(|e| e.to_string())?;
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = z.write_all(&json).and_then(|()| z.finish()).map_err(|e| e.to_string())?;
    let mut out = crc32fast::hash(&packed).to_le_bytes().to_vec();
    out.extend(packed);
    let code = format!("{prefix}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(out));
    if json.len() > room * MAX_UNPACKED || code.len() > room * MAX_CODE { Err("look_too_big".into()) } else { Ok(code) }
}

/// `family`: the prefix without its version, which tells a newer code from something else.
fn unseal<T: serde::de::DeserializeOwned>(family: &str, prefix: &str, code: &str, room: usize) -> Result<T, String> {
    use base64::Engine;
    let broken = || "look_broken".to_string();
    if code.len() > 2 * room * MAX_CODE {
        return Err("look_too_big".into());
    }
    let code = bare_code(code);
    let Some(body) = code.strip_prefix(prefix) else {
        let newer = code.strip_prefix(family).and_then(|r| r.split_once(':')).is_some_and(|(v, _)| v.parse::<u32>().is_ok_and(|v| v > VERSION));
        return Err(if newer { "look_newer" } else { "not_a_look" }.into());
    };
    if code.len() > room * MAX_CODE {
        return Err("look_too_big".into());
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).map_err(|_| broken())?;
    let (sum, packed) = bytes.split_first_chunk::<4>().ok_or_else(broken)?;
    if crc32fast::hash(packed) != u32::from_le_bytes(*sum) {
        return Err(broken());
    }
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(packed).take((room * MAX_UNPACKED) as u64 + 1).read_to_end(&mut json).map_err(|_| broken())?;
    if json.len() > room * MAX_UNPACKED {
        return Err("look_too_big".into());
    }
    serde_json::from_slice(&json).map_err(|_| broken())
}

/// A chat may break a long line or put the code in marks.
fn bare_code(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace() && *c != '`').collect()
}

/// A look can be sent only when all its mods have pages.
fn sendable(look: &Look) -> Result<(), String> {
    look.mods.iter().find(|m| m.id.is_none()).map_or(Ok(()), |m| Err(format!("look_local_mod:{}", m.name)))
}

/// A look from somebody else.
pub fn received(look: Look) -> Result<Look, String> {
    let look = look.clean()?;
    // only a look of this computer may use a mod that has no page
    sendable(&look).map_err(|_| "look_bad:mods")?;
    Ok(look)
}

pub fn to_code(sent: &Sent) -> Result<String, String> {
    sendable(&sent.look)?;
    seal(CODE_PREFIX, sent, 1)
}

pub fn from_code(code: &str) -> Result<Sent, String> {
    let mut sent: Sent = unseal("kael", CODE_PREFIX, code, 1)?;
    sent.look = received(sent.look)?;
    if sent.parcel {
        // nobody is surprised with an ability that cannot be heard
        sent.look.abilities.iter_mut().filter(|a| a.sound == Some(Sound::Silence)).for_each(|a| a.sound = None);
        sent.look.abilities.retain(|a| a.tint.is_some() || a.sound.is_some());
    }
    Ok(sent)
}

/// One player of a team and what their hero wears.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mate {
    #[serde(default)]
    pub player: String,
    pub look: Look,
}

pub const PARTY_PREFIX: &str = "kaep1:";
pub const PARTY: usize = 6;

/// A team has no hero twice, as in a match.
fn clean_party(mates: Vec<Mate>) -> Result<Vec<Mate>, String> {
    if mates.is_empty() || mates.len() > PARTY {
        return Err("look_bad:party".into());
    }
    let mut heroes = BTreeSet::new();
    mates
        .into_iter()
        .map(|m| {
            let look = received(m.look)?;
            if heroes.insert(look.hero.clone()) { Ok(Mate { player: text(&m.player, MAX_AUTHOR), look }) } else { Err("look_same_hero".into()) }
        })
        .collect()
}

pub fn party_code(mates: Vec<Mate>) -> Result<String, String> {
    mates.iter().try_for_each(|m| sendable(&m.look))?;
    seal(PARTY_PREFIX, &clean_party(mates)?, PARTY)
}

/// Reads the code of a team, or of one look: its author is the player then.
pub fn read_party(code: &str) -> Result<Vec<Mate>, String> {
    if !bare_code(&code.chars().take(200).collect::<String>()).starts_with("kaep") {
        let sent = from_code(code)?;
        // a surprise is not shown to the whole team
        return if sent.parcel { Err("look_sealed".into()) } else { Ok(vec![Mate { player: sent.look.author.clone(), look: sent.look }]) };
    }
    clean_party(unseal("kaep", PARTY_PREFIX, code, PARTY)?)
}

/// Tells one addon file from another by what is inside it, whatever it is called.
pub fn print(addon: &ExistingAddon) -> String {
    let Ok(files) = &addon.entries else { return String::new() };
    let mut all: Vec<_> = files.iter().map(|f| (f.path.to_ascii_lowercase(), f.crc)).collect();
    all.sort();
    let mut sum = sha2::Sha256::new();
    for (path, crc) in all {
        sum.update(path.as_bytes());
        sum.update(crc.to_le_bytes());
    }
    hex::encode(&sum.finalize()[..8])
}

/// An addon file that is here.
#[derive(Debug, Clone, PartialEq)]
pub struct Have {
    /// As the folder has it now.
    pub file: String,
    pub link: ModRef,
    /// The mod of this app it belongs to; files of other managers are switched one by one.
    pub own: Option<i64>,
    pub on: bool,
    /// It dresses the hero in question.
    pub wears: bool,
    /// Load slot; the lowest one wins.
    pub slot: u8,
}

impl Have {
    pub fn slot_in(file: &str) -> u8 {
        slot_of(file).unwrap_or(u8::MAX)
    }

    fn same_mod(&self, other: &Have) -> bool {
        self.file == other.file || (self.own.is_some() && self.own == other.own) || (self.own.is_none() && other.own.is_none() && self.link.id.is_some() && self.link.id == other.link.id)
    }
}

/// The file the hero wears now, the way the heroes page works it out.
pub fn worn(have: &[Have]) -> Option<&Have> {
    have.iter().filter(|h| h.on && h.wears).min_by_key(|h| h.slot)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Found<'a> {
    Exact(&'a Have),
    /// The same mod in another version or variant.
    Other(&'a Have),
    /// The mod is here, but nothing in it can be used for this.
    Useless,
    Missing,
}

impl<'a> Found<'a> {
    pub fn file(self) -> Option<&'a Have> {
        match self {
            Found::Exact(h) | Found::Other(h) => Some(h),
            _ => None,
        }
    }
}

/// `fits`: the file has what the look takes from this mod.
pub fn find<'a>(m: &ModRef, have: &'a [Have], fits: impl Fn(&Have) -> bool) -> Found<'a> {
    if let Some(h) = have.iter().filter(|h| !m.print.is_empty() && h.link.print == m.print).max_by_key(|h| (h.link.id == m.id, h.on)) {
        return Found::Exact(h);
    }
    let of_mod: Vec<&Have> = have.iter().filter(|h| m.id.is_some() && h.link.id == m.id).collect();
    match of_mod.iter().filter(|h| fits(h)).min_by_key(|h| h.slot) {
        Some(h) => Found::Other(h),
        None if of_mod.is_empty() => Found::Missing,
        None => Found::Useless,
    }
}

/// A file (or all files of a mod of this app) and whether the game should load it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Switch {
    pub own: Option<i64>,
    pub print: String,
    pub on: bool,
}

/// What wearing a look needs of the mods that are here.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// `print` of the file that dresses the hero.
    pub skin: Option<String>,
    /// Place in `Look::mods` -> `print` of the file the sounds are taken from.
    pub sounds: BTreeMap<usize, String>,
    pub switches: Vec<Switch>,
    /// Mods with sounds or effects that are not here or would dress the hero themselves.
    pub silent: BTreeSet<usize>,
}

/// `Err` when the hero cannot be dressed. Nothing is changed here. Other skins of the hero are switched off, so that
/// nothing of them shows through.
pub fn plan(look: &Look, have: &[Have], brings_sounds: impl Fn(&Have) -> bool) -> Result<Plan, String> {
    let skin = match look.skin.map(|i| find(&look.mods[i], have, |h| h.wears)) {
        None => None,
        Some(f) => Some(f.file().ok_or(if f == Found::Useless { "look_other_file" } else { "look_no_skin" })?),
    };
    let mut out = Plan { skin: skin.map(|h| h.link.print.clone()), ..Default::default() };
    let mut needed: Vec<&Have> = skin.into_iter().collect();
    let sounds = look.sound_mods();
    // recoloured effects are another mod's work: it has to be on for the change to be seen
    let effects: BTreeSet<usize> = look.abilities.iter().filter(|a| a.tint.is_some()).filter_map(|a| a.over).filter(|i| !sounds.contains(i)).collect();
    for &i in sounds.iter().chain(&effects) {
        let found = find(&look.mods[i], have, |h| effects.contains(&i) || brings_sounds(h)).file();
        let in_the_way = |h: &Have| h.wears && !skin.is_some_and(|s| s.same_mod(h) || s.slot < h.slot);
        match found.filter(|h| !in_the_way(h)) {
            Some(h) => {
                if sounds.contains(&i) {
                    out.sounds.insert(i, h.link.print.clone());
                }
                needed.push(h);
            }
            None => {
                out.silent.insert(i);
            }
        }
    }
    for h in have {
        let need = needed.iter().any(|n| n.same_mod(h));
        let switch = if need && !h.on { true } else if !need && h.on && h.wears { false } else { continue };
        let s = Switch { own: h.own, print: h.link.print.clone(), on: switch };
        // the files of a mod of this app are switched together
        if s.own.is_none() || !out.switches.iter().any(|o| o.own == s.own) {
            out.switches.push(s);
        }
    }
    // off first: a slot may be needed for what goes on
    out.switches.sort_by_key(|s| s.on);
    Ok(out)
}

/// The mods the look would change although their authors allow no changes. `banned`: addon files.
pub fn forbidden(look: &Look, have: &[Have], banned: &std::collections::HashSet<String>) -> BTreeSet<usize> {
    let file_of = |i: usize| find(&look.mods[i], have, |h| look.skin != Some(i) || h.wears).file();
    look.changed_mods().into_iter().filter(|&i| file_of(i).is_some_and(|h| banned.contains(crate::game::recolor::plain(&h.file)))).collect()
}

/// What of the game and the mods a look of this hero can touch, read with the mods that are on.
#[derive(Debug, Default)]
pub struct HeroFiles {
    pub model: String,
    /// Colour textures of the model.
    pub textures: BTreeSet<String>,
    /// Materials and whether their pieces can be left out.
    pub parts: BTreeMap<String, bool>,
    pub effects: Vec<effects::Ability>,
    pub sounds: Vec<sounds::Ability>,
}

/// Everything kept by the editor.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipes {
    pub colors: Vec<Recolor>,
    pub picks: Vec<Pick>,
    pub hidden: Vec<Hidden>,
}

/// The mods a look is being made of, each listed once.
#[derive(Default)]
struct Links<'a> {
    known: &'a [Have],
    list: Vec<ModRef>,
}

impl Links<'_> {
    fn of(&mut self, file: &str) -> Option<usize> {
        let link = &self.known.iter().find(|h| h.file == file)?.link;
        Some(self.list.iter().position(|m| m.print == link.print).unwrap_or_else(|| {
            self.list.push(link.clone());
            self.list.len() - 1
        }))
    }
}

/// The look the hero has now. It gets its name later.
pub fn capture(code: &str, hero: &HeroFiles, have: &[Have], addons: &[ExistingAddon], owners: &Owners, kept: &Recipes) -> Look {
    let mut links = Links { known: have, list: vec![] };
    let skin = worn(have);
    let skin_at = skin.and_then(|h| links.of(&h.file));
    let addon = skin.and_then(|h| addons.iter().find(|a| a.file_name == h.file));
    let color = |file: &String, from: Option<&ExistingAddon>| {
        let now = source_in(from, owners, file);
        kept.colors.iter().rev().find(|r| r.texture == *file && same_source(&r.from, &now)).and_then(|r| r.tint.clean())
    };
    let colors = hero.textures.iter().filter_map(|t| Some(Color { texture: t.clone(), tint: color(t, addon)? })).collect();
    let model = source_in(addon, owners, &hero.model);
    let hidden = kept.hidden.iter().rev().find(|h| h.model == hero.model && same_source(&h.from, &model)).map(|h| h.materials.iter().filter(|m| hero.parts.contains_key(*m)).cloned().collect()).unwrap_or_default();
    let mut abilities: Vec<AbilityLook> = Vec::new();
    for e in &hero.effects {
        let Some((file, tint)) = e.files.iter().find_map(|f| Some((f, color(f, winner(addons, f))?))) else { continue };
        let over = winner(addons, file).and_then(|a| links.of(&a.file_name));
        abilities.push(AbilityLook { class: e.class.clone(), tint: Some(tint), over, sound: None });
    }
    for s in &hero.sounds {
        // without a choice the order of the mods decides: the look says what is heard, not why
        let heard = sounds::chosen(&s.files, &kept.picks, addons, owners).or_else(|| sounds::bringing(&s.files, addons).into_iter().next());
        let sound = match heard.as_deref() {
            None => continue,
            Some("silence") => Sound::Silence,
            Some("game") => Sound::Game,
            Some(file) => match links.of(file) {
                Some(i) => Sound::Mod(i),
                None => continue,
            },
        };
        match abilities.iter_mut().find(|a| a.class == s.class) {
            Some(a) => a.sound = Some(sound),
            None => abilities.push(AbilityLook { class: s.class.clone(), tint: None, over: None, sound: Some(sound) }),
        }
    }
    Look { format: FORMAT.into(), version: VERSION, name: String::new(), author: String::new(), hero: code.into(), based_on: None, mods: links.list, skin: skin_at, colors, hidden, abilities }
}

/// Puts the look into what the editor keeps, with the mods already switched. The second value: how many changes had
/// nothing to go on, as happens with another version of a mod.
#[allow(clippy::too_many_arguments)]
pub fn lay(look: &Look, plan: &Plan, hero: &HeroFiles, addons: &[ExistingAddon], owners: &Owners, kept: &Recipes, has_colours: impl Fn(&str) -> bool, in_game: impl Fn(&str) -> bool) -> Result<(Recipes, usize), String> {
    let by_print = |p: &String| addons.iter().find(|a| !a.disabled && print(a) == *p);
    let skin = match &plan.skin {
        Some(p) => Some(by_print(p).ok_or("addon_missing")?),
        None => None,
    };
    let mut out = kept.clone();
    let mut missed = look.colors.iter().filter(|c| !hero.textures.contains(&c.texture)).count();
    for t in &hero.textures {
        let from = source_in(skin, owners, t);
        out.colors.retain(|r| r.texture != *t || !same_source(&r.from, &from));
        if let Some(c) = look.colors.iter().find(|c| c.texture == *t) {
            out.colors.push(Recolor { texture: t.clone(), from, tint: c.tint });
        }
    }

    let from = source_in(skin, owners, &hero.model);
    out.hidden.retain(|h| h.model != hero.model || !same_source(&h.from, &from));
    let materials: BTreeSet<String> = look.hidden.iter().map(|m| hidden::plain_material(m)).filter(|m| hero.parts.get(m) == Some(&true)).collect();
    missed += look.hidden.len() - materials.len();
    if !materials.is_empty() {
        // a hero nobody can see is not a look
        if materials.len() == hero.parts.len() {
            return Err("look_bad:hidden".into());
        }
        out.hidden.push(Hidden { model: hero.model.clone(), from, materials });
    }

    let of = |class: &str| look.abilities.iter().find(|a| a.class == class);
    for a in &hero.effects {
        let tint = of(&a.class).and_then(|l| l.tint);
        for f in &a.files {
            let from = source_in(winner(addons, f), owners, f);
            out.colors.retain(|r| r.texture != *f || !same_source(&r.from, &from));
            if let Some(tint) = tint.filter(|_| has_colours(f)) {
                out.colors.push(Recolor { texture: f.clone(), from, tint });
            }
        }
    }
    for a in &hero.sounds {
        out.picks.retain(|p| p.ability != a.class && !a.files.contains(&p.sound));
        let want = match of(&a.class).and_then(|l| l.sound.as_ref()) {
            None => continue,
            Some(Sound::Silence) => "silence".to_string(),
            Some(Sound::Game) => "game".to_string(),
            Some(Sound::Mod(i)) => match plan.sounds.get(i).and_then(by_print) {
                Some(m) => m.file_name.clone(),
                None => {
                    missed += 1;
                    continue;
                }
            },
        };
        out.picks.extend(sounds::pick(a, Some(&want), addons, owners, &in_game)?);
    }
    let known = |class: &str| hero.effects.iter().any(|a| a.class == class) || hero.sounds.iter().any(|a| a.class == class);
    missed += look.abilities.iter().filter(|a| !known(&a.class)).count();
    Ok((out, missed))
}

/// The way back from a look that was put on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub hero: String,
    /// The look that is worn since; its name is not shown while it is a parcel.
    pub look: Look,
    pub parcel: bool,
    /// What the look took away and what it put there.
    pub had: Recipes,
    pub put: Recipes,
    /// How the mods were.
    pub mods: Vec<Switch>,
}

fn differ<T: PartialEq + Clone>(a: &[T], b: &[T]) -> Vec<T> {
    a.iter().filter(|x| !b.contains(x)).cloned().collect()
}

fn same_color(a: &Recolor, b: &Recolor) -> bool {
    a.texture == b.texture && same_source(&a.from, &b.from)
}

fn same_part(a: &Hidden, b: &Hidden) -> bool {
    a.model == b.model && same_source(&a.from, &b.from)
}

impl Before {
    pub fn new(look: Look, parcel: bool, old: &Recipes, new: &Recipes, mods: Vec<Switch>) -> Before {
        let diff = |a: &Recipes, b: &Recipes| Recipes { colors: differ(&a.colors, &b.colors), picks: differ(&a.picks, &b.picks), hidden: differ(&a.hidden, &b.hidden) };
        Before { hero: look.hero.clone(), look, parcel, had: diff(old, new), put: diff(new, old), mods }
    }

    /// Two looks put on one after another, with one way back to what was before both.
    pub fn after(self, older: Before) -> Before {
        let mut had = older.had.clone();
        let mut put = older.put.clone();
        let new = |k: bool| !k;
        had.colors.extend(self.had.colors.into_iter().filter(|x| new(older.had.colors.iter().chain(&older.put.colors).any(|o| same_color(o, x)))));
        had.hidden.extend(self.had.hidden.into_iter().filter(|x| new(older.had.hidden.iter().chain(&older.put.hidden).any(|o| same_part(o, x)))));
        had.picks.extend(self.had.picks.into_iter().filter(|x| new(older.had.picks.iter().chain(&older.put.picks).any(|o| o.sound == x.sound))));
        put.colors.extend(self.put.colors);
        put.hidden.extend(self.put.hidden);
        put.picks.extend(self.put.picks);
        let mut mods = older.mods;
        let more: Vec<Switch> = self.mods.into_iter().filter(|m| !mods.iter().any(|o| o.own == m.own && (o.own.is_some() || o.print == m.print))).collect();
        mods.extend(more);
        Before { had, put, mods, ..self }
    }

    /// What is kept once the look is taken off; everything that has nothing to do with it stays as it is now.
    pub fn restore(&self, now: &Recipes) -> Recipes {
        let mut out = now.clone();
        out.colors.retain(|x| !self.put.colors.iter().chain(&self.had.colors).any(|o| same_color(o, x)));
        out.hidden.retain(|x| !self.put.hidden.iter().chain(&self.had.hidden).any(|o| same_part(o, x)));
        out.picks.retain(|x| !self.put.picks.iter().chain(&self.had.picks).any(|o| o.sound == x.sound));
        out.colors.extend(self.had.colors.iter().cloned());
        out.hidden.extend(self.had.hidden.iter().cloned());
        out.picks.extend(self.had.picks.iter().cloned());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::recolor::Source;
    use crate::game::sounds::From;
    use crate::install::vpk::build_vpk;
    use crate::library::scan::scan_addons;
    use std::path::Path;

    const M: &str = "models/heroes_wip/a/a.vmdl_c";
    const T: &str = "models/heroes_wip/a/materials/a_color.vtex_c";
    const G: &str = "models/heroes_wip/a/materials/gun_color.vtex_c";
    const FX: &str = "particles/abilities/a/a_one.vpcf_c";
    const S: &str = "sounds/abilities/a/one.vsnd_c";
    const HAT: &str = "models/heroes_wip/a/materials/hat.vmat";
    const BODY: &str = "models/heroes_wip/a/materials/body.vmat";
    const RED: Tint = Tint { hue: 120.0, saturation: 1.0, brightness: 1.0, only: None };
    const BLUE: Tint = Tint { hue: -90.0, saturation: 1.5, brightness: 1.0, only: Some(30.0) };

    /// Two skins of the hero (the first is worn) and a mod with a sound.
    struct Home {
        dir: tempfile::TempDir,
        ids: BTreeMap<String, (&'static str, i64)>,
    }

    impl Home {
        fn new() -> Home {
            let dir = tempfile::tempdir().unwrap();
            let put = |name: &str, files: &[(&str, &[u8])]| std::fs::write(dir.path().join(name), build_vpk(files)).unwrap();
            put("pak03_dir.vpk", &[(M, b"first"), (T, b"first color")]);
            put("pak05_dir.vpk.disabled", &[(M, b"second"), (T, b"second color")]);
            put("pak07_dir.vpk", &[(S, b"boom")]);
            let ids = [("pak03_dir.vpk", ("100", 1)), ("pak05_dir.vpk", ("200", 2)), ("pak07_dir.vpk", ("s300", 3))];
            Home { dir, ids: ids.into_iter().map(|(f, v)| (f.to_string(), v)).collect() }
        }

        fn path(&self, name: &str) -> std::path::PathBuf {
            Path::new(self.dir.path()).join(name)
        }

        fn addons(&self) -> Vec<ExistingAddon> {
            scan_addons(self.dir.path()).unwrap()
        }

        fn owners(&self) -> Owners {
            self.ids.iter().map(|(f, (_, own))| (f.clone(), *own)).collect()
        }

        fn have(&self) -> Vec<Have> {
            self.addons()
                .iter()
                .map(|a| {
                    let plain = a.file_name.trim_end_matches(".disabled");
                    let (id, own) = self.ids[plain];
                    Have {
                        file: a.file_name.clone(),
                        link: ModRef { id: Some(id.into()), file: Some("7".into()), name: format!("Mod {id}"), version: None, print: print(a) },
                        own: Some(own),
                        on: !a.disabled,
                        wears: a.entries.as_ref().unwrap().iter().any(|e| e.path == M),
                        slot: Have::slot_in(&a.file_name),
                    }
                })
                .collect()
        }

        fn switch(&self, s: &[Switch]) {
            for s in s {
                let h = self.have().into_iter().find(|h| h.own == s.own).unwrap();
                let plain = h.file.trim_end_matches(".disabled");
                std::fs::rename(self.path(&h.file), self.path(&if s.on { plain.to_string() } else { format!("{plain}.disabled") })).unwrap();
            }
        }

        fn wear(&self, look: &Look, kept: &Recipes) -> (Recipes, usize, Plan) {
            let p = plan(look, &self.have(), |h| h.link.id.as_deref() == Some("s300")).unwrap();
            self.switch(&p.switches);
            let (new, missed) = lay(look, &p, &hero(), &self.addons(), &self.owners(), kept, |_| true, |_| true).unwrap();
            (new, missed, p)
        }

        fn capture(&self, kept: &Recipes) -> Look {
            capture("a", &hero(), &self.have(), &self.addons(), &self.owners(), kept)
        }
    }

    fn hero() -> HeroFiles {
        HeroFiles {
            model: M.into(),
            textures: [T.to_string(), G.to_string()].into(),
            parts: [(HAT.to_string(), true), (BODY.to_string(), true)].into(),
            effects: vec![effects::Ability { class: "ability_one".into(), files: vec![FX.into()] }],
            sounds: vec![sounds::Ability { class: "ability_one".into(), files: vec![S.into()], stands_for: BTreeMap::new() }],
        }
    }

    fn look() -> Look {
        let link = |id: &str| ModRef { id: Some(id.into()), file: Some("7".into()), name: format!("Mod {id}"), version: Some("1.0".into()), print: String::new() };
        Look {
            format: FORMAT.into(),
            version: VERSION,
            name: "Night".into(),
            author: "Me".into(),
            hero: "a".into(),
            based_on: Some(Origin { name: "Day".into(), author: "Friend".into(), id: None }),
            mods: vec![link("200"), link("s300")],
            skin: Some(0),
            colors: vec![Color { texture: T.into(), tint: RED }, Color { texture: G.into(), tint: BLUE }],
            hidden: [HAT.to_string()].into(),
            abilities: vec![AbilityLook { class: "ability_one".into(), tint: Some(BLUE), over: None, sound: Some(Sound::Mod(1)) }],
        }
    }

    fn sent(parcel: bool) -> Sent {
        Sent { parcel, look: look() }
    }

    /// Packs any JSON the way `to_code` does.
    fn pack(json: &[u8]) -> String {
        use base64::Engine;
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(json).unwrap();
        let packed = z.finish().unwrap();
        let mut out = crc32fast::hash(&packed).to_le_bytes().to_vec();
        out.extend(packed);
        format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(out))
    }

    #[test]
    fn a_look_is_made_of_what_the_hero_has_now() {
        let home = Home::new();
        let own = |crc: &str, id| Source::Mod { crc: home.addons().iter().flat_map(|a| a.entries.clone().unwrap()).find(|e| e.path == crc).unwrap().crc, id: Some(id) };
        let kept = Recipes {
            colors: vec![
                Recolor { texture: T.into(), from: own(T, 1), tint: RED },
                Recolor { texture: G.into(), from: Source::Game, tint: BLUE },
                Recolor { texture: FX.into(), from: Source::Game, tint: RED },
                // of another skin, and of nobody's hero
                Recolor { texture: T.into(), from: Source::Mod { crc: 5, id: Some(2) }, tint: BLUE },
                Recolor { texture: "models/heroes_wip/b/b_color.vtex_c".into(), from: Source::Game, tint: RED },
            ],
            picks: vec![],
            hidden: vec![Hidden { model: M.into(), from: own(M, 1), materials: [HAT.to_string()].into() }],
        };
        let l = home.capture(&kept);
        assert_eq!(l.mods.iter().map(|m| m.id.as_deref().unwrap()).collect::<Vec<_>>(), ["100", "s300"]);
        assert_eq!((l.skin, l.hidden.len()), (Some(0), 1));
        assert_eq!(l.colors, [Color { texture: T.into(), tint: RED }, Color { texture: G.into(), tint: BLUE }]);
        // the sound was not chosen, it is heard because the mod is on
        assert_eq!(l.abilities, [AbilityLook { class: "ability_one".into(), tint: Some(RED), over: None, sound: Some(Sound::Mod(1)) }]);

        // nothing on, nothing changed: the hero of the game
        home.switch(&[Switch { own: Some(1), print: String::new(), on: false }, Switch { own: Some(3), print: String::new(), on: false }]);
        let plain = home.capture(&Recipes::default());
        assert_eq!((plain.skin, plain.mods.len(), plain.abilities.len()), (None, 0, 0));
    }

    #[test]
    fn a_code_brings_the_look_back() {
        for parcel in [false, true] {
            let code = to_code(&sent(parcel)).unwrap();
            assert!(code.starts_with(CODE_PREFIX) && code.len() < 1000, "{}", code.len());
            assert_eq!(from_code(&code).unwrap(), sent(parcel));
            // broken into lines and marked by a chat
            let (a, b) = code.split_at(50);
            assert_eq!(from_code(&format!(" `{a}\r\n{b}` ")).unwrap(), sent(parcel));
        }
        let mut own = sent(false);
        own.look.mods[0].id = None;
        assert_eq!(to_code(&own).unwrap_err(), "look_local_mod:Mod 200");
    }

    #[test]
    fn a_team_travels_in_one_code() {
        let of = |hero: &str, player: &str| Mate { player: player.into(), look: Look { hero: hero.into(), ..look() } };
        let team = vec![of("a", "Kae"), of("b", "\u{202e}Friend")];
        let code = party_code(team.clone()).unwrap();
        assert!(code.starts_with(PARTY_PREFIX));
        let (x, y) = code.split_at(40);
        let back = read_party(&format!("`{x}\n{y}`")).unwrap();
        assert_eq!(back.iter().map(|m| (m.player.as_str(), m.look.hero.as_str())).collect::<Vec<_>>(), [("Kae", "a"), ("Friend", "b")]);
        assert_eq!(back[0].look, team[0].look);

        // one look is a team of one, a parcel stays closed
        assert_eq!(read_party(&to_code(&sent(false)).unwrap()).unwrap()[0].look, look());
        assert_eq!(read_party(&to_code(&sent(true)).unwrap()).unwrap_err(), "look_sealed");

        assert_eq!(party_code(vec![of("a", ""), of("a", "")]).unwrap_err(), "look_same_hero");
        assert_eq!(party_code(vec![]).unwrap_err(), "look_bad:party");
        assert_eq!(party_code((0..7).map(|i| of(&format!("h{i}"), "")).collect()).unwrap_err(), "look_bad:party");
        let mut own = team;
        own[1].look.mods[0].id = None;
        assert_eq!(party_code(own).unwrap_err(), "look_local_mod:Mod 200");
        assert_eq!(read_party(&code[..code.len() - 3]).unwrap_err(), "look_broken");
        assert_eq!(read_party("kaep2:abc").unwrap_err(), "look_newer");
        assert_eq!(read_party("hello").unwrap_err(), "not_a_look");
        // the code of a team is not the code of a look
        assert_eq!(from_code(&code).unwrap_err(), "not_a_look");
    }

    #[test]
    fn a_damaged_code_is_not_taken() {
        let code = to_code(&sent(false)).unwrap();
        for at in (CODE_PREFIX.len()..code.len()).step_by(7) {
            let other = if &code[at..at + 1] == "A" { "B" } else { "A" };
            let hurt = format!("{}{other}{}", &code[..at], &code[at + 1..]);
            assert!(from_code(&hurt).is_err(), "{at}");
        }
        assert_eq!(from_code(&code[..code.len() - 9]).unwrap_err(), "look_broken");
        assert_eq!(from_code(CODE_PREFIX).unwrap_err(), "look_broken");
        assert_eq!(from_code("kae1:abc").unwrap_err(), "not_a_look");
        assert_eq!(from_code("kael2:abc").unwrap_err(), "look_newer");
        assert_eq!(from_code(&format!("{CODE_PREFIX}{}", "A".repeat(MAX_CODE))).unwrap_err(), "look_too_big");
        // small as a code, huge when unpacked
        assert_eq!(from_code(&pack(&vec![b' '; 5_000_000])).unwrap_err(), "look_too_big");
    }

    #[test]
    fn a_look_from_a_stranger_is_checked() {
        let with = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut v = serde_json::to_value(sent(false)).unwrap();
            change(&mut v["look"]);
            from_code(&pack(&serde_json::to_vec(&v).unwrap()))
        };
        assert!(with(&|_| {}).is_ok());
        for path in ["../../a.vtex_c", "models/../a.vtex_c", "C:/a.vtex_c", "scripts/heroes.vtex_c", "models/a.vmdl_c", "models//a.vtex_c"] {
            assert_eq!(with(&|l| l["colors"][0]["texture"] = path.into()).unwrap_err(), "look_bad:colors", "{path}");
        }
        assert!(with(&|l| l["hidden"] = serde_json::json!(["models/a/../b.vmat"])).is_err());
        assert!(with(&|l| l["skin"] = 9.into()).is_err());
        assert!(with(&|l| l["abilities"][0]["sound"] = serde_json::json!({ "mod": 9 })).is_err());
        assert!(with(&|l| l["mods"][0]["id"] = "200/../5".into()).is_err());
        assert!(with(&|l| l["mods"][0]["id"] = serde_json::Value::Null).is_err());
        assert!(with(&|l| l["hero"] = "../a".into()).is_err());
        assert_eq!(with(&|l| l["version"] = 2.into()).unwrap_err(), "look_newer");
        assert_eq!(with(&|l| l["format"] = "other".into()).unwrap_err(), "not_a_look");
        // what can be put right is put right
        let l = with(&|l| {
            l["name"] = format!("a\u{202e}\n{}", "b".repeat(300)).into();
            l["colors"][0]["hue"] = 9999.into();
            l["from_the_future"] = 1.into();
        })
        .unwrap()
        .look;
        assert_eq!((l.name.chars().count(), l.colors[0].tint.hue), (MAX_NAME, 180.0));
    }

    #[test]
    fn a_parcel_does_not_take_the_sound_away() {
        let mut s = sent(true);
        s.look.abilities[0].sound = Some(Sound::Silence);
        assert_eq!(from_code(&to_code(&s).unwrap()).unwrap().look.abilities[0].sound, None);
        s.parcel = false;
        assert_eq!(from_code(&to_code(&s).unwrap()).unwrap().look.abilities[0].sound, Some(Sound::Silence));
    }

    #[test]
    fn a_missing_mod_is_named_and_nothing_is_dressed() {
        let home = Home::new();
        let mut l = look();
        l.mods[0].id = Some("999".into());
        assert_eq!(find(&l.mods[0], &home.have(), |h| h.wears), Found::Missing);
        assert_eq!(plan(&l, &home.have(), |_| true).unwrap_err(), "look_no_skin");
        // the mod is here, but it does not dress this hero
        l.mods[0].id = Some("s300".into());
        assert_eq!(plan(&l, &home.have(), |_| true).unwrap_err(), "look_other_file");
        // without the sounds the look can be worn
        let mut l = look();
        l.mods[1].id = Some("s999".into());
        let p = plan(&l, &home.have(), |_| true).unwrap();
        assert_eq!((p.silent, p.sounds.len()), (BTreeSet::from([1]), 0));
        // another version is told from the same one
        let have = home.have();
        assert!(matches!(find(&look().mods[0], &have, |h| h.wears), Found::Other(h) if h.link.id.as_deref() == Some("200")));
        assert!(matches!(find(&have[1].link, &have, |h| h.wears), Found::Exact(_)));
    }

    #[test]
    fn a_look_is_put_on_and_the_old_one_comes_back() {
        let home = Home::new();
        let old_crc = home.addons()[0].entries.as_ref().unwrap().iter().find(|e| e.path == T).unwrap().crc;
        let other = Recolor { texture: "models/heroes_wip/b/b_color.vtex_c".into(), from: Source::Game, tint: RED };
        let kept = Recipes {
            colors: vec![Recolor { texture: T.into(), from: Source::Mod { crc: old_crc, id: Some(1) }, tint: RED }, Recolor { texture: G.into(), from: Source::Game, tint: RED }, other.clone()],
            picks: vec![Pick { ability: "ability_one".into(), sound: S.into(), of: sounds::SILENCE.into(), from: From::Silence }],
            hidden: vec![],
        };
        let mine = home.capture(&kept);
        let was: Vec<_> = home.have().iter().map(|h| (h.own, h.on)).collect();

        let (new, missed, p) = home.wear(&look(), &kept);
        assert_eq!(missed, 0);
        assert_eq!(p.switches.iter().map(|s| (s.own, s.on)).collect::<Vec<_>>(), [(Some(1), false), (Some(2), true)]);
        assert!(home.capture(&new).same_as(&{
            let mut l = look();
            l.mods = vec![home.have()[1].link.clone(), home.have()[2].link.clone()];
            l
        }));
        assert!(new.colors.contains(&other) && !new.colors.iter().any(|c| c.texture == G && c.tint == RED));

        let back: Vec<Switch> = p.switches.iter().map(|s| Switch { on: !s.on, ..s.clone() }).collect();
        let before = Before::new(look(), true, &kept, &new, back.clone());
        // a second look over the first: still one way back
        let mut second = look();
        second.colors.truncate(1);
        second.hidden.clear();
        let (newer, _, p2) = home.wear(&second, &new);
        assert!(p2.switches.is_empty());
        let mut both = Before::new(second, false, &new, &newer, vec![]).after(before.clone());
        both.look = before.look.clone();
        // the player has touched another hero meanwhile
        let mut now = newer;
        let later = Recolor { tint: BLUE, ..other.clone() };
        now.colors.retain(|c| *c != other);
        now.colors.push(later.clone());

        home.switch(&both.mods);
        let restored = both.restore(&now);
        assert_eq!(home.have().iter().map(|h| (h.own, h.on)).collect::<Vec<_>>(), was);
        assert!(home.capture(&restored).same_as(&mine));
        assert_eq!(restored.picks, kept.picks);
        assert!(restored.hidden.is_empty() && restored.colors.contains(&later) && restored.colors.len() == kept.colors.len());
    }

    #[test]
    fn what_another_version_does_not_have_is_counted() {
        let home = Home::new();
        let mut l = look();
        l.colors.push(Color { texture: "models/heroes_wip/a/materials/cape_color.vtex_c".into(), tint: RED });
        l.hidden.insert("models/heroes_wip/a/materials/cape.vmat".into());
        let (new, missed, _) = home.wear(&l, &Recipes::default());
        assert_eq!(missed, 2);
        assert!(!new.colors.iter().any(|c| c.texture.contains("cape")));
        // all of the hero cannot be left out
        l.hidden = [HAT.to_string(), BODY.to_string()].into();
        let p = plan(&l, &home.have(), |_| true).unwrap();
        assert!(lay(&l, &p, &hero(), &home.addons(), &home.owners(), &Recipes::default(), |_| true, |_| true).is_err());
    }

    #[test]
    fn changes_are_known_to_the_mod_they_are_made_in() {
        let mut l = look();
        assert_eq!(l.changed_mods(), BTreeSet::from([0]));
        l.abilities[0].over = Some(1);
        assert_eq!(l.changed_mods(), BTreeSet::from([0, 1]));
        let plain = l.without_changes();
        assert!(plain.changed_mods().is_empty() && !plain.changes_hero() && !plain.changes_effects());
        assert_eq!((plain.skin, &plain.abilities[0].sound), (Some(0), &Some(Sound::Mod(1))));
    }

    #[test]
    fn a_change_the_author_forbids_is_found() {
        let home = Home::new();
        let banned = std::collections::HashSet::from(["pak05_dir.vpk".to_string()]);
        assert_eq!(forbidden(&look(), &home.have(), &banned), BTreeSet::from([0]));
        // wearing it as the author made it is fine
        assert!(forbidden(&look().without_changes(), &home.have(), &banned).is_empty());
        let mut l = look();
        l.colors.clear();
        l.hidden.clear();
        assert!(forbidden(&l, &home.have(), &banned).is_empty());
    }

    #[test]
    fn a_skin_with_sounds_does_not_get_in_front_of_the_look() {
        let home = Home::new();
        // the sounds are from the first skin, which would be worn instead of the second one
        let mut l = look();
        l.mods[1].id = Some("100".into());
        let p = plan(&l, &home.have(), |_| true).unwrap();
        assert_eq!(p.silent, BTreeSet::from([1]));
        assert!(p.switches.iter().any(|s| s.own == Some(1) && !s.on));
    }
}
