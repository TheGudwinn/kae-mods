//! Other versions of an installed mod: files on its page, archived ones too, and the copies kept from past updates.
use super::store::Meta;
use super::updates::installable;
use crate::install::journal::{Entry, Op};
use crate::install::pak_order::slot_of;
use crate::sources::{ModDetails, ModFile};
use serde::Serialize;
use std::path::PathBuf;

/// The packages an update of a mod replaced, kept on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub batch: String,
    pub files: Vec<PathBuf>,
    pub size: u64,
    pub replaced_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Version {
    /// The file on the mod page; `None` when only the copy is left.
    pub file: Option<ModFile>,
    /// The action whose copies hold this version: it is installed from them, without a download.
    pub copy: Option<String>,
    pub version: Option<String>,
    pub size: u64,
    /// When the author uploaded it, or when the copy was put aside. Unix time, 0 when unknown.
    pub at: i64,
    pub archived: bool,
    pub current: bool,
}

/// The copies `batch` left behind, in load order. `None` when it was undone or any of them is gone.
pub fn copy_of(entries: &[Entry], batch: &str) -> Option<Copy> {
    let mut files = Vec::new();
    let mut replaced_at = 0;
    for e in entries.iter().filter(|e| e.batch == batch) {
        let Op::DeleteFile { path, backup } = &e.op else { continue };
        let name = path.file_name()?.to_string_lossy().into_owned();
        if e.rolled_back || !name.to_ascii_lowercase().contains(".vpk") {
            return None;
        }
        files.push((slot_of(&name), name, backup.clone()));
        replaced_at = e.ts;
    }
    files.sort();
    let mut size = 0;
    for (_, _, f) in &files {
        size += std::fs::metadata(f).ok().filter(|m| m.is_file())?.len();
    }
    (!files.is_empty()).then(|| Copy { batch: batch.into(), files: files.into_iter().map(|f| f.2).collect(), size, replaced_at })
}

/// Everything the mod can be switched to, the newest first. `kept` goes from the latest update back.
pub fn list(now: &Meta, page: Option<&ModDetails>, kept: &[(Copy, Meta)]) -> Vec<Version> {
    // an author may replace a file without giving it a new id: the checksum tells the two apart
    let same = |id: &Option<String>, md5: &Option<String>, other_id: &str, other_md5: &Option<String>| {
        id.as_deref() == Some(other_id) && !matches!((md5, other_md5), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b))
    };
    let mut out: Vec<Version> = Vec::new();
    if let Some(d) = page {
        let live = d.files.iter().map(|f| (f, false));
        for (f, archived) in live.chain(d.old_files.iter().map(|f| (f, true))).filter(|(f, _)| installable(&f.name)) {
            let current = same(&now.file_id, &now.file_md5, &f.id, &f.md5);
            out.push(Version { file: Some(f.clone()), copy: None, version: None, size: f.size, at: f.added, archived, current });
        }
    }
    let mut seen: Vec<&Meta> = vec![now];
    for (copy, meta) in kept {
        let Some(id) = &meta.file_id else { continue };
        if seen.iter().any(|s| same(&s.file_id, &s.file_md5, id, &meta.file_md5)) {
            continue;
        }
        seen.push(meta);
        match out.iter_mut().find(|v| v.file.as_ref().is_some_and(|f| same(&meta.file_id, &meta.file_md5, &f.id, &f.md5))) {
            Some(v) => {
                v.copy = Some(copy.batch.clone());
                v.version = meta.version.clone();
            }
            None => out.push(Version { file: None, copy: Some(copy.batch.clone()), version: meta.version.clone(), size: copy.size, at: copy.replaced_at, archived: false, current: false }),
        }
    }
    if let Some(v) = out.iter_mut().find(|v| v.current) {
        v.version = now.version.clone();
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::journal::Journal;

    fn file(id: &str, md5: &str, added: i64) -> ModFile {
        ModFile { id: id.into(), name: format!("{id}.zip"), size: 5, url: String::new(), md5: Some(md5.into()), av_clean: true, added }
    }
    fn meta(id: &str, md5: &str, version: &str) -> Meta {
        Meta { version: Some(version.into()), file_id: Some(id.into()), file_md5: Some(md5.into()), game_build: None }
    }
    fn copy(batch: &str, at: i64) -> Copy {
        Copy { batch: batch.into(), files: vec!["x".into()], size: 9, replaced_at: at }
    }
    fn page(files: Vec<ModFile>, old: Vec<ModFile>) -> ModDetails {
        let mut d: ModDetails = serde_json::from_value(serde_json::json!({
            "summary": { "source": "gamebanana", "id": "1", "name": "m", "author": null, "category": null, "thumbnail": null, "version": "3", "likes": 0, "views": 0, "updated_at": 0, "page_url": "" },
            "description_html": null, "downloads": null, "images": [], "files": [], "cached_at": null
        }))
        .unwrap();
        (d.files, d.old_files) = (files, old);
        d
    }

    #[test]
    fn page_files_and_copies_become_one_list() {
        let d = page(vec![file("30", "c", 300)], vec![file("20", "b", 200), file("10", "a", 100)]);
        // 20 is on the page and here; 5 is only here; the second copy of 5 adds nothing
        let kept = [(copy("u3", 310), meta("20", "b", "2")), (copy("u2", 210), meta("5", "z", "0.5")), (copy("u1", 50), meta("5", "z", "0.5"))];
        let got: Vec<_> = list(&meta("30", "c", "3"), Some(&d), &kept)
            .into_iter()
            .map(|v| (v.file.map(|f| f.id), v.copy, v.version, v.archived, v.current))
            .collect();
        let s = |x: &str| Some(x.to_string());
        assert_eq!(got, [
            (s("30"), None, s("3"), false, true),
            (None, s("u2"), s("0.5"), false, false),
            (s("20"), s("u3"), s("2"), true, false),
            (s("10"), None, None, true, false),
        ]);
    }

    #[test]
    fn a_file_replaced_under_the_same_id_is_another_version() {
        let d = page(vec![file("30", "new", 300)], vec![]);
        let v = list(&meta("30", "new", "3"), Some(&d), &[(copy("u1", 10), meta("30", "old", "3"))]);
        assert_eq!(v.iter().map(|v| (v.file.is_some(), v.current)).collect::<Vec<_>>(), [(true, true), (false, false)]);
    }

    #[test]
    fn without_the_page_the_copies_are_still_offered() {
        let v = list(&meta("30", "c", "3"), None, &[(copy("u1", 10), meta("20", "b", "2"))]);
        assert_eq!((v.len(), v[0].copy.as_deref()), (1, Some("u1")));
    }

    #[test]
    fn a_copy_counts_only_whole_and_in_load_order() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("j.jsonl"));
        let add = |batch: &str, name: &str| {
            let backup = dir.path().join(format!("{batch}_{name}"));
            std::fs::write(&backup, b"123").unwrap();
            journal.record(batch, Op::DeleteFile { path: dir.path().join(name), backup: backup.clone() }).unwrap();
            backup
        };
        let (b, a) = (add("u1", "pak11_dir.vpk"), add("u1", "pak09_dir.vpk.disabled"));
        let got = copy_of(&journal.entries().unwrap(), "u1").unwrap();
        assert_eq!((got.files, got.size), (vec![a, b.clone()], 6));
        std::fs::remove_file(b).unwrap();
        assert_eq!(copy_of(&journal.entries().unwrap(), "u1"), None);
        assert_eq!(copy_of(&journal.entries().unwrap(), "u2"), None);
    }
}
