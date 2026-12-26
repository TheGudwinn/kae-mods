//! A compiled model as one glTF file: the parts shown by default, their materials and the skeleton.
use crate::error::{Result, Source2Error};
use crate::glb::Writer;
use crate::kv3::Kv;
use crate::material::{Material, from_texture, read_material};
use crate::mesh::{Buffers, Piece, draws_nothing, read_mesh};
use crate::nm_anim::{compiled, folder};
use crate::resource::Resource;
use crate::skeleton::{Skeleton, skeleton_of};
use crate::vpk_extract::VpkArchive;
use serde_json::{Map, Value, json};
use std::{borrow::Cow, collections::HashMap, sync::Mutex, sync::atomic::{AtomicUsize, Ordering}};

#[derive(Debug, Clone)]
pub struct HeroGlb {
    pub vertex_count: u32,
    pub index_count: u32,
    /// A binary glTF file.
    pub glb: Vec<u8>,
}

fn bad(m: impl Into<String>) -> Source2Error {
    Source2Error::Model(m.into())
}

/// A mesh the model lists.
struct Listed<'a> {
    /// Its place in the model's tables.
    index: usize,
    name: String,
    source: Origin<'a>,
}

enum Origin<'a> {
    File(String),
    Inside(&'a Kv),
}

/// A mesh ready to be written.
struct Part {
    name: String,
    external: bool,
    pieces: Vec<Piece>,
    /// Paths of its materials, each once, in drawing order.
    materials: Vec<String>,
    /// Which of the model's switchable groups it belongs to.
    groups: u64,
}

pub fn model_as_glb(archive: &VpkArchive, entry: &str) -> Result<HeroGlb> {
    let res = Resource::parse(archive.read_file(entry)?)?;
    let model = res.kv("DATA")?;
    let ctrl = if res.section("CTRL").is_some() { res.kv("CTRL")? } else { Kv::Nothing };
    let skeleton = skeleton_of(&model)?;
    let groups = Groups::read(&model);
    let mut parts = vec![];
    let mut last = None;
    for mesh in choose(listed(&res, &model, &ctrl), &model, &groups) {
        match read_part(archive, &res, &model, &mesh, &groups) {
            Ok(p) => parts.extend(p),
            // the game shows a model without a mesh it cannot load
            Err(e) if matches!(mesh.source, Origin::File(_)) => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    if parts.is_empty() {
        return Err(last.unwrap_or_else(|| bad("nothing to show")));
    }
    let materials = load_materials(archive, entry, &parts);
    write(&parts, &materials, skeleton.as_ref(), &groups)
}

fn listed<'a>(res: &Resource, model: &Kv, ctrl: &'a Kv) -> Vec<Listed<'a>> {
    let mut files: Vec<String> = model.list("m_refMeshes").iter().filter_map(|m| m.string()).filter(|m| !m.is_empty()).map(str::to_string).collect();
    if files.is_empty() {
        files = external_references(res).into_iter().filter(|f| f.ends_with(".vmesh")).collect();
    }
    if !files.is_empty() {
        return files.into_iter().enumerate().map(|(index, f)| Listed { index, name: f.clone(), source: Origin::File(compiled(&f)) }).collect();
    }
    ctrl.list("embedded_meshes")
        .iter()
        .enumerate()
        .map(|(i, m)| Listed {
            index: m.index("m_nMeshIndex").or_else(|| m.index("mesh_index")).unwrap_or(i),
            name: m.text("m_Name").or_else(|| m.text("name")).unwrap_or_default().to_string(),
            source: Origin::Inside(m),
        })
        .collect()
}

/// Paths in the block of links to other files.
fn external_references(res: &Resource) -> Vec<String> {
    use crate::bytes::size_at;
    let read = || {
        let b = res.section_bytes("RERL")?;
        let (table, count) = (size_at(b, 0)?, size_at(b, 4)?);
        if count > b.len() / 16 {
            return None;
        }
        // records of 16 bytes: an id and the distance to the name
        Some(
            (0..count)
                .filter_map(|i| {
                    let field = table.checked_add(i * 16 + 8)?;
                    let text = b.get(field.checked_add(size_at(b, field)?)?..)?;
                    Some(String::from_utf8_lossy(&text[..text.iter().position(|c| *c == 0)?]).into_owned())
                })
                .collect(),
        )
    };
    read().unwrap_or_default()
}

/// Parts of the model that can be switched, like a hat on and off.
struct Groups {
    /// For every mesh of the model, in which groups it is.
    masks: Vec<u64>,
    default: u64,
    names: Vec<String>,
}

