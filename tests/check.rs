//! The strict check (`core::run` op `check`) on the example room: clean as it is; each way to break it is refused
//! with one error that says the file, the scene, the element, the property and what is expected.

use gripforge_compiler::core::run;
use serde_json::{json, Value as Json};
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/room"))
}

fn kits() -> Vec<Json> {
    gripforge_compiler::project::kit_catalog(Some(&root().join("kits"))).unwrap()
}

fn room() -> Json {
    serde_json::from_str(&std::fs::read_to_string(root().join("project.gripforge")).unwrap())
        .unwrap()
}

fn scene<'a>(p: &'a mut Json, id: &str) -> &'a mut Json {
    p["data"]["scenes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == id)
        .unwrap()
}

fn node<'a>(s: &'a mut Json, name: &str) -> &'a mut Json {
    s["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["name"] == name)
        .unwrap()
}

fn check(p: Json) -> Json {
    run(&json!({ "op": "check", "project": p, "files": {}, "kits": kits() }))
}

type Break = fn(&mut Json);
/// (what, how the room is broken, code, scene, node, field contains).
type Case = (
    &'static str,
    Break,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    &'static str,
);

/// (what, how the room is broken, code, scene, node, field contains).
const CASES: &[Case] = &[
    (
        "an unknown property of a kit section",
        |p| scene(p, "level")["kits"]["core.light"]["brightness"] = json!(2),
        "section_field_unknown",
        Some("level"),
        None,
        "kits.core.light.brightness",
    ),
    (
        "a value of the wrong type in a node",
        |p| node(scene(p, "level"), "Sun")["light"]["intensity"] = json!("strong"),
        "prop_invalid",
        Some("level"),
        Some("Sun"),
        "light.intensity",
    ),
    (
        "a value out of its bounds",
        |p| scene(p, "level")["kits"]["core.light"]["exposure"] = json!(-1),
        "prop_out_of_range",
        Some("level"),
        None,
        "kits.core.light.exposure",
    ),
    (
        "a sub-scene that is not there",
        |p| node(scene(p, "level"), "Shelf")["scene"] = json!("scenes/cupboard.gfscene"),
        "scene_file_missing",
        Some("level"),
        Some("Shelf"),
        "",
    ),
    (
        "a binding that loads a scene that does not exist",
        |p| scene(p, "menu")["on"][0]["do"][0]["load_scene"]["scene"] = json!("credits"),
        "scene_unknown",
        Some("menu"),
        None,
        "on[0].do[0].load_scene.scene",
    ),
    (
        "the next scene does not exist",
        |p| scene(p, "menu")["next"] = json!("credits"),
        "scene_unknown",
        Some("menu"),
        None,
        "next",
    ),
    (
        "a sub-scene that instances itself",
        |p| {
            p["data"]["scene_files"]["scenes/shelf.gfscene"]["nodes"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "Again", "type": "scene", "scene": "scenes/shelf.gfscene" }))
        },
        "scene_cycle",
        None,
        None,
        "",
    ),
    (
        "a kit not in the project",
        |p| {
            p["installed"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "world.nowhere" }))
        },
        "kit_unknown",
        None,
        None,
        "installed",
    ),
    (
        "an empty scene",
        |p| {
            p["data"]["scenes"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "void", "nodes": [] }))
        },
        "scene_empty",
        Some("void"),
        None,
        "",
    ),
    (
        "two nodes with the same name",
        |p| {
            let m = scene(p, "menu");
            let first = m["nodes"][0].clone();
            m["nodes"].as_array_mut().unwrap().push(first);
        },
        "name_duplicate",
        Some("menu"),
        None,
        "",
    ),
    (
        "two scenes with the same id",
        |p| {
            let m = scene(p, "menu").clone();
            p["data"]["scenes"].as_array_mut().unwrap().push(m);
        },
        "scene_id_duplicate",
        Some("menu"),
        None,
        "",
    ),
    (
        "a project without scenes",
        |p| p["data"]["scenes"] = json!([]),
        "scenes_missing",
        None,
        None,
        "",
    ),
    (
        "a node of an unknown type",
        |p| {
            scene(p, "menu")["nodes"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "Blob", "type": "blob" }))
        },
        "node_type_unknown",
        Some("menu"),
        Some("Blob"),
        "",
    ),
];

#[test]
fn the_room_checks_clean_with_its_scenes_and_modules() {
    let a = check(room());
    assert_eq!(a["ok"], true, "{a}");
    assert_eq!(
        a["scenes"],
        json!([{ "id": "menu", "file": "#menu", "module": "menu" }, { "id": "level", "file": "#level", "module": "level" }])
    );
}

