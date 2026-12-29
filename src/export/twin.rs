//! The files an export takes as they are in the SDK (src/export/web.rs), compared with an SDK given to the check: a page, a
//! player or a kit changed after the export is named. The files of the game (`game/`, its compiled code) are its author's:
//! nothing to compare them with.

use super::check::Seen;
use super::{assets, sha256};
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

/// The renderers of the player: written without its builds for a shared memory when the export leaves them out.
pub(crate) const RENDERERS: &str = "web/player/renderer-manifest.json";
/// Written for each game.
const WRITTEN: &[&str] = &[
    "kits/kit-modules.json",
    "web/play.json",
    "web/player/player-package.json",
    "web/player/present-modules.json",
];
/// Where the SDK keeps its built kits.
const MODULES: &str = "target/base-room-web";

/// A refusal: a code, the file, what is wrong.
type Wrong = (&'static str, String, String);

/// Where the file `path` of an export is in the SDK, the first that exists; `None` when it is written for the game.
fn places(path: &str, own: &str) -> Option<Vec<PathBuf>> {
    let at = |parts: &[&str]| parts.iter().collect::<PathBuf>();
    if WRITTEN.contains(&path) || (!own.is_empty() && path.starts_with(own)) {
        return None;
    }
    if let Some(f) = path.strip_prefix("web/player/") {
        return Some(vec![at(&["player/web/dist/web", f])]);
    }
    if let Some(f) = path.strip_prefix("web/") {
        return Some(vec![at(&["export/page", f])]);
    }
    let f = path.strip_prefix("kits/")?;
    if let Some(hud) = f.strip_prefix("core_webui/hud/") {
        return Some(vec![at(&[MODULES, "hud", hud])]);
    }
    let name = match f.split_once("/web/") {
        Some((_, name)) => name,
        None => f,
    };
    Some(vec![at(&[MODULES, name]), at(&["export/poser", name])])
}

/// Compares the files `seen` in the archive of manifest `m` with the SDK of the folder `root`.
pub(crate) fn compare(root: &Path, m: &Json, seen: &Seen) -> (Json, Vec<Wrong>) {
    let info: Json = std::fs::read(root.join("sdk.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Json::Null);
    let said = |differs: Vec<&str>| json!({ "version": info["version"], "commit": info["commit"], "differs": differs });
    let same = |k: &str| info[k].is_string() && info[k] == m["sdk"][k];
    if !same("version") || !same("commit") {
        let message = format!(
            "made with the SDK {} ({}), compared with {} ({}) in {}: give the same one",
            m["sdk"]["version"],
            m["sdk"]["commit"],
            info["version"],
            info["commit"],
            root.display()
        );
        return (
            said(Vec::new()),
            vec![("sdk_other", "sdk.json".into(), message)],
        );
    }
    let own = match (m["code"] == true, m["gameModule"].as_str()) {
        (true, Some(id)) => format!("kits/{}/", super::web::folder_of(id)),
        _ => String::new(),
    };
    let mut differs = Vec::new();
    for (path, (_, hash)) in &seen.files {
        let Some(places) = places(path, &own) else {
            continue;
        };
        let there = places.iter().find_map(|p| std::fs::read(root.join(p)).ok());
        let same = match there {
            Some(b) if path == RENDERERS => {
                let json = |b: &[u8]| {
                    let mut j: Json = serde_json::from_slice(b).unwrap_or_default();
                    j.as_object_mut().map(|o| o.shift_remove("shared"));
                    j
                };
                seen.docs.get(path).is_some_and(|x| json(x) == json(&b))
            }
            Some(b) => sha256(&b) == *hash,
            // The passport an export writes beside the SDK's model that has none.
            None => path.starts_with("kits/assets/") && *hash == sha256(assets::NO_PASSPORT),
        };
        if !same {
            differs.push(path.as_str());
        }
    }
    let wrong = differs
        .iter()
        .map(|p| {
            let message = "not the file of this SDK: changed or added after the export";
            ("sdk_differs", p.to_string(), message.into())
        })
        .collect();
    (said(differs), wrong)
}
