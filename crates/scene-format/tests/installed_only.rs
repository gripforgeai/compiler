//! The author of a project writes `installed` only (decision of Damien 29/11): a project, its scenes and the
//! projects it includes no longer write `requires`. What a kit needs lives in ITS kit.api.json, checked by `kit_required`
//! (crate::kits), the one check. An old project that still writes `requires` is read without error, with one warning
//! (`requires_unused`) that says to remove it; nothing is refused or added because of it.

use gripforge_scene_format::expand::expand_project;
use gripforge_scene_format::include::resolve_project;
use gripforge_scene_format::project::{validate_project, validate_scene};
use gripforge_scene_format::requires::REQUIRES_UNUSED;
use gripforge_scene_format::{Issue, Registry};
use serde_json::{json, Value as Json};

fn files<'a>(list: &'a [(&'a str, Json)]) -> impl Fn(&str) -> Option<Json> + 'a {
    move |p| list.iter().find(|(k, _)| *k == p).map(|(_, v)| v.clone())
}

fn unused(issues: &[Issue]) -> Vec<(String, String)> {
    issues
        .iter()
        .filter(|i| i.code == REQUIRES_UNUSED)
        .map(|i| {
            assert!(!i.is_error(), "a warning, never an error: {i:?}");
            (i.file.clone(), i.field.clone())
        })
        .collect()
}

/// A project of the old form: `requires` on the project, on an inline scene and on a scene file, naming a kit the
/// project does not install (core.physics).
fn old_project() -> (Json, Vec<(&'static str, Json)>) {
    let p = json!({ "id": "arena", "requires": ["game.engine", "core.physics"],
        "installed": [{ "id": "game.engine", "config": { "startScene": "level" } }],
        "data": { "scenes": [
            { "id": "level", "role": "level", "file": "level.gfscene" },
            { "id": "annex", "role": "level", "requires": ["core.physics"], "nodes": [
                { "name": "Crate", "type": "shape" }
            ] }
        ] } });
    let level = json!({ "requires": ["game.engine", { "id": "core.physics", "version": "^1" }], "nodes": [
        { "name": "Spawn", "type": "entry" }
    ] });
    (p, vec![("level.gfscene", level)])
}

#[test]
fn an_old_requires_is_read_without_error_with_one_warning_per_file() {
    let (p, disk) = old_project();
    let issues = validate_project(&p, &files(&disk), &Registry::base());
    assert!(
        issues.iter().all(|i| !i.is_error()),
        "no error for an old requires: {issues:?}"
    );
    let mut got = unused(&issues);
    got.sort();
    assert_eq!(
        got,
        [
            ("".to_string(), "requires".to_string()),
            ("#annex".to_string(), "requires".to_string()),
            ("level.gfscene".to_string(), "requires".to_string()),
        ],
        "{issues:?}"
    );
    let w = issues.iter().find(|i| i.code == REQUIRES_UNUSED).unwrap();
    assert!(
        w.fix.contains("installed") && w.fix.contains("remove"),
        "the fix says to remove it and where the kits go: {}",
        w.fix
    );
}

#[test]
fn a_kit_named_by_an_old_requires_and_not_installed_refuses_nothing() {
    let (mut p, disk) = old_project();
    p["data"]["scene_files"] = json!({ "level.gfscene": disk[0].1 });
    let x = expand_project(&p, &Registry::base()).expect("expanded");
    let level = &x["data"]["scenes"][0];
    assert!(
        level.get("instances").is_some() || level.get("entries").is_some(),
        "the scene is placed, never refused for its requires: {level}"
    );
    assert!(level.get("requires").is_none(), "{level}");
    let codes: Vec<&str> = x["data"]["scene_file_issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["code"].as_str())
        .collect();
    assert!(!codes.contains(&"kit_required_missing"), "{codes:?}");
}

#[test]
fn the_resolved_project_carries_no_requires_and_an_include_s_is_said_in_its_file() {
    let room = json!({ "id": "room", "requires": ["core.light"],
        "installed": [{ "id": "core.light" }], "data": { "scenes": [] } });
    let p = json!({ "id": "game", "includes": [{ "file": "room.gripforge" }],
        "installed": [{ "id": "game.engine" }], "data": { "scenes": [] } });
    let disk = [("room.gripforge", room)];
    let (resolved, issues) = resolve_project(&p, &files(&disk));
    assert!(resolved.get("requires").is_none(), "{resolved}");
    assert_eq!(
        unused(&issues),
        [("room.gripforge".to_string(), "requires".to_string())]
    );
    // The installed lists still merge: the kits of the game are the union of the installed.
    let ids: Vec<&str> = resolved["installed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|k| k["id"].as_str())
        .collect();
    assert_eq!(ids, ["core.light", "game.engine"]);
}

fn physics_registry() -> Registry {
    let api = json!({ "id": "core.physics", "expose": [
        { "id": "core.physics.collider", "for": ["scene"], "at": "node", "nodeTypes": ["shape"],
          "props": { "size": { "type": "f64x3", "default": [1, 1, 1] } },
          "create": "core.physics.elementCreate", "remove": "core.physics.elementRemove" }
    ] });
    let mut reg = Registry::base();
    reg.add_kit_api(&api);
    reg
}

#[test]
fn a_section_is_checked_against_installed_not_a_requires_of_the_file() {
    let scene = json!({ "nodes": [
        { "name": "Crate", "type": "shape", "kits": { "core.physics": { "size": [1, 2, 1] } } }
    ] });
    let list = [("level.gfscene", scene)];
    let reg = physics_registry();
    let with = [
        ("game.engine".to_string(), None),
        ("core.physics".to_string(), None),
    ];
    let ok = validate_scene("level", "level.gfscene", &files(&list), &reg, Some(&with));
    assert!(
        ok.is_empty(),
        "an installed kit's section needs nothing more: {ok:?}"
    );
    let without = [("game.engine".to_string(), None)];
    let issues = validate_scene(
        "level",
        "level.gfscene",
        &files(&list),
        &reg,
        Some(&without),
    );
    let codes: Vec<&str> = issues.iter().map(|i| i.code).collect();
    // One code for a section no kit reads, the one dev.builder says (`place::unread`, decision of Damien 02/12):
    // `section_not_installed` is retired.
    assert_eq!(codes, ["section_not_read"], "{issues:?}");
    assert!(!issues[0].is_error());
    assert_eq!(
        (issues[0].node.as_str(), issues[0].field.as_str()),
        ("Crate", "kits.core.physics")
    );
    assert!(
        issues[0].fix.contains("install core.physics"),
        "{}",
        issues[0].fix
    );
}
