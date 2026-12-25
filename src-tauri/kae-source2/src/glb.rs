//! Writing and patching binary glTF.
use crate::bytes::{size_at, slice, u32_at};
use crate::error::{Result, Source2Error};
use crate::material::{Alpha, Material, Picture};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, sync::Arc};

const MAGIC: u32 = 0x4654_6c67;
const JSON_CHUNK: u32 = 0x4e4f_534a;
const BIN_CHUNK: u32 = 0x004e_4942;

pub const FLOAT: u32 = 5126;
pub const U16: u32 = 5123;
pub const U32: u32 = 5125;

/// The number part of a glTF file as it grows.
#[derive(Default)]
pub struct Writer {
    pub bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
    /// Pictures already written, by where they are in memory: several materials may share one.
    known: HashMap<usize, usize>,
}

impl Writer {
    fn view(&mut self, write: impl FnOnce(&mut Vec<u8>), target: Option<u32>) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let start = self.bin.len();
        write(&mut self.bin);
        let mut view = json!({ "buffer": 0, "byteOffset": start, "byteLength": self.bin.len() - start });
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        self.views.push(view);
        self.views.len() - 1
    }

    fn accessor(&mut self, view: usize, kind: &str, component: u32, count: usize) -> usize {
        self.accessors.push(json!({ "bufferView": view, "componentType": component, "count": count, "type": kind }));
        self.accessors.len() - 1
    }

    pub fn floats<const N: usize>(&mut self, rows: &[[f32; N]], attribute: bool) -> usize {
        let view = self.view(|out| rows.iter().flatten().for_each(|v| out.extend(v.to_le_bytes())), attribute.then_some(34962));
        let kind = match N {
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => "MAT4",
        };
        self.accessor(view, kind, FLOAT, rows.len())
    }

    pub fn positions(&mut self, rows: &[[f32; 3]]) -> usize {
        let i = self.floats(rows, true);
        let edge = |pick: fn(f32, f32) -> f32, start: f32| rows.iter().fold([start; 3], |a, r| [pick(a[0], r[0]), pick(a[1], r[1]), pick(a[2], r[2])]);
        self.accessors[i]["min"] = json!(edge(f32::min, f32::INFINITY));
        self.accessors[i]["max"] = json!(edge(f32::max, f32::NEG_INFINITY));
        i
    }

    pub fn joints(&mut self, rows: impl ExactSizeIterator<Item = [u16; 4]>) -> usize {
        let count = rows.len();
        let view = self.view(|out| rows.flatten().for_each(|v| out.extend(v.to_le_bytes())), Some(34962));
        self.accessor(view, "VEC4", U16, count)
    }

    pub fn indices(&mut self, list: &[u32], vertices: usize) -> usize {
        let short = vertices <= 65535;
        let write = |out: &mut Vec<u8>| {
            if short {
                list.iter().for_each(|i| out.extend((*i as u16).to_le_bytes()));
            } else {
                list.iter().for_each(|i| out.extend(i.to_le_bytes()));
            }
        };
        let view = self.view(write, Some(34963));
        self.accessor(view, "SCALAR", if short { U16 } else { U32 }, list.len())
    }

    fn picture(&mut self, p: &Picture) -> usize {
        let key = Arc::as_ptr(&p.png) as usize;
        let view = match self.known.get(&key) {
            Some(v) => *v,
            None => {
                let v = self.view(|out| out.extend_from_slice(&p.png), None);
                self.known.insert(key, v);
                v
            }
        };
        self.images.push(json!({ "bufferView": view, "mimeType": "image/png", "name": p.name }));
        self.textures.push(json!({ "sampler": 0, "source": self.images.len() - 1 }));
        self.textures.len() - 1
    }

    pub fn material(&mut self, m: &Material) -> Value {
        let mut slot = |p: &Option<Picture>| p.as_ref().map(|p| self.picture(p));
        let (color, normal, orm, emissive, mask) = (slot(&m.color), slot(&m.normal), slot(&m.orm), slot(&m.emissive), slot(&m.mask));
        let mut pbr = json!({ "baseColorFactor": m.factor, "metallicFactor": if orm.is_some() { m.metallic } else { 0.0 }, "roughnessFactor": if orm.is_some() { 1.0 } else { 0.8 } });
        let texture = |i: usize| json!({ "index": i });
        if let Some(i) = color {
            pbr["baseColorTexture"] = texture(i);
        }
        let mut out = json!({ "name": m.name, "doubleSided": m.double_sided });
        if let Some(i) = orm {
            pbr["metallicRoughnessTexture"] = texture(i);
            out["occlusionTexture"] = texture(i);
        }
        out["pbrMetallicRoughness"] = pbr;
        if let Some(i) = normal {
            out["normalTexture"] = texture(i);
        }
        if let (Some(i), Some(f)) = (emissive, m.emissive_factor) {
            out["emissiveTexture"] = texture(i);
            out["emissiveFactor"] = json!(f);
            if m.emissive_strength > 1.0 {
                out["extensions"] = json!({ "KHR_materials_emissive_strength": { "emissiveStrength": m.emissive_strength } });
            }
        }
        out["alphaMode"] = json!(match m.alpha {
            Alpha::Opaque => "OPAQUE",
            Alpha::Mask(_) => "MASK",
            Alpha::Blend => "BLEND",
        });
        out["alphaCutoff"] = json!(if let Alpha::Mask(at) = m.alpha { at } else { 0.5 });
        let mut extras = m.extras.clone();
        if let (Some(i), Some(effect)) = (mask, extras.get_mut("source2Effect")) {
            effect["maskTexture"] = json!(i);
        }
        out["extras"] = extras.into();
        out
    }

    /// Adds the lists kept here to the document and packs it all.
    pub fn finish(self, mut doc: Map<String, Value>) -> Result<Vec<u8>> {
        doc.insert("accessors".into(), self.accessors.into());
        doc.insert("bufferViews".into(), self.views.into());
        if !self.images.is_empty() {
            doc.insert("samplers".into(), json!([{ "magFilter": 9729, "minFilter": 9729, "wrapS": 10497, "wrapT": 10497 }]));
            doc.insert("textures".into(), self.textures.into());
            doc.insert("images".into(), self.images.into());
        }
        doc.insert("buffers".into(), json!([{ "byteLength": self.bin.len() }]));
        pack(&doc.into(), &self.bin)
    }
}

