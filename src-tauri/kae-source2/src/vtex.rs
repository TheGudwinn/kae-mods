//! Compiled textures. The header follows ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
use crate::bytes::{size_at, slice, u16_at, u32_at};
use crate::error::{Result, Source2Error};
use crate::resource::Resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VtexFormat {
    Unknown,
    Dxt1,
    Dxt5,
    I8,
    Rgba8888,
    R16,
    Rg1616,
    Rgba16161616,
    R16f,
    Rg1616f,
    Rgba16161616f,
    R32f,
    Rg3232f,
    Rgb323232f,
    Rgba32323232f,
    JpegRgba8888,
    PngRgba8888,
    JpegDxt5,
    PngDxt5,
    Bc6h,
    Bc7,
    Ati2n,
    Ia88,
    Etc2,
    Etc2Eac,
    R11Eac,
    Rg11Eac,
    Ati1n,
    Bgra8888,
}

use VtexFormat::*;

/// By their number in the file.
const FORMATS: [VtexFormat; 29] = [
    Unknown, Dxt1, Dxt5, I8, Rgba8888, R16, Rg1616, Rgba16161616, R16f, Rg1616f, Rgba16161616f, R32f, Rg3232f, Rgb323232f, Rgba32323232f, JpegRgba8888, PngRgba8888, JpegDxt5,
    PngDxt5, Bc6h, Bc7, Ati2n, Ia88, Etc2, Etc2Eac, R11Eac, Rg11Eac, Ati1n, Bgra8888,
];

fn unsupported(m: impl Into<String>) -> Source2Error {
    Source2Error::UnsupportedFormat(m.into())
}

fn bad(m: impl Into<String>) -> Source2Error {
    Source2Error::Resource(m.into())
}

impl VtexFormat {
    /// Bytes one level of this size takes when it is not packed.
    pub fn mip_byte_size(self, width: u32, height: u32) -> Result<usize> {
        let (w, h) = (width as usize, height as usize);
        let (units, bytes) = match self {
            Dxt1 | Ati1n => (w.div_ceil(4).checked_mul(h.div_ceil(4)), 8),
            Dxt5 | Bc6h | Bc7 | Ati2n => (w.div_ceil(4).checked_mul(h.div_ceil(4)), 16),
            Rgba8888 | Bgra8888 => (w.checked_mul(h), 4),
            Ia88 => (w.checked_mul(h), 2),
            I8 => (w.checked_mul(h), 1),
            Rgba16161616 | Rgba16161616f => (w.checked_mul(h), 8),
            other => return Err(unsupported(format!("no fixed size for {other:?}"))),
        };
        units.and_then(|u| u.checked_mul(bytes)).ok_or_else(|| bad("texture is too large"))
    }

    pub(crate) fn is_picture_file(self) -> bool {
        matches!(self, JpegRgba8888 | PngRgba8888 | JpegDxt5 | PngDxt5)
    }
}

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct VtexHeader {
    pub width: u16,
    pub height: u16,
    pub depth: u16,
    pub flags: u16,
    pub format: VtexFormat,
    pub num_mip_levels: u8,
    /// The first byte of the file that belongs to neither the header nor its additions.
    pub data_offset: usize,
    /// Where the header starts.
    start: usize,
}

const HEADER: usize = 40;
const EXTRA_ENTRY: usize = 12;
/// The addition that lists the stored size of every level.
const EXTRA_MIP_SIZES: u32 = 4;
const LZ4: u32 = 1;

/// Stored sizes, the full level first, and where the pixels start.
struct Packed {
    sizes: Vec<usize>,
    start: usize,
}

impl VtexHeader {
    pub fn parse(res: &Resource) -> Result<Self> {
        let block = res.section("DATA").ok_or_else(|| bad("no DATA block"))?;
        let (data, at) = (&res.data, block.offset);
        if block.size < HEADER {
            return Err(bad("texture header is cut"));
        }
        let short = |o: usize| u16_at(data, at + o).ok_or_else(|| bad("texture header is cut"));
        let [format, num_mip_levels] = short(26)?.to_le_bytes();
        let mut head = Self {
            flags: short(2)?,
            width: short(20)?,
            height: short(22)?,
            depth: short(24)?,
            format: *FORMATS.get(format as usize).ok_or_else(|| unsupported(format!("texture format {format}")))?,
            num_mip_levels,
            data_offset: at + HEADER,
            start: at,
        };
        let mut end = head.data_offset;
        for (_, from, to) in head.extras(data)? {
            end = end.max(from).max(to);
        }
        if let Some((table, count)) = head.extra_table(data) {
            end = end.max(table + count * EXTRA_ENTRY);
        }
        head.data_offset = end;
        Ok(head)
    }

    fn extra_table(&self, data: &[u8]) -> Option<(usize, usize)> {
        let count = size_at(data, self.start + 36)?;
        let table = size_at(data, self.start + 32)?.checked_add(self.start + 32)?;
        (count > 0).then_some((table, count))
    }

    /// Kind, first and last byte of every addition.
    fn extras(&self, data: &[u8]) -> Result<Vec<(u32, usize, usize)>> {
        let Some((table, count)) = self.extra_table(data) else { return Ok(vec![]) };
        let outside = || bad("texture additions leave the file");
        slice(data, table, count.checked_mul(EXTRA_ENTRY).ok_or_else(outside)?).ok_or_else(outside)?;
        (0..count)
            .map(|i| {
                let at = table + i * EXTRA_ENTRY;
                let read = || {
                    let from = size_at(data, at + 4)?.checked_add(at + 4)?;
                    let to = from.checked_add(size_at(data, at + 8)?)?;
                    (to <= data.len()).then_some((u32_at(data, at)?, from, to))
                };
                read().ok_or_else(outside)
            })
            .collect()
    }

