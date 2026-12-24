//! Vertex and index buffers and the pieces that are drawn from them.
//! Buffer layouts and packed normals follow ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
use crate::bytes::{array, f32_at, size_at, slice, u16_at, u32_at};
use crate::error::{Result, Source2Error};
use crate::kv3::KvValue;
use crate::math::{Vec3, direction, point_to_gltf};
use crate::resource::Resource;
use std::cmp::Ordering;

fn bad(m: impl Into<String>) -> Source2Error {
    Source2Error::Model(m.into())
}

/// Pixel and vertex format numbers of DirectX.
mod dxgi {
    pub const RGBA32_FLOAT: u32 = 2;
    pub const RGBA32_SINT: u32 = 4;
    pub const RGB32_FLOAT: u32 = 6;
    pub const RGBA16_UNORM: u32 = 11;
    pub const RGBA16_UINT: u32 = 12;
    pub const RGBA16_SINT: u32 = 14;
    pub const RG32_FLOAT: u32 = 16;
    pub const RGBA8_UNORM: u32 = 28;
    pub const RGBA8_UINT: u32 = 30;
    pub const RG16_FLOAT: u32 = 34;
    pub const RG16_UNORM: u32 = 35;
    pub const RG16_SNORM: u32 = 37;
    pub const RG16_SINT: u32 = 38;
    pub const R32_UINT: u32 = 42;
}
use dxgi::*;

struct Field {
    name: String,
    index: u32,
    format: u32,
    offset: usize,
}

pub struct VertexBuffer {
    count: usize,
    stride: usize,
    fields: Vec<Field>,
    data: Vec<u8>,
}

pub struct IndexBuffer {
    pub count: usize,
    size: usize,
    data: Vec<u8>,
}

impl IndexBuffer {
    fn at(&self, i: usize) -> Option<u32> {
        if self.size == 2 { u16_at(&self.data, i * 2).map(u32::from) } else { u32_at(&self.data, i * 4) }
    }
}

#[derive(Default)]
pub struct Buffers {
    pub vertex: Vec<VertexBuffer>,
    pub index: Vec<IndexBuffer>,
}

/// Unpacks a stored buffer to `count * size` bytes.
fn unpack(raw: &[u8], count: usize, size: usize, packed: bool, vertices: bool) -> Result<Vec<u8>> {
    let len = count.checked_mul(size).ok_or_else(|| bad("a buffer is too large"))?;
    if !packed || count == 0 {
        return Ok(slice(raw, 0, len).ok_or_else(|| bad("a buffer is cut"))?.to_vec());
    }
    // the decoders take these for granted
    let fits = if vertices { (1..=256).contains(&size) && size.is_multiple_of(4) } else { matches!(size, 2 | 4) && count.is_multiple_of(3) };
    // neither packs better than this
    if !fits || len / 4096 > raw.len() {
        return Err(bad("a packed buffer has an impossible size"));
    }
    let mut out = vec![0u8; len];
    // SAFETY: `out` has room for `count` items of `size` bytes, the input is given with its length,
    // and the decoders check what they read (meshoptimizer documents them as safe for untrusted data).
    let code = unsafe {
        if vertices {
            meshopt::ffi::meshopt_decodeVertexBuffer(out.as_mut_ptr().cast(), count, size, raw.as_ptr(), raw.len())
        } else {
            meshopt::ffi::meshopt_decodeIndexBuffer(out.as_mut_ptr().cast(), count, size, raw.as_ptr(), raw.len())
        }
    };
    if code == 0 { Ok(out) } else { Err(bad("a packed buffer is damaged")) }
}

