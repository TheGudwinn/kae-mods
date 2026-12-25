//! Append-only operation journal (JSON lines) with one-call rollback per batch.
//! File based on purpose: rollback must keep working even if the database is unavailable.
use sha2::{Digest, Sha256};
use super::error::InstallError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// A file we created; rollback deletes it.
    CreateFile { path: PathBuf },
    /// A directory we created; rollback removes it if empty.
    CreateDir { path: PathBuf },
    /// A file we overwrote; rollback copies `backup` back, unless the file was changed again since.
    ReplaceFile {
        path: PathBuf,
        backup: PathBuf,
        /// SHA-256 of what we wrote. Absent in journals of earlier versions.
        #[serde(default)]
        written: Option<String>,
    },
    /// A file we deleted (backup kept); rollback copies the backup back.
    DeleteFile { path: PathBuf, backup: PathBuf },
    /// A rename; rollback renames back.
    Rename { from: PathBuf, to: PathBuf },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub ts: i64,
    pub batch: String,
    pub op: Op,
    pub rolled_back: bool,
}

pub struct Journal {
    path: PathBuf,
}

fn jerr(e: impl std::fmt::Display) -> InstallError {
    InstallError::Journal(e.to_string())
}

impl Journal {
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn entries(&self) -> Result<Vec<Entry>, InstallError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(jerr)).collect()
    }

    fn write_all(&self, entries: &[Entry]) -> Result<(), InstallError> {
        let mut s = String::new();
        for e in entries {
            s.push_str(&serde_json::to_string(e).map_err(jerr)?);
            s.push('\n');
        }
        // Same crash-safe replace as every other file we own: temp file, flushed, then renamed.
        super::gameinfo::write_atomic(&self.path, s.as_bytes())?;
        Ok(())
    }

    /// Record an operation. Call this BEFORE performing a destructive step where possible.
    pub fn record(&self, batch: &str, op: Op) -> Result<Entry, InstallError> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut all = self.entries()?;
        let entry = Entry {
            id: all.last().map(|e| e.id + 1).unwrap_or(1),
            ts: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
            batch: batch.to_string(),
            op,
            rolled_back: false,
        };
        all.push(entry.clone());
        self.write_all(&all)?;
        Ok(entry)
    }

    /// False when a copy that undoing `batch` needs is no longer kept (see `backups`).
    pub fn undoable(&self, batch: &str) -> Result<bool, String> {
        Ok(copies_exist(&self.entries().map_err(|e| e.to_string())?, batch))
    }

    /// Undo every not-yet-rolled-back entry of `batch`, newest first. Returns how many were undone.
    pub fn rollback_batch(&self, batch: &str) -> Result<usize, InstallError> {
        let mut all = self.entries()?;
        // checked first, so a batch is never left half undone for the lack of a copy
        if !copies_exist(&all, batch) {
            return Err(InstallError::BackupGone);
        }
        let mut n = 0;
        for i in (0..all.len()).rev() {
            if all[i].batch != batch || all[i].rolled_back {
                continue;
            }
            undo(&all[i].op)?;
            all[i].rolled_back = true;
            n += 1;
            self.write_all(&all)?; // persist progress so a crash mid-rollback is resumable
        }
        Ok(n)
    }
}

fn copies_exist(entries: &[Entry], batch: &str) -> bool {
    entries.iter().filter(|e| e.batch == batch && !e.rolled_back).all(|e| match &e.op {
        Op::ReplaceFile { backup, .. } | Op::DeleteFile { backup, .. } => backup.is_file(),
        _ => true,
    })
}

fn undo(op: &Op) -> Result<(), InstallError> {
    match op {
        Op::CreateFile { path } => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
        Op::CreateDir { path } => {
            let _ = std::fs::remove_dir(path); // only succeeds when empty
            Ok(())
        }
        Op::ReplaceFile { path, backup, written } => {
            let old = std::fs::read(backup)?;
            let current = match std::fs::read(path) {
                Ok(c) => Some(c),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            };
            // A game update, the player or another manager may have rewritten the file after us: theirs stays.
            if current.as_deref().is_some_and(|c| c != old && !still_ours(path, c, written.as_deref())) {
                return Ok(());
            }
            super::gameinfo::write_atomic(path, &old)?;
            Ok(())
        }
        Op::DeleteFile { path, backup } => {
            if path.exists() {
                // another mod may have taken the name since
                if content_hash_of_file(path)? != content_hash_of_file(backup)? {
                    return Err(InstallError::AlreadyExists(path.clone()));
                }
                return Ok(());
            }
            back_folder(path)?;
            super::gameinfo::copy_atomic(backup, path)?;
            Ok(())
        }
        Op::Rename { from, to } => {
            if to.exists() {
                if from.exists() {
                    return Err(InstallError::AlreadyExists(from.clone()));
                }
                back_folder(from)?;
                std::fs::rename(to, from)?;
            }
            Ok(())
        }
    }
}

