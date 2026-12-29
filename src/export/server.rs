//! The archive for the server of a match (`server-linux-x86_64`): the game packed for the target `server`
//! ([`SERVER_TARGET`]) and the files a game without a window reads. No player and no kit: they are those of the image, or of
//! the machine, that serves it, at the version of the SDK the manifest names.
//!
//!   export.json        the manifest; its entry is game/game.json
//!   game/game.json     the game; beside it, the files of the project at their own paths, where a server reads them
//!   game/present.json  the file of each model, for the shapes the entities collide with
//!   NOTICES.md         licences and credits

use super::{
    assets, game::Game, issue, manifest, notices, sdk::Sdk, web::text, ExportOptions, Files, SCHEMA,
};
pub use gripforge_scene_format::kits::SERVER_TARGET;
use serde_json::{json, Map, Value as Json};

pub const TARGET: &str = "server-linux-x86_64";
/// What the archive opens on.
pub const ENTRY: &str = "game/game.json";
pub const PRESENT: &str = "game/present.json";
/// The files of a project a server may read, beside its models and images: no sound, no font, no interface.
const OTHERS: &[&str] = &["gltf", "bin"];

/// Is `path`, a file of the archive, one a server has a use for?
pub(crate) fn serves(path: &str) -> bool {
    let e = path.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
    let read = [assets::MODELS, assets::IMAGES, OTHERS]
        .iter()
        .any(|l| l.contains(&e.as_str()));
    path == ENTRY || path == PRESENT || path.ends_with(".gfmesh.json") || read
}

/// Said with every archive for a server, until the sides of a game exist: what is true of the archive its players have.
pub(crate) fn told() -> Json {
    let mut i = issue(
        "server_rules_in_client",
        None,
        "the rules and the data of the server are in the archive of the players too (target web): whoever downloads the game can read them".into(),
        "keep out of the project what a player must not know; judge on the server what a player must not decide",
    );
    i["level"] = json!("warning");
    i
}

pub(crate) fn assemble(game: &Game, sdk: &Sdk, o: &ExportOptions) -> Result<Files, Vec<Json>> {
    let mut files = Files::new();
    for (path, b) in &game.assets.files {
        let at = format!("game/{path}");
        if serves(&at) {
            files.insert(at, b.clone());
        }
    }
    let models: Map<String, Json> = game
        .assets
        .models
        .iter()
        .map(|m| (m.clone(), json!(m.trim_start_matches("./"))))
        .collect();
    files.insert(PRESENT.into(), text(&json!({ "models": models })));
    files.insert(ENTRY.into(), text(&game.json));
    files.insert(
        "NOTICES.md".into(),
        notices::notices(game, sdk, &Json::Null)?.into_bytes(),
    );
    let kits: Vec<Json> = game
        .kits
        .iter()
        .map(|k| json!({ "id": k, "version": sdk.api_version(k) }))
        .collect();
    let mut head = json!({ "schema": SCHEMA, "game": { "id": game.id, "name": game.name, "version": game.version },
        "target": TARGET, "entry": ENTRY, "sdk": sdk.said(), "kits": kits,
        "gameModule": game.json["build"]["gameModule"], "code": false });
    if let Some(c) = &o.commit {
        head["commit"] = json!(c);
    }
    let said = manifest(head, &files);
    files.insert(super::MANIFEST.into(), text(&said));
    Ok(files)
}
