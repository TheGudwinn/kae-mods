//! Binary KeyValues3, versions 1 to 5. The layout follows ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
use crate::bytes::{array, size_at, slice, u16_at, u32_at};
use crate::error::{Result, Source2Error};
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Nothing,
    Bool(bool),
    Real(f64),
    Int(i64),
    /// Only for what an `Int` cannot hold or the file marks as unsigned.
    UInt(u64),
    Text(String),
    Bytes(Vec<u8>),
    Map(BTreeMap<String, Kv>),
    List(Vec<Kv>),
}

/// What the value is, when it is of the kind asked for.
impl Kv {
    pub fn get(&self, key: &str) -> Option<&Kv> {
        if let Self::Map(fields) = self { fields.get(key) } else { None }
    }

    pub fn items(&self) -> Option<&[Kv]> {
        if let Self::List(list) = self { Some(list) } else { None }
    }

    pub fn string(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    pub fn truth(&self) -> Option<bool> {
        if let Self::Bool(yes) = self { Some(*yes) } else { None }
    }

    /// Whole numbers of both kinds.
    fn integer(&self) -> Option<i128> {
        match *self {
            Self::Int(n) => Some(n.into()),
            Self::UInt(n) => Some(n.into()),
            _ => None,
        }
    }

    pub fn whole(&self) -> Option<i64> {
        self.integer()?.try_into().ok()
    }

    pub fn unsigned(&self) -> Option<u64> {
        self.integer()?.try_into().ok()
    }

    pub fn small(&self) -> Option<u32> {
        self.integer()?.try_into().ok()
    }

    /// Any number: whole values of fractional fields are stored as integers.
    pub fn real(&self) -> Option<f32> {
        if let Self::Real(n) = self { Some(*n as f32) } else { self.integer().map(|n| n as f32) }
    }
}

// Shorthands for the readers of this crate.
impl Kv {
    /// The items of a list field, none when there is no such list.
    pub(crate) fn list(&self, key: &str) -> &[Kv] {
        self.get(key).and_then(Self::items).unwrap_or_default()
    }

    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.string()
    }

    pub(crate) fn number(&self, key: &str) -> Option<f32> {
        self.get(key)?.real()
    }

    pub(crate) fn index(&self, key: &str) -> Option<usize> {
        self.get(key)?.small().map(|v| v as usize)
    }

    pub(crate) fn flag(&self, key: &str) -> bool {
        self.get(key).is_some_and(|v| v.truth().unwrap_or_else(|| v.whole().is_some_and(|n| n != 0)))
    }

    /// Three or four numbers kept as a list or as x, y, z, w.
    pub(crate) fn floats<const N: usize>(&self) -> Option<[f32; N]> {
        let mut out = [0.0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = match self {
                Self::List(a) => a.get(i)?.real()?,
                Self::Map(o) => o.get(*["x", "y", "z", "w"].get(i)?)?.real()?,
                _ => return None,
            };
        }
        Some(out)
    }
}

const TRAILER: u32 = 0xffee_dd00;
const LZ4_WINDOW: usize = 64 * 1024;
/// Far deeper than any game file; keeps a broken one from exhausting the stack.
const MAX_DEPTH: usize = 200;
/// Items that take no bytes in the file (null, true, 0...) are limited separately.
const MAX_FREE_ITEMS: usize = 1 << 20;

fn bad(m: impl Into<String>) -> Source2Error {
    Source2Error::Kv3(m.into())
}

fn cut() -> Source2Error {
    bad("the data ends too early")
}

#[derive(Clone, Copy, PartialEq)]
enum Packing {
    None,
    Lz4,
    Zstd,
}

/// Values of one width each, read from the front.
#[derive(Default, Clone, Copy)]
struct Lanes<'a> {
    by1: &'a [u8],
    by2: &'a [u8],
    by4: &'a [u8],
    by8: &'a [u8],
}

fn take<const N: usize>(lane: &mut &[u8]) -> Result<[u8; N]> {
    let (head, rest) = lane.split_first_chunk::<N>().ok_or_else(cut)?;
    *lane = rest;
    Ok(*head)
}

