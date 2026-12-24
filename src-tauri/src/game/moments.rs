//! Kills, deaths and assists of the player, read from the game log where the Kae Mods interface mod writes them.
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const TAG: &str = "[KaeMods] ";
/// More than this in one read means the log was not followed for a while; only its end matters then.
const MAX_READ: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Kill,
    Death,
    Assist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moment {
    pub kind: Kind,
    /// How many at once: two kills within one look of the mod come as one line.
    pub count: u32,
    /// Match clock as the game shows it.
    pub clock: String,
    /// Unix time in milliseconds.
    pub at: u64,
}

type Kda = (u32, u32, u32);

/// Turns log lines into moments. The mod sits in several panels, so the same change may come more than once.
#[derive(Debug, Default)]
pub struct Reader {
    /// The player's own name as the mod may write it, see [`marks`].
    me: Vec<u32>,
    kda: Option<Kda>,
    /// Kills and assists already told, in the numbers of the score.
    told: (u32, u32),
    /// Enemies whose killer is not known to be the player: time and clock.
    unsure: Vec<(u64, String)>,
    dead: bool,
}

/// The score in the card may be late by this much: it changes when the player opens the table.
const LATE: u64 = 90_000;

/// Every number the player's name may have: the feed shows names in capitals, the card as they are.
pub fn marks(name: &str) -> Vec<u32> {
    vec![mark(name), mark(&name.to_uppercase())]
}

/// The number the mod writes instead of a name (FNV-1a over UTF-16).
fn mark(name: &str) -> u32 {
    name.trim().encode_utf16().fold(0x811c_9dc5, |h, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193))
}

fn kda(s: &str) -> Option<Kda> {
    let mut n = s.split('/').map(|x| x.parse().ok());
    let out = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(out)
}

fn field<'a>(words: &[&'a str], key: &str) -> Option<&'a str> {
    words.iter().find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
}

impl Reader {
    pub fn new(me: Vec<u32>) -> Self {
        Self { me, ..Self::default() }
    }

    /// An enemy died: is it the player's kill or assist?
    fn enemy(&mut self, words: &[&str], clock: String, at: u64) -> Option<Moment> {
        let list = |key: &str| field(words, key).unwrap_or("").split(',').filter_map(|x| x.parse::<u32>().ok()).filter(|x| *x > 0).collect::<Vec<_>>();
        let mut names = list("m");
        names.extend(&self.me);
        let hero = list("mh");
        // heroes do not repeat within a team, so the hero is enough when the name is not known
        let own = |n: &str, h: &str| list(n).iter().any(|x| names.contains(x)) || list(h).iter().any(|x| hero.contains(x));
        let kind = if own("k", "kh") {
            self.told.0 += 1;
            Kind::Kill
        } else if own("a", "ah") {
            self.told.1 += 1;
            Kind::Assist
        } else {
            self.unsure.push((at, clock));
            return None;
        };
        Some(Moment { kind, count: 1, clock, at })
    }

    /// The score grew by more than was told: the rest happened when the last unclear enemies died.
    fn missed(&mut self, kind: Kind, n: u32, clock: &str, at: u64) -> Vec<Moment> {
        (0..n)
            .map(|_| match self.unsure.pop().filter(|(t, _)| at.saturating_sub(*t) <= LATE) {
                Some((at, clock)) => Moment { kind, count: 1, clock, at },
                None => Moment { kind, count: 1, clock: clock.to_string(), at },
            })
            .collect()
    }

