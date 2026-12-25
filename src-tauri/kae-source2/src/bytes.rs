//! Little-endian reads that never leave the buffer.

pub fn slice(data: &[u8], at: usize, len: usize) -> Option<&[u8]> {
    data.get(at..at.checked_add(len)?)
}

pub fn array<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    slice(data, at, N)?.try_into().ok()
}

pub fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    array(data, at).map(u16::from_le_bytes)
}

pub fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    array(data, at).map(u32::from_le_bytes)
}

pub fn f32_at(data: &[u8], at: usize) -> Option<f32> {
    array(data, at).map(f32::from_le_bytes)
}

/// A u32 used as a position or a size.
pub fn size_at(data: &[u8], at: usize) -> Option<usize> {
    u32_at(data, at).map(|v| v as usize)
}