/// A walk through one unpacked buffer.
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let part = slice(self.data, self.at, len).ok_or_else(cut)?;
        self.at += len;
        Ok(part)
    }

    fn lane(&mut self, count: usize, width: usize) -> Result<&'a [u8]> {
        if count == 0 {
            return Ok(&[]);
        }
        self.align(width);
        self.take(count.checked_mul(width).ok_or_else(cut)?)
    }

    fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    /// Counts of 1, 2, 4 and 8 byte values.
    fn lanes(&mut self, counts: [usize; 4]) -> Result<Lanes<'a>> {
        Ok(Lanes { by1: self.lane(counts[0], 1)?, by2: self.lane(counts[1], 2)?, by4: self.lane(counts[2], 4)?, by8: self.lane(counts[3], 8)? })
    }

    fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }
}

/// Numbers at the start of the block.
struct Header {
    version: u32,
    packing: Packing,
    frame: usize,
    counts: [usize; 4],
    types: usize,
    blobs: usize,
    blob_bytes: usize,
    /// Unpacked and stored size of each buffer.
    first: (usize, usize),
    second: (usize, usize),
    second_counts: [usize; 4],
    second_objects: usize,
    /// Stored size of everything after the header.
    stored: usize,
    len: usize,
}

fn header(data: &[u8]) -> Result<Header> {
    let magic = u32_at(data, 0).ok_or_else(cut)?;
    let version = magic & 0xff;
    if magic >> 8 != 0x4b_5633 {
        return Err(bad("not binary KV3"));
    }
    if !(1..=5).contains(&version) {
        return Err(bad(format!("version {version}")));
    }
    let packing = match u32_at(data, 20).ok_or_else(cut)? {
        0 => Packing::None,
        1 => Packing::Lz4,
        2 => Packing::Zstd,
        n => return Err(bad(format!("compression {n}"))),
    };
    // every field from here on is a 32-bit number
    let n = |i: usize, base: usize| size_at(data, base + i * 4).ok_or_else(cut);
    let mut h = Header {
        version,
        packing,
        frame: 0,
        counts: [0; 4],
        types: 0,
        blobs: 0,
        blob_bytes: 0,
        first: (0, 0),
        second: (0, 0),
        second_counts: [0; 4],
        second_objects: 0,
        stored: 0,
        len: 40,
    };
    if version == 1 {
        h.counts = [n(0, 24)?, 0, n(1, 24)?, n(2, 24)?];
        h.stored = data.len().saturating_sub(h.len);
        h.first = (n(3, 24)?, h.stored);
        return Ok(h);
    }
    if u16_at(data, 24) != Some(0) {
        return Err(bad("needs a compression dictionary"));
    }
    h.frame = u16_at(data, 26).ok_or_else(cut)? as usize;
    h.counts = [n(0, 28)?, 0, n(1, 28)?, n(2, 28)?];
    h.types = n(3, 28)?;
    // two 16-bit totals of objects and arrays sit here, they are only hints
    h.first = (n(5, 28)?, n(6, 28)?);
    h.stored = h.first.1;
    h.blobs = n(7, 28)?;
    h.blob_bytes = n(8, 28)?;
    h.len = 64;
    if version >= 4 {
        h.counts[1] = n(0, 64)?;
        h.len = 72;
    }
    if version >= 5 {
        h.first = (n(0, 72)?, n(1, 72)?);
        h.second = (n(2, 72)?, n(3, 72)?);
        h.second_counts = [n(4, 72)?, n(5, 72)?, n(6, 72)?, n(7, 72)?];
        h.second_objects = n(9, 72)?;
        h.len = 120;
    }
    Ok(h)
}

/// Rejects sizes no honest file of this length can have, before memory is asked for.
fn plausible(size: usize, stored: usize) -> Result<usize> {
    if size > 64 << 20 && size / 1024 > stored { Err(bad("the unpacked size is not believable")) } else { Ok(size) }
}

fn unzstd(input: &[u8], size: usize) -> Result<Vec<u8>> {
    if size == 0 && input.is_empty() {
        return Ok(vec![]);
    }
    let out = zstd::bulk::decompress(input, plausible(size, input.len())?).map_err(|e| bad(format!("zstd: {e}")))?;
    if out.len() != size { Err(bad("zstd: unexpected size")) } else { Ok(out) }
}

