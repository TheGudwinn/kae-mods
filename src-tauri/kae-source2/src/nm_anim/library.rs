//! Which clips a model uses.
use crate::kv3::Kv;
use crate::resource::Resource;
use crate::vpk_extract::VpkArchive;
use std::collections::BTreeSet;

/// How the archive calls a file that another file refers to: lower case, with the `_c` of compiled files.
pub(crate) fn compiled(path: &str) -> String {
    let path = path.to_ascii_lowercase().replace('\\', "/");
    if path.ends_with("_c") { path } else { path + "_c" }
}

pub(crate) fn folder(path: &str) -> &str {
    &path[..path.rfind('/').unwrap_or(0)]
}

/// The clip's name without folder and extension.
pub(crate) fn clip_name(path: &str) -> &str {
    let file = &path[path.rfind('/').map_or(0, |slash| slash + 1)..];
    &file[..file.find(".vnmclip").unwrap_or(file.len())]
}

/// Clips from the model's animation graphs and from its own clip folder, sorted.
pub fn clips_of_model(archive: &VpkArchive, model: &str) -> Vec<String> {
    clips_among(archive, model, archive.names())
}

/// The same with the names of the files to look among given: a skin's archive does not list the game's.
pub(crate) fn clips_among<'a>(archive: &VpkArchive, model: &str, files: impl Iterator<Item = &'a str>) -> Vec<String> {
    let tree = |path: &str| -> Kv { archive.read_file(path).and_then(Resource::parse).and_then(|r| r.kv("DATA")).unwrap_or(Kv::Nothing) };
    let refers_to: Vec<String> = tree(model).list("m_animGraph2Refs").iter().filter_map(|r| r.text("m_hGraph")).map(compiled).collect();
    // graphs name other graphs: go on until a round brings nothing new
    let (mut found, mut round) = (BTreeSet::new(), refers_to);
    while !round.is_empty() {
        let fresh: Vec<String> = round.into_iter().filter(|f| found.insert(f.clone())).collect();
        round = fresh
            .iter()
            .filter(|f| f.ends_with(".vnmgraph_c"))
            .flat_map(|graph| tree(graph).list("m_resources").iter().filter_map(|r| r.string()).map(compiled).collect::<Vec<_>>())
            .collect();
    }
    let home = folder(model).to_ascii_lowercase();
    found.extend(files.map(str::to_ascii_lowercase).filter(|f| [format!("{home}/clips"), format!("{home}/clip")].iter().any(|own| f.starts_with(&format!("{own}/")))));
    found.retain(|f| f.ends_with(".vnmclip_c"));
    found.into_iter().collect()
}
