//! Limits on the copies of removed and replaced mods that are kept for "Undo".
//!
//! Actions are undone strictly one by one, newest first, so the copies are kept the same way: from the newest
//! action back, until the age or the size limit is reached. A copy behind that point could never be restored.
//! Small text files (gameinfo.gi) are not touched: they hold the player's original settings and take no room.
use super::error::InstallError;
use super::journal::{Journal, Op};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const MAX_AGE_SECS: i64 = 14 * 24 * 60 * 60;
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Trimmed {
    pub files: usize,
    pub bytes: u64,
}

fn is_mod_copy(name: &str) -> bool {
    name.to_ascii_lowercase().contains(".vpk")
}

/// Seconds from the nanosecond stamp in names like `update-1-1795293258431468300_pak08_dir.vpk`.
fn stamp_secs(name: &str) -> Option<i64> {
    let batch = name.split('_').next()?;
    let digits = batch.rsplit('-').next().filter(|d| d.len() == 19)?;
    digits.parse::<i64>().ok().map(|ns| ns / 1_000_000_000)
}

/// Deletes the copies that no longer fit. The newest action keeps its copies whatever their size, unless they are
/// too old. When the journal cannot be read nothing is deleted.
pub fn trim(dir: &Path, journal: &Journal, now: i64, max_age: i64, max_bytes: u64) -> Result<Trimmed, InstallError> {
    let entries = journal.entries()?;
    let mut sizes: HashMap<String, u64> = HashMap::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (Ok(name), Ok(meta)) = (e.file_name().into_string(), e.metadata()) else { continue };
        if meta.is_file() && is_mod_copy(&name) {
            sizes.insert(name, meta.len());
        }
    }

    // the copies of each action that can still be undone, newest action first
    let mut batches: Vec<(&str, i64, Vec<String>)> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    for e in entries.iter().rev() {
        let (Op::ReplaceFile { backup, .. } | Op::DeleteFile { backup, .. }) = &e.op else { continue };
        let Some(name) = backup.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if !sizes.contains_key(&name) {
            continue;
        }
        known.insert(name.clone());
        if e.rolled_back {
            continue; // already put back: the copy has done its job
        }
        match batches.iter_mut().find(|b| b.0 == e.batch) {
            Some(b) => b.2.push(name),
            None => batches.push((&e.batch, e.ts, vec![name])),
        }
    }

    let mut keep: HashSet<String> = HashSet::new();
    let mut total = 0;
    for (i, (_, ts, names)) in batches.into_iter().enumerate() {
        total += names.iter().map(|n| sizes[n]).sum::<u64>();
        if now - ts > max_age || (i > 0 && total > max_bytes) {
            break;
        }
        keep.extend(names);
    }

    let mut out = Trimmed::default();
    for (name, size) in &sizes {
        // a copy the journal does not know is judged by the time in its name, and stays when there is none
        let stale = if known.contains(name) { !keep.contains(name) } else { stamp_secs(name).is_some_and(|ts| now - ts > max_age) };
        if stale && std::fs::remove_file(dir.join(name)).is_ok() {
            out.files += 1;
            out.bytes += size;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const DAY: i64 = 24 * 60 * 60;

    struct Bed {
        dir: tempfile::TempDir,
        journal: Journal,
        now: i64,
    }

    impl Bed {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join("b")).unwrap();
            let journal = Journal::open(dir.path().join("journal.jsonl"));
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
            Self { dir, journal, now }
        }
        fn backups(&self) -> PathBuf {
            self.dir.path().join("b")
        }
        /// A mod file that was deleted by `batch`, with a copy of `size` bytes.
        fn deleted(&self, batch: &str, file: &str, size: usize) -> PathBuf {
            let backup = self.backups().join(format!("{batch}_{file}"));
            std::fs::write(&backup, vec![7; size]).unwrap();
            let path = self.dir.path().join(file);
            self.journal.record(batch, Op::DeleteFile { path: path.clone(), backup }).unwrap();
            path
        }
        fn left(&self) -> Vec<String> {
            let mut v: Vec<_> = std::fs::read_dir(self.backups()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        }
    }

    #[test]
    fn the_oldest_actions_lose_their_copies_first_and_whole() {
        let bed = Bed::new();
        bed.deleted("update-1-1", "a.vpk", 10);
        bed.deleted("update-2-2", "b.vpk", 60);
        bed.deleted("update-2-2", "c.vpk", 60);
        bed.deleted("update-3-3", "d.vpk", 50);
        let out = trim(&bed.backups(), &bed.journal, bed.now, 14 * DAY, 100).unwrap();
        // 2 does not fit; 1 would, but it can only be undone after 2
        assert_eq!(out, Trimmed { files: 3, bytes: 130 });
        assert_eq!(bed.left(), ["update-3-3_d.vpk"]);
    }

    #[test]
    fn the_last_action_stays_undoable_however_big_until_it_is_too_old() {
        let bed = Bed::new();
        let path = bed.deleted("uninstall-1-1", "a.vpk", 500);
        assert_eq!(trim(&bed.backups(), &bed.journal, bed.now, 14 * DAY, 100).unwrap().files, 0);
        assert_eq!(bed.journal.undoable("uninstall-1-1"), Ok(true));
        assert_eq!(trim(&bed.backups(), &bed.journal, bed.now + 15 * DAY, 14 * DAY, 1000).unwrap().files, 1);
        assert_eq!(bed.journal.undoable("uninstall-1-1"), Ok(false));
        assert!(matches!(bed.journal.rollback_batch("uninstall-1-1"), Err(InstallError::BackupGone)));
        assert!(!path.exists());
    }

    #[test]
    fn copies_already_put_back_go_and_gameinfo_stays() {
        let bed = Bed::new();
        let path = bed.deleted("uninstall-1-1", "a.vpk", 10);
        bed.deleted("fix-gameinfo-1", "gameinfo.gi", 10);
        bed.journal.rollback_batch("uninstall-1-1").unwrap();
        trim(&bed.backups(), &bed.journal, bed.now + 100 * DAY, 14 * DAY, 1000).unwrap();
        assert_eq!(bed.left(), ["fix-gameinfo-1_gameinfo.gi"]);
        assert!(path.exists(), "the restored mod itself is not a copy");
    }

    #[test]
    fn unknown_copies_go_by_the_time_in_their_name() {
        let bed = Bed::new();
        let old = format!("update-1-{}_a.vpk", (bed.now - 20 * DAY) as i128 * 1_000_000_000);
        let new = format!("update-1-{}_a.vpk", (bed.now - DAY) as i128 * 1_000_000_000);
        for n in [&old, &new, &"mine.vpk".to_string()] {
            std::fs::write(bed.backups().join(n), "x").unwrap();
        }
        trim(&bed.backups(), &bed.journal, bed.now, 14 * DAY, 0).unwrap();
        assert_eq!(bed.left(), ["mine.vpk".to_string(), new]);
    }

    #[test]
    fn a_broken_journal_deletes_nothing() {
        let bed = Bed::new();
        bed.deleted("update-1-1", "a.vpk", 10);
        std::fs::write(bed.dir.path().join("journal.jsonl"), "not json\n").unwrap();
        assert!(trim(&bed.backups(), &bed.journal, bed.now + 100 * DAY, 14 * DAY, 0).is_err());
        assert_eq!(bed.left().len(), 1);
    }

    /// `KAE_BACKUPS_TEST_DIR` is a copy of an app folder (`journal.jsonl` and `backups`): prints what would stay.
    #[test]
    #[ignore]
    fn trims_the_folder_in_test_dir() {
        let dir = PathBuf::from(std::env::var("KAE_BACKUPS_TEST_DIR").unwrap());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        println!("{:?}", trim(&dir.join("backups"), &Journal::open(dir.join("journal.jsonl")), now, MAX_AGE_SECS, MAX_BYTES).unwrap());
    }
}
