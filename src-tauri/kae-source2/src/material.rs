//! Turning the game's materials into what glTF can show, with the rest kept as notes for the viewer.
use crate::kv3::KvValue;
use crate::math::direction;
use crate::nm_anim::compiled;
use crate::resource::Resource;
use crate::vpk_extract::VpkArchive;
use crate::vtex::{DecodedTexture, VtexHeader};
use image::{DynamicImage, RgbaImage, imageops::FilterType};
use serde_json::{Map, Value, json};
use std::sync::Arc;

const MAX_SIDE: u32 = 1024;
const MAX_TEXTURE_FILE: usize = 128 << 20;
/// Cube, volume and array textures.
const LAYERED: u16 = 0x70;
/// Limits for the notes: a broken file must not fill the viewer with garbage.
const MAX_NOTES: usize = 128;
const MAX_NAME: usize = 128;
const MAX_PATH: usize = 512;

/// A picture of a material, already packed as PNG.
#[derive(Clone)]
pub struct Picture {
    pub name: String,
    pub png: Arc<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct Material {
    /// Path of the colour texture.
    pub name: String,
    pub color: Option<Picture>,
    pub normal: Option<Picture>,
    pub orm: Option<Picture>,
    pub emissive: Option<Picture>,
    pub mask: Option<Picture>,
    pub factor: [f32; 4],
    pub metallic: f32,
    pub emissive_factor: Option<[f32; 3]>,
    pub emissive_strength: f32,
    pub alpha: Alpha,
    pub double_sided: bool,
    pub vertex_color: bool,
    pub extras: Map<String, Value>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Alpha {
    #[default]
    Opaque,
    Mask(f32),
    Blend,
}

/// The named values of a material file.
struct Params<'a> {
    shader: String,
    ints: Vec<(&'a str, i64)>,
    floats: Vec<(&'a str, f32)>,
    vectors: Vec<(&'a str, [f32; 4])>,
    textures: Vec<(&'a str, String)>,
}

fn named<'v, T>(list: &'v [(&str, T)], name: &str) -> Option<&'v T> {
    list.iter().find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| &p.1)
}

/// The first of these names that the list has.
fn first<'v, T>(list: &'v [(&str, T)], names: &[&str]) -> Option<&'v T> {
    names.iter().find_map(|n| named(list, n))
}

impl<'a> Params<'a> {
    fn read(kv: &'a KvValue) -> Self {
        fn each<'a, T>(kv: &'a KvValue, list: &str, value: impl Fn(&'a KvValue) -> Option<T>) -> Vec<(&'a str, T)> {
            kv.list(list).iter().filter_map(|p| Some((p.text("m_name")?, value(p)?))).collect()
        }
        Self {
            shader: kv.text("m_shaderName").unwrap_or_default().to_ascii_lowercase(),
            ints: each(kv, "m_intParams", |p| p.get("m_nValue")?.as_i64()),
            floats: each(kv, "m_floatParams", |p| p.number("m_flValue")),
            vectors: each(kv, "m_vectorParams", |p| p.get("m_value")?.floats()),
            textures: each(kv, "m_textureParams", |p| p.text("m_pValue").filter(|t| !t.is_empty()).map(compiled)),
        }
    }

    fn on(&self, flag: &str) -> bool {
        named(&self.ints, flag).is_some_and(|v| *v != 0)
    }

    fn texture(&self, names: &[&str]) -> Option<&str> {
        first(&self.textures, names).map(String::as_str)
    }

    /// The texture with the picture itself, by its name and path; the last of equally good ones.
    fn color_texture(&self) -> Option<&str> {
        self.textures.iter().map(|(name, path)| (color_score(name, path), path.as_str())).filter(|c| c.0 > 0).max_by_key(|c| c.0).map(|c| c.1)
    }
}

pub fn color_score(name: &str, path: &str) -> i32 {
    let (name, path) = (name.to_ascii_lowercase(), path.to_ascii_lowercase());
    let has = |s: &str, words: &[&str]| words.iter().any(|w| s.contains(w));
    if matches!(name.as_str(), "g_tcolor" | "g_tcolor1" | "g_talbedo" | "g_tbasecolor") {
        return 1000;
    }
    if has(&name, &["transmiss", "npr", "specular"]) {
        return 0;
    }
    let mut score = 0;
    if has(&name, &["color", "albedo", "base"]) {
        score += 120;
    }
    if has(&path, &["color", "albedo"]) {
        score += 80;
    }
    if has(&name, &["normal", "rough", "metal", "mask", "ao", "illum", "tint"]) || has(&path, &["normal", "rough", "metal", "mask", "_ao", "illum"]) {
        score -= 220;
    }
    score
}

