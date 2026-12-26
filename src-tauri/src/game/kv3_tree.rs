//! A whole binary KV3 v5 document as a tree that can be changed and written again: panel layouts and lists of sound
//! events, where pieces are added and not just numbers changed. Every value keeps the type code it was written
//! with, so a document that was not touched comes back with the same content.
//!
//! Layout of the file: a 120-byte header, then two buffers. The first holds the strings and the numbers of the
//! "auxiliary" arrays; the second the sizes of the objects, four lanes of values (1, 2, 4 and 8 bytes) and the types.
use super::resource::{pack, unpack, LZ4};

const MAGIC: [u8; 4] = [5, 0x33, 0x56, 0x4b];
const HEAD: usize = 120;
/// Ends the second buffer.
const TAIL: [u8; 4] = [0x00, 0xdd, 0xee, 0xff];
/// The key-value format all of the game's documents name.
const FORMAT: [u8; 16] = [0x7c, 0x16, 0x12, 0x74, 0xe9, 0x06, 0x98, 0x46, 0xaf, 0xf2, 0xe6, 0x3e, 0xb5, 0x90, 0x37, 0xe7];
const MAX_BUFFER: usize = 64 << 20;
const MAX_DEPTH: usize = 200;

const F64: u8 = 5;
const TEXT: u8 = 6;
const LIST: u8 = 8;
const MAP: u8 = 9;
const SAME: u8 = 10;
const I32: u8 = 11;
const U32: u8 = 12;
const SAME_SHORT: u8 = 24;
const SAME_AUX: u8 = 25;

/// A type code with its flag byte, when it has one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ty {
    code: u8,
    flag: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// The type says it all (true, 0, null).
    Bare,
    Num(u64),
    Text(Option<String>),
    List(Vec<Node>),
    /// Elements of one type, which is written once.
    Same(Ty, Vec<Val>),
    Map(Vec<(String, Node)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    ty: Ty,
    pub val: Val,
}

const fn plain(code: u8) -> Ty {
    Ty { code, flag: None }
}

impl Node {
    pub fn text(s: &str) -> Node {
        Node { ty: plain(TEXT), val: Val::Text(Some(s.into())) }
    }

    pub fn real(v: f64) -> Node {
        Node { ty: plain(F64), val: Val::Num(v.to_bits()) }
    }

    pub fn map(fields: Vec<(&str, Node)>) -> Node {
        Node { ty: plain(MAP), val: Val::Map(fields.into_iter().map(|(k, v)| (k.into(), v)).collect()) }
    }

    pub fn list(items: Vec<Node>) -> Node {
        Node { ty: plain(LIST), val: Val::List(items) }
    }

    pub fn signed(v: i32) -> Node {
        Node { ty: plain(I32), val: Val::Num(u64::from(v as u32)) }
    }

    pub fn unsigned(v: u32) -> Node {
        Node { ty: plain(U32), val: Val::Num(u64::from(v)) }
    }

    /// Two whole numbers, the way layouts name a line and a column.
    pub fn pair(a: i32, b: i32) -> Node {
        Node { ty: plain(SAME_AUX), val: Val::Same(plain(I32), [a, b].map(|v| Val::Num(u64::from(v as u32))).to_vec()) }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        let Val::Map(m) = &self.val else { return None };
        m.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        let Val::Map(m) = &mut self.val else { return None };
        m.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn string(&self) -> Option<&str> {
        if let Val::Text(Some(s)) = &self.val { Some(s) } else { None }
    }

    /// Puts the field in place of the one with the same name or after the others.
    pub fn set(&mut self, key: &str, value: Node) -> bool {
        let Val::Map(m) = &mut self.val else { return false };
        match m.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => m.push((key.into(), value)),
        }
        true
    }

    pub fn remove(&mut self, key: &str) {
        if let Val::Map(m) = &mut self.val {
            m.retain(|(k, _)| k != key);
        }
    }

    /// An element of a list whose elements have types of their own.
    pub fn child_mut(&mut self, at: usize) -> Option<&mut Node> {
        let Val::List(l) = &mut self.val else { return None };
        l.get_mut(at)
    }