pub fn pack(doc: &Value, bin: &[u8]) -> Result<Vec<u8>> {
    let bad = |m: String| Source2Error::Model(m);
    let mut text = serde_json::to_vec(doc).map_err(|e| bad(e.to_string()))?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let bin_len = bin.len().next_multiple_of(4);
    let total = 28 + text.len() + bin_len;
    if u32::try_from(total).is_err() {
        return Err(bad("the model is larger than 4 GB".into()));
    }
    let mut out = Vec::with_capacity(total);
    for v in [MAGIC, 2, total as u32, text.len() as u32, JSON_CHUNK] {
        out.extend(v.to_le_bytes());
    }
    out.extend(text);
    for v in [bin_len as u32, BIN_CHUNK] {
        out.extend(v.to_le_bytes());
    }
    out.extend_from_slice(bin);
    out.resize(total, 0);
    Ok(out)
}

/// The document and the numbers of a file written by `pack`.
pub fn unpack(glb: &[u8]) -> Option<(Value, &[u8])> {
    if u32_at(glb, 0)? != MAGIC || u32_at(glb, 16)? != JSON_CHUNK {
        return None;
    }
    let len = size_at(glb, 12)?;
    let doc = serde_json::from_slice(slice(glb, 20, len)?).ok()?;
    let at = 20usize.checked_add(len)?;
    Some((doc, slice(glb, at + 8, size_at(glb, at)?)?))
}