/// The level of a texture that is small enough to show, or its only one, whatever the size. Kinds the viewer has no use for are left out.
fn load(archive: &VpkArchive, path: &str) -> Option<DecodedTexture> {
    let bytes = archive.extract_entry(path).ok().filter(|b| b.len() <= MAX_TEXTURE_FILE)?;
    let res = Resource::parse(bytes).ok()?;
    let head = VtexHeader::parse(&res).ok()?;
    if head.depth > 1 || head.flags & LAYERED != 0 || !(1..=16).contains(&head.num_mip_levels) || head.format.is_picture_file() {
        return None;
    }
    head.decode_preview(&res.data, MAX_SIDE).ok()
}

fn picture(name: String, t: &DecodedTexture) -> Option<Picture> {
    use image::{ExtendedColorType, ImageEncoder, codecs::png};
    if t.width.max(t.height) > MAX_SIDE {
        // only now: channels are mixed and normals unfolded pixel by pixel, not from averaged ones
        let full = RgbaImage::from_raw(t.width, t.height, t.rgba.clone())?;
        let small = DynamicImage::ImageRgba8(full).resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle).into_rgba8();
        return picture(name, &DecodedTexture { width: small.width(), height: small.height(), rgba: small.into_raw() });
    }
    let mut out = Vec::with_capacity(t.rgba.len() / 2);
    let encoder = png::PngEncoder::new_with_quality(&mut out, png::CompressionType::Fast, png::FilterType::Adaptive);
    // three channels are quicker to pack and to load
    if t.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255) {
        let rgb: Vec<u8> = t.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        encoder.write_image(&rgb, t.width, t.height, ExtendedColorType::Rgb8).ok()?;
    } else {
        encoder.write_image(&t.rgba, t.width, t.height, ExtendedColorType::Rgba8).ok()?;
    }
    Some(Picture { name, png: Arc::new(out) })
}

fn recolored(t: &DecodedTexture, change: impl Fn(&[u8; 4]) -> [u8; 4]) -> DecodedTexture {
    DecodedTexture { width: t.width, height: t.height, rgba: t.rgba.as_chunks::<4>().0.iter().flat_map(change).collect() }
}

/// The pixel of `t` at the same place as x, y of a `w` by `h` picture.
fn nearest(t: &DecodedTexture, x: u32, y: u32, w: u32, h: u32) -> [u8; 4] {
    let (sx, sy) = ((x as u64 * t.width as u64 / w as u64) as usize, (y as u64 * t.height as u64 / h as u64) as usize);
    t.rgba.as_chunks::<4>().0.get(sy * t.width as usize + sx).copied().unwrap_or([255; 4])
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Red and green hold a direction of the upper half, turned by 45 degrees to use the whole square.
fn hemi_oct(p: &[u8; 4]) -> [u8; 4] {
    let (r, g) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0);
    let (x, y) = (r + g - 256.0 / 255.0, r - g);
    let [x, y, z] = direction([x, y, 1.0 - x.abs() - y.abs()]).unwrap_or([0., 0., 1.]);
    [to_byte(x * 0.5 + 0.5), to_byte(-y * 0.5 + 0.5), to_byte(z * 0.5 + 0.5), 255]
}

fn plain_normal(p: &[u8; 4]) -> [u8; 4] {
    let (x, y) = (p[0] as f32 / 127.5 - 1.0, p[1] as f32 / 127.5 - 1.0);
    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
    [p[0], p[1], to_byte(z * 0.5 + 0.5), 255]
}

/// One channel of a texture.
type Channel<'t> = Option<(&'t DecodedTexture, usize)>;

/// Occlusion, roughness and metalness in one picture.
fn pack_orm(occlusion: Channel, roughness: Channel, metal: Channel) -> Option<DecodedTexture> {
    let (size, _) = roughness.or(occlusion).or(metal)?;
    let (w, h) = (size.width, size.height);
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let one = |c: Channel, missing: u8| c.map_or(missing, |(t, i)| nearest(t, x, y, w, h)[i]);
            rgba.extend([one(occlusion, 255), one(roughness, 220), one(metal, 255), 255]);
        }
    }
    Some(DecodedTexture { width: w, height: h, rgba })
}

