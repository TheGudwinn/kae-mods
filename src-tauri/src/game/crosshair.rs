//! The crosshair, which the game keeps in `cfg/citadel_hero_settings.lst` (KV3 text, block `base`).
//!
//! Only the values of `crosshair_*` are changed; every other byte of the file stays. The game rewrites the
//! file when it closes, so it must not be running. Settings of single heroes (`heroes`) are left alone: what
//! the game writes there has not been seen yet.
use super::checks::{autoexec_path, replace_journaled, stamp};
use crate::install::error::InstallError;
use crate::install::gameinfo::write_atomic;
use crate::install::installer::Ctx;
use crate::install::journal::Op;
use crate::steam::locate::GameInstall;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ops::Range;
use std::path::{Path, PathBuf};

const FILE: &str = "citadel_hero_settings.lst";
const EMPTY: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tbase = \n\t{\n\t}\n\theroes = \n\t{\n\t}\n}\n";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crosshair {
    pub gap: f64,
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
    /// The gap does not grow with the spread of the weapon.
    pub gap_static: bool,
    pub gap_collapse: bool,
    pub outline: f64,
    pub outline_gap: f64,
    pub outline_opacity: f64,
    pub dot_size: f64,
    pub dot_opacity: f64,
    pub dot_outline: f64,
    pub dot_outline_gap: f64,
    pub dot_outline_opacity: f64,
    pub color: [u8; 3],
    pub outline_color: [u8; 3],
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            gap: 4.0,
            width: 2.0,
            height: 16.0,
            opacity: 0.5,
            gap_static: false,
            gap_collapse: false,
            outline: 1.0,
            outline_gap: 0.0,
            outline_opacity: 0.7,
            dot_size: 4.0,
            dot_opacity: 0.7,
            dot_outline: 2.0,
            dot_outline_gap: 0.0,
            dot_outline_opacity: 0.7,
            color: [255; 3],
            outline_color: [0; 3],
        }
    }
}

