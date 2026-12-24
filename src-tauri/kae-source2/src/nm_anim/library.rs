//! Which clips a model uses.
use crate::resource::Resource;
use crate::vpk_extract::VpkArchive;
use std::collections::BTreeSet;

/// The compiled name of a file.
pub(crate) fn compiled(path: &str) -> String {
    let mut p = path.replace('\\', "/").to_ascii_lowercase();
    if !p.ends_with("_c") {
        p.push_str("_c");
    }
    p
}

pub(crate) fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |p| p.0)
}

/// The clip's name without folder and extension.
pub(crate) fn clip_stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.split_once(".vnmclip").map_or(file, |f| f.0)
}

/// Clips from the model's animation graphs and from its own clip folder, sorted. `listing` names the archive's files.
pub fn model_clip_paths(archive: &VpkArchive, model: &str, listing: &[String]) -> Vec<String> {
    model_clips(archive, model, listing.iter().map(String::as_str))
}

pub(crate) fn model_clips<'a>(archive: &VpkArchive, model: &str, listing: impl Iterator<Item = &'a str>) -> Vec<String> {
    let kv = |path: &str| archive.extract_entry(path).and_then(Resource::parse).and_then(|r| r.kv("DATA")).ok();
    let mut clips = BTreeSet::new();
    let mut graphs: Vec<String> = kv(model).iter().flat_map(|m| m.list("m_animGraph2Refs")).filter_map(|r| r.text("m_hGraph")).map(compiled).collect();
    let mut seen: BTreeSet<String> = graphs.iter().cloned().collect();
    while let Some(graph) = graphs.pop() {
        for path in kv(&graph).iter().flat_map(|g| g.list("m_resources")).filter_map(|r| r.as_string()).map(compiled) {
            if path.ends_with(".vnmclip_c") {
                clips.insert(path);
            } else if path.ends_with(".vnmgraph_c") && seen.insert(path.clone()) {
                graphs.push(path);
            }
        }
    }
    let folder = folder_of(model).to_ascii_lowercase();
    let own = [format!("{folder}/clips/"), format!("{folder}/clip/")];
    clips.extend(listing.filter(|e| e.ends_with(".vnmclip_c")).map(str::to_ascii_lowercase).filter(|e| own.iter().any(|f| e.starts_with(f.as_str()))));
    clips.into_iter().collect()
}