fn rgb(v: &[f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

/// Reads a `.vmat`; nothing when it or its picture cannot be shown.
pub fn read_material(archive: &VpkArchive, path: &str) -> Option<Material> {
    let kv = Resource::parse(archive.extract_entry(&compiled(path)).ok()?).ok()?.kv("DATA").ok()?;
    let p = Params::read(&kv);
    let color_path = p.color_texture()?;
    let color = load(archive, color_path)?;

    let pbr = p.shader == "pbr.vfx";
    let alpha = if p.on("F_ALPHA_TEST") {
        Alpha::Mask(first(&p.floats, &["g_flAlphaTestReference", "g_flAlphaTestReference1"]).map_or(0.5, |v| v.clamp(0.0, 1.0)))
    } else if p.on("F_TRANSLUCENT") || p.on("F_ADVANCED_TRANSLUCENCY") {
        Alpha::Blend
    } else {
        Alpha::Opaque
    };

    // direction of the surface and what shares its texture
    let both = p.texture(&["g_tNormalRoughness", "g_tNormalRoughness1"]).filter(|_| pbr || p.shader == "citadel_overlay.vfx").and_then(|t| load(archive, t));
    let normal = match &both {
        Some(t) => Some(recolored(t, hemi_oct)),
        None if p.texture(&["g_tNormalRoughness", "g_tNormalRoughness1"]).is_some() => None,
        None => p.texture(&["g_tNormal", "g_tNormal1"]).and_then(|t| load(archive, t)).map(|t| recolored(&t, plain_normal)),
    };

    let packed = p.texture(&["g_tORM", "g_tOcclusionRoughnessMetalness"]).and_then(|t| load(archive, t));
    let own_occlusion = p.texture(&["g_tAmbientOcclusion", "g_tOcclusion", "g_tAO", "g_tAmbientOcclusion1"]).and_then(|t| load(archive, t));
    let own_roughness = p.texture(&["g_tRoughness", "g_tRoughness1"]).and_then(|t| load(archive, t));
    let own_metal = p.texture(&["g_tMetalness", "g_tMetalness1"]).filter(|_| pbr && alpha != Alpha::Opaque && !p.on("F_UNLIT")).and_then(|t| load(archive, t));
    let occlusion: Channel = own_occlusion.as_ref().or(packed.as_ref()).map(|t| (t, 0));
    let roughness: Channel = both.as_ref().map(|t| (t, 2)).or(packed.as_ref().map(|t| (t, 1))).or(own_roughness.as_ref().map(|t| (t, 0)));
    let metal: Channel = if pbr && !p.on("F_UNLIT") {
        if alpha == Alpha::Opaque { Some((&color, 3)) } else { own_metal.as_ref().map(|t| (t, 0)) }
    } else {
        packed.as_ref().map(|t| (t, 2))
    };
    let orm = pack_orm(occlusion, roughness, metal);
    let metallic = match metal {
        Some(_) => 1.0,
        None if pbr => 0.0,
        None => first(&p.floats, &["g_flMetalness", "g_flMetalness1"]).map_or(0.0, |v| v.clamp(0.0, 1.0)),
    };

    let glow_path = p.textures.iter().find(|(n, t)| [n.to_ascii_lowercase(), t.clone()].iter().any(|s| s.contains("selfillum") || s.contains("emissive"))).map(|t| t.1.as_str());
    let glow_scale = first(&p.floats, &["g_flSelfIllumScale1", "g_flSelfIllumScale"]).copied().unwrap_or(1.0);
    let glow = glow_path.filter(|_| p.on("F_SELF_ILLUM") && glow_scale > 0.0).and_then(|t| load(archive, t)).map(|mask| {
        let tinted = first(&p.floats, &["g_flSelfIllumAlbedoFactor1", "g_flSelfIllumAlbedoFactor"]).map_or(1.0, |v| v.clamp(0.0, 1.0));
        let mut out = Vec::with_capacity(color.rgba.len());
        for (i, px) in color.rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i as u32 % color.width, i as u32 / color.width);
            let m = nearest(&mask, x, y, color.width, color.height)[0] as f32 / 255.0;
            out.extend([0, 1, 2].map(|c| to_byte((1.0 + (px[c] as f32 / 255.0 - 1.0) * tinted) * m)));
            out.push(255);
        }
        DecodedTexture { width: color.width, height: color.height, rgba: out }
    });

    let mut factor = first(&p.vectors, &["g_vColorTint", "g_vColorTint1"]).copied().unwrap_or([1.0; 4]);
    factor[3] = 1.0;
    if factor[..3].iter().all(|c| *c < 0.05) && glow_path.is_none() {
        // black skin that lets light through: the light's colour is what one sees
        let through = p.texture(&["g_tNprTransmissiveColor", "g_tNprTransmissiveColor1"]).filter(|t| !t.starts_with("materials/default/")).and_then(|t| load(archive, t));
        if let Some(t) = through {
            let px = nearest(&t, t.width / 2, t.height / 2, t.width, t.height);
            if px[..3].iter().any(|c| *c > 128) {
                factor = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0, 1.0];
            }
        }
    }

    let mut masks: Vec<_> = p.textures.iter().filter(|t| ["g_tJitterMask", "g_tTranslucencyMask", "g_tTranslucency", "g_tTranslucency1", "g_tMask"].iter().any(|n| t.0.eq_ignore_ascii_case(n))).collect();
    masks.sort_by_key(|t| t.0);
    let mask = masks.first().and_then(|t| load(archive, &t.1)).map(|t| recolored(&t, |p| [p[0], p[1], p[2], 255]));

    let shown = if alpha == Alpha::Opaque { recolored(&color, |p| [p[0], p[1], p[2], 255]) } else { color.clone() };
    let title = |kind: &str| format!("{color_path}{kind}");
    let emissive = glow.and_then(|t| picture(title(" emissive"), &t));
    let glow_tint = first(&p.vectors, &["g_vSelfIllumTint1", "g_vSelfIllumTint"]).map_or([1.0; 3], rgb);
    Some(Material {
        color: picture(title(""), &shown),
        normal: normal.and_then(|t| picture(title(" normal"), &t)),
        orm: orm.and_then(|t| picture(title(" orm"), &t)),
        mask: mask.and_then(|t| picture(title(" effect mask"), &t)),
        factor,
        metallic,
        emissive_factor: emissive.as_ref().map(|_| glow_tint.map(|c| c * glow_scale.min(1.0))),
        emissive_strength: glow_scale.clamp(1.0, 2.5),
        emissive,
        alpha,
        double_sided: named(&p.ints, "F_RENDER_BACKFACES") == Some(&1),
        vertex_color: p.on("F_VERTEX_COLOR"),
        extras: extras(&p, path, color_path),
        name: color_path.to_string(),
    })
}

