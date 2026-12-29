//! The archive for the web: the page, the player and the kits of the game, taken as they are in the SDK.

use super::{
    game::Game, manifest, needs, notices, sdk::Sdk, twin::RENDERERS, ExportOptions, Files,
    MANIFEST, SCHEMA, WEB_ENTRY,
};
use crate::json::pretty;
use serde_json::{json, Map, Value as Json};
use std::path::Path;

/// What the page reads first, and the places it says, always the same ones, from its own folder.
pub(crate) const PLAY_SCHEMA: &str = "gripforge.export-play/1";
pub(crate) const PLACES: &[(&str, &str)] = &[
    ("game", "../game/game.json"),
    ("assets", "../game/assets/"),
    ("kitModules", "../kits/kit-modules.json"),
    ("player", "player/"),
];

/// The files of the player an export carries (its type declarations and its build report stay in the SDK).
pub(crate) const PLAYER: &[&str] = &[
    "player.mjs",
    "presenter.html",
    "renderer-manifest.json",
    "player_bg.wasm",
    "player-shared_bg.wasm",
    "webgl2/player_bg.wasm",
    "webgl2/player-shared_bg.wasm",
];
/// The mixer of core.audio, looked for beside kit-modules.json by its page part.
pub(crate) const MIXER: &str = "core-audio-mixer.wasm";
/// The model the player of the SDK gives to an archetype that names none of its own.
const CAPSULE: &str = "capsule";

pub(crate) fn text(v: &Json) -> Vec<u8> {
    format!("{}\n", pretty(v)).into_bytes()
}

/// Copies every file an entry of kit-modules.json names (`wasm`, `api`, its other builds) in `kits/<folder>/web/`, and
/// gives the entry back with the new places.
fn module(
    sdk: &Sdk,
    from: &Path,
    folder: &str,
    entry: &Json,
    files: &mut Files,
) -> Result<Json, Vec<Json>> {
    let mut out = entry.clone();
    for key in ["wasm", "api"] {
        if let Some(name) = entry[key].as_str() {
            let at = format!("{folder}/web/{name}");
            if let Some(why) = super::zip::path_problem(&at) {
                return Err(vec![super::issue(
                    "path_refused",
                    Some(&from.join(name)),
                    format!("{name}: {why}"),
                    "build the module again",
                )]);
            }
            files.insert(format!("kits/{at}"), sdk.read(&from.join(name))?);
            out[key] = json!(at);
        }
    }
    for key in ["shared", "pic"] {
        if key == "shared" && !sdk.shared {
            if let Some(o) = out.as_object_mut() {
                o.shift_remove(key);
            }
        } else if entry[key].is_object() {
            out[key] = module(sdk, from, folder, &entry[key], files)?;
        }
    }
    Ok(out)
}

pub(crate) fn folder_of(id: &str) -> String {
    id.replace(['.', '-'], "_")
}

