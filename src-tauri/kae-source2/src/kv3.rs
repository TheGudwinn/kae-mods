//! Binary KeyValues3, versions 1 to 5. The layout follows ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
use crate::bytes::{array, size_at, slice, u16_at, u32_at};
use crate::error::{Result, Source2Error};
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Debug, Clone, PartialEq)]
pub enum KvValue {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    String(String),
    Binary(Vec<u8>),
    Array(Vec<KvValue>),
    Object(BTreeMap<String, KvValue>),
}

impl KvValue {
    pub fn get(&self, key: &str) -> Option<&KvValue> {
        match self {
            Self::Object(o) => o.get(key),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[KvValue]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::UInt(v) => i64::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Int(v) => u64::try_from(*v).ok(),
            Self::UInt(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        self.as_u64()?.try_into().ok()
    }

    /// Any number: whole values of fractional fields are stored as integers.
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Float(v) => Some(*v as f32),
            Self::Int(v) => Some(*v as f32),
            Self::UInt(v) => Some(*v as f32),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

// Shorthands for the readers of this crate.
impl KvValue {
    /// The items of a list field, none when there is no such list.
    pub(crate) fn list(&self, key: &str) -> &[KvValue] {
        self.get(key).and_then(Self::as_array).unwrap_or_default()
    }

    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_string()
    }

    pub(crate) fn number(&self, key: &str) -> Option<f32> {
        self.get(key)?.as_f32()
    }

    pub(crate) fn index(&self, key: &str) -> Option<usize> {
        self.get(key)?.as_u32().map(|v| v as usize)
    }

    pub(crate) fn flag(&self, key: &str) -> bool {
        self.get(key).is_some_and(|v| v.as_bool().unwrap_or_else(|| v.as_i64().is_some_and(|n| n != 0)))
    }

    /// Three or four numbers kept as a list or as x, y, z, w.
    pub(crate) fn floats<const N: usize>(&self) -> Option<[f32; N]> {
        let mut out = [0.0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = match self {
                Self::Array(a) => a.get(i)?.as_f32()?,
                Self::Object(o) => o.get(*["x", "y", "z", "w"].get(i)?)?.as_f32()?,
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
}

pub fn parse(data: &[u8]) -> Result<KvValue> {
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
    let mut r = Reader { version: h.version, types, objects, main, side, strings, blobs: blobs.into_iter(), free: MAX_FREE_ITEMS };
    let kind = r.kind()?;
    r.value(kind, false, 0)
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

    fn list(&mut self, count: usize, side: bool, depth: usize) -> Result<KvValue> {
        let kind = self.kind()?;
        // types that take no bytes of their own
        if matches!(kind, 1 | 13..=18 | 26 | 27) {
            self.free = self.free.checked_sub(count).ok_or_else(|| bad("a list is too long"))?;
        }
        let mut out = Vec::with_capacity(count.min(self.main.by4.len() + self.main.by1.len() + self.side.by4.len() + 16));
        for _ in 0..count {
            out.push(self.value(kind, side, depth + 1)?);
        }
        Ok(KvValue::Array(out))
    }

    fn value(&mut self, kind: u8, side: bool, depth: usize) -> Result<KvValue> {
        use KvValue::*;
        if depth > MAX_DEPTH {
            return Err(bad("nested too deep"));
        }
        let lanes = if side { &mut self.side } else { &mut self.main };
        Ok(match kind {
            1 => Null,
            2 => Bool(take::<1>(&mut lanes.by1)?[0] != 0),
            3 => Int(i64::from_le_bytes(take(&mut lanes.by8)?)),
            4 => UInt(u64::from_le_bytes(take(&mut lanes.by8)?)),
            5 => Float(f64::from_le_bytes(take(&mut lanes.by8)?)),
            6 => String(self.string()?),
            7 if self.version < 2 => {
                let len = u32::from_le_bytes(take(&mut self.main.by4)?) as usize;
                let part = slice(self.main.by1, 0, len).ok_or_else(cut)?;
                self.main.by1 = &self.main.by1[len..];
                Binary(part.to_vec())
            }
            7 => Binary(self.blobs.next().ok_or_else(|| bad("a binary value is missing"))?),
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
                Array(out)
            }
            9 => {
                let lengths = if self.version >= 5 { &mut self.objects } else { &mut self.main.by4 };
                let count = u32::from_le_bytes(take(lengths)?);
                let mut out = BTreeMap::new();
                for _ in 0..count {
                    let kind = self.kind()?;
                    let name = self.string()?;
                    out.insert(name, self.value(kind, false, depth + 1)?);
                }
                Object(out)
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
            17 => Float(0.0),
            18 => Float(1.0),
            19 => Float(f32::from_le_bytes(take(&mut lanes.by4)?).into()),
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
