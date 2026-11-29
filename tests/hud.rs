//! The asset HUD a project brings itself, through the whole `build()` (src/hud.rs, module-kits
//! `docs/design/dependances-npm-projet.md`): a project that installs core.webui and names an asset in a slot of its `hud`
//! config, without `file`, gets in the written `.build/game.json` the `file` of the folder it brings itself — its build of
//! `webui/` (`.build/hud/<id>/`) before the copy it carries (`hud/<id>/`) — relative to game.json; a slot with its own
//! `file`, or whose asset the project does not bring, is left alone. npm never runs here (the CLI built `webui/` before:
//! the test writes what that build leaves, a folder with its `passport.json`).
//!
//! core.webui is not one of the example room's kits: its `kit.api.json` here is a fixture that keeps what the check reads
//! (the id, the `game.engine` it needs, the `hud` entries as the real one declares them: `<owner>/<slot>` → `asset`, `file`) and
//! an empty accessor beside it.
//!
//!   cargo test --test hud

use gripforge_compiler::build::{build, BuildOptions};
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gfc-hud-build-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &q);
        } else {
            std::fs::copy(&p, &q).unwrap();
        }
    }
}

/// The kits of the example room, and the fixture of core.webui beside them.
fn kits(into: &Path) -> PathBuf {
    let k = into.join("kits");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room/kits"),
        &k,
    );
    std::fs::create_dir_all(k.join("core_webui")).unwrap();
    let api = json!({
        "schema": "gripforge.kit-api/1", "id": "core.webui", "version": "1.11.0", "requires": ["game.engine"], "dependencies": [],
        "provides": [{ "id": "core.webui", "version": "1.11.0", "description": "fixture of core.webui for the hud slots of a project" }],
        "configSchema": { "type": "object", "properties": { "hud": {
            "type": "object", "propertyNames": { "type": "string", "pattern": "^[^/]+/.+$" },
            "additionalProperties": { "anyOf": [{ "const": false }, { "type": "null" }, { "type": "object", "properties": {
                "asset": { "type": "string", "minLength": 1 }, "file": { "type": "string", "minLength": 1 } } }] } } } },
        "methods": [], "events": [], "hooks": [], "views": [], "shared": []
    });
    std::fs::write(k.join("core_webui/kit.api.json"), api.to_string()).unwrap();
    // The accessor the generated game would call: the build only checks that its manifest is there (nothing is compiled).
    std::fs::create_dir_all(k.join("core_webui/access/rust/src")).unwrap();
    std::fs::write(k.join("core_webui/access/rust/Cargo.toml"), "[package]\nname = \"gripforge-kit-access-core-webui\"\nversion = \"1.11.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(k.join("core_webui/access/rust/src/lib.rs"), "").unwrap();
    k
}

/// An asset folder as `vite build` (or a copy carried by the project) leaves it: at least its passport.
fn asset(dir: &Path, id: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("passport.json"),
        json!({ "id": id, "version": "1.0.0" }).to_string(),
    )
    .unwrap();
}

/// The example room with core.webui installed and four slots: a project's asset, one with its own folder, one the project
/// does not bring, and the asset of a copy carried beside the project.
fn project(name: &str) -> PathBuf {
    let d = tmp(name);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room"),
        &d,
    );
    let file = d.join("project.gripforge");
    let mut p: Json = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    p["installed"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "core.webui", "config": { "hud": {
        "demo/colors": { "asset": "demo.npm.colors@^1" },
        "demo/own": { "asset": "demo.npm.colors@^1", "file": "own/" },
        "demo/none": { "asset": "demo.npm.none@^1" },
        "demo/carried": { "asset": "demo.carried@^1" } } } }));
    std::fs::write(&file, p.to_string()).unwrap();
    d
}

fn built(d: &Path) -> (gripforge_compiler::build::BuildResult, Json) {
    let r = build(&BuildOptions {
        project: Some(d.to_path_buf()),
        kits_path: Some(kits(d)),
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    let game: Json =
        serde_json::from_str(&std::fs::read_to_string(d.join(".build/game.json")).unwrap())
            .unwrap();
    (r, game)
}

fn hud(game: &Json) -> &Json {
    game["project"]["installed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "core.webui")
        .map(|k| &k["config"]["hud"])
        .unwrap()
}

#[test]
fn build_writes_the_file_of_the_slot_from_the_projects_webui_build_before_its_carried_copy() {
    let d = project("order");
    asset(&d.join(".build/hud/demo.npm.colors"), "demo.npm.colors");
    asset(&d.join("hud/demo.npm.colors"), "demo.npm.colors"); // carried too: the build of webui/ comes first
    asset(&d.join("hud/demo.carried"), "demo.carried");
    let (r, game) = built(&d);
    let hud = hud(&game);
    // Relative to game.json (`.build/game.json`), so that core.webui reads it from the address of game.json.
    assert_eq!(
        hud["demo/colors"]["file"], "hud/demo.npm.colors/",
        "the build of webui/, in .build/hud/<id>/"
    );
    assert_eq!(
        hud["demo/carried"]["file"], "../hud/demo.carried/",
        "the copy carried beside project.gripforge, referenced"
    );
    assert_eq!(
        hud["demo/own"]["file"], "own/",
        "a slot with its own folder is left as it is"
    );
    assert!(
        hud["demo/none"].get("file").is_none(),
        "an asset the project does not bring is left to the kits"
    );
    assert_eq!(
        hud["demo/colors"]["asset"], "demo.npm.colors@^1",
        "the slot still names its asset and range"
    );
    assert_eq!(
        r.artifacts["ownHud"],
        json!([{ "slot": "demo/colors", "file": "hud/demo.npm.colors/" }, { "slot": "demo/carried", "file": "../hud/demo.carried/" }]),
        "the report lists what was given"
    );
    assert!(
        !d.join(".build/hud/demo.carried").exists(),
        "referenced, never copied"
    );
}

#[test]
fn a_project_that_brings_nothing_gets_no_file_and_no_report_entry() {
    let d = project("nothing");
    let (r, game) = built(&d);
    for slot in ["demo/colors", "demo/none", "demo/carried"] {
        assert!(hud(&game)[slot].get("file").is_none(), "{slot}");
    }
    assert!(r.artifacts.get("ownHud").is_none());
}

#[test]
fn another_out_folder_gets_the_path_relative_to_its_game_json() {
    let d = project("out");
    asset(&d.join(".build/hud/demo.npm.colors"), "demo.npm.colors");
    let out = d.join("dist/web");
    let r = build(&BuildOptions {
        project: Some(d.clone()),
        kits_path: Some(kits(&d)),
        out: Some(out.clone()),
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    let game: Json =
        serde_json::from_str(&std::fs::read_to_string(out.join("game.json")).unwrap()).unwrap();
    assert_eq!(
        hud(&game)["demo/colors"]["file"],
        "../../.build/hud/demo.npm.colors/"
    );
}
