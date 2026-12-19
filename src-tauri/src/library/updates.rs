//! Deciding whether a newer file exists for an installed mod.
//!
//! GameBanana gives no reliable "version" for most mods and `_tsDateModified` changes on any edit,
//! so the decision rests on file ids (they only grow) with the version string and MD5 as support.
use crate::sources::ModFile;

/// Archive types the installer can open (also used to pick the file to update to).
pub fn installable(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".zip", ".7z", ".rar", ".vpk"].iter().any(|e| n.ends_with(e))
}

/// What we remember about the file that is installed.
pub struct InstalledFile<'a> {
    pub file_id: &'a str,
    pub version: Option<&'a str>,
    pub md5: Option<&'a str>,
}

fn numeric(id: &str) -> Option<u64> {
    id.parse().ok()
}

/// What the mod page offers instead of the installed file.
#[derive(Debug)]
pub struct Update<'a> {
    /// Files that can take the installed one's place, never empty.
    pub files: Vec<&'a ModFile>,
    /// The only file is safe to install without asking. Otherwise the person chooses: the files may be
    /// variants (colour, no sound, another language) and picking one for them would change the mod.
    pub sure: bool,
}

/// Variants of one release are uploaded together; a file this much later is a new upload.
const SAME_UPLOAD: i64 = 24 * 60 * 60;

/// What to update to, or `None` when the installed file is still the latest.
///
/// Flagged when:
/// - the installed file was removed from the mod page (the author replaced it), or
/// - the installed file id still exists but its MD5 changed (re-uploaded in place), or
/// - a file with a higher id exists AND the page version differs from the installed version, or
/// - a file was uploaded well after the installed one, even with the same version (never automatic).
///
/// A higher id alone is not enough: authors often add an alternative variant next to the main file.
pub fn find_update<'a>(
    installed: &InstalledFile,
    remote_version: Option<&str>,
    files: &'a [ModFile],
    installable: impl Fn(&str) -> bool,
) -> Option<Update<'a>> {
    let candidates: Vec<&ModFile> = files.iter().filter(|f| installable(&f.name)).collect();
    let choice = |files: Vec<&'a ModFile>| {
        let sure = files.len() == 1;
        (!files.is_empty()).then_some(Update { files, sure })
    };

    let Some(cur) = files.iter().find(|f| f.id == installed.file_id) else { return choice(candidates) };
    let md5_changed = matches!((installed.md5, cur.md5.as_deref()), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b));
    if md5_changed && installable(&cur.name) {
        return choice(vec![cur]);
    }
    let higher: Vec<&ModFile> = candidates
        .iter()
        .copied()
        .filter(|f| match (numeric(&f.id), numeric(installed.file_id)) {
            (Some(n), Some(i)) => n > i,
            _ => f.id != installed.file_id,
        })
        .collect();
    let later: Vec<&ModFile> = higher.iter().copied().filter(|f| f.added > cur.added + SAME_UPLOAD).collect();
    let version_differs = matches!((installed.version, remote_version), (Some(a), Some(b)) if a.trim() != b.trim());
    if version_differs {
        return choice(if later.is_empty() { higher } else { later });
    }
    choice(later).map(|u| Update { sure: false, ..u })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(id: &str, name: &str, md5: Option<&str>) -> ModFile {
        ModFile { id: id.into(), name: name.into(), size: 1, url: String::new(), md5: md5.map(str::to_string), av_clean: true, added: 0 }
    }
    fn ok(n: &str) -> bool {
        n.ends_with(".zip") || n.ends_with(".vpk") || n.ends_with(".rar") || n.ends_with(".7z")
    }
    fn inst<'a>(id: &'a str, v: Option<&'a str>, md5: Option<&'a str>) -> InstalledFile<'a> {
        InstalledFile { file_id: id, version: v, md5 }
    }

    #[test]
    fn same_file_means_no_update() {
        let files = [f("100", "a.zip", Some("aa"))];
        assert!(find_update(&inst("100", Some("1.0"), Some("aa")), Some("1.0"), &files, ok).is_none());
    }

    #[test]
    fn replaced_file_is_an_update() {
        let files = [f("200", "a_v2.zip", None)];
        assert_eq!(find_update(&inst("100", Some("1.0"), None), Some("2.0"), &files, ok).unwrap().files[0].id, "200");
    }

    #[test]
    fn new_file_next_to_old_needs_a_version_change() {
        let files = [f("100", "main.zip", None), f("200", "alt.zip", None)];
        // Alternative variant added, version unchanged: not an update.
        assert!(find_update(&inst("100", Some("1.0"), None), Some("1.0"), &files, ok).is_none());
        // Same layout but the author bumped the version: update to the newest file.
        assert_eq!(find_update(&inst("100", Some("1.0"), None), Some("1.1"), &files, ok).unwrap().files[0].id, "200");
        // Unknown versions are not enough evidence.
        assert!(find_update(&inst("100", None, None), None, &files, ok).is_none());
    }

    #[test]
    fn reuploaded_in_place_is_detected_by_md5() {
        let files = [f("100", "a.zip", Some("BB"))];
        assert_eq!(find_update(&inst("100", None, Some("aa")), None, &files, ok).unwrap().files[0].id, "100");
        // Case differences in hex are not a change.
        assert!(find_update(&inst("100", None, Some("bb")), None, &files, ok).is_none());
    }

    #[test]
    fn unsupported_files_are_never_offered() {
        let files = [f("200", "setup.exe", None)];
        assert!(find_update(&inst("100", None, None), None, &files, ok).is_none());
        assert!(find_update(&inst("100", None, None), None, &[], ok).is_none());
    }

    fn at(id: &str, day: i64) -> ModFile {
        ModFile { added: day * SAME_UPLOAD, ..f(id, "a.zip", None) }
    }

    #[test]
    fn a_later_upload_with_the_same_version_is_offered_but_not_automatic() {
        let files = [at("100", 1), at("101", 1), at("200", 18)];
        let u = find_update(&inst("100", Some("1"), None), Some("1"), &files, ok).unwrap();
        assert!(!u.sure);
        assert_eq!(u.files.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["200"]);
    }

    #[test]
    fn a_replaced_file_with_several_variants_asks_which_one() {
        let files = [at("200", 18), at("201", 18)];
        let u = find_update(&inst("100", Some("1.2"), None), Some("1.3"), &files, ok).unwrap();
        assert!(!u.sure && u.files.len() == 2);
    }

    #[test]
    fn a_new_version_does_not_offer_the_old_siblings() {
        let files = [at("100", 1), at("101", 1), at("200", 18)];
        let u = find_update(&inst("100", Some("1"), None), Some("2"), &files, ok).unwrap();
        assert!(u.sure && u.files[0].id == "200");
    }
}