fn unpack(packing: Packing, input: &mut &[u8], size: usize, stored: usize) -> Result<Vec<u8>> {
    let stored = if packing == Packing::None { size } else { stored };
    let part = slice(input, 0, stored).ok_or_else(cut)?;
    *input = &input[stored..];
    match packing {
        Packing::None => Ok(part.to_vec()),
        Packing::Zstd => unzstd(part, size),
        Packing::Lz4 => {
            let mut out = vec![0; plausible(size, stored)?];
            match lz4_flex::block::decompress_into(part, &mut out) {
                Ok(n) if n == size => Ok(out),
                Ok(_) => Err(bad("lz4: unexpected size")),
                Err(e) => Err(bad(format!("lz4: {e}"))),
            }
        }
    }
}

/// Binary values, stored after the buffers. `sizes` lists the stored size of every LZ4 frame.
fn read_blobs(h: &Header, lengths: &[usize], sizes: &[u8], input: &mut &[u8], first: &[u8]) -> Result<Vec<Vec<u8>>> {
    let total = lengths.iter().try_fold(0usize, |a, b| a.checked_add(*b)).ok_or_else(cut)?;
    if total != h.blob_bytes {
        return Err(bad("binary values do not add up"));
    }
    let joined: Cow<[u8]> = match h.packing {
        Packing::None => {
            let part = slice(input, 0, total).ok_or_else(cut)?;
            *input = &input[total..];
            Cow::Borrowed(part)
        }
        // until version 5 they were unpacked together with the first buffer
        Packing::Zstd if h.version < 5 => Cow::Borrowed(slice(first, h.first.0, total).ok_or_else(cut)?),
        Packing::Zstd => {
            let stored = h.stored.checked_sub(h.first.1).and_then(|s| s.checked_sub(h.second.1)).ok_or_else(cut)?;
            Cow::Owned(unpack(h.packing, input, total, stored)?)
        }
        Packing::Lz4 => {
            if h.frame == 0 {
                return Err(bad("lz4 frames of no size"));
            }
            let mut out = vec![0; plausible(total, input.len())?];
            let (mut at, mut sizes) = (0, sizes);
            for len in lengths {
                let end = at + len;
                while at < end {
                    let stored = u16::from_le_bytes(take(&mut sizes)?) as usize;
                    let part = slice(input, 0, stored).ok_or_else(cut)?;
                    *input = &input[stored..];
                    // a frame may repeat what the ones before it unpacked to
                    let (done, todo) = out.split_at_mut(at);
                    let room = (end - at).min(h.frame);
                    let known = &done[at.saturating_sub(LZ4_WINDOW)..];
                    match lz4_flex::block::decompress_into_with_dict(part, &mut todo[..room], known) {
                        Ok(n) if n > 0 => at += n,
                        _ => return Err(bad("lz4: damaged binary value")),
                    }
                }
            }
            Cow::Owned(out)
        }
    };
    if array(input, 0).map(u32::from_le_bytes) != Some(TRAILER) {
        return Err(bad("no end mark after binary values"));
    }
    let mut rest = &*joined;
    Ok(lengths
        .iter()
        .map(|len| {
            let (one, next) = rest.split_at(*len);
            rest = next;
            one.to_vec()
        })
        .collect())
}

fn read_strings(cursor: &mut Cursor, count: usize) -> Result<Vec<String>> {
    if count > cursor.rest().len() {
        return Err(cut());
    }
    (0..count)
        .map(|_| {
            let len = cursor.rest().iter().position(|b| *b == 0).ok_or_else(cut)?;
            let s = String::from_utf8_lossy(cursor.take(len)?).into_owned();
            cursor.at += 1;
            Ok(s)
        })
        .collect()
}

struct Reader<'a> {
    version: u32,
    types: &'a [u8],
    objects: &'a [u8],
    main: Lanes<'a>,
    /// Version 5 keeps the values of some lists in the first buffer.
    side: Lanes<'a>,
    strings: Vec<String>,
    blobs: std::vec::IntoIter<Vec<u8>>,
    free: usize,
    /// Set while values to change are looked for.
    seek: Option<Seek>,
}

/// A colour of a document: three or four whole numbers from 0 to 255, and the address each one was read from
/// (none for a number that is only noted in its type).
type Colour = Vec<(u8, Option<(usize, u8)>)>;

#[derive(Default)]
struct Seek {
    /// Every number read so far inside the value being looked at.
    numbers: Vec<(i64, Option<(usize, u8)>)>,
    colours: Vec<Colour>,
    draws: Vec<Draw>,
}

/// One thing a mesh draws: its material, how many indices it takes and the address of that number.
struct Draw {
    material: String,
    count: i64,
    at: Option<(usize, u8)>,
}