impl Buffers {
    /// A block of its own with every buffer of the mesh.
    pub fn from_block(block: &[u8]) -> Result<Self> {
        let cut = || bad("the buffer block is cut");
        let n = |at: usize| size_at(block, at).ok_or_else(cut);
        let (vertex_at, vertex_count) = (n(0)?, n(4)?);
        let (index_at, index_count) = (n(8)?.checked_add(8).ok_or_else(cut)?, n(12)?);
        const RECORD: usize = 24;
        if vertex_count > block.len() / RECORD || index_count > block.len() / RECORD {
            return Err(cut());
        }
        let read = |at: usize, vertices: bool| -> Result<(usize, usize, Vec<Field>, Vec<u8>)> {
            let (count, size) = (n(at)?, n(at + 4)?);
            if size & 0x800_0000 != 0 {
                return Err(Source2Error::UnsupportedFormat("ZSTD in a model's buffers".into()));
            }
            let packed = size & 0x400_0000 == 0;
            let size = size & 0x3ff_ffff;
            let fields_at = n(at + 8)?.checked_add(at + 8).ok_or_else(cut)?;
            let fields = n(at + 12)?;
            const FIELD: usize = 56;
            slice(block, fields_at, fields.checked_mul(FIELD).ok_or_else(cut)?).ok_or_else(cut)?;
            let fields = (0..fields)
                .map(|i| {
                    let at = fields_at + i * FIELD;
                    let name = slice(block, at, 32)?;
                    let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(32)];
                    Some(Field { name: String::from_utf8_lossy(name).to_ascii_uppercase(), index: u32_at(block, at + 32)?, format: u32_at(block, at + 36)?, offset: size_at(block, at + 40)? })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(cut)?;
            let raw = slice(block, n(at + 16)?.checked_add(at + 16).ok_or_else(cut)?, n(at + 20)?).ok_or_else(cut)?;
            let packed = packed && count.checked_mul(size).is_none_or(|len| len > raw.len());
            Ok((count, size, fields, unpack(raw, count, size, packed, vertices)?))
        };
        let mut out = Self::default();
        for i in 0..vertex_count {
            let (count, stride, fields, data) = read(vertex_at.checked_add(i * RECORD).ok_or_else(cut)?, true)?;
            out.vertex.push(VertexBuffer { count, stride, fields, data });
        }
        for i in 0..index_count {
            let (count, size, _, data) = read(index_at.checked_add(i * RECORD).ok_or_else(cut)?, false)?;
            out.index.push(IndexBuffer { count, size, data });
        }
        Ok(out)
    }

    /// Buffers in blocks of the model's file, listed in its key-values.
    pub fn from_list(res: &Resource, mesh: &KvValue) -> Result<Self> {
        let mut out = Self::default();
        let read = |b: &KvValue, vertices: bool| -> Result<(usize, usize, Vec<u8>)> {
            let (count, size) = (b.index("m_nElementCount").ok_or_else(|| bad("a buffer has no size"))?, b.index("m_nElementSizeInBytes").ok_or_else(|| bad("a buffer has no size"))?);
            if b.flag("m_bCompressedZSTD") || b.flag("m_bCompressedZ3") || b.flag("m_bMeshoptIndexSequence") {
                return Err(Source2Error::UnsupportedFormat("the packing of a model's buffers".into()));
            }
            let raw = match b.get("m_pData") {
                Some(KvValue::Binary(raw)) => raw,
                _ => b.index("m_nBlockIndex").and_then(|i| res.bytes_of(res.blocks.get(i)?)).ok_or_else(|| bad("a buffer is missing"))?,
            };
            let packed = b.get("m_bMeshoptCompressed").map_or(Some(raw.len()) != count.checked_mul(size), |_| b.flag("m_bMeshoptCompressed"));
            Ok((count, size, unpack(raw, count, size, packed, vertices)?))
        };
        for b in mesh.list("m_vertexBuffers") {
            let (count, stride, data) = read(b, true)?;
            let fields = b
                .list("m_inputLayoutFields")
                .iter()
                .filter_map(|f| {
                    let name = match f.get("m_pSemanticName")? {
                        KvValue::String(s) => s.clone(),
                        KvValue::Binary(b) => String::from_utf8_lossy(b).trim_end_matches('\0').to_string(),
                        _ => return None,
                    };
                    Some(Field { name: name.to_ascii_uppercase(), index: f.get("m_nSemanticIndex")?.as_u32()?, format: f.get("m_Format")?.as_u32()?, offset: f.index("m_nOffset")? })
                })
                .collect();
            out.vertex.push(VertexBuffer { count, stride, fields, data });
        }
        for b in mesh.list("m_indexBuffers") {
            let (count, size, data) = read(b, false)?;
            out.index.push(IndexBuffer { count, size, data });
        }
        Ok(out)
    }
}

/// One value of every vertex.
#[derive(Clone, Copy)]
struct Channel<'a> {
    buffer: &'a VertexBuffer,
    format: u32,
    offset: usize,
}

