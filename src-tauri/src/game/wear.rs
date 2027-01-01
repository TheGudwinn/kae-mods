//! Puts a thing on a trooper's head, inside the model: its vertices join a vertex buffer of every head mesh,
//! its triangles an index buffer, and one more draw call paints them with their own vertex colours.

use super::creeps::{resource_id, Hat};
use super::hats::Place;
use super::kv3::{Kv3, Node, Step, Step::At, Step::Key};
use super::resource::{add_reference, block_table, replace_block_at};

const PAINT: &str = "materials/dev/vertcolor_pbr_basic.vmat";
/// How wide a thing of size 1 is, in the model's units; the preview has the same number.
const WIDTH: f32 = 12.0;
const FLOAT3: u32 = 6;
const BYTES4_UNORM: u32 = 28;
const PACKED_NORMAL: u32 = 42;

fn bad(what: &str) -> String {
    format!("the model is not as expected: {what}")
}

fn block(res: &[u8], i: usize) -> Result<Vec<u8>, String> {
    let (_, start, size) = *block_table(res).ok_or_else(|| bad("header"))?.get(i).ok_or_else(|| bad("block"))?;
    Ok(res[start..start + size].to_vec())
}

fn doc(res: &[u8], i: usize) -> Result<(Kv3, Node), String> {
    let k = Kv3::open(&block(res, i)?)?;
    let tree = k.tree()?;
    Ok((k, tree))
}

/// Changes a document inside the resource.
fn change(res: &mut Vec<u8>, i: usize, edit: impl FnOnce(&Kv3) -> Result<Vec<u8>, String>) -> Result<(), String> {
    let new = edit(&Kv3::open(&block(res, i)?)?)?;
    *res = replace_block_at(res, i, &new)?;
    Ok(())
}

fn number(k: &Kv3, n: &Node, key: &str) -> Result<usize, String> {
    let v = n.get(key).and_then(Node::val).ok_or_else(|| bad(key))?;
    Ok(k.num(&v).ok_or_else(|| bad(key))? as usize)
}

fn text<'a>(n: &'a Node, key: &str) -> &'a str {
    n.get(key).and_then(Node::str).unwrap_or("")
}

/// One vertex or index buffer of a mesh, unpacked.
struct Buffer {
    block: usize,
    count: usize,
    size: usize,
    data: Vec<u8>,
    /// The version of the packing; `None` when the game has it plain.
    packed: Option<u8>,
}

fn open_buffer(res: &[u8], ctrl: &Kv3, n: &Node, vertices: bool) -> Result<Buffer, String> {
    let (at, count, size) = (number(ctrl, n, "m_nBlockIndex")?, number(ctrl, n, "m_nElementCount")?, number(ctrl, n, "m_nElementSizeInBytes")?);
    let raw = block(res, at)?;
    if raw.len() == count * size {
        return Ok(Buffer { block: at, count, size, data: raw, packed: None });
    }
    let mut data = vec![0u8; count * size];
    // SAFETY: `data` holds exactly `count` elements of `size` bytes, which is what the decoder writes
    let code = unsafe {
        if vertices {
            meshopt::ffi::meshopt_decodeVertexBuffer(data.as_mut_ptr().cast(), count, size, raw.as_ptr(), raw.len())
        } else {
            meshopt::ffi::meshopt_decodeIndexBuffer(data.as_mut_ptr().cast(), count, size, raw.as_ptr(), raw.len())
        }
    };
    if code != 0 {
        return Err(bad("a packed buffer"));
    }
    Ok(Buffer { block: at, count, size, data, packed: Some(raw[0] & 0x0F) })
}

fn pack_vertices(data: &[u8], size: usize) -> Vec<u8> {
    let count = data.len() / size;
    // SAFETY: the bound is asked from the library for these very numbers
    unsafe {
        meshopt::ffi::meshopt_encodeVertexVersion(0);
        let mut out = vec![0u8; meshopt::ffi::meshopt_encodeVertexBufferBound(count, size)];
        let n = meshopt::ffi::meshopt_encodeVertexBuffer(out.as_mut_ptr(), out.len(), data.as_ptr().cast(), count, size);
        out.truncate(n);
        out
    }
}