/// The second mods folder may have been taken away since: a file that goes back there brings it along.
fn back_folder(file: &Path) -> std::io::Result<()> {
    match file.parent() {
        Some(dir) if dir.ends_with(super::pak_order::EXTRA_FOLDER) => std::fs::create_dir_all(dir),
        _ => Ok(()),
    }
}

pub fn content_hash(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn content_hash_of_file(path: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn still_ours(path: &Path, current: &[u8], written: Option<&str>) -> bool {
    match written {
        Some(hash) => content_hash(current) == hash,
        // Old journals do not say what was written. The one known trap is a game update that put the stock
        // gameinfo.gi back: it has no addons line, so there is nothing of ours left to take out.
        None => !path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("gameinfo.gi")) || String::from_utf8_lossy(current).contains("citadel/addons"),
    }
}

pub fn ensure_within(root: &Path, p: &Path) -> Result<(), InstallError> {
    // our own second mods folder is part of `addons`, one file deep and nothing else
    let second = p.strip_prefix(root).ok().is_some_and(|rel| {
        let mut c = rel.components();
        c.next() == Some(std::path::Component::ParentDir)
            && c.next().is_some_and(|d| d.as_os_str() == super::pak_order::EXTRA_FOLDER)
            && matches!(c.next(), Some(std::path::Component::Normal(_)))
            && c.next().is_none()
    });
    if second && root.ends_with("addons") {
        return Ok(());
    }
    // Lexical check (files may not exist yet): no `..` components and must start with root.
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) || !p.starts_with(root) {
        return Err(InstallError::OutsideRoot(p.to_path_buf()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file replaced from `old` to `new`, journaled as one batch.
    fn replaced(name: &str, old: &str, new: &str, written: bool) -> (tempfile::TempDir, Journal, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (path, backup) = (dir.path().join(name), dir.path().join("backup"));
        std::fs::write(&path, new).unwrap();
        std::fs::write(&backup, old).unwrap();
        let journal = Journal::open(dir.path().join("journal.jsonl"));
        let written = written.then(|| content_hash(new.as_bytes()));
        journal.record("b", Op::ReplaceFile { path: path.clone(), backup, written }).unwrap();
        (dir, journal, path)
    }

    #[test]
    fn undo_restores_a_file_nobody_touched() {
        let (_dir, journal, path) = replaced("gameinfo.gi", "old", "Game citadel/addons", true);
        journal.rollback_batch("b").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "old");
    }

    #[test]
    fn undo_keeps_a_file_changed_since() {
        let (_dir, journal, path) = replaced("gameinfo.gi", "old", "Game citadel/addons", true);
        std::fs::write(&path, "new game patch").unwrap();
        assert_eq!(journal.rollback_batch("b").unwrap(), 1);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "new game patch");
    }

    #[test]
    fn an_old_journal_does_not_put_gameinfo_over_a_patched_one() {
        let (_dir, journal, path) = replaced("gameinfo.gi", "old", "Game citadel/addons", false);
        std::fs::write(&path, "stock file of the new patch").unwrap();
        journal.rollback_batch("b").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "stock file of the new patch");
    }

    #[test]
    fn a_deleted_file_is_not_restored_over_another_one() {
        let dir = tempfile::tempdir().unwrap();
        let (path, backup) = (dir.path().join("pak01_dir.vpk"), dir.path().join("backup"));
        std::fs::write(&backup, "first mod").unwrap();
        std::fs::write(&path, "second mod").unwrap();
        let journal = Journal::open(dir.path().join("journal.jsonl"));
        journal.record("b", Op::DeleteFile { path: path.clone(), backup }).unwrap();
        assert!(journal.rollback_batch("b").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second mod");
        std::fs::remove_file(&path).unwrap();
        journal.rollback_batch("b").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first mod");
    }
}
