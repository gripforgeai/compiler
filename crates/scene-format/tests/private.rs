//! `private`: the work of the ones who make a game is taken out, and the game stays whole.

use gripforge_scene_format::private::{find, is_private_file, take_out};
use serde_json::json;

#[test]
fn the_work_is_taken_out_and_the_game_stays() {
    let mut p = json!({ "id": "g", "name": "G", "meta": { "prompt": "secret" },
        "installed": [{ "id": "a.kit", "config": { "meta": 1, "studio": "kept" } }],
        "data": {
            "studio": { "idea": "secret", "play": { "title": "secret" } },
            "quests": [{ "id": "q", "meta": "kept", "studio": "kept" }],
            "scripts": [{ "id": "rune_a", "rune": { "name": "secret" }, "meta": "secret", "rules": [{ "do": [{ "meta": "kept" }] }] }],
            "scenes": [{ "id": "one", "studio": "secret", "meta": "secret", "nodes": [
                { "name": "A", "meta": "secret", "children": [{ "name": "B", "studio": "secret", "children": [{ "name": "C", "meta": "secret" }] }] }] }],
            "scene_trees": [{ "id": "one", "meta": "secret" }],
            "scene_files": { "b.gfscene": { "studio": "secret", "nodes": [{ "name": "D", "meta": "secret" }] } } } });
    let before = p.clone();
    let places = find(&p);
    assert_eq!(p, before, "find changes nothing");
    assert_eq!(take_out(&mut p), places);
    assert_eq!(
        places,
        [
            "data.scene_files.*.nodes[].meta",
            "data.scene_files.*.studio",
            "data.scenes[].meta",
            "data.scenes[].nodes[].meta",
            "data.scenes[].nodes[].studio",
            "data.scenes[].studio",
            "data.scripts[].meta",
            "data.scripts[].rune",
            "data.studio",
            "meta",
        ]
    );
    assert!(!p.to_string().contains("secret"), "{p}");
    // The data and the config of a kit are the game's, whatever the names of their keys.
    assert_eq!(p.to_string().matches("kept").count(), 4, "{p}");
    assert_eq!(p["installed"], before["installed"]);
    assert!(find(&p).is_empty());
}

#[test]
fn the_plan_is_a_private_file_anywhere() {
    for f in ["game-plan.json", "docs/Game-Plan.json"] {
        assert!(is_private_file(f), "{f}");
    }
    for f in ["plan.json", "models/game-plan.glb"] {
        assert!(!is_private_file(f), "{f}");
    }
}