/// Whether a member of an effect holds a colour.
fn names_colour(key: &str) -> bool {
    key.contains("Color") || key.contains("Tint")
}

/// The unpacked buffers of a document.
struct Buffers {
    first: Vec<u8>,
    second: Vec<u8>,
}

impl Buffers {
    /// Writes a small whole number where one of this width stands.
    fn put(&mut self, at: usize, width: u8, n: u8) {
        let split = self.first.len();
        let place = if at < split { &mut self.first[at..] } else { &mut self.second[at - split..] };
        place[..width as usize].fill(0);
        place[0] = n;
    }
}

pub fn parse(data: &[u8]) -> Result<Kv> {
    Ok(read(data, None)?.0)
}

/// Changes the colours of a document (`m_ConstantColor`, `m_ColorMin`, gradient stops and the like) where they
/// stand; everything else stays as it was. `None` when nothing had to change. Also tells how many colours could
/// not be written because their numbers take no room in the file.
pub fn recolour(data: &[u8], change: impl Fn([u8; 3]) -> [u8; 3]) -> Result<Option<(Vec<u8>, usize, usize)>> {
    let (h, seek, mut buffers) = open_to_change(data)?;
    let (mut done, mut stuck) = (0, 0);
    for colour in seek.colours {
        let new = change([colour[0].0, colour[1].0, colour[2].0]);
        let edits: Vec<_> = colour.iter().zip(new).filter(|((old, _), new)| old != new).collect();
        if edits.is_empty() {
            continue;
        }
        if edits.iter().any(|((_, at), _)| at.is_none()) {
            stuck += 1;
            continue;
        }
        for ((_, at), new) in edits {
            let Some((at, width)) = *at else { continue };
            buffers.put(at, width, new);
        }
        done += 1;
    }
    if done == 0 {
        return Ok(None);
    }
    Ok(Some((write_back(data, &h, &buffers)?, done, stuck)))
}

/// Materials a mesh draws with, each once, and whether `hide` can take all of its pieces out.
pub fn drawn_materials(mesh: &[u8]) -> Result<Vec<(String, bool)>> {
    let mut out: BTreeMap<String, bool> = BTreeMap::new();
    for d in open_to_change(mesh)?.1.draws.into_iter().filter(|d| d.count != 0) {
        *out.entry(d.material).or_insert(true) &= d.at.is_some();
    }
    Ok(out.into_iter().collect())
}

/// The mesh without the pieces of the materials picked: they stay listed but draw nothing. `None` when there are none.
pub fn hide(mesh: &[u8], pick: impl Fn(&str) -> bool) -> Result<Option<Vec<u8>>> {
    let (h, seek, mut buffers) = open_to_change(mesh)?;
    let mut done = false;
    for d in seek.draws.iter().filter(|d| d.count != 0 && pick(&d.material)) {
        let (at, width) = d.at.ok_or_else(|| bad("the size of a piece takes no room in the file"))?;
        buffers.put(at, width, 0);
        done = true;
    }
    if done { write_back(mesh, &h, &buffers).map(Some) } else { Ok(None) }
}

fn open_to_change(data: &[u8]) -> Result<(Header, Seek, Buffers)> {
    let h = header(data)?;
    if h.version < 4 || h.blobs > 0 {
        return Err(bad("this kind of document cannot be changed"));
    }
    let (_, seek, buffers) = read(data, Some(Seek::default()))?;
    Ok((h, seek.unwrap_or_default(), buffers))
}

/// The document with its buffers changed in place.
fn write_back(data: &[u8], h: &Header, buffers: &Buffers) -> Result<Vec<u8>> {
    let pack = |raw: &[u8]| -> Result<Vec<u8>> {
        Ok(match h.packing {
            Packing::None => raw.to_vec(),
            Packing::Lz4 => lz4_flex::block::compress(raw),
            Packing::Zstd => zstd::bulk::compress(raw, 3).map_err(|e| bad(format!("zstd: {e}")))?,
        })
    };
    let (one, two) = (pack(&buffers.first)?, if h.version >= 5 { pack(&buffers.second)? } else { vec![] });
    let mut out = data[..h.len].to_vec();
    let mut put = |at: usize, n: usize| out[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes());
    // a buffer that is not packed keeps what its fields said, its size did not change
    if h.packing != Packing::None {
        put(52, one.len() + two.len());
        if h.version >= 5 {
            put(76, one.len());
            put(84, two.len());
        }
    }
    let stored = |(size, packed): (usize, usize)| if h.packing == Packing::None { size } else { packed };
    let old = h.len + stored(h.first) + if h.version >= 5 { stored(h.second) } else { 0 };
    out.extend(one);
    out.extend(two);
    out.extend_from_slice(data.get(old..).unwrap_or_default());
    Ok(out)
}

