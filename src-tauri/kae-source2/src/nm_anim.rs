//! Clips of the game's animation system: finding them, reading them and putting them on a model.
//! The packing of poses follows ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
mod actions;
mod clip;
mod library;
mod retarget;

pub use actions::{MAX_CLIPS, About, HeroAction, hero_actions};
pub use clip::{Animation, Clip, ClipSkeleton, load_animation};
pub(crate) use clip::load_clip;
pub use library::clips_of_model;
pub(crate) use library::{clip_name, compiled, folder, clips_among};
pub use retarget::{put_on_model, moved_bones};
