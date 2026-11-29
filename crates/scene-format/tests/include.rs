//! A project that includes another `.gripforge` (`includes`: `file`, `as`, `variables`, `hide`, `overrides`), the
//! variables of a node (`<id>.<name>`), the read of a variable in a property (`{ "$var" }`: `visible`, a node's
//! variable, `data.scenes[].enabled`, a data hook's operands), and every code of the format
//! (docs/design/banc-de-demo-gripforge.md § 5).

use gripforge_scene_format::include::{resolve_project, resolve_project_with};
use gripforge_scene_format::project::{pack, validate_project};
use gripforge_scene_format::{Issue, Registry};
use serde_json::{json, Value as Json};

fn files<'a>(list: &'a [(&'a str, Json)]) -> impl Fn(&str) -> Option<Json> + 'a {
    move |p| list.iter().find(|(k, _)| *k == p).map(|(_, v)| v.clone())
}

fn codes(issues: &[Issue]) -> Vec<&'static str> {
    issues.iter().map(|i| i.code).collect()
}

/// The room shared by the demos: two scenes (one inline, one in its file), a pillar shown by a variable, a crate.
fn salle() -> Json {
    json!({
        "id": "salle",
        "variables": { "pilier": true, "annexe": true },
        "installed": [
            { "id": "game.engine", "config": { "startScene": "salle_room", "tick": { "hz": 30 } } },
            { "id": "core.light", "config": { "shadows": { "cascades": 1, "size": 1024 } } }
        ],
        "data": {
            "scenes": [
                { "id": "salle_room", "role": "level", "nodes": [
                    { "name": "Pilier", "id": "pilier", "type": "shape",
                      "variables": { "shown": { "$var": "pilier" } },
                      "visible": { "$var": "pilier.shown" } },
                    { "name": "Props", "type": "group", "children": [
                        { "name": "Caisse", "id": "caisse", "type": "shape" }
                    ] },
                    { "name": "Sun", "id": "sun", "type": "light", "light": { "intensity": 1.0 } }
                ] },
                { "id": "salle_maison", "role": "level", "file": "scenes/maison.json" },
                { "id": "salle_annexe", "role": "level", "enabled": { "$var": "annexe" }, "nodes": [] }
            ],
            "archetypes": [{ "id": "box" }]
        }
    })
}

fn maison() -> Json {
    json!({ "nodes": [{ "name": "Mur", "id": "mur", "type": "shape" }] })
}

fn master(entry: Json) -> Json {
    json!({
        "id": "core_light_demo",
        "includes": [entry],
        "installed": [{ "id": "core.light", "config": { "shadows": { "cascades": 3 } } }],
        "data": { "stations": [{ "id": "light-sun" }] }
    })
}

fn disk() -> Vec<(&'static str, Json)> {
    vec![
        ("../base/salle.gripforge", salle()),
        ("../base/scenes/maison.json", maison()),
    ]
}

fn scene<'a>(p: &'a Json, id: &str) -> Option<&'a Json> {
    p.pointer("/data/scenes")?
        .as_array()?
        .iter()
        .find(|s| s["id"] == json!(id))
}

fn node<'a>(scene: &'a Json, name: &str) -> &'a Json {
    fn find<'a>(nodes: &'a Json, name: &str) -> Option<&'a Json> {
        nodes.as_array()?.iter().find_map(|n| {
            if n["name"] == json!(name) {
                Some(n)
            } else {
                find(&n["children"], name)
            }
        })
    }
    find(&scene["nodes"], name).expect("node")
}