fn pack_indices(indices: &[u32], vertices: usize, version: u8) -> Vec<u8> {
    // SAFETY: as above
    unsafe {
        meshopt::ffi::meshopt_encodeIndexVersion(version as i32);
        let mut out = vec![0u8; meshopt::ffi::meshopt_encodeIndexBufferBound(indices.len(), vertices)];
        let n = meshopt::ffi::meshopt_encodeIndexBuffer(out.as_mut_ptr(), out.len(), indices.as_ptr(), indices.len());
        out.truncate(n);
        out
    }
}

/// Where a semantic sits in a vertex: (offset, format).
fn field(ctrl: &Kv3, buffer: &Node, semantic: &str) -> Option<(usize, u32)> {
    let f = buffer.get("m_inputLayoutFields")?.items().iter().find(|f| text(f, "m_pSemanticName").eq_ignore_ascii_case(semantic))?;
    Some((number(ctrl, f, "m_nOffset").ok()?, number(ctrl, f, "m_Format").ok()? as u32))
}

fn point(data: &[u8], stride: usize, offset: usize, i: usize) -> [f32; 3] {
    std::array::from_fn(|k| {
        let at = i * stride + offset + k * 4;
        f32::from_le_bytes(data[at..at + 4].try_into().unwrap())
    })
}

/// A direction as the game packs it: two ten-bit halves of an octahedron above the tangent.
fn pack_normal(n: [f32; 3], tangent: u32) -> u32 {
    let sum = (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-6);
    let (mut x, mut y) = (n[0] / sum, n[1] / sum);
    if n[2] < 0.0 {
        let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        (x, y) = ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y));
    }
    let ten = |v: f32| ((v.clamp(-1.0, 1.0) + 1.0) / 2.0 * 1023.0).round() as u32;
    (ten(x) << 12) | (ten(y) << 22) | (tangent & 0x0FFF)
}

/// A thing as `assets/hats` keeps it: z up, facing x, one unit wide, standing on the origin.
struct Shape {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[u8; 4]>,
    triangles: Vec<u16>,
}

fn shape(bytes: &[u8]) -> Result<Shape, String> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(|| "bad_hat".to_string());
    let (n, m) = (word(0)?, word(4)?);
    if bytes.len() < 8 + n * 28 + m * 2 {
        return Err("bad_hat".into());
    }
    let triple = |at: usize| std::array::from_fn(|k| f32::from_le_bytes(bytes[at + k * 4..at + k * 4 + 4].try_into().unwrap()));
    Ok(Shape {
        points: (0..n).map(|i| triple(8 + i * 12)).collect(),
        normals: (0..n).map(|i| triple(8 + n * 12 + i * 12)).collect(),
        colors: (0..n).map(|i| bytes[8 + n * 24 + i * 4..][..4].try_into().unwrap()).collect(),
        triangles: (0..m).map(|i| u16::from_le_bytes(bytes[8 + n * 28 + i * 2..][..2].try_into().unwrap())).collect(),
    })
}

/// Tilts and turns a direction the way the preview does: forward and back first, then around the upright axis.
fn turned(v: [f32; 3], turn: f32, tilt: f32) -> [f32; 3] {
    let ((st, ct), (sa, ca)) = (turn.to_radians().sin_cos(), tilt.to_radians().sin_cos());
    let [x, y, z] = v;
    let (x, z) = (x * ca + z * sa, z * ca - x * sa);
    [x * ct - y * st, x * st + y * ct, z]
}

/// The top of a head and how its highest vertex is bound to the bones.
struct Top {
    at: [f32; 3],
    bones: Vec<u8>,
    weights: Option<Vec<u8>>,
}