    fn packed(&self, data: &[u8]) -> Option<Packed> {
        let (_, at, _) = self.extras(data).ok()?.into_iter().find(|e| e.0 == EXTRA_MIP_SIZES)?;
        if u32_at(data, at)? != LZ4 {
            return None;
        }
        let from = size_at(data, at + 4)?.checked_add(at + 4)?;
        let count = size_at(data, at + 8)?;
        if count > self.levels() as usize {
            return None;
        }
        let sizes = slice(data, from, count * 4)?.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c) as usize).collect();
        Some(Packed { sizes, start: self.data_offset.max(from + count * 4) })
    }

    /// Whether the levels are compressed on top of the pixel format.
    pub fn stores_packed_mips(&self, data: &[u8]) -> bool {
        self.packed(data).is_some()
    }

    fn levels(&self) -> u32 {
        self.num_mip_levels.max(1) as u32
    }

    fn level_size(&self, level: u32) -> (u32, u32) {
        let side = |v: u16| (v as u32).checked_shr(level).unwrap_or(0).max(1);
        (side(self.width), side(self.height))
    }

    fn level_bytes(&self, level: u32) -> Result<usize> {
        let (w, h) = self.level_size(level);
        self.format.mip_byte_size(w, h)
    }

    /// The largest level whose longer side is at most `max_side`, or the smallest one there is.
    pub fn decode_preview(&self, data: &[u8], max_side: u32) -> Result<DecodedTexture> {
        let fits = |l: &u32| {
            let (w, h) = self.level_size(*l);
            w.max(h) <= max_side
        };
        self.decode_level(data, (0..self.levels()).find(fits).unwrap_or(self.levels() - 1))
    }

    /// Level 0 is the full picture.
    pub fn decode_level(&self, data: &[u8], level: u32) -> Result<DecodedTexture> {
        if level >= self.levels() {
            return Err(bad(format!("no level {level}")));
        }
        if self.format.is_picture_file() {
            return self.picture_file(data);
        }
        let (w, h) = self.level_size(level);
        let size = self.level_bytes(level)?;
        let cut = || bad("the pixels are cut");
        let pixels = match self.packed(data) {
            Some(p) => {
                // the smallest level comes first
                let stored = |l: u32| p.sizes.get(l as usize).copied().map_or_else(|| self.level_bytes(l), Ok);
                let mut at = p.start;
                for l in level + 1..self.levels() {
                    at = at.checked_add(stored(l)?).ok_or_else(cut)?;
                }
                let len = stored(level)?;
                let raw = slice(data, at, len).ok_or_else(cut)?;
                if len == size {
                    raw.into()
                } else {
                    if size / 256 > len {
                        return Err(cut());
                    }
                    let mut out = vec![0; size];
                    match lz4_flex::block::decompress_into(raw, &mut out) {
                        Ok(n) if n == size => std::borrow::Cow::Owned(out),
                        _ => return Err(bad("packed pixels are damaged")),
                    }
                }
            }
            None => {
                let mut after = 0;
                let mut total = 0;
                for l in 0..self.levels() {
                    let n = self.level_bytes(l)?;
                    total += n;
                    if l > level {
                        after += n;
                    }
                }
                // the pixels end the file: additions may be followed by a gap the header does not mention
                let start = data.len().checked_sub(total).map_or(self.data_offset, |tail| tail.max(self.data_offset));
                slice(data, start + after, size).ok_or_else(cut)?.into()
            }
        };
        Ok(DecodedTexture { width: w, height: h, rgba: self.to_rgba(&pixels, w as usize, h as usize)? })
    }

    fn picture_file(&self, data: &[u8]) -> Result<DecodedTexture> {
        let raw = data.get(self.data_offset..).ok_or_else(|| bad("the pixels are cut"))?;
        let picture = image::load_from_memory(raw).map_err(|e| bad(format!("picture inside a texture: {e}")))?.to_rgba8();
        Ok(DecodedTexture { width: picture.width(), height: picture.height(), rgba: picture.into_raw() })
    }

    fn to_rgba(&self, pixels: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
        let swapped = |mut px: Vec<u8>| {
            px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
            px
        };
        let decode = match self.format {
            Rgba8888 => return Ok(pixels.to_vec()),
            Bgra8888 => return Ok(swapped(pixels.to_vec())),
            Dxt1 => texture2ddecoder::decode_bc1,
            Dxt5 => texture2ddecoder::decode_bc3,
            Bc7 => texture2ddecoder::decode_bc7,
            Ati1n => texture2ddecoder::decode_bc4,
            Ati2n => texture2ddecoder::decode_bc5,
            Bc6h => |d: &[u8], w: usize, h: usize, o: &mut [u32]| texture2ddecoder::decode_bc6(d, w, h, o, false),
            other => return Err(unsupported(format!("cannot show {other:?}"))),
        };
        let mut out = vec![0u32; w * h];
        decode(pixels, w, h, &mut out).map_err(bad)?;
        Ok(out.into_iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]).collect())
    }
}
