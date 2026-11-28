//! A project file is JSON with comments (`// …` to the end of the line, `/* … */`): read by the one reader of the format
//! (`parse_project`), an URL keeps its `//`, a trailing comma is still an error that says where; an edit of the site
//! (ops.rs, writeback.rs) keeps every comment, a removed node takes its own, and an edit that would erase one is refused.

#![allow(
    clippy::result_large_err,
    reason = "the refusals of the commands, as the library returns them"
)]

use gripforge_scene_format::jsontext::{comments, strip_comments};
use gripforge_scene_format::ops::apply_command;
use gripforge_scene_format::parse_project;
use gripforge_scene_format::writeback::apply_in_project;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

const LEVEL: &str = r#"// The hall of the demo: one light, one crate.
{
  /* What the scene needs. */
  "requires": ["game.engine"],
  "x-site": "https://gripforge.ai/docs", // an URL keeps its two slashes
  "nodes": [
    // The light of the hall.
    { "name": "Sun", "type": "light", "light": { "kind": "directional", "intensity": 3 } }, // bright
    // The crate the player pushes.
    { "name": "Crate", "type": "model", "model": { "asset": "models/crate.glb" }, "position": [2, 0, 0] },
    // The door at the end.
    {
      "name": "Door",
      "type": "trigger",
      "trigger": {
        // opened by the crate
        "radius": 1
      }
    }
  ]
}
"#;

fn read(_: &str) -> Option<String> {
    None
}

fn cmd(text: &str, c: Json) -> Result<String, gripforge_scene_format::Issue> {
    apply_command(text, "scenes/level.gfscene", &c, &read)
}

#[test]
fn a_file_with_comments_is_read_and_an_url_keeps_its_slashes() {
    let v = parse_project(LEVEL).expect("read with its comments");
    assert_eq!(v["x-site"], "https://gripforge.ai/docs");
    assert_eq!(v["nodes"][2]["trigger"]["radius"], 1);
    assert_eq!(v["nodes"].as_array().map(Vec::len), Some(3));
    let strings = r#"{ "a": "/* not a comment */", "b": "// nor this", "c": "\"// quoted\"" }"#;
    let s = parse_project(strings).expect("strings untouched");
    assert_eq!(s["a"], "/* not a comment */");
    assert_eq!(s["b"], "// nor this");
    assert_eq!(s["c"], "\"// quoted\"");
    assert!(comments(strings).is_empty());
}

#[test]
fn the_comments_are_blanked_in_place_so_an_error_keeps_its_line_and_column() {
    let stripped = strip_comments(LEVEL);
    assert_eq!(stripped.len(), LEVEL.len());
    assert_eq!(stripped.lines().count(), LEVEL.lines().count());
    let bad = "{\n  // a comment\n  \"a\": 1,\n  \"b\": 2, // a comma after the last member\n}\n";
    let e = parse_project(bad).expect_err("a trailing comma is not JSON with comments");
    assert_eq!(
        e.line(),
        5,
        "the error says the line of the closing brace: {e}"
    );
    let open = "{ \"a\": 1 /* never closed }";
    assert!(
        parse_project(open).is_err(),
        "an unterminated comment is an error"
    );
}

#[test]
fn an_edit_keeps_every_comment() {
    let out = cmd(
        LEVEL,
        json!({ "type": "transform", "id": "Crate", "transform": { "translation": { "x": 3, "y": 0, "z": 1 } } }),
    )
    .expect("applied");
    assert_eq!(comments(&out), comments(LEVEL));
    assert_eq!(
        parse_project(&out).unwrap()["nodes"][1]["position"],
        json!([3, 0, 1])
    );
}

#[test]
fn an_added_node_goes_after_the_comment_that_ends_the_line_and_before_the_comments_above_the_next()
{
    let end = cmd(
        LEVEL,
        json!({ "type": "insert", "node": { "name": "Lamp", "type": "light" } }),
    )
    .expect("added at the end");
    assert_eq!(comments(&end), comments(LEVEL));
    assert_eq!(
        parse_project(&end).unwrap()["nodes"][3]["name"],
        "Lamp",
        "{end}"
    );
    let first = cmd(
        LEVEL,
        json!({ "type": "insert", "index": 1, "node": { "name": "Lamp", "type": "light" } }),
    )
    .expect("added before the crate");
    assert!(
        first.contains("// bright\n    { \"name\": \"Lamp\", \"type\": \"light\" },\n    // The crate the player pushes.\n"),
        "{first}"
    );
}

#[test]
fn a_removed_node_takes_its_comment_lines_and_leaves_the_others() {
    let out = cmd(LEVEL, json!({ "type": "remove", "id": "Crate" })).expect("removed");
    assert!(!out.contains("The crate the player pushes"), "{out}");
    assert!(
        out.contains("// The light of the hall.")
            && out.contains("// bright")
            && out.contains("// The door at the end."),
        "{out}"
    );
    let last = cmd(LEVEL, json!({ "type": "remove", "id": "Door" })).expect("removed");
    assert!(
        !last.contains("The door at the end") && !last.contains("opened by the crate"),
        "{last}"
    );
    assert!(last.contains("// The crate the player pushes."), "{last}");
    let v = parse_project(&last).expect("still JSON with comments");
    assert_eq!(v["nodes"].as_array().map(Vec::len), Some(2));
}

#[test]
fn an_edit_that_would_erase_a_comment_is_refused() {
    let e = cmd(
        LEVEL,
        json!({ "type": "update", "id": "Door", "node": { "trigger": 2 } }),
    )
    .expect_err("the comment inside trigger would go");
    assert_eq!(e.code, "comment_lost", "{e:?}");
    assert!(e.message.contains("// opened by the crate"), "{e:?}");
}

#[test]
fn a_command_written_back_in_a_commented_project_keeps_its_comments() {
    let project = "{\n  // The game.\n  \"id\": \"hall\",\n  \"data\": {\n    \"scenes\": [\n      {\n        \"id\": \"hall\", // the only scene\n        \"nodes\": [\n          { \"name\": \"Crate\", \"type\": \"group\", \"position\": [1, 0, 0] } // pushed\n        ]\n      }\n    ]\n  }\n}\n";
    let texts = BTreeMap::from([("project.gripforge".to_string(), project.to_string())]);
    let w = apply_in_project(
        &texts,
        "project.gripforge",
        "hall",
        &json!({ "type": "transform", "id": "Crate", "transform": { "translation": { "x": 2, "y": 0, "z": 0 } } }),
    )
    .expect("written back");
    assert_eq!(comments(&w.after), comments(project));
    assert_eq!(
        parse_project(&w.after).unwrap()["data"]["scenes"][0]["nodes"][0]["position"],
        json!([2, 0, 0])
    );
}
