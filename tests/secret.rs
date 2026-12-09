//! A secret config key (`"x-secret": true` in a kit's configSchema) in a build: a value written in project.gripforge
//! stops the check and the pack with an error that names the kit and the key, and never prints the value; a reference
//! `{ "env": … }` builds, and the built game.json carries the reference only (module-kits docs/design/sides.md § 3.3,
//! Q15 = A).

use gripforge_compiler::core::run;
use serde_json::{json, Value as Json};
use std::path::Path;

const FAKE: &str = "not-a-real-key-only-a-test-value";

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/room"))
}

/// The example room's catalog, plus a kit with a secret key (no module: its config is all the build reads).
fn kits() -> Vec<Json> {
    let mut k = gripforge_compiler::project::kit_catalog(Some(&root().join("kits"))).unwrap();
    k.push(
        json!({ "id": "test.secretive", "version": "0.1.0", "configSchema": { "type": "object",
        "additionalProperties": false, "properties": {
            "port": { "type": "integer", "default": 7777 },
            "signingKey": { "x-secret": true, "oneOf": [ { "type": "string" },
                { "type": "object", "required": ["env"], "additionalProperties": false,
                  "properties": { "env": { "type": "string" } } } ] } } } }),
    );
    k
}

fn room_with(config: Json) -> Json {
    let mut p: Json =
        serde_json::from_str(&std::fs::read_to_string(root().join("project.gripforge")).unwrap())
            .unwrap();
    p["installed"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "test.secretive", "config": config }));
    p
}

fn op(op: &str, p: Json) -> Json {
    run(&json!({ "op": op, "project": p, "files": {}, "kits": kits() }))
}

#[test]
fn a_secret_value_in_the_project_stops_the_check_and_the_pack_without_printing_it() {
    for which in ["check", "pack"] {
        let a = op(which, room_with(json!({ "signingKey": FAKE })));
        assert_eq!(a["ok"], false, "{which}: {a}");
        let issues = a["issues"].as_array().expect("issues");
        let i = issues
            .iter()
            .find(|i| i["code"] == "config_secret_inline")
            .unwrap_or_else(|| panic!("{which}: {a}"));
        assert_eq!(i["level"], "error", "{i}");
        assert_eq!(i["field"], "installed.test.secretive.config.signingKey");
        assert!(
            i["message"].as_str().unwrap().contains("test.secretive"),
            "{i}"
        );
        assert!(
            a.get("game").is_none_or(Json::is_null),
            "{which}: a game was packed: {a}"
        );
        assert!(
            !a.to_string().contains(FAKE),
            "{which}: the value leaks in the answer"
        );
    }
}

#[test]
fn a_reference_builds_and_the_game_carries_the_reference_only() {
    let a = op(
        "pack",
        room_with(json!({ "signingKey": { "env": "GF_TEST_SIGNING_KEY" } })),
    );
    assert_eq!(a["ok"], true, "{a}");
    let text = a["game"].to_string();
    assert!(text.contains("GF_TEST_SIGNING_KEY"), "{text}");
    let kit = a["game"]["project"]["installed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "test.secretive")
        .expect("the kit is in the game")
        .clone();
    assert_eq!(
        kit["config"]["signingKey"],
        json!({ "env": "GF_TEST_SIGNING_KEY" })
    );
}
