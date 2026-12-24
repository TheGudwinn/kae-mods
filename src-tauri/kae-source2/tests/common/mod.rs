//! Builds small game files byte by byte, so that the tests need no game.
#![allow(dead_code)]
use source2_model::kv3::KvValue::{self, *};
use std::path::{Path, PathBuf};

const TRAILER: u32 = 0xffee_dd00;

fn align(b: &mut Vec<u8>, to: usize) {
    b.resize(b.len().next_multiple_of(to), 0);
}

#[derive(Default)]
struct Writer {
    by1: Vec<u8>,
    by4: Vec<u8>,
    by8: Vec<u8>,
    types: Vec<u8>,
    strings: Vec<u8>,
    count: u32,
    blobs: Vec<Vec<u8>>,
}

impl Writer {
    fn string(&mut self, s: &str) {
        self.strings.extend(s.bytes().chain([0]));
        self.by4.extend(self.count.to_le_bytes());
        self.count += 1;
    }

    fn value(&mut self, v: &KvValue) {
        let kind = match v {
            Null => 1,
            Bool(b) => 14 - *b as u8,
            Int(_) => 3,
            UInt(_) => 4,
            Float(_) => 5,
            String(_) => 6,
            Binary(_) => 7,
            Array(_) => 8,
            Object(_) => 9,
        };
        self.types.push(kind);
        self.body(v);
    }

    fn body(&mut self, v: &KvValue) {
        match v {
            Null | Bool(_) => {}
            Int(v) => self.by8.extend(v.to_le_bytes()),
            UInt(v) => self.by8.extend(v.to_le_bytes()),
            Float(v) => self.by8.extend(v.to_le_bytes()),
            String(s) => self.string(s),
            Binary(b) => self.blobs.push(b.clone()),
            Array(a) => {
                self.by4.extend((a.len() as u32).to_le_bytes());
                a.iter().for_each(|v| self.value(v));
            }
            Object(o) => {
                self.by4.extend((o.len() as u32).to_le_bytes());
                for (k, v) in o {
                    // the type goes before the name, what the value holds after it
                    let types = self.types.len();
                    let mut one = Writer { count: self.count + 1, ..Default::default() };
                    one.value(v);
                    self.string(k);
                    self.by1.extend(one.by1);
                    self.by4.extend(one.by4);
                    self.by8.extend(one.by8);
                    self.strings.extend(one.strings);
                    self.blobs.extend(one.blobs);
                    self.count = one.count;
                    self.types.splice(types.., one.types);
                }
            }
        }
    }
}

/// Header and buffer of a KV3 block of version 4, not compressed. `types` counts the strings too.
pub fn kv3_v4(by1: &[u8], by2: &[u8], by4: &[u8], by8: &[u8], strings: &[u8], types: &[u8], blobs: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = by1.to_vec();
    if !by2.is_empty() {
        align(&mut buf, 2);
        buf.extend(by2);
    }
    align(&mut buf, 4);
    buf.extend(by4);
    if !by8.is_empty() {
        align(&mut buf, 8);
        buf.extend(by8);
    }
    align(&mut buf, 8);
    buf.extend(strings);
    buf.extend(types);
    blobs.iter().for_each(|b| buf.extend((b.len() as u32).to_le_bytes()));
    buf.extend(TRAILER.to_le_bytes());

    let mut out = 0x4b56_3304u32.to_le_bytes().to_vec();
    out.extend([0x11; 16]);
    let blob_bytes: usize = blobs.iter().map(Vec::len).sum();
    let numbers = [0, 0, by1.len(), by4.len() / 4, by8.len() / 8, strings.len() + types.len(), 0, buf.len(), buf.len(), blobs.len(), blob_bytes, by2.len() / 2, 0];
    numbers.iter().for_each(|n| out.extend((*n as u32).to_le_bytes()));
    out.extend(buf);
    if !blobs.is_empty() {
        blobs.iter().for_each(|b| out.extend(b));
        out.extend(TRAILER.to_le_bytes());
    }
    out
}

pub fn kv3(v: &KvValue) -> Vec<u8> {
    let mut w = Writer::default();
    w.value(v);
    let by4 = [&w.count.to_le_bytes()[..], &w.by4].concat();
    kv3_v4(&w.by1, &[], &by4, &w.by8, &w.strings, &w.types, &w.blobs)
}

pub fn object<const N: usize>(fields: [(&str, KvValue); N]) -> KvValue {
    Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

pub fn text(s: &str) -> KvValue {
    String(s.into())
}

pub fn floats(v: &[f32]) -> KvValue {
    Array(v.iter().map(|v| Float(*v as f64)).collect())
}

pub fn resource(blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0, 12, 0, 1, 0];
    out.extend(8u32.to_le_bytes());
    out.extend((blocks.len() as u32).to_le_bytes());
    let mut at = 16 + blocks.len() * 12;
    for (i, (name, data)) in blocks.iter().enumerate() {
        at = at.next_multiple_of(16);
        out.extend(name.bytes());
        out.extend(((at - (16 + i * 12 + 4)) as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        at += data.len();
    }
    for (_, data) in blocks {
        align(&mut out, 16);
        out.extend(data);
    }
    out
}

/// A VPK of version 1 with everything in one file. Paths look like `folder/name.ext`.
pub fn vpk(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (mut tree, mut data) = (vec![], vec![]);
    for (path, bytes) in files {
        let (folder, file) = path.rsplit_once('/').unwrap();
        let (name, ext) = file.rsplit_once('.').unwrap();
        for word in [ext, folder, name] {
            tree.extend(word.bytes().chain([0]));
        }
        tree.extend([0, 0, 0, 0, 0, 0, 0xff, 0x7f]);
        tree.extend((data.len() as u32).to_le_bytes());
        tree.extend((bytes.len() as u32).to_le_bytes());
        tree.extend([0xff, 0xff, 0, 0]);
        data.extend(bytes);
    }
    tree.push(0);
    [&0x55aa_1234u32.to_le_bytes()[..], &1u32.to_le_bytes(), &(tree.len() as u32).to_le_bytes(), &tree, &data].concat()
}

/// A file that goes away with the value.
pub struct Temp(pub PathBuf);

impl Temp {
    pub fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("kae-source2-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// Damages of every kind: cut at each place, and bytes replaced here and there.
pub fn damaged(bytes: &[u8], cuts: usize, changes: usize) -> impl Iterator<Item = Vec<u8>> + '_ {
    let step = (bytes.len() / cuts.max(1)).max(1);
    let cut = (0..bytes.len()).step_by(step).map(|n| bytes[..n].to_vec());
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let changed = (0..changes).map(move |i| {
        let mut b = bytes.to_vec();
        // the beginning holds the sizes, so it gets its share
        let area = if i % 2 == 0 { b.len() } else { b.len().min(256) };
        for _ in 0..1 + next() % 4 {
            let at = next() % area;
            b[at] = [0, 1, 0x7f, 0x80, 0xff, next() as u8][next() % 6];
        }
        b
    });
    cut.chain(changed)
}