/// Flames and wicks stand above a head and do not count; the preview leaves out the same materials.
fn counts(material: &str) -> bool {
    !material.contains("flame") && !material.contains("trooper_01_vc")
}

fn handle(k: &Kv3, call: &Node, key: &str) -> Result<usize, String> {
    let n = call.get(key).ok_or_else(|| bad(key))?;
    number(k, n.items().first().unwrap_or(n), "m_hBuffer")
}

fn top_of(res: &[u8], ctrl: &Kv3, mesh: &Node, mdat: &Kv3, calls: &[Node]) -> Result<Top, String> {
    let buffers = mesh.get("m_vertexBuffers").ok_or_else(|| bad("vertex buffers"))?.items();
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut highest: Option<(f32, Vec<u8>, Option<Vec<u8>>)> = None;
    let index_buffers = mesh.get("m_indexBuffers").ok_or_else(|| bad("index buffers"))?.items();
    for call in calls.iter().filter(|c| counts(text(c, "m_material"))) {
        let node = buffers.get(handle(mdat, call, "m_vertexBuffers")?).ok_or_else(|| bad("vertex buffer"))?;
        let ib = index_buffers.get(handle(mdat, call, "m_indexBuffer")?).ok_or_else(|| bad("index buffer"))?;
        let (b, indices) = (open_buffer(res, ctrl, node, true)?, open_buffer(res, ctrl, ib, false)?);
        let (position, format) = field(ctrl, node, "POSITION").ok_or_else(|| bad("positions"))?;
        if format != FLOAT3 {
            return Err(bad("position format"));
        }
        let (bones, _) = field(ctrl, node, "BLENDINDICES").ok_or_else(|| bad("bones"))?;
        let weights = field(ctrl, node, "blendweight").map(|w| w.0);
        let (start, count, base) = (number(mdat, call, "m_nStartIndex")?, number(mdat, call, "m_nIndexCount")?, number(mdat, call, "m_nBaseVertex")?);
        for t in indices.data.get(start * 2..(start + count) * 2).ok_or_else(|| bad("indices"))?.chunks_exact(6) {
            let corner = |k: usize| u16::from_le_bytes([t[k * 2], t[k * 2 + 1]]) as usize + base;
            // a folded triangle is not drawn
            if corner(0) == corner(1) {
                continue;
            }
            for i in [corner(0), corner(1), corner(2)] {
                let p = point(&b.data, b.size, position, i);
                if highest.as_ref().is_none_or(|h| p[2] > h.0) {
                    let four = |o: usize| b.data[i * b.size + o..i * b.size + o + 4].to_vec();
                    highest = Some((p[2], four(bones), weights.map(four)));
                }
                points.push(p);
            }
        }
    }
    let (top, bones, weights) = highest.ok_or_else(|| bad("empty head"))?;
    let cap: Vec<&[f32; 3]> = points.iter().filter(|p| p[2] > top - 8.0).collect();
    let middle = |a: usize| (cap.iter().map(|p| p[a]).fold(f32::MAX, f32::min) + cap.iter().map(|p| p[a]).fold(f32::MIN, f32::max)) / 2.0;
    Ok(Top { at: [middle(0), middle(1), top], bones, weights })
}

/// The buffer that takes the new vertices: one that has a vertex colour already, else the first drawn.
fn donor(k: &Kv3, buffers: &[Node], calls: &[Node]) -> Result<usize, String> {
    let colours = |b: &Node| b.get("m_inputLayoutFields").map_or(0, |f| f.items().iter().filter(|f| text(f, "m_pSemanticName") == "COLOR").count());
    for (n, call) in calls.iter().enumerate() {
        if colours(buffers.get(handle(k, call, "m_vertexBuffers")?).ok_or_else(|| bad("vertex buffer"))?) == 1 {
            return Ok(n);
        }
    }
    Ok(0)
}