/// Copies an asset HUD of the SDK, the files its passport lists.
fn hud_asset(sdk: &Sdk, id: &str, entry: &Json, files: &mut Files) -> Result<Json, Vec<Json>> {
    let from = sdk.modules.join(entry["path"].as_str().unwrap_or(""));
    let at = format!(
        "core_webui/hud/{id}@{}/",
        entry["version"].as_str().unwrap_or("0")
    );
    let passport = sdk.passport(entry)?;
    let listed = passport["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["path"].as_str());
    for name in ["passport.json"].into_iter().chain(listed) {
        // Its tests are not delivered in the SDK; its preview is for the site.
        if name.starts_with("tests/")
            || name == "preview.json"
            || super::zip::path_problem(name).is_some()
        {
            continue;
        }
        files.insert(format!("kits/{at}{name}"), sdk.read(&from.join(name))?);
    }
    let mut out = entry.clone();
    out["path"] = json!(at);
    Ok(out)
}

/// The scripts of the page the kits of the game need: the closure of the ones it starts from.
fn scripts(page: &Json, kits: &[String]) -> Vec<String> {
    let mut out: Vec<String> = page["script"]
        .as_str()
        .into_iter()
        .map(str::to_string)
        .collect();
    out.extend(
        kits.iter()
            .filter_map(|k| page["parts"][k].as_str().map(str::to_string)),
    );
    let mut at = 0;
    while at < out.len() {
        for f in page["scripts"][&out[at]]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
        {
            if !out.iter().any(|x| x == f) {
                out.push(f.to_string());
            }
        }
        at += 1;
    }
    out
}

fn address(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b"/-_.~@".contains(&b) => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn assemble(game: &Game, sdk: &Sdk, o: &ExportOptions) -> Result<Files, Vec<Json>> {
    let mut files = Files::new();
    let presented = sdk.presented(&game.kits);
    let m = &sdk.manifest;

    // kits/
    let mut kits = Map::new();
    let mut declared = Map::new();
    let page = &sdk.base["page"];
    for id in &presented {
        let Some(entry) = sdk.entry(id) else { continue };
        let mut e = module(sdk, &sdk.modules, &folder_of(id), entry, &mut files)?;
        if let Some(o) = e.as_object_mut() {
            // Where the repository keeps its page part: the export names the script of its own page.
            o.shift_remove("page");
        }
        if let Some(part) = page["parts"][id].as_str() {
            e["page"] = json!(format!("web/{part}"));
        }
        let into = if m["kits"].get(id).is_some() {
            &mut kits
        } else {
            &mut declared
        };
        into.insert(id.clone(), e);
    }
    let (poser, _) = sdk.poser()?;
    let entry = module(
        sdk,
        &sdk.root.join("export/poser"),
        &folder_of(&poser),
        &sdk.base["poser"]["entry"],
        &mut files,
    )?;
    kits.insert(poser, entry);
    if let Some(c) = &game.code {
        kits.insert(
            c.id.clone(),
            module(sdk, &c.dir, &folder_of(&c.id), &c.entry, &mut files)?,
        );
    }
    let mut out = json!({ "schema": m["schema"], "contract": m["contract"], "commonMemory": m["commonMemory"],
        "core": module(sdk, &sdk.modules, "core", &m["core"], &mut files)?,
        "sceneFormat": module(sdk, &sdk.modules, "core", &m["sceneFormat"], &mut files)? });
    // The ports of the core: the physics engine, when the game asks one.
    let mut ports = Vec::new();
    for p in m["ports"].as_array().into_iter().flatten() {
        if p["port"] != "physics" || game.physics != "none" {
            let name = p["name"].as_str().unwrap_or("port");
            ports.push(module(sdk, &sdk.modules, &folder_of(name), p, &mut files)?);
        }
    }
    out["ports"] = json!(ports);
    let has = |id: &str| game.kits.iter().any(|k| k == id);
    if has("core.webui") {
        let (hud, libraries) = sdk.hud(&game.json, &game.kits, &game.assets.passports)?;
        for (key, list) in [("hud", &hud), ("hudLibraries", &libraries)] {
            let mut placed = Map::new();
            for (id, e) in list {
                placed.insert(id.clone(), hud_asset(sdk, id, e, &mut files)?);
            }
            out[key] = Json::Object(placed);
        }
        if m["hudPlan"].is_object() {
            out["hudPlan"] = module(sdk, &sdk.modules, "core_webui", &m["hudPlan"], &mut files)?;
        }
    }
    if has("core.audio") {
        files.insert(format!("kits/{MIXER}"), sdk.read(&sdk.modules.join(MIXER))?);
    }
    let built = m["present"].as_array().cloned().unwrap_or_default();
    let present: Vec<Json> = built
        .into_iter()
        .filter(|p| presented.iter().any(|k| p == k.as_str()))
        .collect();
    out["present"] = json!(present);
    out["declared"] = Json::Object(declared);
    out["kits"] = Json::Object(kits);
    files.insert("kits/kit-modules.json".into(), text(&out));

    // web/
    let player = || {
        PLAYER
            .iter()
            .filter(|f| sdk.shared || !f.contains("player-shared"))
    };
    for f in player() {
        files.insert(format!("web/player/{f}"), sdk.read(&sdk.player.join(f))?);
    }
    let said = |name: &str| -> Result<Json, Vec<Json>> {
        let f = sdk.player.join(name);
        serde_json::from_slice(&sdk.read(&f)?).map_err(|e| {
            vec![super::issue(
                "sdk_incomplete",
                Some(&f),
                format!("not JSON: {e}"),
                "take another version of the SDK",
            )]
        })
    };
    if !sdk.shared {
        // The player reads there which builds it has: without them it runs on one thread, wherever the page is served.
        let mut renderers = said("renderer-manifest.json")?;
        if let Some(o) = renderers.as_object_mut() {
            o.shift_remove("shared");
        }
        files.insert(RENDERERS.into(), text(&renderers));
    }
    let mut package = said("player-package.json")?;
    if let Some(l) = package["files"].as_object_mut() {
        l.retain(|f, _| player().any(|p| p == f));
    }
    files.insert("web/player/player-package.json".into(), text(&package));
    let mut modules = said("present-modules.json")?;
    if let Some(l) = modules["modules"].as_array_mut() {
        l.retain(|x| presented.iter().any(|k| x["kit"] == k.as_str()));
        for f in l.iter().filter_map(|x| x["wasm"].as_str()) {
            files.insert(format!("web/player/{f}"), sdk.read(&sdk.player.join(f))?);
        }
    }
    files.insert("web/player/present-modules.json".into(), text(&modules));
    let from = sdk.root.join("export/page");
    for f in scripts(page, &game.kits) {
        files.insert(format!("web/{f}"), sdk.read(&from.join(&f))?);
    }
    // What a page part reads beside the page: the fonts of the interface.
    for k in &game.kits {
        for f in page["assets"][k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
        {
            files.insert(format!("web/{f}"), sdk.read(&from.join(f))?);
        }
    }
    files.insert(
        WEB_ENTRY.into(),
        sdk.read(&from.join(page["index"].as_str().unwrap_or("index.html")))?,
    );

    // game/
    let place = |list: &[String]| -> Map<String, Json> {
        list.iter()
            .map(|s| {
                (
                    s.clone(),
                    json!(address(&format!(
                        "../game/assets/{}",
                        s.trim_start_matches("./")
                    ))),
                )
            })
            .collect()
    };
    let mut models = place(&game.assets.models);
    let named = |v: &Json| v["asset"]["slot"] == CAPSULE;
    let archetypes = game
        .json
        .pointer("/project/data/archetypes")
        .and_then(Json::as_array);
    if archetypes.is_some_and(|a| a.iter().any(named)) {
        let f = sdk.modules.join(format!("assets/{CAPSULE}.glb"));
        files.insert(format!("kits/assets/{CAPSULE}.glb"), sdk.read(&f)?);
        let beside = super::assets::passport_of(&format!("{CAPSULE}.glb"));
        let own = sdk.modules.join("assets").join(&beside);
        let passport = if own.is_file() {
            sdk.read(&own)?
        } else {
            super::assets::NO_PASSPORT.into()
        };
        files.insert(format!("kits/assets/{beside}"), passport);
        models.insert(
            CAPSULE.into(),
            json!(format!("../kits/assets/{CAPSULE}.glb")),
        );
    }
    for (path, b) in &game.assets.files {
        files.insert(format!("game/assets/{path}"), b.clone());
    }
    let mut play = json!({ "schema": PLAY_SCHEMA, "kits": presented, "physics": game.physics,
        "models": models, "textures": place(&game.assets.images) });
    for (key, at) in PLACES {
        play[key] = json!(at);
    }
    files.insert("web/play.json".into(), text(&play));
    files.insert("game/game.json".into(), text(&game.json));
    files.insert(
        "NOTICES.md".into(),
        notices::notices(game, sdk, &out)?.into_bytes(),
    );

    // A game published on the web never carries what only its author needs.
    let dev = files.keys().find(|f| {
        [
            "dev_builder",
            "dev.builder",
            "debug_inspector",
            "debug.inspector",
        ]
        .iter()
        .any(|d| f.contains(d))
    });
    if let Some(f) = dev {
        return Err(vec![super::issue(
            "dev_in_export",
            Some(Path::new(f)),
            format!("{f} is a tool of development: it never goes in an export"),
            "take the kit that requires it out of the project",
        )]);
    }
    // Refused here, an archive that would stop in the browser: its author can do nothing about it, the SDK is at fault.
    let scripts = files
        .iter()
        .filter(|(p, _)| needs::is_script(p))
        .map(|(p, b)| (p.clone(), needs::addresses(b)))
        .collect();
    let docs = needs::DOCS
        .iter()
        .filter_map(|p| Some((p.to_string(), serde_json::from_slice(files.get(*p)?).ok()?)))
        .collect();
    let missing = needs::missing(&|p| files.contains_key(p), &scripts, &docs);
    if !missing.is_empty() {
        return Err(missing
            .iter()
            .map(|(by, file)| {
                super::issue(
                    "sdk_incomplete",
                    Some(Path::new(file)),
                    format!("{by} loads {file}, which this SDK does not give: nothing in the project can bring it"),
                    "take another version of the SDK",
                )
            })
            .collect());
    }
    let listed: Vec<Json> = game
        .kits
        .iter()
        .map(|k| json!({ "id": k, "version": sdk.version_of(k) }))
        .collect();
    let mut head = json!({ "schema": SCHEMA, "game": { "id": game.id, "name": game.name, "version": game.version },
        "target": "web", "entry": WEB_ENTRY, "sdk": sdk.said(), "kits": listed,
        "gameModule": game.json["build"]["gameModule"], "code": game.code.is_some() });
    if let Some(c) = &o.commit {
        head["commit"] = json!(c);
    }
    let said = manifest(head, &files);
    files.insert(MANIFEST.into(), text(&said));
    Ok(files)
}