/// A material that is nothing but a picture.
pub fn from_texture(archive: &VpkArchive, path: &str) -> Option<Material> {
    let color = load(archive, path)?;
    let extras = Map::from_iter([("colorTexture".to_string(), json!(path))]);
    Some(Material {
        color: picture(path.to_string(), &recolored(&color, |p| [p[0], p[1], p[2], 255])),
        name: path.to_string(),
        factor: [1.0; 4],
        emissive_strength: 1.0,
        extras,
        ..Default::default()
    })
}

/// What the viewer needs to know beyond glTF.
fn extras(p: &Params, path: &str, color_path: &str) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("colorTexture".into(), json!(color_path));
    if p.on("F_USE_NPR_LIGHTING") && !p.on("F_DISABLE_NPR_OUTLINE") {
        let tint = named(&p.vectors, "g_vSolidOutlineTint").filter(|_| p.on("F_SOLID_COLOR_OUTLINE")).map(rgb);
        out.insert("outline".into(), json!({ "tint": tint }));
    }
    fn notes<T>(list: &[(&str, T)], value: impl Fn(&T) -> Option<Value>) -> Value {
        list.iter().filter(|p| p.0.len() <= MAX_NAME).filter_map(|(n, v)| Some((n.to_string(), value(v)?))).take(MAX_NOTES).collect::<Map<_, _>>().into()
    }
    let effect = json!({
        "shader": p.shader,
        "material": compiled(path),
        "floats": notes(&p.floats, |v| v.is_finite().then(|| json!(v))),
        "vectors": notes(&p.vectors, |v| v.iter().all(|c| c.is_finite()).then(|| json!(v))),
        "flags": notes(&p.ints, |v| Some(json!(v))),
        "textures": notes(&p.textures, |v| (v.len() <= MAX_PATH).then(|| json!(v))),
    });
    out.insert("source2Effect".into(), effect);
    out
}
