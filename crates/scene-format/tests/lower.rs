//! A scene file lowered into game.engine's documents, the required kits, the sections, and the packing of a project.

use gripforge_scene_format::{lower::lower, project, requires, tree::resolve, Registry};
use serde_json::{json, Value as Json};

fn files<'a>(list: &'a [(&'a str, Json)]) -> impl Fn(&str) -> Option<Json> + 'a {
    move |p| list.iter().find(|(k, _)| *k == p).map(|(_, v)| v.clone())
}

fn level() -> Json {
    json!({ "nodes": [
        { "name": "Spawn", "type": "entry", "rotation": [0, 90, 0] },
        { "name": "Hall", "position": [0, 0, -6], "children": [
            { "name": "Crate", "type": "model", "model": { "asset": "models/crate.glb" }, "position": [2, 0, 0],
              "on": [{ "when": "interact", "do": [{ "emit": { "topic": "room.crate_used" } }] }] },
            { "name": "Door", "type": "trigger", "trigger": { "shape": "box", "size": [2, 3, 1] }, "position": [0, 1.5, -4],
              "on": [{ "when": "enter", "do": [{ "hide": {}, "on": "../Crate" }, { "emit": { "topic": "room.door" } }] }] }
        ] },
        { "name": "Sun", "type": "light" }
    ] })
}

#[test]
fn a_scene_becomes_instances_entries_the_zones_of_world_zones_and_the_script_of_its_bindings() {
    let list = [("level.gfscene", level())];
    let t = resolve("level.gfscene", &Registry::base(), &files(&list));
    let l = lower("level", &t, &Registry::base());
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    assert_eq!(l.content["entries"][0]["id"], json!("spawn"));
    assert!(
        (l.content["entries"][0]["yaw"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs()
            < 1e-9
    );
    assert_eq!(
        l.content["instances"],
        json!([{ "id": "hall_crate", "archetype": "gfscene_hall_crate", "at": [2, 0, -6] }])
    );
    assert_eq!(
        l.archetypes,
        vec![
            json!({ "id": "gfscene_hall_crate", "kind": "prop", "asset": { "slot": "models/crate.glb" },
                "components": { "model.placement": { "mode": "native" } } })
        ]
    );
    assert_eq!(
        l.content["data"]["zones"],
        json!([{ "id": "hall_door", "shape": "box", "center": [0, 1.5, -10], "size": [2, 3, 1] }])
    );
    assert_eq!(
        l.scripts[0]["id"],
        json!("gfnode_hall_crate"),
        "an instance's bindings make its own script"
    );
    assert_eq!(l.scripts[0]["on"], json!("hall_crate"));
    assert_eq!(
        l.scripts[0]["rules"][0]["when"],
        json!({ "interact": "hall_crate" })
    );
    let rules = &l.scripts[1]["rules"];
    assert_eq!(l.scripts[1]["on"], json!("scene:level"));
    assert_eq!(
        rules[0]["when"],
        json!({ "event": "world.zones.entered", "match": { "zone": "hall_door" } }),
        "a zone's bindings stay in the scene's script"
    );
    assert_eq!(
        rules[0]["then"][0]["on"],
        json!("hall_crate"),
        "a relative path becomes the node's game.engine id"
    );
    assert!(
        l.content.get("lights").is_none(),
        "a light is dev.builder's, not game.engine's"
    );
}

#[test]
fn two_nodes_that_give_the_same_id_and_a_tilted_entry_are_reported() {
    // A tilted shape is no longer reported (its tilt reaches game.engine); an entry keeps a heading only.
    let scene = json!({ "nodes": [
        { "name": "A_b", "type": "shape" },
        { "name": "A", "children": [{ "name": "b", "type": "shape" }] },
        { "name": "Tilted", "type": "shape", "rotation": [30, 0, 0] },
        { "name": "Leaning", "type": "entry", "rotation": [30, 0, 0] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let codes: Vec<&str> = lower("s", &t, &Registry::base())
        .issues
        .iter()
        .map(|i| i.code)
        .collect();
    assert_eq!(codes, ["id_collision", "rotation_dropped"]);
}

/// The instance of a node, lowered alone in a scene.
fn lowered_instance(node: Json) -> (Json, Vec<&'static str>) {
    let list = [("s.gfscene", json!({ "nodes": [node] }))];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let codes = l.issues.iter().map(|i| i.code).collect();
    (l.content["instances"][0].clone(), codes)
}

fn near(v: &Json, want: f64, at: &str) {
    let got = v
        .as_f64()
        .unwrap_or_else(|| panic!("{at}: not a number: {v}"));
    assert!((got - want).abs() < 1e-9, "{at}: {got} != {want}");
}

#[test]
fn a_tilted_and_scaled_instance_keeps_its_yaw_its_tilt_and_its_scale() {
    // The decor of game.engine's demo (engine-decor): turned 30°, tilted 18° around Z, taller than wide.
    let (inst, codes) = lowered_instance(json!({ "name": "tilted_crate", "type": "shape",
        "shape": { "shape": "box", "size": [0.8, 0.8, 0.8] },
        "position": [1, 0.75, 0], "rotation": [0, 30, 18], "scale": [1, 1.3, 1] }));
    // Nothing dropped (no solid of its own: nothing said of its body, the_body_of_a_tilted_or_scaled_instance_is_said_upright).
    assert!(codes.is_empty(), "nothing dropped: {codes:?}");
    near(&inst["yaw"], 30f64.to_radians(), "yaw");
    near(&inst["rotation"][0], 0.0, "rotation[0]");
    assert_eq!(
        inst["rotation"][1],
        json!(0.0),
        "the yaw is given once, by yaw"
    );
    near(&inst["rotation"][2], 18.0, "rotation[2]");
    assert_eq!(inst["scale"], json!([1.0, 1.3, 1.0]));
}

#[test]
fn the_tilt_and_the_scale_of_a_parent_reach_the_instance() {
    let list = [(
        "s.gfscene",
        json!({ "nodes": [
        { "name": "Leaning", "rotation": [20, 90, 0], "scale": 2, "children": [{ "name": "Box", "type": "shape" }] }
    ] }),
    )];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let codes: Vec<&str> = l.issues.iter().map(|i| i.code).collect();
    assert!(codes.is_empty(), "{:?}", l.issues);
    let inst = &l.content["instances"][0];
    near(&inst["yaw"], 90f64.to_radians(), "yaw");
    near(&inst["rotation"][0], 20.0, "rotation[0]");
    near(&inst["rotation"][2], 0.0, "rotation[2]");
    assert_eq!(inst["scale"], json!([2.0, 2.0, 2.0]));
}

#[test]
fn an_instance_turned_around_y_only_is_lowered_as_before() {
    // No rotation nor scale key: the projects written so far lower byte for byte the same.
    let (inst, codes) =
        lowered_instance(json!({ "name": "Box", "type": "shape", "rotation": [0, 90, 0] }));
    assert!(codes.is_empty(), "{codes:?}");
    near(&inst["yaw"], std::f64::consts::FRAC_PI_2, "yaw");
    assert!(
        inst.get("rotation").is_none() && inst.get("scale").is_none(),
        "{inst}"
    );
}

#[test]
fn the_rotation_and_the_scale_written_in_the_section_of_game_engine_win() {
    let (inst, _) = lowered_instance(
        json!({ "name": "Box", "type": "shape", "rotation": [10, 0, 0], "scale": 3,
        "kits": { "game.engine": { "rotation": [5, 0, 0], "scale": 2 } } }),
    );
    assert_eq!(inst["rotation"], json!([5, 0, 0]));
    assert_eq!(inst["scale"], json!(2));
}

#[test]
fn a_node_pitched_by_ninety_degrees_keeps_its_heading_and_its_tilt() {
    // Gimbal lock: at a pitch of ±90° the yaw and the roll turn around the same axis; the roll is 0 and the yaw takes
    // the rest. Each case: the node's rotation, the yaw (degrees) and the tilt game.engine must get.
    for (rotation, yaw, tilt) in [
        ([90.0, 30.0, 0.0], 30.0, [90.0, 0.0, 0.0]),
        ([90.0, 0.0, 30.0], -30.0, [90.0, 0.0, 0.0]),
        ([-90.0, 45.0, 10.0], 55.0, [-90.0, 0.0, 0.0]),
    ] {
        let (inst, _) =
            lowered_instance(json!({ "name": "Box", "type": "shape", "rotation": rotation }));
        near(
            &inst["yaw"],
            f64::to_radians(yaw),
            &format!("yaw of {rotation:?}"),
        );
        for i in 0..3 {
            near(
                &inst["rotation"][i],
                tilt[i],
                &format!("rotation[{i}] of {rotation:?}"),
            );
        }
    }
}

#[test]
fn the_tilt_of_an_instance_carries_no_float_noise() {
    // rotation [0, 30, 18]: the pitch comes back as -7.95e-16 before rounding; game.engine is given 0.
    let (inst, _) =
        lowered_instance(json!({ "name": "Box", "type": "shape", "rotation": [0, 30, 18] }));
    assert_eq!(inst["rotation"][0], json!(0.0), "{inst}");
    assert_eq!(inst["rotation"][2], json!(18.0), "{inst}");
}

#[test]
fn a_scale_zero_or_negative_is_not_given_to_game_engine_and_is_said() {
    // game.engine refuses it (transform_invalid): the lowering leaves it out and says so, as before.
    for scale in [json!([-1, 1, 1]), json!([1, 0, 1])] {
        let (inst, codes) =
            lowered_instance(json!({ "name": "Box", "type": "shape", "scale": scale }));
        assert!(inst.get("scale").is_none(), "{scale}: {inst}");
        assert!(codes.contains(&"scale_dropped"), "{scale}: {codes:?}");
    }
}

#[test]
fn the_body_of_a_tilted_or_scaled_instance_is_said_upright() {
    // game.engine poses the solid of an instance upright and at its size, only its look is tilted and scaled: said
    // when a solid is made for sure (the node's section gives one), unless its collision nodes make its body.
    for node in [
        json!({ "name": "Box", "type": "shape", "rotation": [20, 0, 0],
            "kits": { "game.engine": { "set": { "solid": { "shape": "box" } } } } }),
        json!({ "name": "Box", "type": "shape", "scale": 2,
            "kits": { "game.engine": { "set": { "solid": true } } } }),
    ] {
        let (_, codes) = lowered_instance(node.clone());
        assert!(codes.contains(&"solid_not_posed"), "{node}: {codes:?}");
    }
    // No solid made, nothing said: a shape with no solid of its own (no body), a solid taken off, a named archetype or
    // a model whose body the lowering cannot see (game.engine and the passports know it), a yaw only.
    for node in [
        json!({ "name": "Box", "type": "shape", "scale": 2 }),
        json!({ "name": "Box", "type": "shape", "scale": 2, "kits": { "game.engine": { "set": { "solid": false } } } }),
        json!({ "name": "Box", "type": "shape", "rotation": [20, 0, 0], "kits": { "game.engine": { "archetype": "crate" } } }),
        json!({ "name": "Tree", "type": "model", "model": { "asset": "models/tree.glb" }, "scale": 2 }),
        json!({ "name": "Box", "type": "shape", "rotation": [0, 45, 0],
            "kits": { "game.engine": { "set": { "solid": true } } } }),
    ] {
        let (_, codes) = lowered_instance(node.clone());
        assert!(!codes.contains(&"solid_not_posed"), "{node}: {codes:?}");
    }
}

#[test]
fn version_ranges() {
    for (v, r, ok) in [
        ("1.22.0", "^1", true),
        ("2.0.0", "^1", false),
        ("1.2.9", "~1.2", true),
        ("1.3.0", "~1.2", false),
        ("1.4.0", ">=1.4.0", true),
        ("1.3.9", ">=1.4", false),
        ("0.2.5", "^0.2", true),
        ("0.3.0", "^0.2", false),
        ("1.2.3", "1.2.3", true),
        ("9.9.9", "*", true),
    ] {
        assert_eq!(requires::satisfies(v, r), ok, "{v} in {r}");
    }
}

fn project_of(installed: Json) -> Json {
    json!({ "id": "arena", "installed": installed,
        "data": { "scenes": [{ "id": "level", "role": "level", "file": "level.gfscene" }] } })
}

#[test]
fn a_section_is_checked_against_its_kit_and_the_installed_kits() {
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.collider", "for": ["scene"], "at": "node", "nodeTypes": ["model", "shape"],
          "props": { "body": { "type": "enum", "choices": ["static", "dynamic"], "default": "static" } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let scene = json!({ "nodes": [
        { "name": "Crate", "type": "shape", "kits": { "core.physics": { "body": "flying", "mass": 3 } } }
    ] });
    let list = [("level.gfscene", scene)];
    let installed = [("game.engine".to_string(), None)];
    let issues = project::validate_scene(
        "level",
        "level.gfscene",
        &files(&list),
        &reg,
        Some(&installed),
    );
    let codes: Vec<&str> = issues.iter().map(|i| i.code).collect();
    assert_eq!(
        codes,
        [
            "section_invalid",
            "section_field_unknown",
            "section_not_read"
        ]
    );
    assert!(
        issues[0].fix.contains("one of static, dynamic"),
        "{}",
        issues[0].fix
    );
    assert_eq!(issues[0].field, "kits.core.physics.body");
    assert_eq!(issues[0].node, "Crate");
}

#[test]
fn a_section_of_the_scene_is_checked_against_the_elements_exposed_on_the_scene() {
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.world", "for": ["scene"], "at": "scene",
          "props": { "gravity": { "type": "f64x3", "default": [0, -9.81, 0] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" },
        { "id": "core.physics.collider", "for": ["scene"], "at": "node", "nodeTypes": ["shape"],
          "props": { "size": { "type": "f64x3", "default": [1, 1, 1] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let scene = json!({
        "kits": { "core.physics": { "gravity": "down" } },
        "nodes": [
            { "name": "Floor", "type": "group", "kits": { "core.physics": { "size": [4, 1, 4] } } },
            { "name": "Wall", "type": "shape", "kits": { "core.physics": { "element": "world" } } }
        ] });
    let list = [("level.gfscene", scene)];
    let installed = [
        ("game.engine".to_string(), None),
        ("core.physics".to_string(), None),
    ];
    let issues = project::validate_scene(
        "level",
        "level.gfscene",
        &files(&list),
        &reg,
        Some(&installed),
    );
    let got: Vec<(&str, &str, &str)> = issues
        .iter()
        .map(|i| (i.code, i.node.as_str(), i.field.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("section_invalid", "", "kits.core.physics.gravity"),
            ("section_type_mismatch", "Floor", "kits.core.physics"),
            ("section_invalid", "Wall", "kits.core.physics.element"),
        ],
        "the scene's own section is read against the elements on the scene, a node's against those on a node"
    );
    let tree = gripforge_scene_format::tree::resolve("level.gfscene", &reg, &files(&list));
    assert!(
        tree.kits["core.physics"].get("gravity").is_none(),
        "the bad gravity is dropped: the default applies"
    );
}

#[test]
fn a_project_is_packed_with_its_scene_files_and_its_lock() {
    let shelf = json!({ "nodes": [{ "name": "Book", "type": "shape" }] });
    let mut scene = level();
    scene["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Shelf", "type": "scene", "scene": "shelf.gfscene" }));
    let list = [("level.gfscene", scene), ("shelf.gfscene", shelf)];
    let p = project_of(json!([{ "id": "game.engine" }]));
    let version = |id: &str| (id == "game.engine").then(|| "1.22.0".to_string());
    let game = project::pack(&p, &files(&list), &Registry::base(), &version).expect("packed");
    let sf = game["project"]["data"]["scene_files"].as_object().unwrap();
    assert_eq!(
        sf.keys().collect::<Vec<_>>(),
        ["level.gfscene", "shelf.gfscene"]
    );
    assert_eq!(
        game["lock"]["kits"]["game.engine"]["version"],
        json!("1.22.0")
    );
    let none = |_: &str| None;
    let refused =
        project::pack(&p, &files(&list), &Registry::base(), &none).expect_err("no version");
    assert_eq!(
        refused.iter().find(|i| i.is_error()).map(|i| i.code),
        Some("kit_version_unknown")
    );
}

#[test]
fn the_project_level_of_a_kit_is_checked_against_its_config_schema() {
    let api = json!({ "id": "core.physics", "configSchema": { "type": "object", "additionalProperties": false,
        "properties": { "gravity": { "type": "array", "default": [0, -9.81, 0] }, "defaultMass": { "type": "number", "default": 1 } } } });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let project = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "core.physics", "config": { "gravity": "down", "defaultMass": 2, "wind": 1 } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let list: [(&str, Json); 0] = [];
    let issues = project::validate_project(&project, &files(&list), &reg);
    let got: Vec<(&str, &str)> = issues.iter().map(|i| (i.code, i.field.as_str())).collect();
    assert!(
        got.contains(&("config_invalid", "installed.core.physics.config.gravity")),
        "{got:?}"
    );
    assert!(
        got.contains(&("config_field_unknown", "installed.core.physics.config.wind")),
        "{got:?}"
    );
    assert!(!got.iter().any(|g| g.1.ends_with("defaultMass")), "{got:?}");
}

#[test]
fn the_common_key_debugger_of_a_kit_config_is_accepted_by_a_closed_schema_as_game_engine_accepts_it(
) {
    let api = json!({ "id": "core.physics", "configSchema": { "type": "object", "additionalProperties": false,
        "properties": { "defaultMass": { "type": "number", "default": 1 } } } });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let project = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "core.physics", "config": { "debugger": { "icon": "cube" } } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let list: [(&str, Json); 0] = [];
    let issues = project::validate_project(&project, &files(&list), &reg);
    assert!(
        !issues.iter().any(|i| i.field.ends_with("config.debugger")),
        "{issues:?}"
    );
}

#[test]
fn the_spec_of_an_element_names_the_type_asset_archetype_and_entity_of_its_node() {
    use gripforge_scene_format::place;
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.body", "for": ["scene"], "at": "node",
          "props": { "kind": { "type": "string", "default": "" } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let scene = json!({ "nodes": [
        { "name": "Hall", "children": [
            { "name": "Door", "type": "model", "model": { "asset": "models/door.glb" },
              "kits": { "game.engine": { "archetype": "door" }, "core.physics": { "kind": "door" } } },
            { "name": "Wall", "id": "north_wall", "type": "shape", "kits": { "core.physics": {} } }
        ] }
    ] });
    let list = [("level.gfscene", scene)];
    let tree = resolve("level.gfscene", &reg, &files(&list));
    let specs: Vec<Json> = place::wanted(&tree, "level.gfscene")
        .iter()
        .filter_map(|w| {
            let (el, props, _) = place::resolve_section(&reg, w)?;
            let node = tree.nodes.iter().find(|n| n.path == w.node);
            Some(place::element_spec(
                "level",
                w,
                &el,
                &props,
                node,
                None,
                Json::Null,
            ))
        })
        .collect();
    let got: Vec<(Json, Json, Json, Json)> = specs
        .iter()
        .map(|s| {
            (
                s["type"].clone(),
                s["asset"].clone(),
                s["archetype"].clone(),
                s["entity"].clone(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                json!("model"),
                json!("models/door.glb"),
                json!("door"),
                json!("hall_door")
            ),
            (json!("shape"), Json::Null, Json::Null, json!("north_wall")),
        ],
        "a kit gets what it needs to give one rule to a whole kind of element"
    );
}

#[test]
fn collision_and_animation_nodes_are_children_of_the_tree_read_by_their_kit() {
    use gripforge_scene_format::place;
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.collision", "for": ["scene"], "at": "node", "nodeType": "collision", "nodeTypes": ["collision"],
          "props": { "shape": { "type": "enum", "choices": ["box", "sphere"], "default": "box" },
                     "type": { "type": "enum", "choices": ["static", "dynamic"], "default": "static" },
                     "size": { "type": "f64x3", "default": [1, 1, 1] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let anim = json!({ "id": "core.animation", "expose": [
        { "id": "core.animation.clips", "for": ["scene"], "at": "node", "nodeType": "animation", "nodeTypes": ["animation"],
          "props": { "loop": { "type": "string", "default": "" } },
          "create": "core.animation.elementCreate", "remove": "core.animation.elementRemove" }
    ] });
    let mut reg = Registry::base();
    assert!(
        !reg.node_types.contains_key("collision"),
        "not a base type: core.physics declares it"
    );
    reg.add_kit_api(&api);
    reg.add_kit_api(&anim);
    // A group with no model nor entity (an invisible wall), moved and turned: its two shapes follow it.
    let scene = json!({ "nodes": [
        { "name": "Wall", "type": "group", "position": [10, 0, 0], "rotation": [0, 90, 0], "children": [
            { "name": "Low", "type": "collision", "position": [0, 0.5, 0], "collision": { "size": [4, 1, 0.2] } },
            { "name": "High", "type": "collision", "position": [0, 2, 0], "collision": { "shape": "sphere", "type": "dynamic", "speed": 3 } }
        ] },
        { "name": "Mill", "type": "model", "model": { "asset": "models/mill.glb" }, "children": [
            { "name": "Turn", "type": "animation", "animation": { "loop": "Spin" } }
        ] }
    ] });
    let list = [("level.gfscene", scene)];
    let tree = resolve("level.gfscene", &reg, &files(&list));
    let issues: Vec<(&str, &str)> = tree
        .issues
        .iter()
        .map(|i| (i.code, i.field.as_str()))
        .collect();
    assert_eq!(
        issues,
        [("section_field_unknown", "kits.core.physics.speed")],
        "a typed node is checked against its kit's element, not as a node type of its own"
    );
    let found: Vec<(String, String, Json, Json, Json)> = place::wanted(&tree, "level.gfscene")
        .iter()
        .filter_map(|w| {
            let (el, props, _) = place::resolve_section(&reg, w)?;
            let node = tree.nodes.iter().find(|n| n.path == w.node)?;
            let up = tree.nodes.iter().find(|p| p.path == node.parent);
            let spec = place::element_spec("level", w, &el, &props, Some(node), up, Json::Null);
            Some((
                w.kit.clone(),
                el.name,
                spec["parentNode"].clone(),
                spec["parentType"].clone(),
                spec["props"].clone(),
            ))
        })
        .collect();
    assert_eq!(found.len(), 3, "two shapes and one animation: {found:?}");
    assert_eq!(
        (found[0].0.as_str(), found[0].1.as_str()),
        ("core.physics", "collision")
    );
    assert_eq!(
        (found[0].2.clone(), found[0].3.clone()),
        (json!("Wall"), json!("group"))
    );
    assert_eq!(found[0].4["size"], json!([4, 1, 0.2]));
    assert_eq!(
        (found[1].4["shape"].clone(), found[1].4["type"].clone()),
        (json!("sphere"), json!("dynamic"))
    );
    assert_eq!(
        (found[2].0.as_str(), found[2].1.as_str()),
        ("core.animation", "clips")
    );
    assert_eq!(
        (found[2].2.clone(), found[2].4["loop"].clone()),
        (json!("Mill"), json!("Spin"))
    );
    let mill = tree.nodes.iter().find(|n| n.path == "Mill/Turn").unwrap();
    let w = place::wanted(&tree, "level.gfscene")
        .into_iter()
        .find(|w| w.node == "Mill/Turn")
        .unwrap();
    let (el, props, _) = place::resolve_section(&reg, &w).unwrap();
    let up = tree.nodes.iter().find(|p| p.path == "Mill");
    let spec = place::element_spec("level", &w, &el, &props, Some(mill), up, Json::Null);
    assert_eq!(
        spec["parentAsset"],
        json!("models/mill.glb"),
        "a collision mesh or an animation reads its parent's model"
    );
    assert_eq!(spec["parentArchetype"], Json::Null);
    // The shapes take the group's place: its position and turn, then their own.
    let low = tree.nodes.iter().find(|n| n.path == "Wall/Low").unwrap();
    assert!(
        (low.world.position[0] - 10.0).abs() < 1e-9 && (low.world.position[1] - 0.5).abs() < 1e-9
    );
}

#[test]
fn the_code_of_a_collision_under_a_group_gives_its_kit_the_parent_as_dev_builder_does() {
    use gripforge_scene_format::code::code;
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.collision", "for": ["scene"], "at": "node", "nodeType": "collision", "nodeTypes": ["collision"],
          "props": { "size": { "type": "f64x3", "default": [1, 1, 1] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let project = json!({ "id": "p",
        "installed": [{ "id": "game.engine", "config": { "startScene": "level" } }, { "id": "core.physics" }],
        "data": { "scenes": [{ "id": "level", "role": "level", "file": "scenes/level.gfscene" }] } });
    let scene = json!({ "nodes": [
        { "name": "Wall", "type": "group", "children": [
            { "name": "Low", "type": "collision", "collision": { "size": [4, 1, 0.2] } }
        ] }
    ] });
    let list = [("scenes/level.gfscene", scene)];
    let out = code(&project, &files(&list), &reg, "test").unwrap();
    let level = &out
        .files
        .iter()
        .find(|(p, _)| p.ends_with("level.rs"))
        .unwrap()
        .1;
    assert!(
        level.contains(r#"ty: Some("collision")"#)
            && level.contains(r#"parent_node: Some("Wall")"#)
            && level.contains(r#"parent_type: Some("group")"#),
        "the collision acts on its parent group, as dev.builder tells core.physics:\n{level}"
    );
}

#[test]
fn a_watch_node_of_core_physics_is_checked_with_a_fix_and_read_by_its_kit_as_its_parents() {
    use gripforge_scene_format::place;
    // The real declaration of core.physics (its `watch` node type, docs/design/core-physics-surveillances.md).
    let api: Json =
        serde_json::from_str(include_str!("../../../kits/core_physics/kit.api.json")).unwrap();
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    assert!(
        reg.node_types.contains_key("watch"),
        "core.physics declares the node type watch"
    );
    let scene = json!({ "nodes": [
        { "name": "Door", "type": "shape", "shape": { "shape": "box" }, "position": [0, 1, -8], "children": [
            { "name": "Near", "type": "watch", "watch": { "kind": "around", "radius": 3, "tags": ["hero"], "radiu": 2 } }
        ] }
    ] });
    let list = [("level.gfscene", scene)];
    let tree = resolve("level.gfscene", &reg, &files(&list));
    let typo = tree
        .issues
        .iter()
        .find(|i| i.code == "section_field_unknown")
        .expect("the typo is said");
    assert_eq!(typo.field, "kits.core.physics.radiu");
    assert!(
        typo.fix.contains("radius"),
        "the fix names the right fields: {}",
        typo.fix
    );
    let w = place::wanted(&tree, "level.gfscene")
        .into_iter()
        .find(|w| w.node == "Door/Near")
        .expect("the watch node is a section of core.physics");
    let (el, props, _) = place::resolve_section(&reg, &w).unwrap();
    assert_eq!(
        (w.kit.as_str(), el.name.as_str()),
        ("core.physics", "watch")
    );
    let node = tree.nodes.iter().find(|n| n.path == "Door/Near");
    let up = tree.nodes.iter().find(|n| n.path == "Door");
    let spec = place::element_spec("level", &w, &el, &props, node, up, Json::Null);
    assert_eq!(
        (spec["parentNode"].clone(), spec["props"]["radius"].clone()),
        (json!("Door"), json!(3))
    );
    assert_eq!(spec["props"]["tags"], json!(["hero"]));
}

#[test]
fn a_shape_under_a_node_that_has_an_entity_hangs_under_it() {
    // A crate holds its states on a group (an element) and is drawn by its child shape; a ball is a shape with a
    // shape under it; a lamp under a plain group follows nobody.
    let scene = json!({ "nodes": [
        { "name": "Crate", "id": "crate", "position": [-6, 0.4, 0],
          "entity": { "states": { "crate": { "values": ["intact", "broken"] } } },
          "children": [
            { "name": "Box", "type": "shape", "shape": { "shape": "box", "size": [0.8, 0.8, 0.8] } },
            { "name": "Lid", "type": "group", "children": [
                { "name": "Plank", "type": "shape", "shape": { "shape": "box" }, "position": [0, 0.4, 0] }
            ] }
          ] },
        { "name": "Ball", "id": "ball", "type": "shape", "shape": { "shape": "sphere", "radius": 0.25 },
          "children": [ { "name": "Dot", "type": "shape", "shape": { "shape": "sphere", "radius": 0.05 } } ] },
        { "name": "Hall", "children": [ { "name": "Lamp", "type": "shape", "shape": { "shape": "cone" } } ] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let parent = |id: &str| {
        l.content["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == json!(id))
            .unwrap_or_else(|| panic!("no instance {id}"))
            .get("parent")
            .cloned()
    };
    assert_eq!(parent("crate"), None);
    assert_eq!(parent("crate_box"), Some(json!("crate")));
    assert_eq!(parent("crate_lid_plank"), Some(json!("crate")));
    assert_eq!(parent("ball"), None);
    assert_eq!(parent("ball_dot"), Some(json!("ball")));
    assert_eq!(parent("hall_lamp"), None);
}

#[test]
fn an_element_keeps_the_place_its_node_asks_for() {
    // A vase holds its states on a group (an element) raised on its pedestal: `kits.game.engine.place: none` keeps the
    // place the file gives it; without it, game.engine's default (ground) is left as it is.
    let scene = json!({ "nodes": [
        { "name": "Vase", "id": "vase", "position": [-2, 1.2, 0], "kits": { "game.engine": { "place": "none" } },
          "entity": { "states": { "vase": { "values": ["intact", "broken"] } } } },
        { "name": "Crate", "id": "crate", "position": [-6, 0.4, 0],
          "entity": { "states": { "crate": { "values": ["intact", "broken"] } } } }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let place = |id: &str| {
        l.content["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == json!(id))
            .unwrap_or_else(|| panic!("no instance {id}"))
            .get("place")
            .cloned()
    };
    assert_eq!(place("vase"), Some(json!("none")));
    assert_eq!(place("crate"), None);
}

/// Collision nodes under a node are its collision (a free shape, a composition of shapes): game.engine's automatic
/// solid gives way to them (`solid.shape: nodes`), said when the node also wrote one; a trigger volume (sensor) is
/// a body of its own and leaves the solid alone.
#[test]
fn collision_children_replace_the_automatic_solid_of_their_parent() {
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.collision", "for": ["scene"], "at": "node", "nodeType": "collision", "nodeTypes": ["collision"],
          "parentCollision": { "except": { "type": "sensor" } },
          "props": { "shape": { "type": "string", "default": "" }, "type": { "type": "string", "default": "" },
                     "size": { "type": "f64x3", "default": [0, 0, 0] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let solid = json!({ "game.engine": { "place": "none", "set": { "solid": { "shape": "box", "size": [3, 1, 1] } } } });
    let scene = json!({ "nodes": [
        // An L made of two boxes: the drawn shape is one bar, its collision the two boxes of the L.
        { "name": "Corner", "id": "corner", "type": "shape", "shape": { "shape": "box", "size": [3, 1, 1] }, "kits": solid, "children": [
            { "name": "Long", "type": "collision", "collision": { "shape": "box", "size": [3, 1, 1] } },
            { "name": "Short", "type": "collision", "position": [-1, 0, 1.5], "collision": { "shape": "box", "size": [1, 1, 2] } }
        ] },
        { "name": "Bare", "id": "bare", "type": "shape", "shape": { "shape": "box" }, "children": [
            { "name": "Hit", "type": "collision", "collision": { "shape": "sphere" } }
        ] },
        { "name": "Gate", "id": "gate", "type": "shape", "shape": { "shape": "box" }, "kits": solid, "children": [
            { "name": "Zone", "type": "collision", "collision": { "type": "sensor", "size": [2, 2, 2] } }
        ] },
        { "name": "Plain", "id": "plain", "type": "shape", "shape": { "shape": "box" }, "kits": solid }
    ] });
    let list = [("level.gfscene", scene)];
    let tree = resolve("level.gfscene", &reg, &files(&list));
    let l = lower("level", &tree, &reg);
    let solid_of = |id: &str| {
        l.content["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .map(|i| i["set"]["solid"].clone())
            .unwrap()
    };
    assert_eq!(solid_of("corner"), json!({ "shape": "nodes" }));
    assert_eq!(solid_of("bare"), json!({ "shape": "nodes" }));
    assert_eq!(
        solid_of("gate"),
        json!({ "shape": "box", "size": [3, 1, 1] }),
        "a sensor leaves the solid"
    );
    assert_eq!(
        solid_of("plain"),
        json!({ "shape": "box", "size": [3, 1, 1] })
    );
    let replaced: Vec<&str> = l
        .issues
        .iter()
        .filter(|i| i.code == "solid_replaced")
        .map(|i| i.node.as_str())
        .collect();
    assert_eq!(replaced, ["Corner"], "{:?}", l.issues);
}

#[test]
fn a_group_that_carries_a_game_engine_section_is_an_entity_of_its_named_archetype() {
    // The node `player` of a template: a group with no states, which names its archetype (its values) and its place.
    let scene = json!({ "nodes": [
        { "name": "player", "id": "player", "type": "group",
          "kits": { "game.engine": { "archetype": "vitals", "place": "none", "tags": ["hero"] } } },
        { "name": "Marker", "type": "group", "kits": { "game.engine": { "tags": ["mark"] } } },
        { "name": "Empty", "type": "group" }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    assert_eq!(
        l.content["instances"],
        json!([
            { "id": "player", "archetype": "vitals", "place": "none", "tags": ["hero"], "at": [0, 0, 0] },
            { "id": "marker", "archetype": "gfscene_marker", "tags": ["mark"], "at": [0, 0, 0] }
        ]),
        "a group with a section is an instance: its named archetype, else its own; a bare group is none"
    );
    assert_eq!(
        l.archetypes,
        vec![json!({ "id": "gfscene_marker", "kind": "prop", "states": {} })],
        "no archetype is made for a node that names one"
    );
}

#[test]
fn a_shape_node_that_names_its_archetype_gives_the_instance_its_shape() {
    let scene = json!({ "nodes": [
        { "name": "Target", "id": "target_1", "type": "shape",
          "shape": { "shape": "box", "size": [0.8, 2, 0.2], "color": "#d5603a" }, "position": [0, 1, 8],
          "kits": { "game.engine": { "archetype": "fps_target", "place": "none",
            "set": { "solid": { "shape": "box", "size": [0.8, 2, 0.2] } } } } },
        { "name": "Painted", "type": "shape", "shape": { "size": 1, "color": "#000000" },
          "kits": { "game.engine": { "archetype": "crate", "set": { "model": { "color": "#ffffff" } } } } },
        { "name": "Bare", "type": "shape", "kits": { "game.engine": { "archetype": "crate" } } }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    let inst = l.content["instances"].as_array().unwrap();
    assert_eq!(inst[0]["archetype"], json!("fps_target"));
    assert_eq!(
        inst[0]["set"],
        json!({ "solid": { "shape": "box", "size": [0.8, 2, 0.2] },
            "model": { "shape": "box", "size": [0.8, 2, 0.2], "color": "#d5603a" } }),
        "the node's shape is the instance's, over its archetype's (game.engine's model component)"
    );
    assert_eq!(
        inst[1]["set"]["model"],
        json!({ "color": "#ffffff", "shape": "box", "size": 1 }),
        "what the author wrote in set.model wins; a shape that names no kind is a box"
    );
    assert!(
        inst[2].get("set").is_none(),
        "a node that writes no look keeps its archetype's: {}",
        inst[2]
    );
    assert!(l.archetypes.is_empty(), "{:?}", l.archetypes);
}

/// A binding is a rule of game.engine like any other: every key of its rule reaches it, `contexts` too, on an entity, on
/// a node without one and on the scene.
#[test]
fn a_binding_keeps_every_key_of_a_rule() {
    let rule = |when: &str, contexts: Json| {
        json!({ "when": when, "contexts": contexts, "once": true, "if": [{ "var": "room.open" }],
            "do": [{ "emit": { "topic": "room.yes" } }], "else": [{ "emit": { "topic": "room.no" } }] })
    };
    let two = json!(["dialogue", "menu"]);
    let mut lamp = rule("event", json!("all"));
    lamp["event"] = json!("room.next");
    let scene = json!({ "nodes": [
        { "name": "Lamp", "type": "group", "entity": { "states": { "lit": { "default": false } } }, "on": [lamp] },
        { "name": "Door", "type": "trigger", "on": [rule("enter", two.clone())] }
    ], "on": [rule("entered", two.clone())] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    let lowered = |when: Json, contexts: &Json| {
        json!({ "when": when, "contexts": contexts, "once": true, "if": [{ "var": "room.open" }],
            "then": [{ "emit": { "topic": "room.yes" } }], "else": [{ "emit": { "topic": "room.no" } }] })
    };
    assert_eq!(
        l.scripts[0]["rules"],
        json!([lowered(json!({ "event": "room.next" }), &json!("all"))])
    );
    let entered = json!({ "event": "world.zones.entered", "match": { "zone": "door" } });
    assert_eq!(
        l.scripts[1]["rules"],
        json!([
            lowered(entered, &two),
            lowered(json!({ "scene": "entered" }), &two)
        ])
    );
}

/// An `if` that is not a list is given as written: game.engine refuses the rule. Left out, it would run with no guard.
#[test]
fn a_guard_that_is_not_a_list_is_never_left_out() {
    let guard = json!({ "var": "room.open" });
    let scene = json!({ "nodes": [
        { "name": "Lamp", "type": "group", "entity": { "states": { "lit": { "default": false } } },
          "on": [{ "when": "event", "event": "room.next", "if": guard, "do": [{ "emit": { "topic": "room.yes" } }] }] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert_eq!(l.scripts[0]["rules"][0]["if"], guard);
}

#[test]
fn the_bindings_of_an_entity_make_its_own_script_where_self_is_its_entity() {
    let scene = json!({ "nodes": [
        { "name": "Mannequin", "type": "shape", "shape": { "shape": "capsule", "radius": 0.3, "height": 1.6 },
          "entity": { "states": { "locked": { "default": false } } },
          "on": [{ "when": "event", "event": "locomotion.third_person.locked",
            "do": [{ "set_state": { "locked": { "calc": "event.target == self.entity" } } }] }] },
        { "name": "Lamp", "type": "group", "entity": { "states": { "lit": { "default": false } } },
          "on": [{ "when": "event", "event": "room.night", "do": [{ "set_state": { "lit": true } }] }] }
    ], "on": [{ "when": "entered", "do": [{ "emit": { "topic": "room.ready" } }] }] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    let scripts: Vec<(Json, Json)> = l
        .scripts
        .iter()
        .map(|s| (s["id"].clone(), s["on"].clone()))
        .collect();
    assert_eq!(
        scripts,
        [
            (json!("gfnode_mannequin"), json!("mannequin")),
            (json!("gfnode_lamp"), json!("lamp")),
            (json!("gfscene_s"), json!("scene:s"))
        ],
        "one script per entity (on: its instance, where game.engine reads self), then the scene's"
    );
    assert_eq!(
        l.scripts[0]["rules"][0]["then"][0],
        json!({ "set_state": { "locked": { "calc": "event.target == self.entity" } }, "on": "mannequin" })
    );
    assert_eq!(
        l.scripts[2]["rules"],
        json!([{ "when": { "scene": "entered" }, "then": [{ "emit": { "topic": "room.ready" } }] }])
    );
}

#[test]
fn what_cannot_be_given_to_game_engine_is_said_never_left_out_in_silence() {
    let scene = json!({ "nodes": [
        { "name": "Hidden", "type": "shape", "visible": false,
          "on": [{ "when": "event", "event": "room.go", "do": [{ "emit": { "topic": "room.hidden" } }] }] },
        { "name": "Sun", "type": "light",
          "on": [{ "when": "event", "event": "room.night", "do": [{ "emit": { "topic": "room.dark" } }] },
                 { "when": "event", "event": "room.day", "do": [{ "set_state": { "lit": true } }] }] },
        { "name": "Spawn", "type": "entry", "kits": { "game.engine": { "tags": ["start"] } } }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let said: Vec<(&str, &str)> = l.issues.iter().map(|i| (i.code, i.node.as_str())).collect();
    assert_eq!(
        said,
        [
            ("binding_dropped", "Hidden"),
            ("binding_needs_entity", "Sun"),
            ("section_ignored", "Spawn")
        ],
        "{:?}",
        l.issues
    );
    assert!(l.issues.iter().all(|i| !i.fix.is_empty()));
    let rules = l.scripts[0]["rules"].as_array().unwrap();
    assert_eq!(l.scripts[0]["on"], json!("scene:s"));
    assert_eq!(
        rules.len(),
        2,
        "the bindings of a node without an entity go in the scene's script (game.engine says what it refuses)"
    );
    assert_eq!(
        rules[0]["when"],
        json!({ "event": "room.night" }),
        "a node without an entity keeps its bindings"
    );
}

#[test]
fn a_model_node_that_names_its_archetype_gives_the_instance_its_material_never_its_file() {
    let scene = json!({ "nodes": [
        { "name": "Hero", "id": "hero", "type": "model",
          "model": { "asset": "models/other.glb", "material": { "color": "#3a7bd5" } },
          "kits": { "game.engine": { "archetype": "player" } } },
        { "name": "Statue", "type": "model", "model": { "asset": "models/statue.glb" },
          "kits": { "game.engine": { "archetype": "statue" } } }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(
        l.issues.is_empty(),
        "the file of a model that names its archetype is its archetype's, by design: {:?}",
        l.issues
    );
    let inst = l.content["instances"].as_array().unwrap();
    assert_eq!(
        inst[0]["set"],
        json!({ "model": { "material": { "color": "#3a7bd5" } } }),
        "a model node's material is the instance's; its file is not given (game.engine reads it from the archetype)"
    );
    assert!(
        inst[1].get("set").is_none(),
        "a model node that writes no material keeps its archetype's look: {}",
        inst[1]
    );
    assert!(l.archetypes.is_empty(), "{:?}", l.archetypes);
}

#[test]
fn a_node_hidden_by_its_parent_gives_nothing_and_its_bindings_are_said() {
    let scene = json!({ "nodes": [
        { "name": "Attic", "type": "group", "visible": false, "children": [
            { "name": "Chest", "type": "shape",
              "on": [{ "when": "event", "event": "room.open", "do": [{ "emit": { "topic": "room.chest" } }] }] }
        ] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let said: Vec<(&str, &str)> = l.issues.iter().map(|i| (i.code, i.node.as_str())).collect();
    assert_eq!(said, [("binding_dropped", "Attic/Chest")], "{:?}", l.issues);
    assert!(l.content.get("instances").is_none(), "{:?}", l.content);
    assert!(l.scripts.is_empty(), "{:?}", l.scripts);
}

#[test]
fn a_binding_that_aims_at_a_node_without_an_entity_is_said_for_interact_self_entity_and_on_self() {
    let scene = json!({ "nodes": [
        { "name": "Sun", "type": "light", "on": [
            { "when": "interact", "do": [{ "emit": { "topic": "room.sun" } }] },
            { "when": "event", "event": "room.noon",
              "do": [{ "emit": { "topic": "room.noon", "data": { "who": { "calc": "self.entity" } } } }] },
            { "when": "event", "event": "room.dusk", "do": [{ "hide": {}, "on": "self" }] },
            { "when": "event", "event": "room.dawn",
              "do": [{ "emit": { "topic": "room.self_check", "data": { "by": "myself.name" } } }] }
        ] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let codes: Vec<&str> = l.issues.iter().map(|i| i.code).collect();
    assert_eq!(
        codes,
        ["binding_needs_entity"; 3],
        "interact, self.entity and \"on\": \"self\" aim at the node; a word that only holds self does not: {:?}",
        l.issues
    );
    let msgs: Vec<&str> = l.issues.iter().map(|i| i.message.as_str()).collect();
    for (i, m) in msgs.iter().enumerate() {
        assert!(m.starts_with(&format!("on[{i}]")), "{m}");
    }
    assert_eq!(
        l.scripts[0]["rules"].as_array().unwrap().len(),
        4,
        "they are still given to the scene's script, game.engine says why it refuses them"
    );
}

#[test]
fn the_scripts_of_the_entities_come_before_the_scenes_whatever_the_order_of_the_nodes() {
    // The zone and the light come first in the file; the scene's script still comes after every entity's, so the
    // rules of zones, entries and nodes without an entity run after those of the entities.
    let scene = json!({ "nodes": [
        { "name": "Door", "type": "trigger", "trigger": { "shape": "box", "size": [2, 3, 1] },
          "on": [{ "when": "enter", "do": [{ "emit": { "topic": "room.door" } }] }] },
        { "name": "Sun", "type": "light",
          "on": [{ "when": "event", "event": "room.night", "do": [{ "emit": { "topic": "room.dark" } }] }] },
        { "name": "Crate", "type": "shape",
          "on": [{ "when": "event", "event": "room.go", "do": [{ "emit": { "topic": "room.crate" } }] }] },
        { "name": "Lamp", "type": "group", "entity": { "states": { "lit": { "default": false } } },
          "on": [{ "when": "event", "event": "room.night", "do": [{ "set_state": { "lit": true } }] }] }
    ], "on": [{ "when": "entered", "do": [{ "emit": { "topic": "room.ready" } }] }] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    assert!(l.issues.is_empty(), "{:?}", l.issues);
    let ids: Vec<&str> = l
        .scripts
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["gfnode_crate", "gfnode_lamp", "gfscene_s"]);
    let scene_rules: Vec<&Json> = l.scripts[2]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["when"])
        .collect();
    assert_eq!(
        scene_rules,
        [
            &json!({ "event": "world.zones.entered", "match": { "zone": "door" } }),
            &json!({ "event": "room.night" }),
            &json!({ "scene": "entered" })
        ],
        "in the scene's script: the nodes' bindings in the order of the nodes, then the scene's own"
    );
}

#[test]
fn a_node_a_kit_places_says_that_its_game_engine_section_and_its_states_are_not_read() {
    let api = json!({ "id": "world.scatter", "expose": [
        { "id": "world.scatter.spot", "for": ["scene"], "at": "node", "nodeTypes": ["group", "shape"], "places": true,
          "props": {}, "create": "world.scatter.elementCreate", "remove": "world.scatter.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    let scene = json!({ "nodes": [
        { "name": "Rock", "type": "shape", "entity": { "states": { "moved": { "default": false } } },
          "kits": { "world.scatter": {}, "game.engine": { "tags": ["rock"] } } },
        { "name": "Bush", "type": "group", "kits": { "world.scatter": {} } }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &reg, &files(&list));
    let l = lower("s", &t, &reg);
    let said: Vec<(&str, &str)> = l.issues.iter().map(|i| (i.code, i.node.as_str())).collect();
    assert_eq!(
        said,
        [("section_ignored", "Rock"), ("states_not_kept", "Rock")],
        "a node a kit places has no entity of game.engine: what it wrote for game.engine is said, a bare one is not: {:?}",
        l.issues
    );
    assert!(l.issues[0].message.contains("world.scatter") && l.issues[0].message.contains("tags"));
    assert!(l.content.get("instances").is_none(), "{:?}", l.content);
    assert!(l.archetypes.is_empty(), "{:?}", l.archetypes);
}

#[test]
fn the_bindings_of_a_model_node_left_out_for_want_of_an_asset_are_said() {
    let scene = json!({ "nodes": [
        { "name": "Ghost", "type": "model", "model": {},
          "on": [{ "when": "event", "event": "room.go", "do": [{ "emit": { "topic": "room.ghost" } }] }] }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let codes: Vec<&str> = l.issues.iter().map(|i| i.code).collect();
    assert_eq!(codes, ["prop_invalid", "binding_dropped"], "{:?}", l.issues);
    assert!(l.scripts.is_empty(), "{:?}", l.scripts);
}

#[test]
fn a_derived_formula_of_a_node_that_gets_no_instance_of_its_own_is_an_error() {
    let calc = json!({ "states": { "hurt": { "derived": { "calc": "self.hp < 2" } } } });
    let scene = json!({ "nodes": [
        { "name": "Ghost", "type": "shape", "visible": false, "entity": calc },
        { "name": "Dummy", "type": "shape", "entity": calc, "kits": { "game.engine": { "archetype": "dummy" } } },
        { "name": "Area", "type": "trigger", "entity": calc },
        { "name": "Kept", "type": "shape", "entity": calc }
    ] });
    let list = [("s.gfscene", scene)];
    let t = resolve("s.gfscene", &Registry::base(), &files(&list));
    let l = lower("s", &t, &Registry::base());
    let said: Vec<(&str, &str, bool)> = l
        .issues
        .iter()
        .map(|i| (i.code, i.node.as_str(), i.is_error()))
        .collect();
    assert_eq!(
        said,
        [
            ("derived_calc_dropped", "Ghost", true),
            ("states_ignored", "Dummy", false),
            ("derived_calc_dropped", "Dummy", true),
            ("states_not_kept", "Area", false),
            ("derived_calc_dropped", "Area", true)
        ],
        "{:?}",
        l.issues
    );
    let e = l.issues.iter().find(|i| i.node == "Ghost").unwrap();
    assert_eq!(e.field, "entity.states.hurt");
    assert!(e.message.contains("hurt") && !e.fix.is_empty(), "{e:?}");
    assert_eq!(
        l.archetypes
            .iter()
            .find(|a| a["id"] == "gfscene_kept")
            .map(|a| a["states"]["hurt"].clone()),
        Some(json!({ "derived": { "calc": "self.hp < 2" } })),
        "a node with its own instance carries its formula"
    );
}