#[test]
fn each_way_to_break_the_room_is_refused_with_a_located_error() {
    for (what, break_it, code, sc, nd, field) in CASES {
        let mut p = room();
        break_it(&mut p);
        let a = check(p);
        assert_eq!(a["ok"], false, "{what}: the build should be refused");
        let found = a["issues"].as_array().unwrap().iter().find(|i| {
            i["level"] == "error"
                && i["code"] == *code
                && sc.is_none_or(|s| i["scene"] == s)
                && nd.is_none_or(|n| i["node"] == n)
                && i["field"].as_str().unwrap_or("").contains(field)
        });
        let i = found.unwrap_or_else(|| panic!("{what}: no error {code} in {}", a["issues"]));
        assert!(
            i["message"].is_string() && i["fix"].is_string(),
            "{what}: every error says what is wrong and what is expected"
        );
    }
}

#[test]
fn lenient_keeps_the_warnings_and_a_promoted_warning_says_so() {
    let mut p = room();
    scene(&mut p, "level")["kits"]["core.light"]["brightness"] = json!(2);
    let strict = check(p.clone());
    assert_eq!(strict["issues"][0]["promoted"], true);
    let a =
        run(&json!({ "op": "check", "project": p, "files": {}, "kits": kits(), "lenient": true }));
    assert_eq!(a["ok"], true, "{a}");
}

#[test]
fn the_generator_writes_one_module_per_scene_parents_first() {
    let a = run(&json!({ "op": "code", "project": room(), "files": {}, "kits": kits() }));
    assert_eq!(a["ok"], true);
    let paths: Vec<&str> = a["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        ["init_scene.rs", "init_scene/menu.rs", "init_scene/level.rs"]
    );
    let level = a["files"][2]["text"].as_str().unwrap();
    let (hall, krate) = (
        level.find("\"Hall\"").unwrap(),
        level.find("\"Hall/Crate\"").unwrap(),
    );
    assert!(hall < krate, "the parent is posed before its child");
    assert!(
        level.contains("exposure: 1.2"),
        "the values are typed in the code"
    );
}