#[test]
fn the_master_gets_the_sub_file_its_kits_its_scenes_and_its_variables() {
    let list = disk();
    let (p, issues) = resolve_project(
        &master(json!({ "file": "../base/salle.gripforge", "as": "salle" })),
        &files(&list),
    );
    assert!(issues.is_empty(), "{issues:?}");
    // The master keeps its id; no requires is carried (installed only, Damien 29/11).
    assert_eq!(p["id"], json!("core_light_demo"));
    assert!(p.get("requires").is_none(), "{p}");
    // installed: the sub-file's order, the master's config merged over.
    let ids: Vec<_> = p["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["id"].clone())
        .collect();
    assert_eq!(ids, vec![json!("game.engine"), json!("core.light")]);
    assert_eq!(
        p["installed"][1]["config"]["shadows"],
        json!({ "cascades": 3, "size": 1024 })
    );
    // The variables of the sub-file are prefixed by `as`, the node's variable is a game variable `<id>.<name>`.
    assert_eq!(p["variables"]["salle.pilier"], json!(true));
    assert_eq!(p["variables"]["pilier.shown"], json!(true));
    // The scene file is carried under the prefix, the scene entry names it.
    assert_eq!(
        scene(&p, "salle_maison").unwrap()["file"],
        json!("salle/scenes/maison.json")
    );
    assert_eq!(
        p["data"]["scene_files"]["salle/scenes/maison.json"],
        maison()
    );
    // data collections merged by id.
    assert_eq!(p["data"]["stations"], json!([{ "id": "light-sun" }]));
    assert_eq!(p["data"]["archetypes"], json!([{ "id": "box" }]));
    assert!(p.get("includes").is_none());
}

#[test]
fn a_variable_of_the_entry_hides_the_pillar_and_a_set_var_brings_it_back_at_render() {
    let list = disk();
    let (p, issues) = resolve_project(
        &master(
            json!({ "file": "../base/salle.gripforge", "as": "salle", "variables": { "pilier": false } }),
        ),
        &files(&list),
    );
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(p["variables"]["salle.pilier"], json!(false));
    assert_eq!(p["variables"]["pilier.shown"], json!(false));
    // `visible` follows the variable through the reflection (a state derived from it), never copied at the tick.
    let pilier = node(scene(&p, "salle_room").unwrap(), "Pilier");
    let states = &pilier["entity"]["states"];
    let (state, decl) = states.as_object().unwrap().iter().next().unwrap();
    assert_eq!(decl, &json!({ "derived": { "var": "pilier.shown" } }));
    let reflect = pilier["reflect"].as_array().unwrap();
    assert!(reflect
        .contains(&json!({ "when": { state.clone(): true }, "set": { "": { "visible": true } } })));
    assert!(reflect.contains(
        &json!({ "when": { state.clone(): false }, "set": { "": { "visible": false } } })
    ));
    assert!(pilier.get("variables").is_none());
}

#[test]
fn hide_takes_a_scene_out_of_the_flow_and_hides_a_node_and_overrides_patch_it() {
    let list = disk();
    let (p, issues) = resolve_project(
        &master(json!({ "file": "../base/salle.gripforge", "as": "salle",
            "hide": { "scenes": ["salle_maison"], "nodes": ["salle_room:Props/Caisse"] },
            "overrides": { "salle_room:#sun": { "light": { "intensity": 2.5 } } } })),
        &files(&list),
    );
    assert!(issues.is_empty(), "{issues:?}");
    assert!(scene(&p, "salle_maison").is_none());
    let room = scene(&p, "salle_room").unwrap();
    assert_eq!(node(room, "Caisse")["visible"], json!(false));
    assert_eq!(node(room, "Sun")["light"]["intensity"], json!(2.5));
}

#[test]
fn a_scene_disabled_by_a_variable_leaves_the_flow() {
    let list = disk();
    let on = resolve_project(
        &master(json!({ "file": "../base/salle.gripforge", "as": "salle" })),
        &files(&list),
    )
    .0;
    assert!(scene(&on, "salle_annexe").is_some());
    assert!(scene(&on, "salle_annexe").unwrap().get("enabled").is_none());
    let off = resolve_project(
        &master(json!({ "file": "../base/salle.gripforge", "as": "salle", "variables": { "annexe": false } })),
        &files(&list),
    )
    .0;
    assert!(scene(&off, "salle_annexe").is_none());
}

#[test]
fn include_missing() {
    let (_, issues) = resolve_project(
        &master(json!({ "file": "nowhere.gripforge", "as": "x" })),
        &files(&[]),
    );
    assert_eq!(codes(&issues), vec!["include_missing"]);
    assert!(issues[0].is_error());
    assert_eq!(issues[0].file, "nowhere.gripforge");
}

#[test]
fn include_cycle() {
    let list = vec![
        (
            "a.gripforge",
            json!({ "id": "a", "includes": [{ "file": "b.gripforge", "as": "b" }] }),
        ),
        (
            "b.gripforge",
            json!({ "id": "b", "includes": [{ "file": "a.gripforge", "as": "a" }] }),
        ),
    ];
    let (_, issues) = resolve_project(
        &json!({ "id": "m", "includes": [{ "file": "a.gripforge", "as": "a" }] }),
        &files(&list),
    );
    assert!(codes(&issues).contains(&"include_cycle"), "{issues:?}");
}

#[test]
fn the_depth_of_includes_is_bounded() {
    let list = vec![
        (
            "a.gripforge",
            json!({ "id": "a", "includes": [{ "file": "b.gripforge", "as": "b" }] }),
        ),
        ("b.gripforge", json!({ "id": "b" })),
    ];
    let m = json!({ "id": "m", "includes": [{ "file": "a.gripforge", "as": "a" }] });
    assert!(resolve_project_with(&m, &files(&list), 2).1.is_empty());
    assert!(codes(&resolve_project_with(&m, &files(&list), 1).1).contains(&"include_cycle"));
}

#[test]
fn include_conflict_unless_replace() {
    let list = disk();
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    m["data"]["archetypes"] = json!([{ "id": "box", "mass": 2 }]);
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
    m["data"]["archetypes"] = json!([{ "id": "box", "mass": 2, "replace": true }]);
    let (p, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(p["data"]["archetypes"], json!([{ "id": "box", "mass": 2 }]));
}

#[test]
fn include_unknown_variable() {
    let list = disk();
    let (_, issues) = resolve_project(
        &master(
            json!({ "file": "../base/salle.gripforge", "as": "salle", "variables": { "colonne": false } }),
        ),
        &files(&list),
    );
    assert_eq!(codes(&issues), vec!["include_unknown_variable"]);
}

#[test]
fn node_variables_without_id() {
    let p = json!({ "id": "m", "data": { "scenes": [{ "id": "s", "nodes": [
        { "name": "A", "type": "group", "variables": { "on": true } }
    ] }] } });
    assert_eq!(
        codes(&resolve_project(&p, &files(&[])).1),
        vec!["node_variables_without_id"]
    );
}

#[test]
fn var_ref_not_allowed_and_var_unknown() {
    let p = json!({ "id": "m", "variables": { "a": 1 }, "data": { "scenes": [{ "id": "s", "nodes": [
        { "name": "A", "id": "a_node", "type": "shape", "position": { "$var": "a" } },
        { "name": "B", "id": "b_node", "type": "shape", "visible": { "$var": "nope" } }
    ] }] } });
    let c = codes(&resolve_project(&p, &files(&[])).1);
    assert!(c.contains(&"var_ref_not_allowed"), "{c:?}");
    assert!(c.contains(&"var_unknown"), "{c:?}");
}

/// The operands of a data hook (`data.hooks[].set` / `add` / `mul` / `min` / `max` / `patch`) may read a variable, alone
/// or inside an expression: game.engine reads it when the hook runs. The format leaves them as written.
#[test]
fn a_data_hook_operand_may_read_a_variable() {
    let hooks = json!([
        { "id": "guard", "hook": "core.weapon.deliver", "mul": { "amount": { "$var": "guardThrough" } } },
        { "id": "bonus", "hook": "core.weapon.deliver",
          "add": { "amount": { "$mul": [{ "$field": "amount" }, { "$var": "guardThrough" }] } },
          "set": { "kind": { "$if": [{ "$gt": [{ "$var": "guardThrough" }, 0.5] }, "heavy", "light"] } },
          "min": { "amount": { "$var": "guardThrough" } }, "max": { "amount": { "$var": "guardThrough" } },
          "patch": { "tags": { "append": [{ "$var": "guardThrough" }] } } }
    ]);
    let p = json!({ "id": "m", "variables": { "guardThrough": 0.25 }, "data": { "hooks": hooks.clone() } });
    let (r, issues) = resolve_project(&p, &files(&[]));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(
        r["data"]["hooks"], hooks,
        "the operands are left for game.engine"
    );
}

/// Elsewhere in a data hook (its `if`, its `match`, its `id`) a `$var` is still not read; an operand that reads a
/// variable declared nowhere is `var_unknown`.
#[test]
fn a_data_hook_reads_a_variable_only_in_its_operands_and_only_a_declared_one() {
    let p = json!({ "id": "m", "variables": { "a": 1 }, "data": { "hooks": [
        { "id": "h1", "hook": "x.y", "match": { "kind": { "$var": "a" } }, "mul": { "amount": 2 } },
        { "id": "h2", "hook": "x.y", "mul": { "amount": { "$var": "nope" } } }
    ] } });
    let issues = resolve_project(&p, &files(&[])).1;
    let c = codes(&issues);
    assert_eq!(c, vec!["var_ref_not_allowed", "var_unknown"], "{issues:?}");
}

/// An included file's hook reads its own root variable, renamed `<as>.<name>` like its other reads.
#[test]
fn an_included_hook_reads_its_prefixed_variable() {
    let combat = json!({ "id": "combat", "variables": { "guardThrough": 0.25 },
        "data": { "hooks": [{ "id": "guard", "hook": "core.weapon.deliver", "mul": { "amount": { "$var": "guardThrough" } } }] } });
    let list = vec![("combat.gripforge", combat)];
    let p = json!({ "id": "m", "includes": [{ "file": "combat.gripforge", "as": "rules" }] });
    let (r, issues) = resolve_project(&p, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(r["variables"]["rules.guardThrough"], json!(0.25));
    assert_eq!(
        r["data"]["hooks"][0]["mul"]["amount"],
        json!({ "$var": "rules.guardThrough" })
    );
}

#[test]
fn the_validator_and_the_pack_see_the_resolved_project() {
    let list = disk();
    let m = master(
        json!({ "file": "../base/salle.gripforge", "as": "salle", "variables": { "pilier": false } }),
    );
    let issues = validate_project(&m, &files(&list), &Registry::base());
    assert!(!codes(&issues).contains(&"field_unknown"), "{issues:?}");
    let version = |_: &str| Some("0.1.0".to_string());
    let game = pack(&m, &files(&list), &Registry::base(), &version).expect("packed");
    assert_eq!(game["project"]["variables"]["salle.pilier"], json!(false));
    assert_eq!(game["lock"]["order"], json!(["game.engine", "core.light"]));
    assert_eq!(game["fixed_hz"], json!(30.0));
    // Resolving twice gives the same project, byte for byte (dev.builder, devGame, the validator and the build agree).
    let once = resolve_project(&m, &files(&list)).0;
    let twice = resolve_project(&once, &files(&list)).0;
    assert_eq!(
        serde_json::to_string(&once).unwrap(),
        serde_json::to_string(&twice).unwrap()
    );
}

#[test]
fn the_variables_of_an_instanced_sub_scene_are_per_instance() {
    let shelf = json!({ "nodes": [
        { "name": "Book", "id": "book", "type": "shape",
          "variables": { "open": false }, "visible": { "$var": "book.open" } }
    ] });
    let list = vec![("scenes/shelf.json", shelf)];
    let p = json!({ "id": "m", "data": { "scenes": [{ "id": "s", "nodes": [
        { "name": "Shelf", "type": "scene", "scene": "scenes/shelf.json" },
        { "name": "Shelf2", "type": "scene", "scene": "scenes/shelf.json" }
    ] }], "scene_files": { "scenes/shelf.json": list[0].1.clone() } } });
    let (r, issues) = resolve_project(&p, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(r["variables"]["shelf_book.open"], json!(false));
    assert_eq!(r["variables"]["shelf2_book.open"], json!(false));
    assert!(r["variables"].get("book.open").is_none());
    let ov = &r["data"]["scenes"][0]["nodes"][1]["overrides"]["book"];
    assert_eq!(
        ov["entity"]["states"]["var_shelf2_book_open"],
        json!({ "derived": { "var": "shelf2_book.open" } })
    );
    // The shared file keeps no per-instance binding.
    let book = &r["data"]["scene_files"]["scenes/shelf.json"]["nodes"][0];
    assert!(book.get("variables").is_none() && book.get("visible").is_none());
    let again = resolve_project(&r, &files(&list)).0;
    assert_eq!(again, r);
}

#[test]
fn the_formulas_of_an_included_file_read_its_prefixed_variables() {
    let sub = json!({ "id": "sub", "variables": { "coins": 0, "coins_max": 9 }, "data": { "scenes": [{ "id": "z", "on": [
        { "when": "entered", "do": [{ "set_var": { "path": "coins", "value": { "calc": "(var.coins ?? 0) + var.coins_max + var.other + novar.coins" } } }] }
    ] }] } });
    let list = vec![("sub.gripforge", sub)];
    let (r, _) = resolve_project(
        &json!({ "id": "m", "includes": [{ "file": "sub.gripforge", "as": "s" }] }),
        &files(&list),
    );
    let act = &r["data"]["scenes"][0]["on"][0]["do"][0]["set_var"];
    assert_eq!(act["path"], json!("s.coins"));
    assert_eq!(
        act["value"]["calc"],
        json!("(var.s.coins ?? 0) + var.s.coins_max + var.other + novar.coins")
    );
}

#[test]
fn a_reader_that_fetches_gets_the_paths_it_misses() {
    use gripforge_scene_format::include::resolve_with_files;
    let m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    let first = resolve_with_files(&m, &serde_json::Map::new());
    assert_eq!(first["missing"], json!(["../base/salle.gripforge"]));
    let mut got = serde_json::Map::new();
    got.insert("../base/salle.gripforge".into(), salle());
    let second = resolve_with_files(&m, &got);
    assert_eq!(second["missing"], json!(["../base/scenes/maison.json"]));
    got.insert("../base/scenes/maison.json".into(), maison());
    let done = resolve_with_files(&m, &got);
    assert_eq!(done["missing"], json!([]));
    assert_eq!(done["issues"], json!([]));
    let list = disk();
    assert_eq!(done["project"], resolve_project(&m, &files(&list)).0);
}

/// The proof room of the bench (tests/base-room/configs/includes*.gripforge) resolves without an error.
#[test]
fn the_proof_room_of_the_bench_resolves() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/base-room/configs");
    let read = |p: &str| {
        std::fs::read_to_string(dir.join(p))
            .ok()
            .and_then(|t| serde_json::from_str::<Json>(&t).ok())
    };
    let defaut = resolve_project(&read("includes-defaut.gripforge").unwrap(), &read);
    let tuned = resolve_project(&read("includes.gripforge").unwrap(), &read);
    for (p, issues) in [&defaut, &tuned] {
        assert!(!issues.iter().any(Issue::is_error), "{issues:?}");
        assert_eq!(
            p["installed"][0]["config"]["startScene"],
            json!("salle_preuve")
        );
    }
    assert_eq!(defaut.0["variables"]["pilier.shown"], json!(true));
    assert_eq!(tuned.0["variables"]["pilier.shown"], json!(false));
    assert!(scene(&defaut.0, "east_cell").is_some() && scene(&tuned.0, "east_cell").is_none());
    assert!(
        scene(&defaut.0, "salle_annexe").is_some() && scene(&tuned.0, "salle_annexe").is_none()
    );
    let room = scene(&tuned.0, "salle_preuve").unwrap();
    assert_eq!(node(room, "Caisse")["color"], json!("#30c040"));
    assert_eq!(node(room, "Boule")["visible"], json!(false));
}

/// The code written for a project poses the scenes of its included files, as the validator and the pack read them
/// (gripforge-build calls `code::code` on the project as written).
#[test]
fn the_code_of_a_project_poses_the_scenes_of_its_included_files() {
    let list = disk();
    let m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    let g = gripforge_scene_format::code::code(
        &m,
        &files(&list),
        &Registry::base(),
        "project.gripforge",
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let paths: Vec<&str> = g.files.iter().map(|(p, _)| p.as_str()).collect();
    assert!(
        paths.iter().any(|p| p.contains("salle_room")),
        "the included scene salle_room is written: {paths:?}"
    );
}

/// Two layers that each give `audio.cues.cues`: the second list replaces the first whole. Said, with what is lost; an
/// object merges by key, a vector of plain numbers and a list that repeats the entries lose nothing and say nothing.
#[test]
fn a_list_that_drops_the_entries_of_a_layer_is_said() {
    let layer = |cues: Json, extra: Json| {
        let mut p =
            json!({ "id": "l", "installed": [{ "id": "audio.cues", "config": { "cues": cues } }] });
        for (k, v) in extra.as_object().unwrap() {
            p["installed"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": k, "config": v }));
        }
        p
    };
    let wind = json!({ "event": "wind", "sound": "w" });
    let gate = json!({ "event": "gate", "sound": "g" });
    let list = vec![
        (
            "base/a.gripforge",
            layer(
                json!([wind.clone()]),
                json!({ "core.audio": { "sounds": { "w": {} } }, "core.physics": { "gravity": [0, -9, 0] } }),
            ),
        ),
        (
            "base/b.gripforge",
            layer(
                json!([gate.clone()]),
                json!({ "core.audio": { "sounds": { "g": {} } }, "core.physics": { "gravity": [0, -4, 0] } }),
            ),
        ),
        (
            "base/c.gripforge",
            layer(json!([wind.clone(), gate.clone()]), json!({})),
        ),
    ];
    let game = |second: &str| json!({ "id": "g", "includes": [{ "file": "base/a.gripforge" }, { "file": second }] });
    let (out, issues) = resolve_project(&game("base/b.gripforge"), &files(&list));
    assert_eq!(codes(&issues), vec!["include_list_replaced"], "{issues:?}");
    assert!(
        issues[0].message.contains("audio.cues.config.cues") && issues[0].message.contains("wind"),
        "names the kit, the key and what is lost: {}",
        issues[0].message
    );
    let sounds = out["installed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "core.audio")
        .unwrap()["config"]["sounds"]
        .clone();
    assert_eq!(
        sounds,
        json!({ "w": {}, "g": {} }),
        "an object still merges by name"
    );
    let (_, issues) = resolve_project(&game("base/c.gripforge"), &files(&list));
    assert!(
        codes(&issues).is_empty(),
        "nothing lost, nothing said: {issues:?}"
    );
}

/// A layer that only carries sub-scenes (a library of tiles): the project that includes it instances them by its prefix.
#[test]
fn a_library_of_sub_scenes_is_carried() {
    let list = vec![(
        "base/tiles.gripforge",
        json!({ "id": "tiles", "data": { "scene_files": { "scenes/gate.gfscene": { "nodes": [{ "name": "Gate", "type": "group" }] } } } }),
    )];
    let game = json!({ "id": "g", "includes": [{ "file": "base/tiles.gripforge", "as": "tiles" }], "data": { "scenes": [
        { "id": "track", "nodes": [{ "name": "A", "type": "scene", "scene": "tiles/scenes/gate.gfscene" }, { "name": "B", "type": "scene", "scene": "tiles/scenes/gate.gfscene" }] }] } });
    let (out, issues) = resolve_project(&game, &files(&list));
    assert!(codes(&issues).is_empty(), "{issues:?}");
    assert!(
        out["data"]["scene_files"]
            .get("tiles/scenes/gate.gfscene")
            .is_some(),
        "carried: {out}"
    );
}

/// The game's own variables (`vars`, the form of `vars[]` in a kit.api.json): kept by the resolution and the pack, never
/// a `field_unknown`; `schema` stays the format's version.
#[test]
fn the_game_declares_its_vars_and_the_pack_keeps_them() {
    let list = disk();
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    let vars = json!([
        { "path": "player.mood", "type": "string", "derived": true, "label": "Mood" },
        { "path": "player.hp", "type": "number" }
    ]);
    m["vars"] = vars.clone();
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(r["vars"], vars);
    let issues = validate_project(&m, &files(&list), &Registry::base());
    assert!(!codes(&issues).contains(&"field_unknown"), "{issues:?}");
    let version = |_: &str| Some("0.1.0".to_string());
    let game = pack(&m, &files(&list), &Registry::base(), &version).expect("packed");
    assert_eq!(game["project"]["vars"], vars);
    assert_eq!(game["project"]["schema"], json!("gripforge.gameproject/1"));
}

/// The `vars` of an included file are united with the master's by `path`, as its neighbours (`variables`): the same
/// entry twice is one, a path given twice with two entries is an `include_conflict`.
#[test]
fn vars_are_united_across_includes_and_a_path_given_twice_is_a_conflict() {
    let mut list = disk();
    // `pilier` is a variable of the included file: its declaration is renamed with it (`salle.pilier`).
    list[0].1["vars"] = json!([
        { "path": "salle.lit", "type": "bool", "derived": true },
        { "path": "pilier", "type": "bool", "derived": true }
    ]);
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    m["vars"] = json!([
        { "path": "salle.lit", "type": "bool", "derived": true },
        { "path": "player.mood", "type": "string", "derived": true }
    ]);
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    let paths: Vec<&str> = r["vars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["salle.lit", "salle.pilier", "player.mood"]);
    m["vars"] = json!([{ "path": "salle.lit", "type": "number" }]);
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
}

/// The old form (`schema` an object with `vars`) is said, never lost in silence: `schema` is the format's version, the
/// game's variables are `vars`.
#[test]
fn schema_vars_is_said() {
    let p = json!({ "id": "m", "schema": { "vars": [{ "path": "player.mood", "derived": true }] },
        "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
    let (_, issues) = resolve_project(&p, &files(&[]));
    assert_eq!(codes(&issues), vec!["schema_vars_moved"]);
    assert_eq!(issues[0].field, "schema.vars");
    assert!(!issues[0].is_error());
}

/// `vars` is a list of entries, each with its `path`: anything else is said.
#[test]
fn vars_invalid() {
    for bad in [
        json!({ "player.mood": {} }),
        json!([{ "type": "number" }]),
        json!(["player.mood"]),
    ] {
        let p =
            json!({ "id": "m", "vars": bad, "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
        let (_, issues) = resolve_project(&p, &files(&[]));
        assert_eq!(codes(&issues), vec!["vars_invalid"], "{p}");
    }
}

/// The columns the game adds to the entity rows (`columns`, the form of `gameSchema.columns` in a kit.api.json) and the
/// restrictions it puts on who reads and writes them (`rights`, `{ "<column>": { "read": [...], "write": [...] } }`):
/// kept by the resolution and the pack, never a `field_unknown`; `schema` stays the format's version.
#[test]
fn the_game_declares_its_columns_and_rights_and_the_pack_keeps_them() {
    let list = disk();
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    let columns = json!([
        { "name": "game.mood@1", "type": "f64", "default": 0, "read": ["*"] },
        { "name": "game.speed@1", "type": "f64", "derived": true, "of": { "component": "car.state", "field": "speed" } }
    ]);
    let rights = json!({ "game.mood@1": { "write": ["game.engine"] } });
    m["columns"] = columns.clone();
    m["rights"] = rights.clone();
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(r["columns"], columns);
    assert_eq!(r["rights"], rights);
    let issues = validate_project(&m, &files(&list), &Registry::base());
    assert!(!codes(&issues).contains(&"field_unknown"), "{issues:?}");
    let version = |_: &str| Some("0.1.0".to_string());
    let game = pack(&m, &files(&list), &Registry::base(), &version).expect("packed");
    assert_eq!(game["project"]["columns"], columns);
    assert_eq!(game["project"]["rights"], rights);
    assert_eq!(game["project"]["schema"], json!("gripforge.gameproject/1"));
}

/// The `columns` of an included file are united with the master's by `name`, its `rights` by column, as `vars` and
/// `variables`: the same entry twice is one, one name given twice differently is an `include_conflict`.
#[test]
fn columns_and_rights_are_united_across_includes_and_a_name_given_twice_is_a_conflict() {
    let mut list = disk();
    list[0].1["columns"] = json!([
        { "name": "salle.lit@1", "type": "bool" },
        { "name": "salle.heat@1", "type": "f64" }
    ]);
    list[0].1["rights"] = json!({ "salle.lit@1": { "write": ["game.engine"] } });
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    m["columns"] = json!([
        { "name": "salle.lit@1", "type": "bool" },
        { "name": "game.mood@1", "type": "f64" }
    ]);
    m["rights"] = json!({ "game.mood@1": { "read": ["game.engine"] } });
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    let names: Vec<&str> = r["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["salle.lit@1", "salle.heat@1", "game.mood@1"]);
    assert_eq!(
        r["rights"],
        json!({ "salle.lit@1": { "write": ["game.engine"] }, "game.mood@1": { "read": ["game.engine"] } })
    );
    m["columns"] = json!([{ "name": "salle.lit@1", "type": "f64" }]);
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
    m["columns"] = json!([]);
    m["rights"] = json!({ "salle.lit@1": { "write": ["other.kit"] } });
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
}

/// The old form (`schema` an object with `columns` or `rights`) is said, never lost in silence: `schema` is the
/// format's version, the game's columns and rights are `columns` and `rights`.
#[test]
fn schema_columns_and_rights_are_said() {
    for (key, field) in [
        (
            json!({ "columns": [{ "name": "game.mood@1", "type": "f64" }] }),
            "schema.columns",
        ),
        (
            json!({ "rights": { "game.mood@1": { "write": ["game.engine"] } } }),
            "schema.rights",
        ),
    ] {
        let p =
            json!({ "id": "m", "schema": key, "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
        let (_, issues) = resolve_project(&p, &files(&[]));
        assert_eq!(codes(&issues), vec!["schema_columns_moved"], "{p}");
        assert_eq!(issues[0].field, field);
        assert!(!issues[0].is_error());
    }
}

/// `columns` is a list of entries, each with its `name`; `rights` an object of column names to `{ read, write }`:
/// anything else is said.
#[test]
fn columns_and_rights_invalid() {
    for bad in [
        json!({ "game.mood@1": {} }),
        json!([{ "type": "f64" }]),
        json!(["game.mood@1"]),
    ] {
        let p = json!({ "id": "m", "columns": bad, "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
        let (_, issues) = resolve_project(&p, &files(&[]));
        assert_eq!(codes(&issues), vec!["columns_invalid"], "{p}");
    }
    for bad in [
        json!([{ "name": "game.mood@1" }]),
        json!({ "game.mood@1": ["game.engine"] }),
        json!({ "game.mood@1": { "write": "game.engine" } }),
    ] {
        let p =
            json!({ "id": "m", "rights": bad, "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
        let (_, issues) = resolve_project(&p, &files(&[]));
        assert_eq!(codes(&issues), vec!["rights_invalid"], "{p}");
    }
}

/// The engine settings the host reads (`host`: `entity.capacity`, `phases`, `indexes`, `wake`, `placement`,
/// `input.actions`, `atoms`, `zone`, `memory`, in the form the host reads them, docs/game-schema.md of module-kits): kept
/// by the resolution and the pack as written, never a `field_unknown`, never checked here (the host checks them).
#[test]
fn the_game_gives_the_host_its_settings_and_the_pack_keeps_them() {
    let list = disk();
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    let host = json!({
        "entity": { "capacity": 4096 },
        "phases": { "game.mood@1": { "update": ["game.engine"] } },
        "placement": { "core.physics": "worker" },
        "memory": { "initialBytes": 67108864, "shared": false },
        "zone": { "buffers": { "events": { "bytes": 65536 } } },
        "atoms": ["game.ready"],
        "indexes": [{ "name": "game.by_team", "column": "game.team@1" }],
        "wake": { "core.ai": { "update": "dirty" } },
        "input": { "actions": 512 },
        "anything": "kept as written: the host checks"
    });
    m["host"] = host.clone();
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(r["host"], host);
    let issues = validate_project(&m, &files(&list), &Registry::base());
    assert!(!codes(&issues).contains(&"field_unknown"), "{issues:?}");
    let version = |_: &str| Some("0.1.0".to_string());
    let game = pack(&m, &files(&list), &Registry::base(), &version).expect("packed");
    assert_eq!(game["project"]["host"], host);
    assert_eq!(game["project"]["schema"], json!("gripforge.gameproject/1"));
}

/// The `host` of an included file is united with the master's key by key, down its objects, as `vars` and `columns`
/// are united by entry: the same value twice is one, two different values at the same place an `include_conflict`
/// (the master does not silently erase what a room it includes needs, nor the other way round).
#[test]
fn host_is_united_across_includes_and_a_setting_given_twice_is_a_conflict() {
    let mut list = disk();
    list[0].1["host"] = json!({
        "entity": { "capacity": 2048 },
        "placement": { "core.physics": "worker" },
        "atoms": ["salle.lit"]
    });
    let mut m = master(json!({ "file": "../base/salle.gripforge", "as": "salle" }));
    m["host"] = json!({
        "entity": { "capacity": 2048 },
        "placement": { "core.ai": "main" },
        "input": { "actions": 512 }
    });
    let (r, issues) = resolve_project(&m, &files(&list));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(
        r["host"],
        json!({
            "entity": { "capacity": 2048 },
            "placement": { "core.physics": "worker", "core.ai": "main" },
            "atoms": ["salle.lit"],
            "input": { "actions": 512 }
        })
    );
    m["host"] = json!({ "entity": { "capacity": 8192 } });
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
    m["host"] = json!({ "atoms": ["game.ready"] });
    let (_, issues) = resolve_project(&m, &files(&list));
    assert_eq!(codes(&issues), vec!["include_conflict"]);
}

/// The old form (`schema` an object with an engine setting) is said for each setting, never lost in silence: `schema`
/// is the format's version, the host's settings are `host`.
#[test]
fn schema_host_settings_are_said() {
    for key in [
        "phases",
        "entity",
        "indexes",
        "wake",
        "placement",
        "input",
        "atoms",
        "zone",
        "memory",
    ] {
        let mut schema = serde_json::Map::new();
        schema.insert(key.to_string(), json!({}));
        let p = json!({ "id": "m", "schema": schema, "data": { "scenes": [{ "id": "s", "nodes": [] }] } });
        let (_, issues) = resolve_project(&p, &files(&[]));
        assert_eq!(codes(&issues), vec!["schema_host_moved"], "{p}");
        assert_eq!(issues[0].field, format!("schema.{key}"));
        assert!(!issues[0].is_error());
    }
}