/// One vertex to add to a mesh: in the model's space, bound by the mesh's own bone numbers.
struct Vertex {
    point: [f32; 3],
    normal: [f32; 3],
    color: [u8; 4],
    bones: [u8; 4],
    weights: [u8; 4],
}

/// A mesh of the model with what is needed to read it.
struct Mesh {
    node: Node,
    data_at: usize,
    data: Kv3,
    calls: Vec<Node>,
}

fn mesh(res: &[u8], ctrl_at: usize, m: usize) -> Result<(Kv3, Mesh), String> {
    let (ctrl, tree) = doc(res, ctrl_at)?;
    let node = tree.get("embedded_meshes").and_then(|a| a.items().get(m)).ok_or_else(|| bad("mesh"))?.clone();
    let data_at = number(&ctrl, &node, "m_nDataBlock")?;
    let (data, root) = doc(res, data_at)?;
    let calls = root.get("m_sceneObjects").and_then(|o| o.items().first()).and_then(|o| o.get("m_drawCalls")).ok_or_else(|| bad("draw calls"))?.items().to_vec();
    if calls.is_empty() {
        return Err(bad("draw calls"));
    }
    Ok((ctrl, Mesh { node, data_at, data, calls }))
}

/// Adds vertices and their triangles to mesh `m` as one more draw call, painted with their vertex colours.
/// Triangles are seen from both sides: many of the things are open shells.
fn append(res: &mut Vec<u8>, ctrl_at: usize, m: usize, added: &[Vertex], triangles: &[u16]) -> Result<(), String> {
    let (ctrl, Mesh { node: mesh, data_at: mdat_at, data: mdat, calls }) = mesh(res, ctrl_at, m)?;
    let chosen = donor(&mdat, mesh.get("m_vertexBuffers").ok_or_else(|| bad("vertex buffers"))?.items(), &calls)?;
    let (vh, ih) = (handle(&mdat, &calls[chosen], "m_vertexBuffers")?, handle(&mdat, &calls[chosen], "m_indexBuffer")?);
    let node = |key: &str, i: usize| mesh.get(key).and_then(|a| a.items().get(i)).cloned().ok_or_else(|| bad(key));
    let (vb, ib) = (node("m_vertexBuffers", vh)?, node("m_indexBuffers", ih)?);
    let mut vertices = open_buffer(res, &ctrl, &vb, true)?;
    let indices = open_buffer(res, &ctrl, &ib, false)?;
    if indices.size != 2 {
        return Err(bad("index size"));
    }
    let need = |name: &str| field(&ctrl, &vb, name).ok_or_else(|| bad(name));
    let (position, normal, mut bones) = (need("POSITION")?.0, need("NORMAL")?, need("BLENDINDICES")?.0);
    if normal.1 != PACKED_NORMAL {
        return Err(bad("normal format"));
    }
    let mut weights = field(&ctrl, &vb, "blendweight").map(|w| w.0);
    let vertex_path = |rest: &[Step<'static>]| {
        let mut p = vec![Key("embedded_meshes"), At(m), Key("m_vertexBuffers"), At(vh)];
        p.extend_from_slice(rest);
        p
    };

    // The vertices carry their own colour, and a buffer without one gets it, white for what is there.
    let color = match field(&ctrl, &vb, "COLOR") {
        Some((at, BYTES4_UNORM)) => at,
        Some(_) => return Err(bad("colour format")),
        None => {
            // where the game's own buffers keep it: before the bones, which move up
            let fields = vb.get("m_inputLayoutFields").ok_or_else(|| bad("layout"))?.items();
            let place = fields.iter().position(|f| text(f, "m_pSemanticName") == "BLENDINDICES").ok_or_else(|| bad("layout"))?;
            let (at, old) = (bones, vertices.size);
            let entry = |f: &Node| -> Result<(String, String, u32, u32), String> {
                Ok((text(f, "m_pSemanticName").to_string(), text(f, "m_szShaderSemantic").to_string(), number(&ctrl, f, "m_Format")? as u32, number(&ctrl, f, "m_nOffset")? as u32))
            };
            let mut layout = fields.iter().map(entry).collect::<Result<Vec<_>, _>>()?;
            layout.iter_mut().skip(place).for_each(|f| f.3 += 4);
            layout.insert(place, ("COLOR".into(), "Color".into(), BYTES4_UNORM, at as u32));
            change(res, ctrl_at, |k| k.with_copy_of(&vertex_path(&[Key("m_inputLayoutFields")]), place))?;
            for (i, (name, semantic, format, offset)) in layout.iter().enumerate().skip(place) {
                for (key, value) in [("m_pSemanticName", name), ("m_szShaderSemantic", semantic)] {
                    change(res, ctrl_at, |k| k.with_string(&vertex_path(&[Key("m_inputLayoutFields"), At(i), Key(key)]), value))?;
                }
                for (key, value) in [("m_Format", *format), ("m_nOffset", *offset)] {
                    change(res, ctrl_at, |k| k.with_number(&vertex_path(&[Key("m_inputLayoutFields"), At(i), Key(key)]), value))?;
                }
            }
            change(res, ctrl_at, |k| k.with_number(&vertex_path(&[Key("m_nElementSizeInBytes")]), old as u32 + 4))?;
            vertices.data = vertices.data.chunks_exact(old).flat_map(|v| v[..at].iter().copied().chain([255; 4]).chain(v[at..].iter().copied())).collect();
            vertices.size = old + 4;
            bones += 4;
            weights = weights.map(|w| w + 4);
            at
        }
    };

    let old = vertices.count;
    let total = old + added.len();
    if total > u16::MAX as usize {
        return Err(bad("too many vertices"));
    }
    let template = vertices.data.get(..vertices.size).ok_or_else(|| bad("vertex"))?.to_vec();
    let tangent = u32::from_le_bytes(template[normal.0..normal.0 + 4].try_into().unwrap());
    for a in added {
        let mut v = template.clone();
        for k in 0..3 {
            v[position + k * 4..position + k * 4 + 4].copy_from_slice(&a.point[k].to_le_bytes());
        }
        v[normal.0..normal.0 + 4].copy_from_slice(&pack_normal(a.normal, tangent).to_le_bytes());
        v[color..color + 4].copy_from_slice(&a.color);
        v[bones..bones + 4].copy_from_slice(&a.bones);
        if let Some(at) = weights {
            v[at..at + 4].copy_from_slice(&a.weights);
        }
        vertices.data.extend(v);
    }

    let mut list: Vec<u32> = indices.data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect();
    let start = list.len();
    for t in triangles.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| (old + i as usize) as u32);
        list.extend([a, b, c, a, c, b]);
    }

    let new_vertices = match vertices.packed {
        Some(_) => pack_vertices(&vertices.data, vertices.size),
        None => vertices.data.clone(),
    };
    let new_indices = match indices.packed {
        Some(version) => pack_indices(&list, total, version),
        None => list.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect(),
    };
    *res = replace_block_at(res, vertices.block, &new_vertices)?;
    *res = replace_block_at(res, indices.block, &new_indices)?;
    change(res, ctrl_at, |k| k.with_number(&vertex_path(&[Key("m_nElementCount")]), total as u32))?;
    change(res, ctrl_at, |k| k.with_number(&[Key("embedded_meshes"), At(m), Key("m_indexBuffers"), At(ih), Key("m_nElementCount")], list.len() as u32))?;

    let call = [Key("m_sceneObjects"), At(0), Key("m_drawCalls")];
    change(res, mdat_at, |k| k.with_copy_of(&call, chosen))?;
    let new = calls.len();
    let member = |key: &'static str| [Key("m_sceneObjects"), At(0), Key("m_drawCalls"), At(new), Key(key)];
    change(res, mdat_at, |k| k.with_string(&member("m_material"), PAINT))?;
    for (key, value) in [("m_nStartIndex", start), ("m_nIndexCount", list.len() - start), ("m_nVertexCount", total), ("m_nAppliedIndexOffset", old), ("m_nBaseVertex", 0)] {
        change(res, mdat_at, |k| k.with_number(&member(key), value as u32))?;
    }
    Ok(())
}