impl Channel<'_> {
    fn bytes<const N: usize>(&self, vertex: u32) -> [u8; N] {
        array(&self.buffer.data, vertex as usize * self.buffer.stride + self.offset).unwrap_or([0; N])
    }

    fn floats<const N: usize>(&self, vertex: u32) -> [f32; N] {
        let at = vertex as usize * self.buffer.stride + self.offset;
        std::array::from_fn(|i| f32_at(&self.buffer.data, at + i * 4).unwrap_or(0.0))
    }

    fn words<const N: usize>(&self, vertex: u32) -> [u16; N] {
        let at = vertex as usize * self.buffer.stride + self.offset;
        std::array::from_fn(|i| u16_at(&self.buffer.data, at + i * 2).unwrap_or(0))
    }

    fn normal(&self, v: u32) -> Vec3 {
        match self.format {
            RGB32_FLOAT => self.floats(v),
            R32_UINT => octahedral(u32::from_le_bytes(self.bytes(v))),
            _ => {
                let [x, y] = self.bytes(v);
                old_normal(x, y)
            }
        }
    }

    fn uv(&self, v: u32) -> [f32; 2] {
        match self.format {
            RG32_FLOAT => self.floats(v),
            RG16_FLOAT => self.words(v).map(half),
            RG16_UNORM => self.words(v).map(|w| w as f32 / 65535.0),
            _ => self.words(v).map(|w| (w as i16 as f32 / 32767.0).max(-1.0)),
        }
    }

    fn color(&self, v: u32) -> [f32; 4] {
        if self.format == RGBA32_FLOAT {
            return self.floats(v);
        }
        let [r, g, b, a] = self.bytes(v);
        [linear(r), linear(g), linear(b), a as f32 / 255.0]
    }

    fn joints(&self, v: u32) -> [u16; 8] {
        let mut out = [0; 8];
        match self.format {
            RGBA8_UINT | RGBA8_UNORM => out[..4].copy_from_slice(&self.bytes::<4>(v).map(u16::from)),
            // eight bytes under the name of four words
            RGBA16_UINT => out = self.bytes::<8>(v).map(u16::from),
            RGBA32_SINT => out = self.words(v),
            RG16_SINT => {
                let [a, b] = self.words(v);
                out[..4].copy_from_slice(&[a, b, b, b]);
            }
            _ => out[..4].copy_from_slice(&self.words::<4>(v)),
        }
        out
    }

    fn weights(&self, v: u32) -> [f32; 8] {
        let mut out = [0.0; 8];
        match self.format {
            RGBA8_UNORM => out[..4].copy_from_slice(&self.bytes::<4>(v).map(|b| b as f32 / 255.0)),
            RGBA16_UNORM => out = self.bytes::<8>(v).map(|b| b as f32 / 255.0),
            _ => out[..2].copy_from_slice(&self.words::<2>(v).map(|w| w as f32 / 65535.0)),
        }
        out
    }
}

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn half(v: u16) -> f32 {
    let sign = if v & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exp, frac) = ((v >> 10 & 31) as i32, (v & 1023) as f32);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => if frac == 0.0 { f32::INFINITY } else { f32::NAN },
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// A direction folded onto a square, 10 bits a side.
fn octahedral(packed: u32) -> Vec3 {
    let side = |shift: u32| (packed >> shift & 0x3ff) as f32 / 1023.0 * 2.0 - 1.0;
    let (x, y) = (side(12), side(22));
    let z = 1.0 - x.abs() - y.abs();
    let fold = (-z).clamp(0.0, 1.0);
    let back = |v: f32| if v >= 0.0 { v - fold } else { v + fold };
    direction([back(x), back(y), z]).unwrap_or([0., 0., 1.])
}

/// Two bytes, each with a sign in its half and another inside it.
fn old_normal(x: u8, y: u8) -> Vec3 {
    // distance from the middle and on which side of it
    let split = |v: f32, half: f32| if v < half { (half - 1.0 - v, -1.0) } else { (v - half, 1.0) };
    let (x, z_sign) = split(x as f32, 128.0);
    let (y, _) = split(y as f32, 128.0);
    let ((x, x_sign), (y, y_sign)) = (split(x, 64.0), split(y, 64.0));
    let (x, y) = (x / 63.0, y / 63.0);
    let z = 1.0 - x - y;
    let len = (x * x + y * y + z * z).sqrt();
    [x * x_sign / len, y * y_sign / len, z * z_sign / len]
}