    pub fn line(&mut self, line: &str) -> Vec<Moment> {
        // only lines of the script engine: chat is logged too and may contain any text
        let Some((head, rest)) = line.split_once(TAG) else { return vec![] };
        if !head.trim_end().ends_with("[PanoramaScript]") {
            return vec![];
        }
        let words: Vec<&str> = rest.split_whitespace().collect();
        let Some(at) = field(&words, "t").and_then(|t| t.parse().ok()) else { return vec![] };
        let clock = field(&words, "clock").unwrap_or("-").to_string();
        let moment = |kind, count| Moment { kind, count, clock: clock.clone(), at };
        match words.get(1).copied() {
            Some("kda") => {
                let Some(to) = words.get(4).and_then(|w| kda(w)) else { return vec![] };
                let from = words.get(2).and_then(|w| kda(w));
                // the first line of a match gives only the starting point
                let Some(from) = from else {
                    *self = Self { kda: Some(to), told: (to.0, to.2), ..Self::new(std::mem::take(&mut self.me)) };
                    return vec![];
                };
                if self.kda.is_none() {
                    self.told = (from.0 + self.told.0, from.2 + self.told.1);
                }
                self.kda = Some(to);
                // deaths come from the state of the hero: the counter is late
                let (kills, assists) = (to.0.saturating_sub(self.told.0), to.2.saturating_sub(self.told.1));
                self.told = (self.told.0.max(to.0), self.told.1.max(to.2));
                let mut out = self.missed(Kind::Kill, kills, &clock, at);
                out.extend(self.missed(Kind::Assist, assists, &clock, at));
                out.sort_by_key(|m| m.at);
                out
            }
            Some("enemy") => self.enemy(&words, clock, at).into_iter().collect(),
            Some("dead") if !self.dead => {
                self.dead = true;
                vec![moment(Kind::Death, 1)]
            }
            Some("alive") => {
                self.dead = false;
                vec![]
            }
            _ => vec![],
        }
    }
}

/// Follows the log while the game writes it. Starts at its end: old moments have no recording any more.
pub struct Follower {
    path: PathBuf,
    pos: Option<u64>,
    rest: Vec<u8>,
    reader: Reader,
}

impl Follower {
    pub fn new(path: PathBuf, me: Vec<u32>) -> Self {
        Self { path, pos: None, rest: Vec::new(), reader: Reader::new(me) }
    }

    /// New moments since the last call. A missing log is not an error: the game creates it when it starts.
    pub fn poll(&mut self) -> std::io::Result<Vec<Moment>> {
        let mut file = match std::fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.restart(0);
                return Ok(vec![]);
            }
            Err(e) => return Err(e),
        };
        let len = file.metadata()?.len();
        let Some(mut pos) = self.pos else {
            self.pos = Some(len);
            return Ok(vec![]);
        };
        if len < pos {
            // the game was started again and began a new log
            self.restart(0);
            pos = 0;
        }
        if len - pos > MAX_READ {
            pos = len - MAX_READ;
            self.rest.clear();
        }
        file.seek(SeekFrom::Start(pos))?;
        let read = file.take(len - pos).read_to_end(&mut self.rest)?;
        self.pos = Some(pos + read as u64);
        let Some(end) = self.rest.iter().rposition(|b| *b == b'\n') else { return Ok(vec![]) };
        let done: Vec<u8> = self.rest.drain(..=end).collect();
        Ok(String::from_utf8_lossy(&done).lines().flat_map(|l| self.reader.line(l)).collect())
    }

    fn restart(&mut self, pos: u64) {
        self.pos = Some(pos);
        self.rest.clear();
        self.reader = Reader::new(std::mem::take(&mut self.reader.me));
    }
}

/// Recorded before and after the moment, in milliseconds.
pub const BEFORE: u64 = 60_000;
pub const AFTER: u64 = 60_000;
/// Moments this close to one another share a clip: a triple kill is one video, not three.
const TOGETHER: u64 = 30_000;
/// A series longer than this goes on in the next clip, or the recording would take too much memory.
const SERIES: u64 = 120_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clip {
    pub moments: Vec<Moment>,
    /// When to save: the recorder keeps only what has already happened.
    pub save_at: u64,
}

impl Clip {
    /// Times of the first and the last moment.
    fn span(&self) -> (u64, u64) {
        (self.moments.first().map_or(0, |m| m.at), self.moments.last().map_or(0, |m| m.at))
    }