fn wear_mesh(res: &mut Vec<u8>, ctrl_at: usize, m: usize, thing: &Shape, hat: &Hat, place: &Place) -> Result<(), String> {
    let (ctrl, mesh) = mesh(res, ctrl_at, m)?;
    let top = top_of(res, &ctrl, &mesh.node, &mesh.data, &mesh.calls)?;
    let four = |b: &[u8]| -> [u8; 4] { b.try_into().unwrap_or([0; 4]) };
    let (bones, weights) = (four(&top.bones), top.weights.as_deref().map_or([255, 0, 0, 0], four));
    let size = WIDTH * place.size * hat.size;
    let stand = [top.at[0] + place.x + hat.x, top.at[1] + hat.y, top.at[2] + place.z + hat.z];
    let added: Vec<Vertex> = (0..thing.points.len())
        .map(|i| {
            let p = turned(thing.points[i].map(|c| c * size), hat.turn, hat.tilt);
            Vertex { point: std::array::from_fn(|k| stand[k] + p[k]), normal: turned(thing.normals[i], hat.turn, hat.tilt), color: thing.colors[i], bones, weights }
        })
        .collect();
    append(res, ctrl_at, m, &added, &thing.triangles)
}

/// The model with the thing on every state of its head.
pub fn wear(mut res: Vec<u8>, bytes: &[u8], hat: &Hat, place: &Place) -> Result<Vec<u8>, String> {
    let thing = shape(bytes)?;
    let ctrl_at = block_table(&res).and_then(|t| t.iter().position(|b| b.0 == *b"CTRL")).ok_or_else(|| bad("no CTRL"))?;
    let (_, tree) = doc(&res, ctrl_at)?;
    let heads: Vec<usize> = tree
        .get("embedded_meshes")
        .ok_or_else(|| bad("meshes"))?
        .items()
        .iter()
        .enumerate()
        .filter(|(_, m)| text(m, "m_Name").starts_with("head_health_"))
        .map(|(i, _)| i)
        .collect();
    if heads.is_empty() {
        return Err(bad("no head"));
    }
    for m in heads {
        wear_mesh(&mut res, ctrl_at, m, &thing, hat, place)?;
    }
    // the material of what was added goes among the files the model needs
    add_reference(res, resource_id(PAINT), PAINT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::hats;
    use kae_source2::vpk_extract::VpkArchive;

    #[test]
    #[ignore = "needs the game: set DEADLOCK_PAK to its pak01_dir.vpk"]
    fn every_trooper_wears_a_thing_on_every_head() {
        let pak = VpkArchive::open(std::path::Path::new(&std::env::var("DEADLOCK_PAK").unwrap())).unwrap();
        let hat = Hat { id: "santa_hat".into(), x: 0.0, y: 0.0, z: 0.0, turn: 30.0, tilt: -10.0, size: 1.0 };
        for side in ["amber", "sapphire"] {
            for kind in ["trooper_01", "trooper_01_melee", "medic_01"] {
                let model = pak.read_file(&format!("models/npc_units/troopers/{side}_{kind}/{side}_{kind}.vmdl_c")).unwrap();
                let worn = wear(model, hats::model(&hat.id).unwrap(), &hat, &hats::place(&hat.id).unwrap()).unwrap_or_else(|e| panic!("{side} {kind}: {e}"));
                assert!(block_table(&worn).is_some() && worn.windows(PAINT.len()).any(|w| w == PAINT.as_bytes()), "{side} {kind}");
            }
        }
    }
}