/// What a piece of a model is drawn from, only the vertices it uses.
#[derive(Default)]
pub struct Piece {
    pub material: Option<String>,
    pub positions: Vec<Vec3>,
    pub normals: Option<Vec<Vec3>>,
    pub uvs: Option<Vec<[f32; 2]>>,
    pub colors: Option<Vec<[f32; 4]>>,
    pub skin: Option<PieceSkin>,
    pub indices: Vec<u32>,
}

pub struct PieceSkin {
    /// More than four bones on a vertex.
    pub wide: bool,
    pub joints: Vec<[u16; 8]>,
    pub weights: Vec<[f32; 8]>,
}

fn draw_calls(mesh: &KvValue) -> impl Iterator<Item = &KvValue> {
    mesh.list("m_sceneObjects").iter().flat_map(|o| o.list("m_drawCalls"))
}

/// A part taken out of the model keeps its draw calls but draws nothing.
pub fn draws_nothing(mesh: &KvValue) -> bool {
    let mut calls = draw_calls(mesh).peekable();
    calls.peek().is_some() && calls.all(|c| c.get("m_nIndexCount").and_then(|n| n.as_i64()) == Some(0))
}

/// The mesh's pieces in drawing order. `bones` turns its bone numbers into the model's.
pub fn read_mesh(mesh: &KvValue, buffers: &Buffers, bones: Option<&[u16]>) -> Result<Vec<Piece>> {
    let equal = mesh.get("m_skeleton").and_then(|s| s.index("m_nBoneWeightCount")).filter(|n| (1..=8).contains(n));
    let reader = PieceReader { buffers, bones, equal };
    let mut pieces = vec![];
    for call in draw_calls(mesh) {
        if let Some(p) = reader.piece(call)? {
            pieces.push(p);
        }
    }
    if pieces.is_empty() {
        pieces.push(reader.whole()?);
    }
    Ok(pieces)
}

struct PieceReader<'a> {
    buffers: &'a Buffers,
    bones: Option<&'a [u16]>,
    equal: Option<usize>,
}

