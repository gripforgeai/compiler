//! gripforge-build reads a file included from the root (`#tests/…`, a root alias of the format) where the kits
//! repository's readers read it: under the folder its package.json `imports` names, never beside the project.

use gripforge_compiler::project::{project_files, project_files_in};
use gripforge_compiler::reach::Reach;
use serde_json::json;

#[test]
fn an_include_from_the_root_is_read_from_the_root_of_the_repository() {
    let base = std::env::temp_dir().join(format!("gf-build-root-alias-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let demo = base.join("kits/a/demo");
    std::fs::create_dir_all(&demo).unwrap();
    std::fs::create_dir_all(base.join("tests/salles/scenes")).unwrap();
    std::fs::write(
        base.join("package.json"),
        r##"{ "imports": { "#tests/*": "./tests/*" } }"##,
    )
    .unwrap();
    let salle = json!({ "id": "salle", "data": { "scenes": [
        { "id": "salle_room", "role": "level", "file": "scenes/room.json" } ] } });
    let room = json!({ "nodes": [{ "name": "Mur", "type": "shape" }] });
    std::fs::write(base.join("tests/salles/banc.gripforge"), salle.to_string()).unwrap();
    std::fs::write(base.join("tests/salles/scenes/room.json"), room.to_string()).unwrap();
    let project = json!({ "id": "demo",
        "includes": [{ "file": "#tests/salles/banc.gripforge", "as": "banc" }] });
    // The root is above the project: only who runs the compiler opens it (`--root`), never the project.
    let e = project_files(&project, &demo).unwrap_err().0;
    assert_eq!(e["code"], "path_refused", "{e}");
    assert_eq!(e["field"], "includes[0].file", "{e}");
    let reach = Reach::with(&demo, std::slice::from_ref(&base)).unwrap();
    let files = project_files_in(&project, &reach, &mut Vec::new()).unwrap();
    assert_eq!(files.get("#tests/salles/banc.gripforge"), Some(&salle));
    assert_eq!(files.get("#tests/salles/scenes/room.json"), Some(&room));
    std::fs::remove_dir_all(&base).unwrap();
}