fn read(data: &[u8], seek: Option<Seek>) -> Result<(Kv, Option<Seek>, Buffers)> {
    let h = header(data)?;
    let mut input = data.get(h.len..).ok_or_else(cut)?;
    let split = h.version >= 5;
    let joined_blobs = !split && h.packing == Packing::Zstd;
    let first_size = if joined_blobs { h.first.0.checked_add(h.blob_bytes).ok_or_else(cut)? } else { h.first.0 };
    let first = unpack(h.packing, &mut input, first_size, h.first.1)?;
    let second = if split { unpack(h.packing, &mut input, h.second.0, h.second.1)? } else { vec![] };

    let mut one = Cursor { data: first.get(..h.first.0).ok_or_else(cut)?, at: 0 };
    let mut side = one.lanes(h.counts)?;
    let count = u32::from_le_bytes(take(&mut side.by4)?) as usize;
    // the buffer that ends with the types, and how many of them there are
    let (mut tail, types, main, objects, strings) = if split {
        let mut names = Cursor { data: side.by1, at: 0 };
        let strings = read_strings(&mut names, count)?;
        side.by1 = names.rest();
        let mut two = Cursor { data: &second, at: 0 };
        let objects = two.lane(h.second_objects, 4)?;
        let main = two.lanes(h.second_counts)?;
        (two, h.types, main, objects, strings)
    } else {
        one.align(8);
        let start = one.at;
        let strings = read_strings(&mut one, count)?;
        // the count covers the strings too; version 1 has none: everything but the end mark
        let end = if h.version == 1 { h.first.0.checked_sub(4) } else { start.checked_add(h.types) };
        let types = end.and_then(|e| e.checked_sub(one.at)).ok_or_else(cut)?;
        (one, types, side, &[][..], strings)
    };
    let types = tail.take(types)?;
    let lengths: Vec<usize> = tail.take(h.blobs.checked_mul(4).ok_or_else(cut)?)?.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c) as usize).collect();
    if u32::from_le_bytes(take(&mut tail.rest())?) != TRAILER {
        return Err(bad("no end mark"));
    }
    tail.at += 4;
    let blobs = if h.blobs > 0 { read_blobs(&h, &lengths, tail.rest(), &mut input, &first)? } else { vec![] };
    let mut r = Reader { version: h.version, types, objects, main, side, strings, blobs: blobs.into_iter(), free: MAX_FREE_ITEMS, seek };
    let kind = r.kind()?;
    let root = r.value(kind, false, 0)?;
    let mut seek = r.seek.take();
    // addresses in memory become places in the buffers, the second one counted on from the first
    let (one, two) = (first.as_ptr_range(), second.as_ptr_range());
    let found = seek.iter_mut().flat_map(|s| s.colours.iter_mut().flatten().map(|(_, at)| at).chain(s.draws.iter_mut().map(|d| &mut d.at)));
    for (at, _) in found.flatten() {
        *at = if (one.start as usize..one.end as usize).contains(at) { *at - one.start as usize } else { *at - two.start as usize + first.len() };
    }
    Ok((root, seek, Buffers { first, second }))
}

