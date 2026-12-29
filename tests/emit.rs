//! What a project names is written in the generated files as a text, never as code (crates/scene-format/src/emit.rs):
//! a hostile id, name, version or kit adds nothing to the Rust nor to the Cargo.toml, in the tolerant mode too.
//!
//!   cargo test --test emit

use gripforge_compiler::build::{build, BuildOptions};
use gripforge_compiler::crate_gen::{cargo_toml, sdk_of};
use gripforge_compiler::rust_reads::tokens;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

/// Closes a comment, a string, a line and a table; the word `evil` alone is there only if one of them did.
const BAD: &str = "a\nevil!();\n\"evil!(); */ evil!();\r\n[evil]\nevil = { path = \"/evil\" } #";

fn room(name: &str, change: impl FnOnce(&mut Json)) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gfc-emit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room/project.gripforge");
    let mut p: Json = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    change(&mut p);
    std::fs::write(d.join("project.gripforge"), p.to_string()).unwrap();
    d
}

/// Built in the tolerant mode; every generated file read: the lines of its Cargo.toml.
fn built(d: &Path, kits: &Path) -> Vec<String> {
    let r = build(&BuildOptions {
        project: Some(d.to_path_buf()),
        kits_path: Some(kits.to_path_buf()),
        lenient: true,
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    let game = d.join(".build/game");
    for f in r.artifacts["files"].as_array().unwrap() {
        let f = f.as_str().unwrap();
        let text = std::fs::read_to_string(game.join(f)).unwrap();
        if f.ends_with(".rs") {
            assert!(!tokens(&text).iter().any(|t| t.is("evil")), "{f}:\n{text}");
        }
        if f.ends_with(".json") {
            serde_json::from_str::<Json>(&text).unwrap();
        }
    }
    let toml = std::fs::read_to_string(game.join("Cargo.toml")).unwrap();
    assert!(
        !toml
            .lines()
            .any(|l| l.starts_with("evil") || l.starts_with("[evil") || l.starts_with('"')),
        "{toml}"
    );
    toml.lines().map(String::from).collect()
}

fn example_kits() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room/kits")
}

#[test]
fn a_hostile_project_adds_nothing_to_the_generated_files() {
    let clean = built(&room("clean", |_| {}), &example_kits());
    let bad = built(
        &room("bad", |p| {
            p["id"] = json!(BAD);
            p["version"] = json!(BAD);
            p["name"] = json!(BAD);
            p["variables"][BAD] = json!(BAD);
            let scenes = p["data"]["scenes"].as_array_mut().unwrap();
            let level = &mut scenes[1];
            level["title"] = json!(BAD);
            for n in level["nodes"].as_array_mut().unwrap() {
                if ["Sun", "View", "Visitor"].contains(&n["name"].as_str().unwrap()) {
                    n["name"] = json!(format!("{}{BAD}", n["name"].as_str().unwrap()));
                }
                if let Some(e) = n.pointer_mut("/kits/game.engine") {
                    e["tags"] = json!([BAD]);
                }
            }
            level["nodes"].as_array_mut().unwrap().push(json!({
                "name": BAD, "id": BAD, "type": "model", "model": { "asset": BAD } }));
            level["kits"]["core.light"]["note"] = json!(BAD);
            // A scene whose id, then whose file, is hostile: its content is carried by the project.
            let nodes = json!([{ "name": BAD, "type": "light" }, { "name": "B", "type": "group" }]);
            scenes.push(json!({ "id": BAD, "role": "level", "nodes": nodes }));
            scenes.push(json!({ "id": "filed", "role": "level", "file": BAD }));
            p["data"]["scene_files"][BAD] = json!({ "nodes": nodes });
        }),
        &example_kits(),
    );
    assert_eq!(clean.len(), bad.len(), "no line more: {bad:#?}");
}

/// The Cargo.toml alone, for the names a build may refuse earlier one day.
#[test]
fn the_name_and_the_version_of_a_project_stay_in_their_strings() {
    let lines = |id: &str, v: &str| cargo_toml(id, v, &sdk_of(None, Some("v0.1.0")), "");
    let (clean, bad) = (lines("arena_2", "1.0.0"), lines(BAD, BAD));
    assert!(clean.contains("\nname = \"gripforge-game-arena-2\"\nversion = \"1.0.0\"\n"));
    assert_eq!(clean.lines().count(), bad.lines().count(), "{bad}");
    assert!(!bad
        .lines()
        .any(|l| l.contains("[evil]") && !l.starts_with(['#', 'v'])));
}

/// A kit names a crate and a module: its id is a word there, whatever it holds.
#[test]
fn the_id_of_a_kit_is_a_word() {
    use gripforge_compiler::access::crate_name;
    use gripforge_scene_format::code::kit_module;
    assert_eq!(
        crate_name("core.light_2"),
        "gripforge-kit-access-core-light-2"
    );
    assert_eq!(kit_module("core.light-2"), "core_light_2");
    for name in [crate_name(BAD), kit_module(BAD)] {
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "{name}"
        );
    }
}