    fn joins(&self, other: &Clip) -> bool {
        let ((a, b), (c, d)) = (self.span(), other.span());
        c.saturating_sub(b).max(a.saturating_sub(d)) <= TOGETHER && b.max(d) - a.min(c) <= SERIES
    }
}

/// Clips that wait for their second minute to pass.
#[derive(Debug, Default)]
pub struct Plan {
    waiting: std::collections::VecDeque<Clip>,
    /// First and last moment of the clip saved last.
    saved: Option<(u64, u64)>,
}

/// How far the time is from a stretch of time.
fn apart(at: u64, (first, last): (u64, u64)) -> u64 {
    first.saturating_sub(at).max(at.saturating_sub(last))
}

impl Plan {
    pub fn add(&mut self, m: Moment) {
        // told late, and the clip that is already saved shows it
        if self.saved.is_some_and(|s| apart(m.at, s) <= TOGETHER) {
            return;
        }
        let mut new = Clip { save_at: m.at + AFTER, moments: vec![m] };
        // a late moment may join two clips into one
        while let Some(i) = self.waiting.iter().rposition(|c| c.joins(&new)) {
            let old = self.waiting.remove(i).expect("just found");
            new.save_at = new.save_at.max(old.save_at);
            new.moments.extend(old.moments);
            new.moments.sort_by_key(|m| m.at);
        }
        let at = self.waiting.partition_point(|c| c.save_at <= new.save_at);
        self.waiting.insert(at, new);
    }

    /// The next clip whose time has come.
    pub fn due(&mut self, now: u64) -> Option<Clip> {
        if self.waiting.front()?.save_at > now {
            return None;
        }
        let clip = self.waiting.pop_front()?;
        self.saved = Some(clip.span());
        Some(clip)
    }

