//! Turns downloaded glTF models into the launcher's hats: `assets/hats/<id>.bin`.
//! `HATS_RAW` is the folder with one unpacked model per subfolder. Does nothing without it.
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const TRIANGLES: usize = 3000;

type M = [[f32; 4]; 4]; // row major
fn mul(a: M, b: M) -> M {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}
fn local(n: &Value) -> M {
    let f = |k: &str, d: &[f32]| -> Vec<f32> { n.get(k).and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap() as f32).collect()).unwrap_or(d.to_vec()) };
    if n.get("matrix").is_some() {
        let m = f("matrix", &[]); // column major
        return std::array::from_fn(|r| std::array::from_fn(|c| m[c * 4 + r]));
    }
    let (t, q, s) = (f("translation", &[0.0; 3]), f("rotation", &[0.0, 0.0, 0.0, 1.0]), f("scale", &[1.0; 3]));
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = [[0.0; 4]; 4];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = r[i][j] * s[j];
        }
        m[i][3] = t[i];
    }
    m[3][3] = 1.0;
    m
}

struct Gltf {
    j: Value,
    bins: Vec<Vec<u8>>,
    dir: PathBuf,
}
impl Gltf {
    fn read(&self, i: usize) -> Vec<Vec<f64>> {
        let a = &self.j["accessors"][i];
        let v = &self.j["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let n = a["count"].as_u64().unwrap() as usize;
        let parts = match a["type"].as_str().unwrap() { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, _ => 4 };
        let ct = a["componentType"].as_u64().unwrap();
        let size = match ct { 5120 | 5121 => 1, 5122 | 5123 => 2, _ => 4 };
        let stride = v.get("byteStride").and_then(|x| x.as_u64()).unwrap_or(parts as u64 * size as u64) as usize;
        let at = v.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize + a.get("byteOffset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let norm = a.get("normalized").and_then(|x| x.as_bool()).unwrap_or(false);
        let bin = &self.bins[v["buffer"].as_u64().unwrap() as usize];
        (0..n)
            .map(|k| {
                (0..parts)
                    .map(|p| {
                        let b = &bin[at + k * stride + p * size..];
                        match ct {
                            5121 => b[0] as f64 / if norm { 255.0 } else { 1.0 },
                            5123 => u16::from_le_bytes([b[0], b[1]]) as f64 / if norm { 65535.0 } else { 1.0 },
                            5125 => u32::from_le_bytes(b[..4].try_into().unwrap()) as f64,
                            5126 => f32::from_le_bytes(b[..4].try_into().unwrap()) as f64,
                            _ => panic!("component type {ct}"),
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

#[derive(Clone, Copy)]
struct V {
    p: [f32; 3],
    n: [f32; 3],
    uv: [f32; 2],
}
struct Part {
    verts: Vec<V>,
    tris: Vec<[usize; 3]>,
    tint: [f32; 4], // linear
    image: Option<image::RgbaImage>,
}

fn parts(g: &Gltf) -> Vec<Part> {
    let mut out = Vec::new();
    let scene = g.j.get("scene").and_then(|s| s.as_u64()).unwrap_or(0) as usize;
    let identity: M = std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1.0 } else { 0.0 }));
    let mut todo: Vec<(usize, M)> = g.j["scenes"][scene]["nodes"].as_array().unwrap().iter().map(|n| (n.as_u64().unwrap() as usize, identity)).collect();
    while let Some((i, parent)) = todo.pop() {
        let node = &g.j["nodes"][i];
        let m = mul(parent, local(node));
        for c in node.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
            todo.push((c.as_u64().unwrap() as usize, m));
        }
        let Some(mesh) = node.get("mesh").and_then(|x| x.as_u64()) else { continue };
        for pr in g.j["meshes"][mesh as usize]["primitives"].as_array().unwrap() {
            if pr.get("mode").and_then(|x| x.as_u64()).unwrap_or(4) != 4 {
                continue;
            }
            let attr = |k: &str| pr["attributes"].get(k).and_then(|x| x.as_u64()).map(|x| g.read(x as usize));
            let pos = attr("POSITION").unwrap();
            let nor = attr("NORMAL");
            let uv = attr("TEXCOORD_0");
            let col = attr("COLOR_0");
            let verts: Vec<V> = (0..pos.len())
                .map(|k| {
                    let p = &pos[k];
                    let w: [f32; 3] = std::array::from_fn(|r| m[r][0] * p[0] as f32 + m[r][1] * p[1] as f32 + m[r][2] * p[2] as f32 + m[r][3]);
                    let n = nor.as_ref().map(|n| &n[k]);
                    let nw: [f32; 3] = std::array::from_fn(|r| n.map_or(0.0, |n| m[r][0] * n[0] as f32 + m[r][1] * n[1] as f32 + m[r][2] * n[2] as f32));
                    V { p: w, n: nw, uv: uv.as_ref().map_or([0.0; 2], |u| [u[k][0] as f32, u[k][1] as f32]) }
                })
                .collect();
            let idx: Vec<usize> = match pr.get("indices").and_then(|x| x.as_u64()) {
                Some(a) => g.read(a as usize).iter().map(|x| x[0] as usize).collect(),
                None => (0..verts.len()).collect(),
            };
            let mat = pr.get("material").and_then(|x| x.as_u64()).map(|x| g.j["materials"][x as usize].clone()).unwrap_or(Value::Null);
            let sg = &mat["extensions"]["KHR_materials_pbrSpecularGlossiness"];
            let (factor, texture) = if sg.is_object() { (&sg["diffuseFactor"], &sg["diffuseTexture"]) } else { (&mat["pbrMetallicRoughness"]["baseColorFactor"], &mat["pbrMetallicRoughness"]["baseColorTexture"]) };
            let mut tint: [f32; 4] = std::array::from_fn(|c| factor.get(c).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32);
            if let Some(c) = col.as_ref().and_then(|c| c.first()) {
                for k in 0..c.len().min(3) {
                    tint[k] *= c[k] as f32;
                }
            }
            let image = texture.get("index").and_then(|x| x.as_u64()).map(|t| {
                let src = g.j["textures"][t as usize]["source"].as_u64().unwrap() as usize;
                let uri = g.j["images"][src]["uri"].as_str().unwrap();
                assert!(!uri.contains("..") && !uri.contains(':'), "odd image path {uri}");
                image::open(g.dir.join(uri)).unwrap().thumbnail(512, 512).to_rgba8()
            });
            out.push(Part { verts, tris: idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(), tint, image });
        }
    }
    out
}

/// Colour is kept per vertex, so a textured piece needs vertices where its picture has detail.
fn subdivide(part: &mut Part, budget: usize) {
    let mut middle: HashMap<(usize, usize), usize> = HashMap::new();
    for _ in 0..4 {
        if part.tris.len() * 4 > budget {
            break;
        }
        let mut next = Vec::with_capacity(part.tris.len() * 4);
        for t in part.tris.clone() {
            let mut mid = |a: usize, b: usize, verts: &mut Vec<V>| {
                *middle.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (x, y) = (verts[a], verts[b]);
                    let h = |i: f32, j: f32| (i + j) / 2.0;
                    verts.push(V { p: std::array::from_fn(|k| h(x.p[k], y.p[k])), n: std::array::from_fn(|k| h(x.n[k], y.n[k])), uv: std::array::from_fn(|k| h(x.uv[k], y.uv[k])) });
                    verts.len() - 1
                })
            };
            let (ab, bc, ca) = (mid(t[0], t[1], &mut part.verts), mid(t[1], t[2], &mut part.verts), mid(t[2], t[0], &mut part.verts));
            next.extend([[t[0], ab, ca], [ab, t[1], bc], [ca, bc, t[2]], [ab, bc, ca]]);
        }
        part.tris = next;
    }
}

fn convert(dir: &Path) -> Vec<u8> {
    let file = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "gltf")).expect("no .gltf");
    let j: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let bins = j["buffers"].as_array().unwrap().iter().map(|b| {
        let uri = b["uri"].as_str().unwrap();
        assert!(!uri.contains("..") && !uri.contains(':'), "odd buffer path {uri}");
        std::fs::read(dir.join(uri)).unwrap()
    }).collect();
    let g = Gltf { j, bins, dir: dir.to_path_buf() };
    let mut all = parts(&g);
    let total: usize = all.iter().map(|p| p.tris.len()).sum();
    // position, normal, colour; welded
    let mut seen: HashMap<([i32; 3], [i32; 3], [u8; 3]), u32> = HashMap::new();
    let (mut pos, mut nor, mut col, mut idx) = (Vec::<[f32; 3]>::new(), Vec::<[f32; 3]>::new(), Vec::<[u8; 3]>::new(), Vec::<u32>::new());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for part in &all {
        for v in &part.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v.p[k]);
                hi[k] = hi[k].max(v.p[k]);
            }
        }
    }
    let width = (hi[0] - lo[0]).max(hi[2] - lo[2]);
    for part in &mut all {
        if part.image.is_some() {
            let share = TRIANGLES * part.tris.len() / total.max(1);
            subdivide(part, share);
        }
        for t in &part.tris {
            for &i in t {
                let v = part.verts[i];
                // glTF has y up and the front towards z; the model has z up and looks along x
                let q = [(v.p[2] - (lo[2] + hi[2]) / 2.0) / width, (v.p[0] - (lo[0] + hi[0]) / 2.0) / width, (v.p[1] - lo[1]) / width];
                let l = (v.n[0] * v.n[0] + v.n[1] * v.n[1] + v.n[2] * v.n[2]).sqrt().max(1e-6);
                let n = [v.n[2] / l, v.n[0] / l, v.n[1] / l];
                let texel = part.image.as_ref().map_or([1.0f32; 3], |img| {
                    let at = |u: f32, size: u32| ((u - u.floor()) * size as f32).min(size as f32 - 1.0) as u32;
                    let p = img.get_pixel(at(v.uv[0], img.width()), at(v.uv[1], img.height())).0;
                    std::array::from_fn(|c| to_linear(p[c] as f32 / 255.0))
                });
                let c: [u8; 3] = std::array::from_fn(|k| (to_srgb((texel[k] * part.tint[k]).clamp(0.0, 1.0)) * 255.0).round() as u8);
                let key = (q.map(|x| (x * 4000.0).round() as i32), n.map(|x| (x * 20.0).round() as i32), c.map(|x| x / 8));
                let at = *seen.entry(key).or_insert_with(|| {
                    pos.push(q);
                    nor.push(n);
                    col.push(c);
                    pos.len() as u32 - 1
                });
                idx.push(at);
            }
        }
    }
    if idx.len() > TRIANGLES * 3 {
        let flat: Vec<u8> = pos.iter().flat_map(|p| p.iter().flat_map(|x| x.to_le_bytes())).collect();
        let mut out = vec![0u32; idx.len()];
        let n = unsafe {
            meshopt::ffi::meshopt_simplifySloppy(out.as_mut_ptr(), idx.as_ptr(), idx.len(), flat.as_ptr().cast(), pos.len(), 12, std::ptr::null(), TRIANGLES * 3, 0.03, std::ptr::null_mut())
        };
        let mut quality = vec![0u32; idx.len()];
        let m = unsafe { meshopt::ffi::meshopt_simplify(quality.as_mut_ptr(), idx.as_ptr(), idx.len(), flat.as_ptr().cast(), pos.len(), 12, TRIANGLES * 3, 0.04, 0, std::ptr::null_mut()) };
        // the careful one keeps the shape; the rough one only when that cannot get small enough
        if m <= TRIANGLES * 5 { quality.truncate(m); idx = quality; } else { out.truncate(n); idx = out; }
    }
    // only the vertices still drawn
    let mut place = vec![u32::MAX; pos.len()];
    let mut order = Vec::new();
    for i in &mut idx {
        let p = &mut place[*i as usize];
        if *p == u32::MAX {
            *p = order.len() as u32;
            order.push(*i as usize);
        }
        *i = *p;
    }
    assert!(order.len() < 40_000, "{} vertices", order.len());
    let mut out = Vec::new();
    out.extend((order.len() as u32).to_le_bytes());
    out.extend((idx.len() as u32).to_le_bytes());
    for &i in &order { out.extend(pos[i].iter().flat_map(|x| x.to_le_bytes())); }
    for &i in &order { out.extend(nor[i].iter().flat_map(|x| x.to_le_bytes())); }
    for &i in &order { out.extend([col[i][0], col[i][1], col[i][2], 255]); }
    out.extend(idx.iter().flat_map(|i| (*i as u16).to_le_bytes()));
    println!("{}: {total} -> {} triangles, {} vertices, {} KB", dir.file_name().unwrap().to_string_lossy(), idx.len() / 3, order.len(), out.len() / 1024);
    out
}

#[test]
fn hatpack() {
    let Ok(raw) = std::env::var("HATS_RAW") else { return };
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/hats");
    std::fs::create_dir_all(&to).unwrap();
    for dir in std::fs::read_dir(raw).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        let bytes = convert(&dir);
        std::fs::write(to.join(format!("{}.bin", dir.file_name().unwrap().to_string_lossy())), bytes).unwrap();
    }
}
