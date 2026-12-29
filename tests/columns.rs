//! `column_undeclared`: a column an installed kit uses and nobody in the game declares stops the build, as it stops the
//! start of the game; whoever declares it (another kit, the project, the core) satisfies it, and an optional use needs
//! nobody. Kits made up here.

use gripforge_compiler::core::check;
use serde_json::{json, Value as Json};

fn kit(id: &str, schema: Json) -> Json {
    json!({ "schema": "gripforge.kit-api/1", "id": id, "version": "1.0.0", "requires": [], "dependencies": [], "gameSchema": schema })
}

/// The kits of the tests: a body that uses three columns, two kits that declare the first.
fn kits() -> Json {
    let moves = json!({ "columns": [{ "name": "drive.move@1", "type": "f64x3" }] });
    json!([
        kit(
            "test.body",
            json!({ "uses": { "columns": {
            "drive.move@1": "r", "drive.extra@1": "r?", "core.rotation@1": "rw", "*": "r?"
        } } })
        ),
        kit("test.pilot", moves.clone()),
        kit("test.replay", moves),
    ])
}

/// The `column_undeclared` issues of a project with these kits installed and these `extra` keys.
fn said(installed: &[&str], extra: Json, lenient: bool) -> Vec<Json> {
    let mut project = json!({ "schema": "gripforge.project/1", "id": "test", "name": "Test",
        "installed": installed.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(),
        "data": { "scenes": [] } });
    for (k, v) in extra.as_object().unwrap() {
        project[k] = v.clone();
    }
    check(&json!({ "project": project, "kits": kits(), "lenient": lenient }))
        .0
        .into_iter()
        .filter(|i| i["code"] == "column_undeclared")
        .collect()
}

#[test]
fn a_column_nobody_declares_is_said_with_the_kit_and_who_declares_it() {
    for lenient in [false, true] {
        let issues = said(&["test.body"], json!({}), lenient);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0]["level"], "error");
        let message = issues[0]["message"].as_str().unwrap();
        assert!(
            message.contains("test.body uses the column drive.move@1"),
            "{message}"
        );
        assert_eq!(
            issues[0]["fix"],
            "add test.pilot or test.replay to installed"
        );
    }
}

#[test]
fn a_kit_or_the_project_that_declares_it_is_enough() {
    assert!(said(&["test.body", "test.pilot"], json!({}), false).is_empty());
    assert!(said(&["test.replay", "test.body"], json!({}), false).is_empty());
    let own = json!({ "columns": [{ "name": "drive.move@1", "type": "f64x3" }] });
    assert!(said(&["test.body"], own, false).is_empty());
    // Another version is another column.
    let other = json!({ "columns": [{ "name": "drive.move@2", "type": "f64x3" }] });
    assert_eq!(said(&["test.body"], other, false).len(), 1);
}