    /// The earliest time the waiting clips still need from the recorder.
    pub fn from(&self) -> Option<u64> {
        self.waiting.iter().map(|c| c.span().0.saturating_sub(BEFORE)).min()
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Everything still waiting: the game was closed, there will be no second minute.
    pub fn rest(&mut self) -> Vec<Clip> {
        self.waiting.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // lines of a real practice match
    const LOG: &str = "\
12/23 19:04:33 [PanoramaScript] [KaeMods] CitadelHudPersonalBest loaded v3
12/23 19:04:40 [PanoramaScript] [KaeMods] CitadelHudPersonalBest start clock=0:00
12/23 19:04:40 [PanoramaScript] [KaeMods] CitadelHudPersonalBest kda none -> 0/0/0 clock=0:00 t=1798041880621
12/23 19:05:22 [PanoramaScript] [KaeMods] CitadelHudPersonalBest kda 0/0/0 -> 1/0/0 clock=0:33 t=1798041922368
12/23 19:05:22 [PanoramaScript] [KaeMods] CitadelHudPersonalBest feed clock=0:33 type=CitadelHudInfoFeed kinds=enemyDied,hasAssists killer=other victim=other assist=other t=1798041922374
12/23 19:05:36 [PanoramaScript] [KaeMods] CitadelHudPersonalBest dead clock=0:49 t=1798041936891
12/23 19:05:40 [PanoramaScript] [KaeMods] CitadelHudPersonalBest alive clock=0:51 t=1798041940371
";

    fn read(r: &mut Reader, s: &str) -> Vec<(Kind, u32)> {
        s.lines().flat_map(|l| r.line(l)).map(|m| (m.kind, m.count)).collect()
    }
    fn say(s: &str) -> String {
        format!("12/23 19:05:22 [PanoramaScript] [KaeMods] Host {s} clock=1:00 t=5\n")
    }

    #[test]
    fn a_real_match_gives_one_kill_and_one_death() {
        let mut r = Reader::default();
        let got: Vec<Moment> = LOG.lines().flat_map(|l| r.line(l)).collect();
        assert_eq!(got, vec![
            Moment { kind: Kind::Kill, count: 1, clock: "0:33".into(), at: 1798041922368 },
            Moment { kind: Kind::Death, count: 1, clock: "0:49".into(), at: 1798041936891 },
        ]);
    }

    #[test]
    fn repeats_from_other_panels_count_once() {
        let mut r = Reader::default();
        let kill = say("kda 0/0/0 -> 1/0/0");
        assert_eq!(read(&mut r, &(say("kda none -> 0/0/0") + &kill + &kill + &say("dead") + &say("dead"))), vec![(Kind::Kill, 1), (Kind::Death, 1)]);
        assert_eq!(read(&mut r, &(say("alive") + &say("kda 1/0/0 -> 3/1/1"))), vec![(Kind::Kill, 1), (Kind::Kill, 1), (Kind::Assist, 1)]);
        // a new match starts from nothing
        assert_eq!(read(&mut r, &(say("kda none -> 0/0/0") + &kill)), vec![(Kind::Kill, 1)]);
    }

    #[test]
    fn the_feed_tells_whose_kill_it_is_before_the_score_does() {
        let mut r = Reader::new(marks("Игрок"));
        let enemy = |k: u32, rest: &str, t: u64| format!("[PanoramaScript] [KaeMods] Host enemy clock=1:00 k={k} {rest} t={t}\n");
        let mut say = |s: String| s.lines().flat_map(|l| r.line(l)).map(|m| (m.kind, m.at)).collect::<Vec<_>>();
        assert_eq!(say(self::say("kda none -> 0/0/0")), vec![]);
        assert_eq!(say(enemy(mark(" Игрок "), "kh= a= ah= m=0 mh=5", 10_000)), vec![(Kind::Kill, 10_000)]);
        assert_eq!(say(enemy(mark("ИГРОК"), "kh= a= ah= m=0 mh=5", 15_000)), vec![(Kind::Kill, 15_000)]);
        // the name was changed: the hero is recognised
        assert_eq!(say(enemy(9, "kh=5 a= ah= m=0 mh=5", 20_000)), vec![(Kind::Kill, 20_000)]);
        assert_eq!(say(enemy(9, "kh=6 a= ah=4,5 m=0 mh=5", 30_000)), vec![(Kind::Assist, 30_000)]);
        assert_eq!(say(enemy(9, "kh= a= ah= m=0 mh=0", 40_000)), vec![]);
        // the late score adds only what was not told, at the time it really happened
        assert_eq!(say("[PanoramaScript] [KaeMods] Host kda 0/0/0 -> 4/0/1 clock=2:00 t=100000".into()), vec![(Kind::Kill, 40_000)]);
        assert_eq!(say("[PanoramaScript] [KaeMods] Host kda 4/0/1 -> 5/0/1 clock=2:00 t=300000".into()), vec![(Kind::Kill, 300_000)]);
    }

    #[test]
    fn a_kill_told_by_the_feed_is_not_told_again_by_the_score() {
        let mut r = Reader::new(vec![7]);
        let feed = "[PanoramaScript] [KaeMods] Host enemy clock=1:00 k=7 kh= a= ah= m=0 mh=0 t=10000\n";
        assert_eq!(read(&mut r, &(say("kda none -> 0/0/0") + feed)), vec![(Kind::Kill, 1)]);
        assert_eq!(read(&mut r, "[PanoramaScript] [KaeMods] Host kda 0/0/0 -> 1/0/0 clock=1:03 t=13000"), vec![]);
    }

    /// Shows what is found in a real log (KAE_LOG): `--ignored live_log --nocapture`.
    #[test]
    #[ignore]
    fn live_log() {
        let text = std::fs::read(std::env::var("KAE_LOG").unwrap()).unwrap();
        let mut r = Reader::new(marks(&crate::steam::locate::player_name().unwrap()));
        for m in String::from_utf8_lossy(&text).lines().flat_map(|l| r.line(l)) {
            println!("{:?} {} {}", m.kind, m.clock, m.at);
        }
    }

    #[test]
    fn chat_and_broken_lines_are_not_moments() {
        let mut r = Reader::default();
        for l in [
            "12/23 19:05:22 [Chat] someone: [KaeMods] Host kda 0/0/0 -> 9/0/0 clock=1:00 t=5",
            "12/23 19:05:22 [PanoramaScript] [KaeMods] Host kda 0/0/0 -> 9/0 clock=1:00 t=5",
            "12/23 19:05:22 [PanoramaScript] [KaeMods] Host dead",
            "12/23 19:05:22 [PanoramaScript] [KaeMods]",
        ] {
            assert_eq!(r.line(l), vec![], "{l}");
        }
    }

    #[test]
    fn the_log_is_followed_through_half_lines_and_a_restart_of_the_game() {
        let dir = std::env::temp_dir().join(format!("kae-moments-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("console.log");
        std::fs::write(&path, LOG).unwrap();
        let mut f = Follower::new(path.clone(), vec![]);
        assert_eq!(f.poll().unwrap(), vec![], "what was there before is not replayed");
        let add = |s: &str| std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(s.as_bytes()).unwrap();
        let kill = say("kda 1/0/0 -> 2/0/0");
        add(&kill[..50]);
        assert_eq!(f.poll().unwrap(), vec![]);
        add(&kill[50..]);
        assert_eq!(f.poll().unwrap().len(), 1);
        assert_eq!(f.poll().unwrap(), vec![]);
        std::fs::write(&path, say("dead")).unwrap();
        assert_eq!(f.poll().unwrap()[0].kind, Kind::Death);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(f.poll().unwrap(), vec![]);
        std::fs::write(&path, LOG).unwrap();
        assert_eq!(f.poll().unwrap().len(), 2, "a log that appears later is read from its start");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_clip_is_saved_a_minute_after_the_kill() {
        let kill = |at| Moment { kind: Kind::Kill, count: 1, clock: "1:00".into(), at };
        let mut p = Plan::default();
        assert_eq!(p.due(u64::MAX), None);
        p.add(kill(100_000));
        p.add(kill(130_001));
        assert_eq!(p.from(), Some(40_000));
        assert_eq!(p.due(159_999), None);
        assert_eq!(p.due(160_000).unwrap().moments, vec![kill(100_000)]);
        assert_eq!(p.due(190_000), None);
        assert_eq!(p.due(190_001).unwrap().moments, vec![kill(130_001)]);
        assert_eq!((p.due(u64::MAX), p.from()), (None, None));
    }

    #[test]
    fn a_series_is_one_clip() {
        let kill = |s: u64| Moment { kind: Kind::Kill, count: 1, clock: "1:00".into(), at: s * 1000 };
        // four kills of a real practice, 29 seconds from the first to the last
        let mut p = Plan::default();
        [100, 110, 121, 129].into_iter().for_each(|s| p.add(kill(s)));
        let clip = p.due(189_000).unwrap();
        assert_eq!((clip.moments.len(), p.len()), (4, 0));
        // told late: before the kills, among them, after them; the saved clip has it all
        [80, 115, 159].into_iter().for_each(|s| p.add(kill(s)));
        assert!(p.is_empty());
        // each within 30 seconds of the one before, in any order
        [200, 250, 225].into_iter().for_each(|s| p.add(kill(s)));
        assert_eq!(p.due(u64::MAX).unwrap().moments, [200, 225, 250].map(kill));
        assert!(p.is_empty());
        // an endless series is cut
        let mut p = Plan::default();
        (0..8).for_each(|n| p.add(kill(1000 + n * 25)));
        assert_eq!(p.due(u64::MAX).unwrap().moments.len(), 5);
        assert_eq!(p.due(u64::MAX).unwrap().moments.len(), 3);
    }
}
