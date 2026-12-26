//! Writing changed pixels back into a compiled texture. The file keeps its format, size, mip count and every byte
//! that is not a pixel; only textures whose mips are stored as they are (not LZ4-packed) are handled.
use crate::error::{Result, Source2Error};
use crate::resource::Resource;
use crate::vtex::{VtexFormat, VtexHeader};

/// Whether `repaint` can handle this texture.
pub fn writable(bytes: Vec<u8>) -> bool {
    Resource::parse(bytes).and_then(|res| VtexHeader::parse(&res).map(|head| check(&head, &res.data).is_ok())).unwrap_or(false)
}

fn check(head: &VtexHeader, data: &[u8]) -> Result<()> {
    if !matches!(head.format, VtexFormat::Bc7 | VtexFormat::Rgba8888 | VtexFormat::Bgra8888) {
        return Err(Source2Error::UnsupportedFormat(format!("cannot write {:?}", head.format)));
    }
    if head.depth > 1 || head.stores_packed_mips(data) {
        return Err(Source2Error::UnsupportedFormat("packed or layered texture".into()));
    }
    Ok(())
}

/// Runs `change` over the pixels (RGBA) of every mip level and encodes them again.
pub fn repaint(bytes: Vec<u8>, change: impl Fn([u8; 4]) -> [u8; 4] + Sync) -> Result<Vec<u8>> {
    rewrite(bytes, |_, _, _| {}, change)
}

/// Lets `draw` change the pixels (RGBA, with the width and height) of every mip level and encodes them again.
pub fn redraw(bytes: Vec<u8>, draw: impl Fn(u32, u32, &mut Vec<u8>)) -> Result<Vec<u8>> {
    rewrite(bytes, draw, |px| px)
}

fn rewrite(bytes: Vec<u8>, draw: impl Fn(u32, u32, &mut Vec<u8>), change: impl Fn([u8; 4]) -> [u8; 4] + Sync) -> Result<Vec<u8>> {
    let res = Resource::parse(bytes)?;
    let head = VtexHeader::parse(&res)?;
    check(&head, &res.data)?;
    let size = |level: u32| ((head.width as u32 >> level).max(1), (head.height as u32 >> level).max(1));
    let mips = head.num_mip_levels.max(1) as u32;
    let mut out = res.data.clone();
    // smallest mip first, the pixels end the file
    let mut end = out.len();
    for level in 0..mips {
        let (w, h) = size(level);
        let len = head.format.mip_byte_size(w, h)?;
        let start = end
            .checked_sub(len)
            .filter(|s| *s >= head.data_offset)
            .ok_or_else(|| Source2Error::Resource("pixels do not fit the header".into()))?;
        let mut rgba = head.decode_level(&res.data, level)?.rgba;
        draw(w, h, &mut rgba);
        if rgba.len() != w as usize * h as usize * 4 {
            return Err(Source2Error::Resource("the drawing has another size".into()));
        }
        if head.format != VtexFormat::Bc7 {
            for px in rgba.chunks_exact_mut(4) {
                let new = change([px[0], px[1], px[2], px[3]]);
                px.copy_from_slice(&new);
            }
        }
        match head.format {
            VtexFormat::Bc7 => encode_bc7(&rgba, w as usize, h as usize, &mut out[start..end], &change),
            VtexFormat::Bgra8888 => {
                rgba.chunks_exact_mut(4).for_each(|px| px.swap(0, 2));
                out[start..end].copy_from_slice(&rgba);
            }
            _ => out[start..end].copy_from_slice(&rgba),
        }
        end = start;
    }
    Ok(out)
}

/// `change` runs here and not before: this part uses several cores.
fn encode_bc7(rgba: &[u8], w: usize, h: usize, out: &mut [u8], change: &(impl Fn([u8; 4]) -> [u8; 4] + Sync)) {
    let across = w.div_ceil(4);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).div_ceil(2);
    let rows = h.div_ceil(4).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (part, chunk) in out.chunks_mut(rows * across * 16).enumerate() {
            s.spawn(move || {
                for (i, block) in chunk.chunks_exact_mut(16).enumerate() {
                    let (bx, by) = (i % across * 4, (part * rows + i / across) * 4);
                    let mut px = [[0f32; 4]; 16];
                    for (n, p) in px.iter_mut().enumerate() {
                        let at = ((by + n / 4).min(h - 1) * w + (bx + n % 4).min(w - 1)) * 4;
                        *p = change([rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]).map(f32::from);
                    }
                    block.copy_from_slice(&bc7_block(&px).to_le_bytes());
                }
            });
        }
    });
}

const WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// One 4x4 block in BC7 mode 6: a line through RGBA with 16 steps, 7 bits per end plus a shared low bit.
fn bc7_block(px: &[[f32; 4]; 16]) -> u128 {
    let mean: [f32; 4] = std::array::from_fn(|c| px.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    // main direction of the colours, by power iteration on their covariance
    let mut cov = [[0f32; 4]; 4];
    for p in px {
        for a in 0..4 {
            for b in 0..4 {
                cov[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    let start = (0..4).max_by(|a, b| cov[*a][*a].total_cmp(&cov[*b][*b])).unwrap_or(0);
    let mut dir = cov[start];
    for _ in 0..6 {
        let next: [f32; 4] = std::array::from_fn(|a| (0..4).map(|b| cov[a][b] * dir[b]).sum());
        let len = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if len < 1e-6 {
            break;
        }
        dir = next.map(|v| v / len);
    }
    let len = dir.iter().map(|v| v * v).sum::<f32>().sqrt();
    if len > 1e-6 {
        dir = dir.map(|v| v / len);
    }
    let along = |p: &[f32; 4]| (0..4).map(|c| (p[c] - mean[c]) * dir[c]).sum::<f32>();
    let (lo, hi) = px.iter().map(along).fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(t), h.max(t)));
    let mut ends = [lo, hi].map(|t| -> [f32; 4] { std::array::from_fn(|c| mean[c] + dir[c] * t) });

    let mut best = pack(px, &ends);
    for _ in 0..2 {
        // with the steps known, the ends that fit them best
        let (mut aa, mut ab, mut bb, mut pa, mut pb) = (0f32, 0f32, 0f32, [0f32; 4], [0f32; 4]);
        for (p, i) in px.iter().zip(best.2) {
            let b = WEIGHTS[i as usize] as f32 / 64.0;
            let a = 1.0 - b;
            aa += a * a;
            ab += a * b;
            bb += b * b;
            for c in 0..4 {
                pa[c] += a * p[c];
                pb[c] += b * p[c];
            }
        }
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-4 {
            break;
        }
        ends = [std::array::from_fn(|c| (pa[c] * bb - pb[c] * ab) / det), std::array::from_fn(|c| (pb[c] * aa - pa[c] * ab) / det)];
        let next = pack(px, &ends);
        if next.0 >= best.0 {
            break;
        }
        best = next;
    }
    let (_, mut ends, mut steps) = best;
    // the first step is stored without its top bit
    if steps[0] > 7 {
        ends.swap(0, 1);
        steps = steps.map(|s| 15 - s);
    }
    let mut bits = 1u128 << 6;
    let mut at = 7;
    let mut put = |v: u128, n: u32| {
        bits |= v << at;
        at += n;
    };
    for c in 0..4 {
        put((ends[0][c] >> 1) as u128, 7);
        put((ends[1][c] >> 1) as u128, 7);
    }
    put((ends[0][0] & 1) as u128, 1);
    put((ends[1][0] & 1) as u128, 1);
    for (i, s) in steps.into_iter().enumerate() {
        put(s as u128, if i == 0 { 3 } else { 4 });
    }
    bits
}

type Packed = (f32, [[u8; 4]; 2], [u8; 16]);

/// Rounds the ends to what the format can hold and picks the nearest step for every pixel.
fn pack(px: &[[f32; 4]; 16], ends: &[[f32; 4]; 2]) -> Packed {
    let ends = ends.map(|e| {
        let with = |low: u8| -> [u8; 4] { e.map(|v| (((v - low as f32) / 2.0).round().clamp(0.0, 127.0) as u8) << 1 | low) };
        let off = |q: &[u8; 4]| (0..4).map(|c| (q[c] as f32 - e[c]).powi(2)).sum::<f32>();
        let (a, b) = (with(0), with(1));
        if off(&a) <= off(&b) { a } else { b }
    });
    let line: [[f32; 4]; 16] = std::array::from_fn(|i| std::array::from_fn(|c| ((ends[0][c] as u32 * (64 - WEIGHTS[i]) + ends[1][c] as u32 * WEIGHTS[i] + 32) >> 6) as f32));
    let mut total = 0.0;
    let steps = std::array::from_fn(|n| {
        let mut near = (f32::MAX, 0u8);
        for (i, q) in line.iter().enumerate() {
            let d = (0..4).map(|c| (q[c] - px[n][c]).powi(2)).sum::<f32>();
            if d < near.0 {
                near = (d, i as u8);
            }
        }
        total += near.0;
        near.1
    });
    (total, ends, steps)
}

/// How far a hue may be from the picked one: fully changed up to the first distance, not at all from the second.
const NEAR: (f32, f32) = (25.0, 50.0);

/// `shift` for the colours around the hue `only` (degrees); `None` = for all. Greys have no hue and stay.
pub fn shift_only(px: [u8; 4], only: Option<f32>, degrees: f32, saturation: f32, brightness: f32) -> [u8; 4] {
    let Some(only) = only else { return shift(px, degrees, saturation, brightness) };
    let Some(hue) = hue_of(px) else { return px };
    let away = ((hue * 60.0 - only + 180.0).rem_euclid(360.0) - 180.0).abs();
    let part = ((NEAR.1 - away) / (NEAR.1 - NEAR.0)).clamp(0.0, 1.0);
    if part == 0.0 {
        return px;
    }
    shift(px, degrees * part, 1.0 + (saturation - 1.0) * part, 1.0 + (brightness - 1.0) * part)
}

/// In sixths of the circle.
fn hue_of(px: [u8; 4]) -> Option<f32> {
    let [r, g, b] = [px[0], px[1], px[2]].map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    Some(match d {
        0.0 => return None,
        _ if max == r => ((g - b) / d).rem_euclid(6.0),
        _ if max == g => (b - r) / d + 2.0,
        _ => (r - g) / d + 4.0,
    })
}

/// Turns the hue by `degrees` and scales saturation and brightness (1 = as it was). Alpha stays.
pub fn shift(px: [u8; 4], degrees: f32, saturation: f32, brightness: f32) -> [u8; 4] {
    let [r, g, b] = [px[0], px[1], px[2]].map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let hue = (hue_of(px).unwrap_or(0.0) + degrees / 60.0).rem_euclid(6.0);
    let s = if max == 0.0 { 0.0 } else { (d / max * saturation).clamp(0.0, 1.0) };
    let v = (max * brightness).clamp(0.0, 1.0);
    let one = |n: f32| {
        let k = (n + hue).rem_euclid(6.0);
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [one(5.0), one(3.0), one(1.0), px[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(blocks: &[u8], w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0u32; w * h];
        texture2ddecoder::decode_bc7(blocks, w, h, &mut out).unwrap();
        out.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect()
    }

    #[test]
    fn blocks_come_back_close_to_what_went_in() {
        let (w, h) = (32usize, 12usize);
        let src: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 8) as u8, (i / w * 20) as u8, 200 - (i % w * 3) as u8, 255]).collect();
        let mut out = vec![0; w * h];
        encode_bc7(&src, w, h, &mut out, &|p| p);
        let worst = decode(&out, w, h).iter().zip(&src).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 12, "{worst}");
        // one flat colour is exact to the lowest bit
        let flat: Vec<u8> = [10u8, 201, 77, 255].repeat(16);
        let mut out = vec![0; 16];
        encode_bc7(&flat, 4, 4, &mut out, &|p| p);
        assert!(decode(&out, 4, 4).iter().zip(&flat).all(|(a, b)| a.abs_diff(*b) <= 1));
    }

    #[test]
    fn hue_turns_and_the_rest_stays() {
        // one colour only: red turns green, blue and grey stay, orange goes part of the way
        let red = |px| shift_only(px, Some(0.0), 120.0, 1.0, 1.0);
        assert_eq!(red([255, 0, 0, 9]), [0, 255, 0, 9]);
        assert_eq!(red([255, 0, 40, 9]), shift([255, 0, 40, 9], 120.0, 1.0, 1.0), "just below 360 degrees is red too");
        assert_eq!((red([0, 0, 255, 9]), red([80, 80, 80, 9])), ([0, 0, 255, 9], [80, 80, 80, 9]));
        let orange = red([255, 160, 0, 9]);
        assert!(orange != [255, 160, 0, 9] && orange != shift([255, 160, 0, 9], 120.0, 1.0, 1.0));
        assert_eq!(shift([255, 0, 0, 9], 120.0, 1.0, 1.0), [0, 255, 0, 9]);
        assert_eq!(shift([255, 0, 0, 9], 240.0, 1.0, 1.0), [0, 0, 255, 9]);
        assert_eq!(shift([90, 90, 90, 1], 77.0, 1.0, 1.0), [90, 90, 90, 1]);
        assert_eq!(shift([12, 200, 143, 1], 0.0, 1.0, 1.0), [12, 200, 143, 1]);
        assert_eq!(shift([200, 100, 50, 1], 0.0, 0.0, 0.5), [100, 100, 100, 1]);
    }
}