const MAX_GROUPS: usize = 64;

impl Groups {
    fn read(model: &Kv) -> Self {
        let bits = |v: &Kv| v.unsigned().or_else(|| v.whole().map(|v| v as u64));
        Self {
            masks: model.list("m_refMeshGroupMasks").iter().filter_map(bits).collect(),
            default: model.get("m_nDefaultMeshGroupMask").and_then(bits).unwrap_or(0),
            names: model.list("m_meshGroups").iter().filter_map(|g| g.string()).take(MAX_GROUPS).map(str::to_string).collect(),
        }
    }

    fn of(&self, mesh: usize) -> u64 {
        self.masks.get(mesh).copied().unwrap_or(u64::MAX)
    }

    /// With several groups the viewer switches them, so it needs every variant.
    fn switchable(&self) -> bool {
        self.names.len() > 1
    }

    /// `head_@1_#&hat` is the variant `hat` of `head`.
    fn describe(&self) -> Vec<Value> {
        self.names
            .iter()
            .enumerate()
            .map(|(bit, full)| {
                let split = || {
                    let (group, rest) = full.split_once("_@")?;
                    let (_, name) = rest.split_once("_#&")?;
                    Some((group, if name.is_empty() { full.as_str() } else { name }))
                };
                let (group, name) = split().unwrap_or((full, full));
                json!({ "bodyGroup": group, "name": name, "bit": bit })
            })
            .collect()
    }
}

/// The most detailed meshes of the groups that are on.
fn choose<'a>(meshes: Vec<Listed<'a>>, model: &Kv, groups: &Groups) -> Vec<Listed<'a>> {
    let lods = model.list("m_refLODGroupMasks");
    let detailed = |m: &Listed| {
        if !lods.is_empty() {
            return lods.get(m.index).and_then(|v| v.unsigned()).is_some_and(|v| v & 1 != 0);
        }
        let name = m.name.to_ascii_lowercase();
        matches!(m.source, Origin::File(_)) || !name.contains("_lod") && !name.ends_with("lod0") && !name.ends_with("lod1")
    };
    let on = |m: &Listed| groups.switchable() || groups.default == 0 || groups.of(m.index) & groups.default != 0;
    let keep: Vec<bool> = meshes.iter().map(|m| detailed(m) && on(m)).collect();
    if !keep.contains(&true) {
        return meshes;
    }
    meshes.into_iter().zip(keep).filter(|m| m.1).map(|m| m.0).collect()
}

/// The mesh's bone numbers to the model's.
fn bone_table(model: &Kv, mesh: usize) -> Option<Vec<u16>> {
    let (table, starts) = (model.list("m_remappingTable"), model.list("m_remappingTableStarts"));
    let from = starts.get(mesh)?.small()? as usize;
    let to = starts.get(mesh + 1).and_then(|s| s.small()).map_or(table.len(), |s| s as usize);
    Some(table.get(from..to)?.iter().map(|b| b.whole().and_then(|b| b.try_into().ok()).unwrap_or(0)).collect())
}

fn read_part(archive: &VpkArchive, res: &Resource, model: &Kv, mesh: &Listed, groups: &Groups) -> Result<Option<Part>> {
    let bones = bone_table(model, mesh.index).filter(|b| !b.is_empty());
    let (data, buffers) = match &mesh.source {
        Origin::File(path) => {
            let file = Resource::parse(archive.read_file(path)?)?;
            let data = file.kv("DATA")?;
            if draws_nothing(&data) {
                return Ok(None);
            }
            let buffers = Buffers::from_block(file.section_bytes("VBIB").ok_or_else(|| bad("the mesh has no buffers"))?)?;
            (data, buffers)
        }
        Origin::Inside(m) => {
            let block = |keys: [&str; 2]| keys.iter().find_map(|k| m.index(k)).and_then(|i| res.bytes_in(res.blocks.get(i)?));
            let data = crate::kv3::parse(block(["m_nDataBlock", "data_block"]).ok_or_else(|| bad("the mesh has no data"))?)?;
            if draws_nothing(&data) {
                return Ok(None);
            }
            let buffers = if m.get("m_vertexBuffers").is_some() {
                Buffers::from_list(res, m)?
            } else {
                Buffers::from_block(block(["vbib_block", "m_nVBIBBlock"]).ok_or_else(|| bad("the mesh has no buffers"))?)?
            };
            (data, buffers)
        }
    };
    let pieces = read_mesh(&data, &buffers, bones.as_deref())?;
    let mut materials: Vec<String> = vec![];
    for m in pieces.iter().filter_map(|p| p.material.as_ref()) {
        if !materials.contains(m) {
            materials.push(m.clone());
        }
    }
    Ok(Some(Part { name: mesh.name.clone(), external: matches!(mesh.source, Origin::File(_)), pieces, materials, groups: groups.of(mesh.index) }))
}

