//! Reads the compiled Source 2 files of Deadlock: archives, resources, key-values, textures, models and animations.
mod bytes;
mod error;
mod glb;
pub mod kv3;
mod material;
mod math;
mod mesh;
mod model;
pub mod nm_anim;
mod pose;
mod resource;
pub mod skeleton;
pub mod vpk_extract;
mod vtex;
pub mod vtex_write;

pub use error::{Result, Source2Error};
pub use material::color_texture;
pub use model::{HeroGlb, model_as_glb};
pub use pose::{stand_in, stand_still};
pub use resource::{Resource, Section};
pub use vtex::{DecodedTexture, VtexFormat, VtexHeader};