impl Crosshair {
    fn numbers(&mut self) -> [(&'static str, &mut f64, f64, f64); 12] {
        [
            ("crosshair_pip_gap", &mut self.gap, -50.0, 100.0),
            ("crosshair_pip_width", &mut self.width, 0.0, 100.0),
            ("crosshair_pip_height", &mut self.height, 0.0, 200.0),
            ("crosshair_pip_opacity", &mut self.opacity, 0.0, 1.0),
            ("crosshair_pip_outline_border", &mut self.outline, 0.0, 20.0),
            ("crosshair_pip_outline_gap", &mut self.outline_gap, 0.0, 20.0),
            ("crosshair_pip_outline_opacity", &mut self.outline_opacity, 0.0, 1.0),
            ("crosshair_dot_size", &mut self.dot_size, 0.0, 100.0),
            ("crosshair_dot_opacity", &mut self.dot_opacity, 0.0, 1.0),
            ("crosshair_dot_outline_border", &mut self.dot_outline, 0.0, 20.0),
            ("crosshair_dot_outline_gap", &mut self.dot_outline_gap, 0.0, 20.0),
            ("crosshair_dot_outline_opacity", &mut self.dot_outline_opacity, 0.0, 1.0),
        ]
    }

    /// Every number inside what the game can draw; not-a-number becomes the lower limit.
    pub fn clamped(mut self) -> Self {
        for (_, v, lo, hi) in self.numbers() {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        }
        self
    }

    fn values(&self) -> Vec<(String, String)> {
        let mut me = self.clone().clamped();
        let mut out: Vec<(String, String)> = me.numbers().into_iter().map(|(k, v, _, _)| (k.to_string(), v.to_string())).collect();
        for (i, c) in ["r", "g", "b"].iter().enumerate() {
            out.push((format!("crosshair_color_{c}"), self.color[i].to_string()));
            out.push((format!("crosshair_outline_color_{c}"), self.outline_color[i].to_string()));
        }
        out.push(("crosshair_pip_gap_static".into(), self.gap_static.to_string()));
        out.push(("crosshair_pip_gap_collapse".into(), self.gap_collapse.to_string()));
        // with the hero's own theme on, the game ignores the colours above
        out.push(("crosshair_themed".into(), "false".into()));
        out
    }

    /// A crosshair of Deadlock Mod Manager; what it does not have keeps the usual value.
    pub fn from_dmm(v: &Value) -> Option<Self> {
        let n = |k: &str| v[k].as_f64();
        let c = |k: &str| v["color"][k].as_u64().map(|x| x.min(255) as u8);
        Some(
            Self {
                gap: n("gap")?,
                width: n("width")?,
                height: n("height")?,
                opacity: n("pipOpacity")?,
                dot_opacity: n("dotOpacity")?,
                dot_outline_opacity: n("dotOutlineOpacity").unwrap_or(0.0),
                gap_static: v["pipGapStatic"].as_bool().unwrap_or(false),
                outline: if v["pipBorder"].as_bool().unwrap_or(false) { 1.0 } else { 0.0 },
                color: [c("r")?, c("g")?, c("b")?],
                ..Self::default()
            }
            .clamped(),
        )
    }
}

/// Splits KV3 text after its header into words, quoted strings and brackets. `None`: not text we understand.
fn tokens(text: &str) -> Option<Vec<Range<usize>>> {
    if !text.trim_start_matches('\u{feff}').trim_start().starts_with("<!-- kv3 encoding:text") {
        return None;
    }
    let b = text.as_bytes();
    let mut i = text.find("-->")? + 3;
    let mut out = Vec::new();
    while i < b.len() {
        let start = i;
        match b[i] {
            c if c.is_ascii_whitespace() || c == b',' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => i = text[i..].find('\n').map_or(b.len(), |n| i + n),
            b'/' if b.get(i + 1) == Some(&b'*') => i += text[i..].find("*/")? + 2,
            b'"' => {
                i += 1;
                while *b.get(i)? != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                out.push(start..i);
            }
            b'{' | b'}' | b'[' | b']' | b'=' => {
                i += 1;
                out.push(start..i);
            }
            _ => {
                while i < b.len() && !b[i].is_ascii_whitespace() && !b"{}[]=,\"".contains(&b[i]) {
                    i += 1;
                }
                out.push(start..i);
            }
        }
    }
    Some(out)
}

type Field = (String, Range<usize>, usize);

/// The fields of the object that opens at token `at`: name, the bytes of the value, the token where it starts.
/// Also returns the token of the closing bracket.
fn fields(text: &str, tok: &[Range<usize>], at: usize) -> Option<(Vec<Field>, usize)> {
    let word = |i: usize| tok.get(i).map(|r| &text[r.clone()]);
    if word(at)? != "{" {
        return None;
    }
    let mut out = Vec::new();
    let mut i = at + 1;
    loop {
        let name = word(i)?;
        if name == "}" {
            return Some((out, i));
        }
        if word(i + 1)? != "=" {
            return None;
        }
        let start = i + 2;
        let mut end = start;
        let mut depth = 0i32;
        loop {
            match word(end)? {
                "{" | "[" => depth += 1,
                "}" | "]" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            if depth < 0 {
                return None;
            }
            end += 1;
        }
        out.push((name.trim_matches('"').to_string(), tok[start].start..tok[end].end, start));
        i = end + 1;
    }
}

/// The fields of `base` and the byte where its closing bracket is.
fn base(text: &str) -> Option<(Vec<Field>, usize)> {
    let tok = tokens(text)?;
    let (top, _) = fields(text, &tok, 0)?;
    let at = top.iter().find(|f| f.0 == "base")?.2;
    let (list, close) = fields(text, &tok, at)?;
    Some((list, tok[close].start))
}

pub fn read(text: &str) -> Option<Crosshair> {
    let (list, _) = base(text)?;
    let get = |k: &str| list.iter().find(|f| f.0 == k).map(|f| text[f.1.clone()].trim_matches('"'));
    let mut c = Crosshair::default();
    for (k, v, _, _) in c.numbers() {
        if let Some(n) = get(k).and_then(|s| s.parse().ok()) {
            *v = n;
        }
    }
    for (i, l) in ["r", "g", "b"].iter().enumerate() {
        let byte = |k: String| get(&k).and_then(|s| s.parse::<f64>().ok()).map(|n| n.clamp(0.0, 255.0) as u8);
        c.color[i] = byte(format!("crosshair_color_{l}")).unwrap_or(c.color[i]);
        c.outline_color[i] = byte(format!("crosshair_outline_color_{l}")).unwrap_or(c.outline_color[i]);
    }
    c.gap_static = get("crosshair_pip_gap_static") == Some("true");
    c.gap_collapse = get("crosshair_pip_gap_collapse") == Some("true");
    Some(c.clamped())
}

/// `text` with the crosshair in it. `None` when the file is not what we expect: then it must stay as it is.
pub fn write(text: &str, c: &Crosshair) -> Option<String> {
    let (list, close) = base(text)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut added = String::new();
    for (k, v) in c.values() {
        match list.iter().find(|f| f.0 == k) {
            Some(f) => edits.push((f.1.clone(), format!("\"{v}\""))),
            None => added.push_str(&format!("\t\t{k} = \"{v}\"\n")),
        }
    }
    if !added.is_empty() {
        // before the line of the closing bracket, or before the bracket itself when it shares the line
        let line = text[..close].rfind('\n').map_or(0, |n| n + 1);
        if text[line..close].trim().is_empty() {
            edits.push((line..line, added));
        } else {
            edits.push((close..close, format!("\n{added}\t")));
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut out = text.to_string();
    for (r, s) in edits {
        out.replace_range(r, &s);
    }
    Some(out)
}

pub fn settings_path(game: &GameInstall) -> PathBuf {
    game.citadel_dir.join("cfg").join(FILE)
}

/// The copy Steam Cloud keeps for the account signed in to Steam now; without it Steam may bring the old
/// crosshair back.
pub fn cloud_copy() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let user: u32 = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam\ActiveProcess").ok()?.get_value("ActiveUser").ok()?;
        if user == 0 {
            return None;
        }
        return crate::steam::locate::steam_roots()
            .into_iter()
            .map(|r| r.join("userdata").join(user.to_string()).join(crate::steam::locate::DEADLOCK_APP_ID).join("remote").join("cfg").join(FILE))
            .find(|p| p.is_file());
    }
    #[cfg(not(windows))]
    None
}

pub fn load(path: &Path) -> Result<Option<Crosshair>, InstallError> {
    match std::fs::read_to_string(path) {
        Ok(t) => read(&t).map(Some).ok_or_else(unreadable),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn unreadable() -> InstallError {
    InstallError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, "crosshair_unreadable"))
}

const DMM_START: &str = "// === Deadlock Mod Manager - Crosshair Settings";
const DMM_END: &str = "// === End Crosshair Settings";

/// `autoexec.cfg` without the crosshair an older Deadlock Mod Manager left there: it could override ours.
/// Only the marked block is touched, and in it only the crosshair: other lines the player put there stay.
/// `None`: there is no such block, or it has no end.
fn without_dmm(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let (mut inside, mut found) = (false, false);
    for line in text.split_inclusive('\n') {
        let t = line.trim_start_matches('\u{feff}').trim();
        if !inside && t.starts_with(DMM_START) {
            (inside, found) = (true, true);
        } else if inside && t.starts_with(DMM_END) {
            inside = false;
        } else if !(inside && (t.is_empty() || t.starts_with("citadel_crosshair_") || t.starts_with("crosshair_"))) {
            out.push_str(line);
        }
    }
    (found && !inside).then_some(out)
}

/// `autoexec.cfg` still has the crosshair of Deadlock Mod Manager; `apply` takes it out.
pub fn dmm_leftover(game: &GameInstall) -> bool {
    std::fs::read_to_string(autoexec_path(game)).is_ok_and(|t| without_dmm(&t).is_some())
}

/// Writes the crosshair into the game's file and into the Steam Cloud copy as one undoable action.
pub fn apply(ctx: &Ctx, cloud: Option<&Path>, c: &Crosshair) -> Result<(), InstallError> {
    let batch = format!("crosshair-{}", stamp());
    let main = settings_path(ctx.game);
    let result = (|| {
        match std::fs::read_to_string(&main) {
            Ok(old) => {
                let new = write(&old, c).ok_or_else(unreadable)?;
                if new != old {
                    replace_journaled(ctx, &batch, &main, old.as_bytes(), new.as_bytes())?;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let new = write(EMPTY, c).ok_or_else(unreadable)?;
                if let Some(dir) = main.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                ctx.journal.record(&batch, Op::CreateFile { path: main.clone() })?;
                write_atomic(&main, new.as_bytes())?;
            }
            Err(e) => return Err(e.into()),
        }
        if let Some(p) = cloud {
            let old = std::fs::read_to_string(p)?;
            if let Some(new) = write(&old, c).filter(|n| *n != old) {
                replace_journaled(ctx, &batch, p, old.as_bytes(), new.as_bytes())?;
            }
        }
        // a file that is not text is not ours to judge: the crosshair is written all the same
        let autoexec = autoexec_path(ctx.game);
        if let Ok(old) = std::fs::read_to_string(&autoexec) {
            if let Some(new) = without_dmm(&old) {
                replace_journaled(ctx, &batch, &autoexec, old.as_bytes(), new.as_bytes())?;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::extract::Limits;
    use crate::install::journal::Journal;

    const REAL: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tbase = \n\t{\n\t\tcrosshair_pip_gap_static = \"false\"\n\t\tcrosshair_pip_width = \"2\"\n\t\tcrosshair_pip_gap = \"4\"\n\t\tcrosshair_color_r = \"255\"\n\t\tmouse_sensitivity = \"0.59999996\"\n\t}\n\theroes = \n\t{\n\t\thero_a = \n\t\t{\n\t\t\tcrosshair_pip_gap = \"9\"\n\t\t}\n\t}\n}";

    fn mine() -> Crosshair {
        Crosshair { gap: -7.0, width: 3.5, color: [1, 2, 3], gap_static: true, ..Default::default() }
    }

    #[test]
    fn changes_only_the_crosshair_of_base() {
        let out = write(REAL, &mine()).unwrap();
        assert_eq!(read(&out).unwrap(), mine());
        assert!(out.contains("\t\tcrosshair_pip_gap = \"-7\"\n"));
        assert!(out.contains("mouse_sensitivity = \"0.59999996\""));
        assert!(out.contains("\t\t\tcrosshair_pip_gap = \"9\""), "a hero's own settings stay");
        assert!(out.contains("crosshair_themed = \"false\""), "missing values are added");
        assert_eq!(write(&out, &mine()).unwrap(), out, "writing twice changes nothing");
    }

    #[test]
    fn compact_and_empty_files() {
        let c = "<!-- kv3 encoding:text:version{x} -->\r\n{ base = {} heroes = {} }";
        assert_eq!(read(&write(c, &mine()).unwrap()).unwrap(), mine());
        assert_eq!(read(&write(EMPTY, &mine()).unwrap()).unwrap(), mine());
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for bad in ["", "hello", "<!-- kv3 encoding:text:x -->\n{ base = {", "<!-- kv3 encoding:text:x -->\n{ other = {} }", "<!-- kv3 encoding:text:x -->\n{ base = { a \"b\" } }", "<!-- kv3 encoding:text:x -->\n{ base = \"q"] {
            assert!(write(bad, &mine()).is_none(), "{bad}");
        }
    }

    #[test]
    fn numbers_stay_in_range() {
        let c = Crosshair { opacity: 9.0, width: f64::NAN, ..Default::default() }.clamped();
        assert_eq!((c.opacity, c.width), (1.0, 0.0));
    }

    #[test]
    fn only_the_crosshair_of_dmm_leaves_autoexec() {
        let dmm = "// === Deadlock Mod Manager - Crosshair Settings (DO NOT EDIT) ===\r\ncitadel_crosshair_color_r \"255\"\r\ncitadel_crosshair_pip_gap \"-7\"\r\n// === End Crosshair Settings ===\r\n";
        assert_eq!(without_dmm(&format!("fps_max 0\r\n{dmm}bind x y\r\n")).unwrap(), "fps_max 0\r\nbind x y\r\n");
        assert_eq!(without_dmm(dmm.trim_end()).unwrap(), "");
        let mixed = dmm.replace("citadel_crosshair_color_r \"255\"", "fps_max 240");
        assert_eq!(without_dmm(&mixed).unwrap(), "fps_max 240\r\n", "the player's line inside the block stays");
        assert!(without_dmm("citadel_crosshair_pip_gap 3\n").is_none(), "the player's own crosshair commands stay");
        assert!(without_dmm(&dmm.replace("// === End", "// End")).is_none(), "a block without an end is left alone");
    }

    #[test]
    fn both_files_are_written_and_restored() {
        let tmp = tempfile::tempdir().unwrap();
        let citadel = tmp.path().join("game/citadel");
        std::fs::create_dir_all(citadel.join("cfg")).unwrap();
        std::fs::write(citadel.join("gameinfo.gi"), "x").unwrap();
        let game = crate::steam::locate::validate_game_dir(tmp.path()).unwrap();
        let cloud = tmp.path().join(FILE);
        let other = REAL.replace("0.59999996", "1.5");
        std::fs::write(settings_path(&game), REAL).unwrap();
        std::fs::write(&cloud, &other).unwrap();
        let old_exec = format!("fps_max 0\n{DMM_START} (DO NOT EDIT) ===\ncitadel_crosshair_pip_gap \"-7\"\n{DMM_END} ===\n");
        std::fs::write(autoexec_path(&game), &old_exec).unwrap();
        assert!(dmm_leftover(&game));
        let journal = Journal::open(tmp.path().join("j.jsonl"));
        let (staging, backups) = (tmp.path().join("s"), tmp.path().join("b"));
        let ctx = Ctx { game: &game, staging: &staging, backups: &backups, journal: &journal, limits: Limits::default() };
        apply(&ctx, Some(&cloud), &mine()).unwrap();
        assert_eq!(load(&settings_path(&game)).unwrap().unwrap(), mine());
        assert_eq!(load(&cloud).unwrap().unwrap(), mine());
        assert_eq!(std::fs::read_to_string(autoexec_path(&game)).unwrap(), "fps_max 0\n");
        assert!(!dmm_leftover(&game));
        let batch = journal.entries().unwrap()[0].batch.clone();
        journal.rollback_batch(&batch).unwrap();
        assert_eq!(std::fs::read_to_string(settings_path(&game)).unwrap(), REAL);
        assert_eq!(std::fs::read_to_string(&cloud).unwrap(), other, "each file gets its own backup back");
        assert_eq!(std::fs::read_to_string(autoexec_path(&game)).unwrap(), old_exec);
    }
}