impl PieceReader<'_> {
    fn piece(&self, call: &KvValue) -> Result<Option<Piece>> {
        let handle = |b: &KvValue| b.index("m_hBuffer");
        let Some(index) = call.get("m_indexBuffer").and_then(handle).and_then(|i| self.buffers.index.get(i)) else { return Ok(None) };
        // the buffers the call names first, then the others
        let mut order: Vec<usize> = call.list("m_vertexBuffers").iter().filter_map(handle).filter(|i| *i < self.buffers.vertex.len()).collect();
        order.sort();
        order.dedup();
        order.extend((0..self.buffers.vertex.len()).filter(|i| !call.list("m_vertexBuffers").iter().any(|b| handle(b) == Some(*i))));
        let int = |key: &str| call.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
        let start = usize::try_from(int("m_nStartIndex")).unwrap_or(0).min(index.count);
        let count = usize::try_from(int("m_nIndexCount")).unwrap_or(0).min(index.count - start);
        let base = int("m_nBaseVertex");
        let raw = (start..start + count).filter_map(|i| index.at(i)).map(|v| v as i64 + base);
        let Some(mut piece) = self.read(&order, raw, true)? else { return Ok(None) };
        piece.material = call.text("m_material").or_else(|| call.text("m_pMaterial")).filter(|m| !m.is_empty()).map(str::to_string);
        Ok(Some(piece))
    }

    fn whole(&self) -> Result<Piece> {
        let index = self.buffers.index.first().ok_or_else(|| bad("the mesh has no indices"))?;
        let raw = (0..index.count).filter_map(|i| index.at(i)).map(i64::from);
        self.read(&[0], raw, false)?.ok_or_else(|| bad("the mesh draws nothing"))
    }

    fn read(&self, order: &[usize], raw: impl Iterator<Item = i64>, only_used: bool) -> Result<Option<Piece>> {
        let list: Vec<&VertexBuffer> = order.iter().filter_map(|i| self.buffers.vertex.get(*i)).collect();
        let channel = |fits: &dyn Fn(&VertexBuffer, &Field) -> bool, best: &dyn Fn(&Field) -> u32| {
            list.iter().find_map(|b| {
                let f = b.fields.iter().filter(|f| fits(b, f)).min_by_key(|f| best(f))?;
                Some(Channel { buffer: b, format: f.format, offset: f.offset })
            })
        };
        let place = channel(&|_, f| f.name == "POSITION", &|f| f.index).ok_or_else(|| bad("the mesh has no positions"))?;
        if place.format != RGB32_FLOAT {
            return Err(Source2Error::UnsupportedFormat(format!("positions in format {}", place.format)));
        }
        let total = place.buffer.count;
        let named = |name: &'static str, formats: &'static [u32]| channel(&move |b, f| b.count == total && (f.name == name || f.name.strip_suffix('S') == Some(name)) && formats.contains(&f.format), &|f| f.index);
        let normal = named("NORMAL", &[RGB32_FLOAT, RGBA8_UNORM, R32_UINT]);
        let uv = named("TEXCOORD", &[RG32_FLOAT, RG16_FLOAT, RG16_UNORM, RG16_SNORM]);
        let color = named("COLOR", &[RGBA8_UNORM, RGBA32_FLOAT]);
        let joints = named("BLENDINDICES", &[RGBA8_UINT, RGBA8_UNORM, RGBA16_UINT, RG16_SINT, RGBA16_SINT, RGBA32_SINT]);
        let weights = named("BLENDWEIGHT", &[RGBA8_UNORM, RGBA16_UNORM, RG16_UNORM]);

        let mut indices: Vec<u32> = raw.filter(|v| (0..total as i64).contains(v)).map(|v| v as u32).collect();
        indices.truncate(indices.len() / 3 * 3);
        if indices.is_empty() {
            return Ok(None);
        }
        let used: Vec<u32> = if only_used {
            let mut place_of = vec![u32::MAX; total];
            let mut used = vec![];
            for i in &mut indices {
                let new = &mut place_of[*i as usize];
                if *new == u32::MAX {
                    *new = used.len() as u32;
                    used.push(*i);
                }
                *i = *new;
            }
            used
        } else {
            (0..total as u32).collect()
        };
        fn all<T>(used: &[u32], read: impl Fn(u32) -> T) -> Vec<T> {
            used.iter().map(|v| read(*v)).collect()
        }
        let skin = joints.and_then(|j| self.skin(&used, j, weights));
        Ok(Some(Piece {
            material: None,
            positions: all(&used, |v| point_to_gltf(place.floats(v))),
            normals: normal.map(|n| all(&used, |v| point_to_gltf(n.normal(v)))),
            uvs: uv.map(|u| all(&used, |v| u.uv(v))),
            colors: color.map(|c| all(&used, |v| c.color(v))),
            skin,
            indices,
        }))
    }

    fn skin(&self, used: &[u32], joints: Channel, weights: Option<Channel>) -> Option<PieceSkin> {
        let equal = self.equal.map(|n| std::array::from_fn(|i| if i < n { 1.0 / n as f32 } else { 0.0 }));
        if weights.is_none() && equal.is_none() {
            return None;
        }
        let wide = matches!(joints.format, RGBA16_UINT | RGBA32_SINT) || weights.is_some_and(|w| w.format == RGBA16_UNORM);
        let mut out = PieceSkin { wide, joints: Vec::with_capacity(used.len()), weights: Vec::with_capacity(used.len()) };
        for v in used {
            let bones = joints.joints(*v).map(|j| self.bones.map_or(j, |b| b.get(j as usize).copied().unwrap_or(0)));
            let w = weights.map_or_else(|| equal.unwrap_or_default(), |w| w.weights(*v));
            let mut pairs: [(u16, f32); 8] = std::array::from_fn(|i| (bones[i], w[i]));
            pairs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
            let sum: f32 = pairs.iter().map(|p| p.1).sum();
            if sum > 0.0 {
                pairs.iter_mut().for_each(|p| p.1 /= sum);
            } else {
                pairs[0].1 = 1.0;
            }
            out.joints.push(pairs.map(|p| p.0));
            out.weights.push(pairs.map(|p| p.1));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves() {
        assert_eq!([0x3c00, 0xc000, 0x3555, 0, 1].map(half), [1.0, -2.0, 0.333_251_95, 0.0, 5.960_464_5e-8]);
        assert!(half(0x7c00).is_infinite() && half(0x7e00).is_nan());
    }

    #[test]
    fn normals_have_length_one() {
        for i in 0..=255u8 {
            for n in [old_normal(i, i.wrapping_mul(31)), octahedral((i as u32).wrapping_mul(0x0123_4567))] {
                assert!((n.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5, "{n:?}");
            }
        }
        // the middle of the square is straight up, its corner straight down
        assert!(octahedral(512 << 12 | 512 << 22)[2] > 0.99);
        assert!(octahedral(1023 << 12 | 1023 << 22)[2] < -0.99);
    }
}
