//! Valve's archive: a `_dir.vpk` with the list of files and, for big ones, numbered neighbours with the data.
use crate::bytes::{size_at, slice, u16_at, u32_at};
use crate::error::{Result, Source2Error};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

const SIGNATURE: u32 = 0x55aa_1234;
/// The archive number that means "in this very file".
const IN_DIR: u16 = 0x7fff;
const RECORD: usize = 18;

#[derive(Debug)]
struct Entry {
    name: String,
    preload: Box<[u8]>,
    archive: u16,
    offset: u32,
    length: u32,
}

#[derive(Debug)]
pub struct VpkArchive {
    path: PathBuf,
    entries: Vec<Entry>,
    /// Lower-case path with `/` to the first entry of that name.
    index: HashMap<String, usize>,
    /// Where the data kept in the file itself starts and how much of it there is.
    own_data: (u64, u64),
    fallbacks: Vec<Arc<VpkArchive>>,
}

fn damaged(m: impl Into<String>) -> Source2Error {
    Source2Error::Vpk(m.into())
}

/// How a path is looked up, whatever its case and slashes.
fn key(path: &str) -> Cow<'_, str> {
    if path.bytes().any(|b| b.is_ascii_uppercase() || b == b'\\') {
        Cow::Owned(path.replace('\\', "/").to_ascii_lowercase())
    } else {
        Cow::Borrowed(path)
    }
}

impl VpkArchive {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let total = file.metadata()?.len();
        let mut head = Vec::with_capacity(28);
        (&mut file).take(28).read_to_end(&mut head)?;
        if u32_at(&head, 0) != Some(SIGNATURE) {
            return Err(damaged("not a VPK file"));
        }
        let version = u32_at(&head, 4).ok_or_else(|| damaged("cut header"))?;
        let head_len: u64 = match version {
            1 => 12,
            2 => 28,
            v => return Err(damaged(format!("version {v}"))),
        };
        let tree_len = u32_at(&head, 8).ok_or_else(|| damaged("cut header"))? as u64;
        let data_start = head_len + tree_len;
        if data_start > total {
            return Err(damaged("the file list is cut"));
        }
        let data_len = match version {
            2 => u32_at(&head, 12).ok_or_else(|| damaged("cut header"))? as u64,
            _ => total - data_start,
        };
        file.seek(SeekFrom::Start(head_len))?;
        let mut tree = vec![0; tree_len as usize];
        file.read_exact(&mut tree)?;
        let entries = read_tree(&tree)?;
        let mut index = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            index.entry(key(&e.name).into_owned()).or_insert(i);
        }
        Ok(Self { path: path.to_path_buf(), entries, index, own_data: (data_start, data_len), fallbacks: vec![] })
    }

    /// Archives to look in, in this order, for files this one does not have.
    pub fn with_fallbacks(mut self, fallbacks: Vec<Arc<VpkArchive>>) -> Self {
        self.fallbacks = fallbacks;
        self
    }

    /// The archive's own files, in the order they are listed in it.
    pub fn list_entries(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// Whether the archive itself has the file; the fallbacks do not count.
    pub fn contains_entry(&self, path: &str) -> bool {
        self.index.contains_key(&*key(path))
    }

    /// The file's bytes. A file that is here but damaged is an error, the fallbacks are not asked then.
    pub fn extract_entry(&self, path: &str) -> Result<Vec<u8>> {
        self.find(&key(path)).unwrap_or_else(|| Err(Source2Error::NotFound(path.into())))
    }

    fn find(&self, key: &str) -> Option<Result<Vec<u8>>> {
        match self.index.get(key) {
            Some(i) => Some(self.read(&self.entries[*i])),
            None => self.fallbacks.iter().find_map(|f| f.find(key)),
        }
    }

    fn read(&self, e: &Entry) -> Result<Vec<u8>> {
        if e.length == 0 {
            return Ok(e.preload.to_vec());
        }
        let (offset, length) = (e.offset as u64, e.length as u64);
        let (mut file, start) = if e.archive == IN_DIR {
            if offset + length > self.own_data.1 {
                return Err(damaged(format!("{} leaves the data section", e.name)));
            }
            (File::open(&self.path)?, self.own_data.0 + offset)
        } else {
            (File::open(self.part(e.archive)?)?, offset)
        };
        if start + length > file.metadata()?.len() {
            return Err(damaged(format!("{} leaves the file", e.name)));
        }
        file.seek(SeekFrom::Start(start))?;
        let mut out = Vec::with_capacity(e.preload.len() + length as usize);
        out.extend_from_slice(&e.preload);
        if file.take(length).read_to_end(&mut out)? as u64 != length {
            return Err(damaged(format!("{} is cut", e.name)));
        }
        Ok(out)
    }

    /// `pak01_dir.vpk` keeps its data in `pak01_000.vpk` and so on.
    fn part(&self, number: u16) -> Result<PathBuf> {
        let name = self.path.file_name().and_then(|n| n.to_str()).ok_or_else(|| damaged("unreadable file name"))?;
        let stem = name.to_ascii_lowercase().rfind(".vpk").map_or(name, |at| &name[..at]);
        let stem = stem.strip_suffix("_dir").unwrap_or(stem);
        Ok(self.path.with_file_name(format!("{stem}_{number:03}.vpk")))
    }
}

/// Extension, folder, name: three nested lists, each ended by an empty string.
fn read_tree(tree: &[u8]) -> Result<Vec<Entry>> {
    let mut at = 0;
    let word = |at: &mut usize| -> Result<Cow<'_, str>> {
        let rest = &tree[(*at).min(tree.len())..];
        let len = rest.iter().position(|b| *b == 0).ok_or_else(|| damaged("the file list is cut"))?;
        *at += len + 1;
        Ok(String::from_utf8_lossy(&rest[..len]))
    };
    let mut entries = vec![];
    loop {
        let ext = word(&mut at)?;
        if ext.is_empty() {
            return Ok(entries);
        }
        loop {
            let folder = word(&mut at)?;
            if folder.is_empty() {
                break;
            }
            loop {
                let name = word(&mut at)?;
                if name.is_empty() {
                    break;
                }
                let read = || {
                    let preload = u16_at(tree, at + 4)? as usize;
                    let entry = Entry {
                        name: full_name(&folder, &name, &ext),
                        preload: slice(tree, at + RECORD, preload)?.into(),
                        archive: u16_at(tree, at + 6)?,
                        offset: u32_at(tree, at + 8)?,
                        length: size_at(tree, at + 12)? as u32,
                    };
                    Some((entry, RECORD + preload))
                };
                let (entry, len) = read().ok_or_else(|| damaged("the file list is cut"))?;
                at += len;
                entries.push(entry);
            }
        }
    }
}

fn full_name(folder: &str, name: &str, ext: &str) -> String {
    let mut s = String::with_capacity(folder.len() + name.len() + ext.len() + 2);
    if folder != " " {
        s.push_str(folder);
        s.push('/');
    }
    if name != " " {
        s.push_str(name);
    }
    if ext != " " {
        s.push('.');
        s.push_str(ext);
    }
    s
}
