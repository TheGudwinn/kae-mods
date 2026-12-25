//! Clips of the game's animation system: finding them, reading them and putting them on a model.
//! The packing of poses follows ValveResourceFormat (MIT, see NOTICE-ValveResourceFormat.txt).
mod actions;
mod clip;
mod library;
mod retarget;

pub use actions::{MAX_PREVIEW_SEQUENCE_CLIPS, PreviewAction, PreviewActionKind, preview_actions};
pub use clip::{NmAnimation, NmClip, NmSkeleton, load_nm_animation_from_archive};
pub(crate) use clip::load_clip;
pub use library::model_clip_paths;
pub(crate) use library::{clip_stem, compiled, folder_of, model_clips};
pub use retarget::{retarget_nm_pose, retargeted_bones};
