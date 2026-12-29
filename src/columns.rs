//! The columns the installed kits use (`gameSchema.uses.columns` of a kit.api.json) are declared by someone in the game:
//! an installed kit (`gameSchema.columns`), the project (`columns`) or the core. The page and the gateways refuse to
//! start a game where one is not (core/gateway-web game-schema-world.mjs, core/gateway game_schema.rs of the kits
//! repository): the build says it earlier, with the kit to install. An optional use (`"r?"`, `"rw?"`) needs nobody.

use serde_json::{json, Value as Json};

/// The columns every game has, declared by the core (`BASE_COLUMNS` of game-schema-world.mjs).
const BASE_COLUMNS: &[&str] = &["core.id@1", "core.position@1", "core.rotation@1"];

/// The names of the columns `declared` lists (`columns` of a project or of a kit's `gameSchema`).
fn names(declared: Option<&Json>) -> impl Iterator<Item = &str> {
    declared
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("name").and_then(Json::as_str))
}

fn id(kit: &Json) -> &str {
    kit.get("id").and_then(Json::as_str).unwrap_or_default()
}

/// One error per column a kit of `loaded` uses and nobody declares; `known`: every kit the build can see, to name the
/// one that would.
pub fn check(project: &Json, loaded: &[Json], known: &[Json]) -> Vec<Json> {
    let mut there: Vec<String> = BASE_COLUMNS.iter().map(|c| c.to_string()).collect();
    there.extend(names(project.get("columns")).map(String::from));
    for kit in loaded {
        there.extend(names(kit.pointer("/gameSchema/columns")).map(String::from));
    }
    let mut out = Vec::new();
    for kit in loaded {
        let uses = kit.pointer("/gameSchema/uses/columns");
        for (column, access) in uses.and_then(Json::as_object).into_iter().flatten() {
            let optional = access.as_str().is_some_and(|a| a.ends_with('?'));
            if optional || column == "*" || there.contains(column) {
                continue;
            }
            let from: Vec<&str> = known
                .iter()
                .filter(|k| names(k.pointer("/gameSchema/columns")).any(|c| c == column))
                .map(id)
                .collect();
            let fix = if from.is_empty() {
                format!("install the kit that declares {column}, or declare it in columns of the project")
            } else {
                format!("add {} to installed", from.join(" or "))
            };
            out.push(json!({ "level": "error", "code": "column_undeclared", "field": "installed",
                "message": format!("{} uses the column {column}, which no installed kit and not the project declare: the game would not start", id(kit)),
                "fix": fix }));
        }
    }
    out
}