/// `$schema` (the path of the published schema, for the editors) is accepted at the head of the project: `check`
/// passes, no `field_unknown` (D03 of gripforgeai/gripforge#420: never refused, never dropped in silence).
#[test]
fn a_project_with_its_schema_checks_clean() {
    let mut p = room();
    let o = p.as_object_mut().unwrap();
    let mut with = serde_json::Map::new();
    with.insert(
        "$schema".into(),
        json!("./.gripforge/kits/schema/gripforge.full.schema.json"),
    );
    with.extend(std::mem::take(o));
    *o = with;
    let a = check(p);
    assert_eq!(a["ok"], true, "{a}");
    assert!(
        !a["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["field"] == "$schema"),
        "{a}"
    );
}

/// `$schema` at the head of a scene file is accepted the same way.
#[test]
fn a_scene_file_with_its_schema_checks_clean() {
    let mut p = room();
    let level = scene(&mut p, "level").clone();
    let mut file =
        json!({ "$schema": "../schema/gripforge.full.schema.json", "nodes": level["nodes"] });
    if let Some(k) = level.get("kits") {
        file["kits"] = k.clone();
    }
    let s = scene(&mut p, "level");
    for k in ["nodes", "kits"] {
        s.as_object_mut().unwrap().remove(k);
    }
    s["file"] = json!("scenes/level.gfscene");
    let a = run(
        &json!({ "op": "check", "project": p, "files": { "scenes/level.gfscene": file }, "kits": kits() }),
    );
    assert_eq!(a["ok"], true, "{a}");
}

/// An old project that still writes `requires` checks clean (strict too): one warning, never promoted, that says to
/// remove it (decision of Damien 29/11: the author writes `installed` only).
#[test]
fn an_old_requires_checks_clean_with_one_warning_never_promoted() {
    let mut p = room();
    p["requires"] = json!(["game.engine", "core.physics"]);
    scene(&mut p, "menu")["requires"] = json!(["core.physics"]);
    let a = check(p);
    assert_eq!(a["ok"], true, "{a}");
    let unused: Vec<&Json> = a["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["code"] == "requires_unused")
        .collect();
    assert_eq!(unused.len(), 2, "{a}");
    assert!(
        unused
            .iter()
            .all(|i| i["level"] == "warning" && i.get("promoted").is_none()),
        "{a}"
    );
}

/// A kit published with a minimum compiler (`compiler` in its kit.api.json) refuses a `dev` compiler (D2, Damien 29/11);
/// a kit in development (no `compiler`) takes it: the room's kits.
#[test]
fn a_published_kit_with_a_minimum_compiler_refuses_a_dev_compiler() {
    let mut kits = kits();
    let light = kits.iter_mut().find(|k| k["id"] == "core.light").unwrap();
    light["compiler"] = json!(">=0.2.0");
    let a = run(&json!({ "op": "check", "project": room(), "files": {}, "kits": kits }));
    assert_eq!(a["ok"], false, "{a}");
    let i = a["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "kit_compiler")
        .expect("kit_compiler");
    assert_eq!(i["level"], "error");
    assert!(i["message"].as_str().unwrap().contains("core.light"), "{i}");
}

/// The issues of a check with one code, as (level, scene, node, field, promoted).
fn with_code(a: &Json, code: &str) -> Vec<(String, String, String, String, bool)> {
    a["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["code"] == code)
        .map(|i| {
            let s = |k: &str| i[k].as_str().unwrap_or("").to_string();
            (
                s("level"),
                s("scene"),
                s("node"),
                s("field"),
                i["promoted"] == true,
            )
        })
        .collect()
}

fn uninstall(p: &mut Json, kit: &str) {
    p["installed"]
        .as_array_mut()
        .unwrap()
        .retain(|k| k["id"] != kit);
}

/// A node that dev.builder only reads and shows, because the kit that places its type is not installed, is said by the
/// check with dev.builder's code (`light_not_placed`, `camera_not_placed`: gripforge-scene-format `place::not_placed`,
/// the one rule), at the node, and promoted like every warning of the strict check; `lenient` keeps it a warning.
#[test]
fn a_light_or_a_camera_no_installed_kit_places_is_said_as_dev_builder_says_it() {
    let mut p = room();
    uninstall(&mut p, "core.light");
    uninstall(&mut p, "core.camera");
    let a = check(p.clone());
    assert_eq!(a["ok"], false, "{a}");
    let at = |s: &str, n: &str| {
        (
            "error".to_string(),
            s.to_string(),
            n.to_string(),
            String::new(),
            true,
        )
    };
    // The lamp of the shelf, a sub-scene of the level, is said in its own file (scenes/shelf.gfscene).
    assert_eq!(
        with_code(&a, "light_not_placed"),
        [at("menu", "Key"), at("level", "Sun"), at("", "Shelf/Lamp")],
        "{a}"
    );
    assert_eq!(
        with_code(&a, "camera_not_placed"),
        [at("menu", "Eye"), at("level", "View")],
        "{a}"
    );
    let i = a["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "light_not_placed")
        .unwrap();
    assert_eq!(
        i["message"],
        "core.light is not installed: this light node is read and shown, not placed"
    );
    assert_eq!(
        i["fix"],
        "install core.light in the project (installed list)"
    );
    let a =
        run(&json!({ "op": "check", "project": p, "files": {}, "kits": kits(), "lenient": true }));
    let light = with_code(&a, "light_not_placed");
    assert_eq!(light.len(), 3, "{a}");
    assert!(light.iter().all(|l| l.0 == "warning" && !l.4), "{a}");
}

/// dev.builder's config that turns the placing of the light nodes off: the light is only read, said the same way.
#[test]
fn a_light_whose_placing_dev_builder_turns_off_is_said() {
    let mut p = room();
    let dev = p["installed"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|k| k["id"] == "dev.builder")
        .unwrap();
    dev["config"] = json!({ "lights": false });
    let a = check(p);
    assert_eq!(with_code(&a, "light_not_placed").len(), 3, "{a}");
    assert!(with_code(&a, "camera_not_placed").is_empty(), "{a}");
}

/// A sound or a hud node: no kit places these types yet, said at each node (`sound_not_placed`, `hud_not_placed`), a
/// warning the build keeps (no fix but to wait for the kit: `LENIENT`).
#[test]
fn a_sound_or_a_hud_node_is_said_not_placed() {
    let mut p = room();
    let nodes = scene(&mut p, "level")["nodes"].as_array_mut().unwrap();
    nodes.push(json!({ "name": "Music", "type": "sound" }));
    nodes.push(json!({ "name": "Panel", "type": "hud" }));
    let a = check(p);
    assert_eq!(a["ok"], true, "{a}");
    assert!(
        with_code(&a, "sound_not_placed")
            .iter()
            .chain(&with_code(&a, "hud_not_placed"))
            .all(|i| i.0 == "warning" && !i.4),
        "{a}"
    );
    assert_eq!(with_code(&a, "sound_not_placed").len(), 1, "{a}");
    assert_eq!(with_code(&a, "hud_not_placed").len(), 1, "{a}");
    assert_eq!(with_code(&a, "sound_not_placed")[0].2, "Music");
}

/// A tilted shape whose section gives a solid: game.engine keeps that body upright, said (`solid_not_posed`), a warning
/// the strict build keeps (decision of Damien 10/12, option B: never promoted, like `config_secret_inline`).
#[test]
fn a_tilted_solid_is_said_and_never_promoted() {
    let mut p = room();
    let nodes = scene(&mut p, "level")["nodes"].as_array_mut().unwrap();
    nodes.push(json!({ "name": "Leaning", "type": "shape", "shape": { "shape": "box" }, "rotation": [20, 0, 0],
        "kits": { "game.engine": { "set": { "solid": { "shape": "box" } } } } }));
    let a = check(p);
    assert_eq!(a["ok"], true, "{a}");
    let said = with_code(&a, "solid_not_posed");
    assert_eq!(said.len(), 1, "{a}");
    assert!(said.iter().all(|i| i.0 == "warning" && !i.4), "{a}");
}

/// A section of a kit that exposes no element to scenes, because it is not installed, is said with dev.builder's code
/// (`section_not_read`, gripforge-scene-format `place::unread`), once: `section_not_installed` is retired (decision of
/// Damien 02/12, one code for one sense).
#[test]
fn a_section_no_installed_kit_reads_is_said_as_dev_builder_says_it() {
    let mut p = room();
    uninstall(&mut p, "core.light");
    let a = check(p);
    assert!(with_code(&a, "section_not_installed").is_empty(), "{a}");
    let unread = with_code(&a, "section_not_read");
    assert_eq!(
        unread.len(),
        1,
        "said once, not by the validator and the check both: {a}"
    );
    assert!(
        unread.iter().any(|(l, s, n, f, promoted)| l == "error"
            && s == "level"
            && n.is_empty()
            && f == "kits.core.light"
            && *promoted),
        "{a}"
    );
}

/// A node of a type that only a kit the project does not install declares is unknown to the check, as it is to
/// dev.builder (the node types of the loaded kits only): `node_type_unknown`, never resolved by an absent kit.
#[test]
fn a_node_type_only_an_absent_kit_declares_is_unknown_as_in_the_development_mode() {
    let mut kits = kits();
    let light = kits.iter_mut().find(|k| k["id"] == "core.light").unwrap();
    light["expose"].as_array_mut().unwrap().push(json!({
        "id": "core.light.glow", "for": ["scene"], "label": "Glow", "at": "node", "nodeType": "glow",
        "description": "A glow of the test.", "props": {}, "create": "core.light.adopt"
    }));
    let mut p = room();
    scene(&mut p, "level")["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Halo", "type": "glow" }));
    let with = |p: &Json| {
        run(&json!({ "op": "check", "project": p, "files": {}, "kits": kits, "lenient": true }))
    };
    assert!(with_code(&with(&p), "node_type_unknown").is_empty());
    uninstall(&mut p, "core.light");
    let a = with(&p);
    let unknown = with_code(&a, "node_type_unknown");
    assert_eq!(unknown.len(), 1, "{a}");
    assert_eq!(unknown[0].2, "Halo", "{a}");
}

/// A kit installed with `enabled: false` is not loaded: dev.builder places nothing through it (`expand::installed_of`).
/// The generated code does the same: no light is posed through a disabled core.light, no camera through a disabled
/// core.camera, no element of a disabled kit's section (`code::code`).
#[test]
fn the_generated_code_poses_nothing_through_a_disabled_kit_as_dev_builder() {
    let disable = |p: &mut Json, kit: &str| {
        let k = p["installed"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|k| k["id"] == kit)
            .unwrap();
        k["enabled"] = json!(false);
    };
    let level = |p: &Json| {
        let a = run(
            &json!({ "op": "code", "project": p, "files": {}, "kits": kits(), "lenient": true }),
        );
        assert_eq!(a["ok"], true, "{a}");
        a["files"][2]["text"].as_str().unwrap().to_string()
    };
    let on = level(&room());
    assert!(on.contains("core_light::adopt") && on.contains("core_camera::adopt"));
    let mut p = room();
    disable(&mut p, "core.light");
    disable(&mut p, "core.camera");
    let off = level(&p);
    assert!(!off.contains("core_light::"), "{off}");
    assert!(!off.contains("core_camera::"), "{off}");
}
