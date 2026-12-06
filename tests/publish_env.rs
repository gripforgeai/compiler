//! A built game is a published game: the build writes `access.env = "prod"` in the config of the debugger the project
//! installs (`debug.inspector`, which reads it there: absent means `dev`), always, whatever the project says, the
//! rest of its config kept; a project without the debugger gets nothing. Only the game.json of the build is written
//! so: `--dev` writes no game.json, and what the development mode reads (`--resolve`, the op `resolve`, the common
//! core's `pack_with`) says what the project says.

use gripforge_compiler::build::{build, BuildOptions};
use gripforge_compiler::cli::main as cli;
use gripforge_compiler::core::run;
use gripforge_scene_format::{project::pack_with, Registry};
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

const DEBUGGER: &str = "debug.inspector";

fn room_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room")
}

fn room() -> Json {
    serde_json::from_str(&std::fs::read_to_string(room_dir().join("project.gripforge")).unwrap())
        .unwrap()
}

/// The room that installs the debugger with `config` (none: no `config` key).
fn room_with_debugger(config: Option<Json>) -> Json {
    let mut p = room();
    let mut k = json!({ "id": DEBUGGER });
    if let Some(c) = config {
        k["config"] = c;
    }
    p["installed"].as_array_mut().unwrap().push(k);
    p
}

/// The card of the debugger, as little as a build reads of it.
fn debugger_api() -> Json {
    json!({ "schema": "gripforge.kit-api/1", "id": DEBUGGER, "version": "1.8.0" })
}

/// The kit.api.json of the room's kits, and the debugger's.
fn kits() -> Vec<Json> {
    let mut out = vec![debugger_api()];
    for e in std::fs::read_dir(room_dir().join("kits"))
        .unwrap()
        .flatten()
    {
        if let Ok(t) = std::fs::read_to_string(e.path().join("kit.api.json")) {
            out.push(serde_json::from_str(&t).unwrap());
        }
    }
    out
}

fn req(op: &str, project: &Json) -> Json {
    json!({ "op": op, "project": project, "files": {}, "kits": kits() })
}

/// The entry of the debugger in the `installed` of a project.
fn debugger(project: &Json) -> Option<&Json> {
    project["installed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == DEBUGGER)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

/// A copy of the room on the disk (its kits beside it, the debugger's card and accessor among them) holding `project`.
fn on_disk(project: &Json) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "gfc-publish-env-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&room_dir(), &d);
    let kit = d.join("kits/debug_inspector");
    std::fs::create_dir_all(kit.join("access/rust")).unwrap();
    std::fs::write(kit.join("kit.api.json"), debugger_api().to_string()).unwrap();
    std::fs::write(
        kit.join("access/rust/Cargo.toml"),
        "[package]\nname = \"gripforge-kit-access-debug-inspector\"\nversion = \"1.8.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        d.join("project.gripforge"),
        serde_json::to_string_pretty(project).unwrap(),
    )
    .unwrap();
    d
}

fn read(file: &Path) -> Json {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn a_built_game_says_prod_to_the_debugger_it_installs() {
    let p = run(&req(
        "pack",
        &room_with_debugger(Some(json!({ "toggleKey": "F9" }))),
    ));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(
        debugger(&p["game"]["project"]).unwrap()["config"],
        json!({ "toggleKey": "F9", "access": { "env": "prod" } })
    );
    // Without any config written by the project.
    let p = run(&req("pack", &room_with_debugger(None)));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(
        debugger(&p["game"]["project"]).unwrap()["config"],
        json!({ "access": { "env": "prod" } })
    );
}

#[test]
fn a_built_game_says_prod_whatever_the_project_wrote() {
    let config = json!({ "toggleKey": "F9", "access": { "env": "dev", "roles": ["author"] } });
    let p = run(&req("pack", &room_with_debugger(Some(config))));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(
        debugger(&p["game"]["project"]).unwrap()["config"],
        json!({ "toggleKey": "F9", "access": { "env": "prod", "roles": ["author"] } })
    );
}

#[test]
fn a_built_game_without_the_debugger_gets_nothing() {
    let p = run(&req("pack", &room()));
    assert_eq!(p["ok"], true, "{p}");
    assert!(debugger(&p["game"]["project"]).is_none());
    let text = p["game"].to_string();
    assert!(
        !text.contains(DEBUGGER) && !text.contains("\"env\""),
        "{text}"
    );
}

#[test]
fn the_build_writes_prod_in_game_json_and_leaves_the_project_as_written() {
    let d = on_disk(&room_with_debugger(Some(
        json!({ "access": { "env": "dev" } }),
    )));
    let written = std::fs::read_to_string(d.join("project.gripforge")).unwrap();
    let r = build(&BuildOptions {
        project: Some(d.clone()),
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    let game = read(&d.join(".build/game.json"));
    assert_eq!(
        debugger(&game["project"]).unwrap()["config"]["access"]["env"],
        "prod"
    );
    assert_eq!(
        std::fs::read_to_string(d.join("project.gripforge")).unwrap(),
        written,
        "the creator's file is never written"
    );
}

#[test]
fn the_development_module_writes_no_game_json_and_no_env() {
    let mut p = room_with_debugger(Some(json!({ "toggleKey": "F9" })));
    p["sources"] = json!(["rules.rs"]);
    let d = on_disk(&p);
    std::fs::write(
        d.join("rules.rs"),
        "use gripforge_kit_guest::KitModule;\n\npub struct RoomRules;\n\nimpl KitModule for RoomRules {\n    fn id(&self) -> &'static str {\n        \"game.main\"\n    }\n}\n",
    )
    .unwrap();
    let written = std::fs::read_to_string(d.join("project.gripforge")).unwrap();
    let r = build(&BuildOptions {
        project: Some(d.clone()),
        dev: true,
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    assert!(d.join(".build/dev/game/Cargo.toml").exists());
    assert!(
        !d.join(".build/game.json").exists(),
        "no game.json for the development mode"
    );
    assert_eq!(
        std::fs::read_to_string(d.join("project.gripforge")).unwrap(),
        written
    );
}

#[test]
fn what_the_development_mode_reads_says_what_the_project_says() {
    for config in [
        None,
        Some(json!({ "toggleKey": "F9" })),
        Some(json!({ "access": { "env": "dev" } })),
    ] {
        let project = room_with_debugger(config.clone());
        // The op `resolve` of the core, and `gripforge-build --resolve`.
        let r = run(&req("resolve", &project));
        assert_eq!(
            debugger(&r["project"]).unwrap().get("config"),
            config.as_ref()
        );
        let d = on_disk(&project);
        let mut text = String::new();
        cli(
            &[d.to_string_lossy().into_owned(), "--resolve".into()],
            &mut |s| text.push_str(s),
            &mut |_| {},
        );
        let r: Json = serde_json::from_str(&text).unwrap();
        assert_eq!(
            debugger(&r["project"]).unwrap().get("config"),
            config.as_ref()
        );
        // The packing of the common core, which the development mode of the kits repository calls.
        let mut reg = Registry::base();
        for api in kits() {
            reg.add_kit_api(&api);
        }
        let (game, _) = pack_with(
            &project,
            &|_: &str| None,
            &reg,
            &|_: &str| Some("1.0.0".into()),
            false,
        )
        .unwrap();
        assert_eq!(
            debugger(&game["project"]).unwrap().get("config"),
            config.as_ref()
        );
    }
}