/// Materials of every part, ready to show, by the path the part knows them under.
struct Loaded {
    by_path: HashMap<String, Option<Material>>,
    /// For parts that name no material at all.
    spare: Vec<Material>,
}

fn load_materials(archive: &VpkArchive, entry: &str, parts: &[Part]) -> Loaded {
    let mut paths: Vec<&String> = parts.iter().flat_map(|p| &p.materials).collect();
    paths.sort();
    paths.dedup();
    let spare = if parts.iter().any(|p| p.materials.is_empty()) { spare_materials(archive, entry) } else { vec![] };
    let by_path = in_parallel(&paths, |p| read_material(archive, p)).into_iter().zip(&paths).map(|(m, p)| (p.to_string(), m)).collect();
    Loaded { by_path, spare }
}

/// Pictures take most of the time and do not depend on each other.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2).min(items.len());
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some((i, item)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
                    let r = work(item);
                    done.lock().unwrap_or_else(|e| e.into_inner()).push((i, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// Something to dress a model in that names no materials: those in the hero's folder, else its pictures.
fn spare_materials(archive: &VpkArchive, entry: &str) -> Vec<Material> {
    let folder = folder(entry).rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    if folder.is_empty() {
        return vec![];
    }
    let find = |ending: &str| {
        let mut v: Vec<String> = archive.names().map(str::to_ascii_lowercase).filter(|n| n.ends_with(ending) && n.contains(&folder)).collect();
        v.sort();
        v
    };
    let materials: Vec<Material> = find(".vmat_c").iter().filter(|n| n.contains("materials/")).take(16).filter_map(|n| read_material(archive, n)).collect();
    if !materials.is_empty() {
        return materials;
    }
    find(".vtex_c").iter().filter(|n| n.contains("_color")).take(4).filter_map(|n| from_texture(archive, n)).collect()
}

fn write(parts: &[Part], loaded: &Loaded, skeleton: Option<&Skeleton>, groups: &Groups) -> Result<HeroGlb> {
    let skinned = skeleton.filter(|s| !s.bones.is_empty() && parts.iter().flat_map(|p| &p.pieces).any(|p| p.skin.is_some()));
    let mut w = Writer::default();
    let mut materials = vec![json!({
        "doubleSided": false,
        "pbrMetallicRoughness": { "baseColorFactor": [0.6, 0.6, 0.6, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9 },
    })];
    let mut primitives = vec![];
    // meshes inside the model share materials, separate files bring their own
    let mut shared: HashMap<&str, usize> = HashMap::new();
    let (mut vertex_count, mut index_count) = (0, 0);
    for part in parts {
        let spare = part.materials.is_empty();
        let own: Vec<(&str, &Material)> = if spare {
            loaded.spare.iter().map(|m| (m.name.as_str(), m)).collect()
        } else {
            part.materials.iter().filter_map(|p| Some((p.as_str(), loaded.by_path.get(p)?.as_ref()?))).collect()
        };
        let mut numbers = Vec::with_capacity(own.len());
        for (path, m) in &own {
            let known = shared.get(path).copied().filter(|_| !part.external);
            numbers.push(known.unwrap_or_else(|| {
                materials.push(w.material(m));
                shared.insert(path, materials.len() - 1);
                materials.len() - 1
            }));
        }
        for piece in &part.pieces {
            let at = match &piece.material {
                Some(path) => own.iter().position(|m| m.0 == path),
                None if part.external || own.is_empty() => (!own.is_empty()).then_some(0),
                None => Some(own.iter().position(|m| !part.name.is_empty() && m.0.contains(&part.name.to_ascii_lowercase())).unwrap_or(0)),
            };
            let colored = at.is_some_and(|i| own[i].1.vertex_color);
            let mut p = json!({ "attributes": attributes(&mut w, piece, colored, skinned.is_some()), "material": at.map_or(0, |i| numbers[i]), "mode": 4 });
            p["indices"] = json!(w.indices(&piece.indices, piece.positions.len()));
            let mut extras = Map::new();
            if let Some(path) = &piece.material {
                extras.insert("material".into(), json!(path));
            }
            if groups.switchable() && part.groups != u64::MAX {
                extras.insert("meshGroups".into(), (0..64).filter(|b| part.groups >> b & 1 != 0).collect::<Vec<_>>().into());
            }
            if !extras.is_empty() {
                p["extras"] = extras.into();
            }
            primitives.push(p);
            vertex_count += piece.positions.len();
            index_count += piece.indices.len();
        }
    }
    let mut nodes = vec![json!({ "mesh": 0 })];
    let mut scene = json!({ "nodes": [0] });
    let mut doc = Map::new();
    if let Some(s) = skinned {
        nodes[0]["skin"] = json!(0);
        let roots: Vec<usize> = (0..s.bones.len()).filter(|i| s.bones[*i].parent < 0).map(|i| i + 1).collect();
        let mut children: Vec<Vec<usize>> = vec![vec![]; s.bones.len()];
        for (i, b) in s.bones.iter().enumerate() {
            if let Some(p) = b.parent_index() {
                children[p].push(i + 1);
            }
        }
        for (b, children) in s.bones.iter().zip(children) {
            let mut n = json!({ "name": b.name, "translation": b.place, "rotation": b.turn, "scale": b.size });
            if !children.is_empty() {
                n["children"] = json!(children);
            }
            nodes.push(n);
        }
        let joints: Vec<usize> = (1..=s.bones.len()).collect();
        let inverse = w.floats(&s.to_bone, false);
        doc.insert("skins".into(), json!([{ "inverseBindMatrices": inverse, "joints": joints, "skeleton": roots.first() }]));
        scene["nodes"] = std::iter::once(0).chain(roots).collect::<Vec<_>>().into();
    }
    if groups.switchable() {
        let on: Vec<usize> = (0..groups.names.len()).filter(|b| groups.default == 0 || groups.default >> b & 1 != 0).collect();
        scene["extras"] = json!({ "meshGroups": groups.describe(), "defaultMeshGroups": on });
    }
    if materials.iter().any(|m| m.get("extensions").is_some()) {
        doc.insert("extensionsUsed".into(), json!(["KHR_materials_emissive_strength"]));
    }
    doc.insert("asset".into(), json!({ "version": "2.0", "generator": "Kae Mods" }));
    doc.insert("scene".into(), json!(0));
    doc.insert("scenes".into(), json!([scene]));
    doc.insert("nodes".into(), nodes.into());
    doc.insert("meshes".into(), json!([{ "primitives": primitives }]));
    doc.insert("materials".into(), materials.into());
    let count = |n: usize| u32::try_from(n).map_err(|_| bad("the model is too large"));
    Ok(HeroGlb { vertex_count: count(vertex_count)?, index_count: count(index_count)?, glb: w.finish(doc)? })
}

fn attributes(w: &mut Writer, piece: &Piece, colored: bool, skinned: bool) -> Value {
    let mut out = Map::new();
    let mut put = |name: &str, at: usize| {
        out.insert(name.into(), json!(at));
    };
    put("POSITION", w.positions(&piece.positions));
    if let Some(n) = &piece.normals {
        put("NORMAL", w.floats(n, true));
    }
    if let Some(u) = &piece.uvs {
        put("TEXCOORD_0", w.floats(u, true));
    }
    if let Some(c) = piece.colors.as_ref().filter(|_| colored) {
        put("COLOR_0", w.floats(c, true));
    }
    if skinned {
        let count = piece.positions.len();
        // a piece without bones of its own follows the first one
        let (wide, joints, weights): (bool, Cow<[[u16; 8]]>, Cow<[[f32; 8]]>) = match &piece.skin {
            Some(s) => (s.wide, (&s.joints).into(), (&s.weights).into()),
            None => (false, vec![[0; 8]; count].into(), vec![[1., 0., 0., 0., 0., 0., 0., 0.]; count].into()),
        };
        let low = |r: &[f32; 8]| [r[0], r[1], r[2], r[3]];
        let high = |r: &[f32; 8]| [r[4], r[5], r[6], r[7]];
        put("JOINTS_0", w.joints(joints.iter().map(|j| [j[0], j[1], j[2], j[3]])));
        put("WEIGHTS_0", w.floats(&weights.iter().map(low).collect::<Vec<_>>(), true));
        if wide {
            put("JOINTS_1", w.joints(joints.iter().map(|j| [j[4], j[5], j[6], j[7]])));
            put("WEIGHTS_1", w.floats(&weights.iter().map(high).collect::<Vec<_>>(), true));
        }
    }
    out.into()
}