    /// The objects of a list, whichever of the two ways it is written.
    pub fn items(&self) -> Vec<&Val> {
        match &self.val {
            Val::List(l) => l.iter().map(|n| &n.val).collect(),
            Val::Same(_, l) => l.iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Inserts an object into a list of objects.
    pub fn insert(&mut self, at: usize, item: Node) -> bool {
        match &mut self.val {
            Val::List(l) if at <= l.len() => l.insert(at, item),
            Val::Same(ty, l) if *ty == item.ty && at <= l.len() => {
                // the short form counts its elements in one byte
                if self.ty.code == SAME_SHORT && l.len() >= 255 {
                    self.ty.code = SAME;
                }
                l.insert(at, item.val);
            }
            _ => return false,
        }
        true
    }

    /// Every text in the document.
    pub fn each_text(&mut self, change: &mut impl FnMut(&mut String)) {
        self.val.each_text(change);
    }

    pub fn has_text(&self, text: &str) -> bool {
        self.val.has_text(text)
    }
}

impl Val {
    /// The field of an object that is an element of a list.
    pub fn field(&self, key: &str) -> Option<&Node> {
        let Val::Map(m) = self else { return None };
        m.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn each_text(&mut self, change: &mut impl FnMut(&mut String)) {
        match self {
            Val::Text(Some(s)) => change(s),
            Val::List(l) => l.iter_mut().for_each(|n| n.val.each_text(change)),
            Val::Same(_, l) => l.iter_mut().for_each(|v| v.each_text(change)),
            Val::Map(m) => m.iter_mut().for_each(|(_, n)| n.val.each_text(change)),
            _ => {}
        }
    }

    fn has_text(&self, text: &str) -> bool {
        match self {
            Val::Text(Some(s)) => s == text,
            Val::List(l) => l.iter().any(|n| n.val.has_text(text)),
            Val::Same(_, l) => l.iter().any(|v| v.has_text(text)),
            Val::Map(m) => m.iter().any(|(_, n)| n.val.has_text(text)),
            _ => false,
        }
    }
}

/// Bytes a number of this type takes; `None` when it is no number.
fn width(code: u8) -> Option<usize> {
    Some(match code {
        3..=5 => 8,
        I32 | U32 | 19 => 4,
        20 | 21 => 2,
        2 | 22 | 23 => 1,
        _ => return None,
    })
}

fn lane(width: usize) -> usize {
    width.trailing_zeros() as usize
}

fn aligned(p: usize, to: usize) -> usize {
    p.div_ceil(to) * to
}

/// Where the four lanes start and the last one ends.
fn lanes(start: usize, n: [usize; 4]) -> ([usize; 4], usize) {
    let two = aligned(start + n[0], 2);
    let four = aligned(two + n[1] * 2, 4);
    let end = four + n[2] * 4;
    let eight = if n[3] > 0 { aligned(end, 8) } else { end };
    ([start, two, four, eight], eight + n[3] * 8)
}

struct Reader<'a> {
    buf: [&'a [u8]; 2],
    /// Read positions of both buffers.
    at: [[usize; 4]; 2],
    /// Values come from the first buffer while an auxiliary array is read.
    side: usize,
    sizes: usize,
    types: usize,
    types_end: usize,
    strings: Vec<String>,
}

type Res<T> = Result<T, String>;

fn cut() -> String {
    "key-values end too early".into()
}

impl Reader<'_> {
    fn num(&mut self, w: usize) -> Res<u64> {
        let at = &mut self.at[self.side][lane(w)];
        let b = self.buf[self.side].get(*at..*at + w).ok_or_else(cut)?;
        *at += w;
        let mut raw = [0u8; 8];
        raw[..w].copy_from_slice(b);
        Ok(u64::from_le_bytes(raw))
    }

    fn count(&mut self, w: usize) -> Res<usize> {
        let n = self.num(w)? as usize;
        if n > MAX_BUFFER { Err("a list is too long".into()) } else { Ok(n) }
    }

    fn string(&mut self) -> Res<Option<String>> {
        let id = self.num(4)? as u32 as i32;
        if id < 0 {
            return Ok(None);
        }
        self.strings.get(id as usize).cloned().map(Some).ok_or_else(|| "a text that is not there".into())
    }

    fn ty(&mut self) -> Res<Ty> {
        let mut byte = || {
            let b = (self.types < self.types_end).then(|| self.buf[1].get(self.types).copied()).flatten().ok_or_else(cut)?;
            self.types += 1;
            Ok::<u8, String>(b)
        };
        let t = byte()?;
        Ok(if t & 0x80 != 0 { Ty { code: t, flag: Some(byte()?) } } else { plain(t) })
    }

    fn val(&mut self, ty: Ty, depth: usize) -> Res<Val> {
        if depth > MAX_DEPTH {
            return Err("key-values are nested too deep".into());
        }
        let code = if ty.flag.is_some() { ty.code & 0x3f } else { ty.code };
        if let Some(w) = width(code) {
            return Ok(Val::Num(self.num(w)?));
        }
        Ok(match code {
            1 | 13..=18 | 26 | 27 => Val::Bare,
            TEXT => Val::Text(self.string()?),
            LIST => {
                let n = self.count(4)?;
                let mut out = Vec::new();
                for _ in 0..n {
                    let ty = self.ty()?;
                    out.push(Node { ty, val: self.val(ty, depth + 1)? });
                }
                Val::List(out)
            }
            SAME | SAME_SHORT | SAME_AUX => {
                let n = self.count(if code == SAME { 4 } else { 1 })?;
                let item = self.ty()?;
                let aux = code == SAME_AUX;
                if aux {
                    self.side ^= 1;
                }
                let mut out = Vec::new();
                for _ in 0..n {
                    let v = self.val(item, depth + 1)?;
                    if matches!(v, Val::Bare) && n > 1 << 20 {
                        return Err("a list is too long".into());
                    }
                    out.push(v);
                }
                if aux {
                    self.side ^= 1;
                }
                Val::Same(item, out)
            }
            MAP => {
                let n = self.buf[1].get(self.sizes..self.sizes + 4).ok_or_else(cut)?;
                let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
                self.sizes += 4;
                let mut out = Vec::new();
                for _ in 0..n {
                    let ty = self.ty()?;
                    let key = self.string()?.ok_or("a field without a name")?;
                    out.push((key, Node { ty, val: self.val(ty, depth + 1)? }));
                }
                Val::Map(out)
            }
            other => return Err(format!("unknown type {other}")),
        })
    }
}

/// Reads a document. Older formats and documents with binary blobs are refused.
pub fn read(data: &[u8]) -> Result<Node, String> {
    if data.get(..4) != Some(&MAGIC[..]) {
        return Err("not the current key-value format".into());
    }
    let head = data.get(..HEAD).ok_or_else(cut)?;
    let h: Vec<usize> = head[20..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize).collect();
    if h[9] != 0 || h[10] != 0 {
        return Err("the document has binary parts".into());
    }
    if h[2..].iter().enumerate().any(|(i, n)| i != 4 && *n > MAX_BUFFER) {
        return Err("the header is damaged".into());
    }
    let method = h[0] as u32;
    let (len1, len2) = if method == 0 { (h[13], h[15]) } else { (h[14], h[16]) };
    let a = unpack(method, data.get(HEAD..HEAD + len1).ok_or_else(cut)?, h[13])?;
    let b = unpack(method, data.get(HEAD + len1..HEAD + len1 + len2).ok_or_else(cut)?, h[15])?;
    let (first, _) = lanes(0, [h[2], h[11], h[3], h[4]]);
    let (second, types) = lanes(h[22] * 4, [h[17], h[18], h[19], h[20]]);
    let mut r = Reader { buf: [&a, &b], at: [first, second], side: 0, sizes: 0, types, types_end: types + h[5], strings: Vec::new() };
    let n = r.count(4)?;
    let mut at = 0;
    for _ in 0..n {
        let rest = a.get(at..).ok_or_else(cut)?;
        let len = rest.iter().position(|c| *c == 0).ok_or_else(cut)?;
        r.strings.push(String::from_utf8(rest[..len].to_vec()).map_err(|_| "a text is not UTF-8")?);
        at += len + 1;
    }
    r.at[0][0] = at;
    r.side = 1;
    let ty = r.ty()?;
    let val = r.val(ty, 0)?;
    if r.types != r.types_end {
        return Err("types are left over".into());
    }
    Ok(Node { ty, val })
}

#[derive(Default)]
struct Writer {
    lanes: [[Vec<u8>; 4]; 2],
    side: usize,
    sizes: Vec<u8>,
    types: Vec<u8>,
    strings: Vec<String>,
    known: std::collections::HashMap<String, u32>,
    objects: u32,
    arrays: u32,
    aux: u32,
    /// Fields of objects and elements of mixed lists.
    typed: u32,
    /// Elements of the lists in the second buffer.
    elements: u32,
}

impl Writer {
    fn num(&mut self, w: usize, v: u64) {
        self.lanes[self.side][lane(w)].extend_from_slice(&v.to_le_bytes()[..w]);
    }

    fn string(&mut self, s: Option<&str>) {
        let id = s.map_or(u32::MAX, |s| {
            *self.known.entry(s.into()).or_insert_with(|| {
                self.strings.push(s.into());
                self.strings.len() as u32 - 1
            })
        });
        self.num(4, u64::from(id));
    }

    fn ty(&mut self, ty: Ty) {
        self.types.push(ty.code);
        self.types.extend(ty.flag);
    }

    fn val(&mut self, ty: Ty, v: &Val) {
        let code = if ty.flag.is_some() { ty.code & 0x3f } else { ty.code };
        match v {
            Val::Bare => {}
            Val::Num(n) => self.num(width(code).unwrap_or(4), *n),
            Val::Text(s) => self.string(s.as_deref()),
            Val::List(l) => {
                self.arrays += 1;
                self.typed += l.len() as u32;
                self.elements += l.len().max(1) as u32;
                self.num(4, l.len() as u64);
                for n in l {
                    self.ty(n.ty);
                    self.val(n.ty, &n.val);
                }
            }
            Val::Same(item, l) => {
                self.num(if code == SAME { 4 } else { 1 }, l.len() as u64);
                self.ty(*item);
                if code == SAME_AUX {
                    self.aux += 1;
                    self.side ^= 1;
                } else {
                    self.arrays += 1;
                    self.elements += l.len() as u32;
                }
                l.iter().for_each(|v| self.val(*item, v));
                if code == SAME_AUX {
                    self.side ^= 1;
                }
            }
            Val::Map(m) => {
                self.objects += 1;
                self.typed += m.len() as u32;
                self.sizes.extend((m.len() as u32).to_le_bytes());
                for (k, n) in m {
                    self.ty(n.ty);
                    self.string(Some(k));
                    self.val(n.ty, &n.val);
                }
            }
        }
    }
}

/// Puts the lanes after `buf`, each where it has to be aligned to.
fn close(mut buf: Vec<u8>, lanes_of: &[Vec<u8>; 4]) -> Vec<u8> {
    let counts = [0, 1, 2, 3].map(|i| lanes_of[i].len() >> i);
    let (at, end) = lanes(buf.len(), counts);
    for i in 0..4 {
        buf.resize(at[i].max(buf.len()), 0);
        buf.extend(&lanes_of[i]);
    }
    buf.resize(end, 0);
    buf
}

pub fn write(root: &Node) -> Vec<u8> {
    let mut w = Writer { side: 1, ..Writer::default() };
    w.ty(root.ty);
    w.val(root.ty, &root.val);
    let mut texts = Vec::new();
    for s in &w.strings {
        texts.extend(s.as_bytes());
        texts.push(0);
    }
    texts.append(&mut w.lanes[0][0]);
    w.lanes[0][0] = texts;
    let mut four = (w.strings.len() as u32).to_le_bytes().to_vec();
    four.append(&mut w.lanes[0][2]);
    w.lanes[0][2] = four;
    let a = close(Vec::new(), &w.lanes[0]);
    let sizes = std::mem::take(&mut w.sizes);
    let mut b = close(sizes, &w.lanes[1]);
    b.extend(&w.types);
    b.extend(TAIL);
    let (ca, cb) = (pack(LZ4, &a), pack(LZ4, &b));
    let n = |side: usize, i: usize| (w.lanes[side][i].len() >> i) as u32;
    let head: [u32; 25] = [
        1,
        16384 << 16,
        n(0, 0),
        n(0, 2),
        n(0, 3),
        w.types.len() as u32,
        (w.aux + w.arrays) << 16 | w.objects,
        (a.len() + b.len()) as u32,
        (ca.len() + cb.len()) as u32,
        0,
        0,
        n(0, 1),
        0,
        a.len() as u32,
        ca.len() as u32,
        b.len() as u32,
        cb.len() as u32,
        n(1, 0),
        n(1, 1),
        n(1, 2),
        n(1, 3),
        w.typed + 1,
        w.objects,
        w.arrays,
        w.elements,
    ];
    let mut out = MAGIC.to_vec();
    out.extend(FORMAT);
    head.iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(ca);
    out.extend(cb);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_comes_back_as_it_was() {
        let mut doc = Node::map(vec![
            ("name", Node::text("Panel")),
            ("kids", Node::list(vec![Node::map(vec![("at", Node::pair(3, -4))]), Node::text("")])),
            ("size", Node::real(1.5)),
            ("count", Node::signed(-7)),
            ("many", Node::unsigned(3_000_000_000)),
            ("none", Node::list(vec![])),
        ]);
        assert_eq!(read(&write(&doc)).unwrap(), doc);
        assert!(doc.has_text("Panel") && !doc.has_text("Label"));
        doc.each_text(&mut |s| *s = s.replace("Panel", "Label"));
        doc.set("name2", Node::text("Label"));
        assert!(doc.get_mut("kids").unwrap().insert(1, Node::map(vec![])));
        let back = read(&write(&doc)).unwrap();
        assert_eq!(back, doc);
        assert_eq!(back.get("name").unwrap().string(), Some("Label"));
        assert_eq!(back.get("kids").unwrap().items().len(), 3);
        // what the rest of the launcher reads it with sees the same
        let kv = kae_source2::kv3::parse(&write(&doc)).unwrap();
        assert_eq!(kv.get("size").unwrap().real(), Some(1.5));
        assert_eq!(kv.get("count").unwrap().whole(), Some(-7));
    }

    #[test]
    fn a_cut_file_is_refused() {
        let whole = write(&Node::map(vec![("a", Node::list(vec![Node::text("b"), Node::real(2.0)]))]));
        for n in 0..whole.len() {
            assert!(read(&whole[..n]).is_err(), "{n}");
        }
        assert!(read(&[3, 0x33, 0x56, 0x4b, 0, 0]).is_err());
    }

    /// `KAE_CITADEL`: every layout of the game is read and written; the buffers must be the same byte for byte.
    #[test]
    #[ignore]
    fn live_every_layout() {
        let citadel = std::path::PathBuf::from(std::env::var("KAE_CITADEL").unwrap());
        let game = kae_source2::vpk_extract::VpkArchive::open(&citadel.join("pak01_dir.vpk")).unwrap();
        let mut done = 0;
        for name in game.file_names().into_iter().filter(|n| n.starts_with("panorama/layout/") || n.starts_with("soundevents/") && n.ends_with(".vsndevts_c")) {
            let file = game.read_file(&name).unwrap();
            let which = if name.ends_with(".vxml_c") { *b"LaCo" } else { *b"DATA" };
            let Some(data) = crate::game::resource::block(&file, which) else { continue };
            let doc = match read(data) {
                Ok(d) => d,
                Err(e) => {
                    println!("LIVE {name}: {e}");
                    continue;
                }
            };
            let new = write(&doc);
            assert_eq!(read(&new).unwrap(), doc, "{name}");
            // the sizes of packed buffers depend on the packer
            let head = |d: &[u8]| -> Vec<u8> { d[..120].chunks(4).enumerate().filter(|(i, _)| ![5, 6, 13, 17, 19, 21].contains(i)).flat_map(|(_, c)| c.to_vec()).collect() };
            assert_eq!(head(&new), head(data), "{name}");
            done += 1;
        }
        println!("LIVE {done} documents");
        assert!(done > 400);
    }
}
