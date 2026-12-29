//! What a project keeps for the ones who make it, and no player ever gets: the idea of its author, the plan, the chat, the
//! drafts and the notes of the tools (an editor, an AI). **The one list**: the packing of a built game and the export take
//! these keys out with [`take_out`], the check of an archive refuses them with [`find`]. The project file is never changed.
//!
//! A tool that writes notes in a project writes them under one of these keys, nowhere else: a key that is not here is data
//! of the game, and goes to its players. No kit reads them. A key a kit reads while the game runs has no place here.

use crate::expand::SCENE_FILES;
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;

/// At the root of the project: free notes (author, description, prompt).
const PROJECT: &[&str] = &["meta"];
/// In `data`: the work of the editor (idea, goal, plan of the objects, chat, drafts).
const DATA: &[&str] = &["studio"];
/// In a script of `data.scripts`: the notes, and the mark of the editor's rulebook.
const SCRIPT: &[&str] = &["meta", "rune"];
/// In a scene, a scene file, and each of their nodes.
pub const SCENE: &[&str] = &["meta", "studio"];
/// The scenes an exported game keeps as they were written, for its poser.
pub const SCENE_TREES: &str = "scene_trees";
/// The files of a project that are work too, by name: never carried, even when the data name them.
pub const FILES: &[&str] = &["game-plan.json"];

/// Is the file at `path` one of [`FILES`], in any folder and any case?
pub fn is_private_file(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    FILES.iter().any(|f| name.eq_ignore_ascii_case(f))
}

fn drop_keys(o: &mut Map<String, Json>, keys: &[&str], at: &str, out: &mut BTreeSet<String>) {
    for k in keys {
        if o.contains_key(*k) {
            // The order of the other keys stays.
            o.retain(|x, _| x != k);
            out.insert(format!("{at}{k}"));
        }
    }
}

fn scene(v: &mut Json, at: &str, out: &mut BTreeSet<String>) {
    let Some(o) = v.as_object_mut() else { return };
    drop_keys(o, SCENE, &format!("{at}."), out);
    for k in ["nodes", "children"] {
        if let Some(list) = o.get_mut(k).and_then(Json::as_array_mut) {
            // One name for the nodes of every depth.
            let at = format!("{}.nodes[]", at.trim_end_matches(".nodes[]"));
            list.iter_mut().for_each(|n| scene(n, &at, out));
        }
    }
}

/// Takes the work out of `project`. Answers the places it was at, as patterns (`data.studio`, `data.scripts[].rune`): never
/// a value.
pub fn take_out(project: &mut Json) -> Vec<String> {
    let mut out = BTreeSet::new();
    let Some(p) = project.as_object_mut() else {
        return Vec::new();
    };
    drop_keys(p, PROJECT, "", &mut out);
    if let Some(d) = p.get_mut("data").and_then(Json::as_object_mut) {
        drop_keys(d, DATA, "data.", &mut out);
        for s in d
            .get_mut("scripts")
            .and_then(Json::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(o) = s.as_object_mut() {
                drop_keys(o, SCRIPT, "data.scripts[].", &mut out);
            }
        }
        for list in ["scenes", SCENE_TREES] {
            for s in d
                .get_mut(list)
                .and_then(Json::as_array_mut)
                .into_iter()
                .flatten()
            {
                scene(s, "data.scenes[]", &mut out);
            }
        }
        if let Some(files) = d.get_mut(SCENE_FILES).and_then(Json::as_object_mut) {
            for s in files.values_mut() {
                scene(s, "data.scene_files.*", &mut out);
            }
        }
    }
    out.into_iter().collect()
}

/// The places of `project` that hold work, as [`take_out`] says them; nothing is changed.
pub fn find(project: &Json) -> Vec<String> {
    take_out(&mut project.clone())
}