impl Reader<'_> {
    /// The type of the next value; notes on how it was written in the source are skipped.
    fn kind(&mut self) -> Result<u8> {
        let [b] = take(&mut self.types)?;
        if b & 0x80 != 0 {
            take::<1>(&mut self.types)?;
        }
        if self.version < 3 {
            return Ok(b & 0x7f);
        }
        if b & 0x40 != 0 {
            take::<1>(&mut self.types)?;
        }
        Ok(b & 0x3f)
    }

    fn string(&mut self) -> Result<String> {
        match i32::from_le_bytes(take(&mut self.main.by4)?) {
            -1 => Ok(String::new()),
            id => usize::try_from(id).ok().and_then(|i| self.strings.get(i)).cloned().ok_or_else(|| bad(format!("string {id}"))),
        }
    }

    fn list(&mut self, count: usize, side: bool, depth: usize) -> Result<Kv> {
        let kind = self.kind()?;
        // types that take no bytes of their own
        if matches!(kind, 1 | 13..=18 | 26 | 27) {
            self.free = self.free.checked_sub(count).ok_or_else(|| bad("a list is too long"))?;
        }
        let mut out = Vec::with_capacity(count.min(self.main.by4.len() + self.main.by1.len() + self.side.by4.len() + 16));
        for _ in 0..count {
            out.push(self.value(kind, side, depth + 1)?);
        }
        Ok(Kv::List(out))
    }

    /// Notes where a whole number stands, for `recolour`.
    fn note(&mut self, kind: u8, side: bool) {
        let lanes = if side { &self.side } else { &self.main };
        let (lane, width) = match kind {
            11 | 12 => (lanes.by4, 4),
            20 | 21 => (lanes.by2, 2),
            // a signed byte has no room for the brighter half
            23 => (lanes.by1, 1),
            _ => (&[][..], 0),
        };
        let raw = lane.get(..width).unwrap_or_default();
        let n = match kind {
            15 | 26 => 0,
            16 | 27 => 1,
            _ if width == 0 => -1,
            _ => raw.iter().rev().fold(0i64, |n, b| n << 8 | i64::from(*b)),
        };
        if let Some(seek) = &mut self.seek {
            seek.numbers.push((n, (width > 0).then_some((lane.as_ptr() as usize, width as u8))));
        }
    }

    /// Keeps the numbers read since `from` as a colour, if they are one.
    fn keep_colour(&mut self, from: usize, value: &Kv) {
        let Some(seek) = &mut self.seek else { return };
        let numbers = &seek.numbers[from..];
        if !value.items().is_some_and(|a| (3..=4).contains(&a.len()) && a.len() == numbers.len()) {
            return;
        }
        if let Some(colour) = numbers.iter().map(|(n, at)| Some((u8::try_from(*n).ok()?, *at))).collect() {
            seek.colours.push(colour);
        }
    }

    fn value(&mut self, kind: u8, side: bool, depth: usize) -> Result<Kv> {
        use Kv::*;
        if self.seek.is_some() && !matches!(kind, 8..=10 | 24 | 25) {
            self.note(kind, side);
        }
        if depth > MAX_DEPTH {
            return Err(bad("nested too deep"));
        }
        let lanes = if side { &mut self.side } else { &mut self.main };
        Ok(match kind {
            1 => Nothing,
            2 => Bool(take::<1>(&mut lanes.by1)?[0] != 0),
            3 => Int(i64::from_le_bytes(take(&mut lanes.by8)?)),
            4 => UInt(u64::from_le_bytes(take(&mut lanes.by8)?)),
            5 => Real(f64::from_le_bytes(take(&mut lanes.by8)?)),
            6 => Text(self.string()?),
            7 if self.version < 2 => {
                let len = u32::from_le_bytes(take(&mut self.main.by4)?) as usize;
                let part = slice(self.main.by1, 0, len).ok_or_else(cut)?;
                self.main.by1 = &self.main.by1[len..];
                Bytes(part.to_vec())
            }
            7 => Bytes(self.blobs.next().ok_or_else(|| bad("a binary value is missing"))?),
            8 => {
                // every item has at least a type
                let count = u32::from_le_bytes(take(&mut self.main.by4)?) as usize;
                if count > self.types.len() {
                    return Err(cut());
                }
                let mut out = Vec::with_capacity(count);
                for _ in 0..count {
                    let kind = self.kind()?;
                    out.push(self.value(kind, false, depth + 1)?);
                }
                List(out)
            }
            9 => {
                let lengths = if self.version >= 5 { &mut self.objects } else { &mut self.main.by4 };
                let count = u32::from_le_bytes(take(lengths)?);
                let mut out = BTreeMap::new();
                let mut drawn = None;
                for _ in 0..count {
                    let kind = self.kind()?;
                    let name = self.string()?;
                    let from = self.seek.as_ref().map_or(0, |s| s.numbers.len());
                    let value = self.value(kind, false, depth + 1)?;
                    if names_colour(&name) {
                        self.keep_colour(from, &value);
                    }
                    if name == "m_nIndexCount" {
                        drawn = self.seek.as_ref().and_then(|s| s.numbers.get(from).copied());
                    }
                    out.insert(name, value);
                }
                let material = ["m_material", "m_pMaterial"].iter().find_map(|k| out.get(*k)?.string());
                if let (Some(seek), Some((count, at)), Some(material)) = (&mut self.seek, drawn, material) {
                    seek.draws.push(Draw { material: material.to_string(), count, at });
                }
                Map(out)
            }
            10 => {
                let count = u32::from_le_bytes(take(&mut self.main.by4)?) as usize;
                self.list(count, false, depth)?
            }
            11 => Int(i32::from_le_bytes(take(&mut lanes.by4)?).into()),
            12 => UInt(u32::from_le_bytes(take(&mut lanes.by4)?).into()),
            13 => Bool(true),
            14 => Bool(false),
            15 => Int(0),
            16 => Int(1),
            17 => Real(0.0),
            18 => Real(1.0),
            19 => Real(f32::from_le_bytes(take(&mut lanes.by4)?).into()),
            20 => Int(i16::from_le_bytes(take(&mut lanes.by2)?).into()),
            21 => UInt(u16::from_le_bytes(take(&mut lanes.by2)?).into()),
            22 => Int(i8::from_le_bytes(take(&mut lanes.by1)?).into()),
            // an int32 that fits one byte
            23 => Int(take::<1>(&mut lanes.by1)?[0].into()),
            24 | 25 => {
                let [count] = take(&mut self.main.by1)?;
                self.list(count as usize, kind == 25, depth)?
            }
            26 => UInt(0),
            27 => UInt(1),
            n => return Err(bad(format!("unknown type {n}"))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `{ <key> = [10, 20, 30] }`, version 4, not packed.
    fn document(key: &str) -> Vec<u8> {
        let mut body = vec![3, 10, 20, 30];
        for n in [1u32, 1, 0] {
            body.extend(n.to_le_bytes());
        }
        body.extend(key.as_bytes());
        body.extend([0, 9, 24, 23]);
        body.extend(TRAILER.to_le_bytes());
        let mut head = vec![0; 72];
        let mut put = |at: usize, n: u32| head[at..at + 4].copy_from_slice(&n.to_le_bytes());
        put(0, 0x4b_5633_04);
        put(28, 4);
        put(32, 3);
        put(40, key.len() as u32 + 4);
        put(48, body.len() as u32);
        [head, body].concat()
    }

    #[test]
    fn colours_change_in_place() {
        let doc = document("m_ConstantColor");
        let (new, done, stuck) = recolour(&doc, |[r, g, b]| [b, g, r]).unwrap().unwrap();
        assert_eq!((done, stuck, new.len()), (1, 0, doc.len()));
        let colour = [30, 20, 10].map(Kv::Int).to_vec();
        assert_eq!(parse(&new).unwrap().get("m_ConstantColor"), Some(&Kv::List(colour)));
    }

    /// `{ m_material = "a.vmat" m_nIndexCount = 300 }`, version 4, not packed.
    fn piece() -> Vec<u8> {
        let mut body = vec![];
        for n in [3u32, 2, 0, 1, 2, 300] {
            body.extend(n.to_le_bytes());
        }
        body.extend(b"m_material\0a.vmat\0m_nIndexCount\0\x09\x06\x0b");
        body.extend(TRAILER.to_le_bytes());
        let mut head = vec![0; 72];
        let mut put = |at: usize, n: u32| head[at..at + 4].copy_from_slice(&n.to_le_bytes());
        put(0, 0x4b_5633_04);
        put(32, 6);
        put(40, 35);
        put(48, body.len() as u32);
        [head, body].concat()
    }

    #[test]
    fn a_piece_is_hidden_by_its_material() {
        let mesh = piece();
        assert_eq!(drawn_materials(&mesh).unwrap(), [("a.vmat".to_string(), true)]);
        assert!(hide(&mesh, |m| m == "b.vmat").unwrap().is_none());
        let new = hide(&mesh, |m| m == "a.vmat").unwrap().unwrap();
        assert_eq!(parse(&new).unwrap().get("m_nIndexCount"), Some(&Kv::Int(0)));
        assert_eq!(parse(&new).unwrap().text("m_material"), Some("a.vmat"));
        assert!(drawn_materials(&new).unwrap().is_empty() && hide(&new, |_| true).unwrap().is_none());
    }

    #[test]
    fn other_numbers_are_left_alone() {
        assert!(recolour(&document("m_vecOffset"), |_| [0, 0, 0]).unwrap().is_none());
        assert!(recolour(&document("m_ConstantColor"), |c| c).unwrap().is_none());
    }
}
