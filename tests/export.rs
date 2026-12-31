//! `gripforge-build export` and `export --check` (src/export): a small project put on a made-up SDK (the kits of the
//! example room, a few bytes for each built file), read back by the check; what an export refuses; and archives made to
//! harm, each refused for its own reason. No real player here: an export is played where a real SDK is.
//!
//!   cargo test --test export

use gripforge_compiler::export::check::{check, Checked};
use gripforge_compiler::export::zip::{self, Limits};
use gripforge_compiler::export::{export, ExportOptions, ExportResult};
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const KITS: &[&str] = &[
    "game.engine",
    "core.scene",
    "core.render",
    "core.light",
    "core.camera",
    "dev.builder",
];
const GLB: &[u8] = b"glTF\x02\0\0\0model";
const WASM: &[u8] = b"\0asm\x01\0\0\0";
type Files = BTreeMap<String, Vec<u8>>;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gfc-export-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let f = root.join(path);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, bytes).unwrap();
}

fn put_json(root: &Path, path: &str, v: &Json) {
    put(root, path, v.to_string());
}

/// An SDK with what an export reads, each built file a few bytes.
fn sdk(root: &Path) -> PathBuf {
    let sdk = root.join("sdk");
    let room = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room/kits");
    let modules = "target/base-room-web";
    let mut kits = json!({});
    for id in KITS {
        let folder = id.replace('.', "_");
        let api = std::fs::read(room.join(&folder).join("kit.api.json")).unwrap();
        put(&sdk, &format!("kits/{folder}/kit.api.json"), &api);
        let version = serde_json::from_slice::<Json>(&api).unwrap()["version"].clone();
        put(&sdk, &format!("{modules}/kit.{id}.wasm"), WASM);
        put(&sdk, &format!("{modules}/kit.{id}.shared.wasm"), WASM);
        put(&sdk, &format!("{modules}/kit.{id}.api.json"), "{}");
        kits[*id] = json!({ "version": version, "wasm": format!("kit.{id}.wasm"), "api": format!("kit.{id}.api.json"),
            "shared": { "wasm": format!("kit.{id}.shared.wasm") }, "page": "kits/x/page.mjs" });
    }
    for f in ["core.wasm", "format.wasm", "rapier.wasm"] {
        put(&sdk, &format!("{modules}/{f}"), WASM);
    }
    put_json(
        &sdk,
        "sdk.json",
        &json!({ "version": "9.9.9", "commit": "abc", "compiler": { "source": "x@1" } }),
    );
    put_json(
        &sdk,
        &format!("{modules}/kit-modules.json"),
        &json!({ "schema": "gripforge.kit-modules/1", "contract": "c",
        "core": { "wasm": "core.wasm" }, "sceneFormat": { "wasm": "format.wasm" }, "kits": kits, "present": ["core.render", "dev.builder"],
        "ports": [{ "name": "physics.rapier", "port": "physics", "wasm": "rapier.wasm" }], "boots": { "dev.builder": {} } }),
    );
    let player = "player/web/dist/web";
    for f in [
        "player_bg.wasm",
        "player-shared_bg.wasm",
        "webgl2/player_bg.wasm",
        "webgl2/player-shared_bg.wasm",
        "present.core.render.wasm",
        "present.dev.builder.wasm",
    ] {
        put(&sdk, &format!("{player}/{f}"), WASM);
    }
    for f in ["player.mjs", "presenter.html", "player.d.mts"] {
        put(&sdk, &format!("{player}/{f}"), "x");
    }
    put_json(
        &sdk,
        &format!("{player}/renderer-manifest.json"),
        &json!({ "backends": ["webgpu", "webgl2"], "shared": ["webgpu", "webgl2"] }),
    );
    put_json(
        &sdk,
        &format!("{player}/player-package.json"),
        &json!({ "files": { "player.mjs": "1", "player.d.mts": "2" } }),
    );
    put_json(
        &sdk,
        &format!("{player}/present-modules.json"),
        &json!({ "modules": [
        { "kit": "core.render", "wasm": "present.core.render.wasm" }, { "kit": "dev.builder", "wasm": "present.dev.builder.wasm" }] }),
    );
    for f in [
        "index.html",
        "play.mjs",
        "kit-game.engine.mjs",
        "kit-core.audio.mjs",
        "chunk-a.mjs",
        "chunk-b.mjs",
        "chunk-c.mjs",
    ] {
        put(&sdk, &format!("export/page/{f}"), "x");
    }
    put(&sdk, "export/poser/poser.wasm", WASM);
    put_json(
        &sdk,
        "export/base.json",
        &json!({ "schema": "gripforge.export-base/1",
        "page": { "index": "index.html", "script": "play.mjs",
            "scripts": { "play.mjs": ["chunk-a.mjs"], "kit-game.engine.mjs": ["chunk-b.mjs"], "kit-core.audio.mjs": ["chunk-c.mjs"], "chunk-a.mjs": ["play.mjs"] },
            "parts": { "game.engine": "kit-game.engine.mjs", "core.audio": "kit-core.audio.mjs" } },
        "poser": { "id": "scene.poser", "entry": { "version": "0.1.0", "wasm": "poser.wasm" } } }),
    );
    sdk
}

fn project() -> Json {
    let kit = |id: &&str| json!({ "id": id });
    json!({ "id": "small", "name": "Small game", "installed": KITS.iter().map(kit).collect::<Vec<_>>(),
        "meta": { "prompt": "a note of the author", "version": "1.2.0" },
        "data": { "scenes": [{ "id": "one", "role": "level", "nodes": [
            { "name": "Sun", "type": "light", "light": { "kind": "directional" } },
            { "name": "Eye", "type": "camera", "camera": { "current": true } },
            { "name": "Tree", "type": "model", "model": { "asset": "models/tree.glb" } }], "meta": { "help": "a note" } }] } })
}

fn game(root: &Path, p: &Json) -> PathBuf {
    let dir = root.join("game");
    put_json(&dir, "project.gripforge", p);
    put(&dir, "models/tree.glb", GLB);
    put(&dir, "models/unused.glb", GLB);
    put(&dir, "game-plan.json", "{}");
    put(&dir, ".env", "TOKEN=1");
    dir
}

fn run(root: &Path, dir: &Path, out: &str) -> ExportResult {
    run_for(root, dir, out, &[])
}

fn run_for(root: &Path, dir: &Path, out: &str, targets: &[&str]) -> ExportResult {
    export(&ExportOptions {
        targets: targets.iter().map(|t| t.to_string()).collect(),
        project: Some(dir.to_path_buf()),
        out: Some(root.join(out)),
        sdk: Some(root.join("sdk")),
        commit: Some("0123456789".into()),
        ..Default::default()
    })
}

fn codes(r: &ExportResult) -> Vec<&str> {
    r.issues
        .iter()
        .filter(|i| i["level"] == "error")
        .filter_map(|i| i["code"].as_str())
        .collect()
}

fn archive(r: &ExportResult) -> Vec<u8> {
    assert!(r.ok, "{:#?}", r.issues);
    std::fs::read(r.archives[0]["file"].as_str().unwrap()).unwrap()
}

fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(b);
    hash.iter().map(|x| format!("{x:02x}")).collect()
}

/// The files of an archive the reading accepts.
fn unzip(b: &[u8]) -> Files {
    let mut files = Files::new();
    zip::read(b, &Limits::default(), |p, b| {
        files.insert(p.to_string(), b);
    })
    .unwrap();
    files
}

fn checked(b: &[u8]) -> Checked {
    check(b, &Limits::default(), None)
}

fn json_in(files: &Files, path: &str) -> Json {
    serde_json::from_slice(&files[path]).unwrap()
}

#[test]
fn an_export_holds_the_game_and_only_what_it_uses() {
    let root = tmp("whole");
    sdk(&root);
    let dir = game(&root, &project());
    let first = archive(&run(&root, &dir, "a"));
    let files = unzip(&first);
    let c = checked(&first);
    assert!(c.ok, "{:#?}", c.issues);
    // The same project and the same SDK: the same bytes, wherever they are written.
    assert!(first == archive(&run(&root, &dir, "b")));
    let m = json_in(&files, "export.json");
    assert_eq!(m["schema"], "gripforge.export/1");
    assert_eq!(
        m["game"],
        json!({ "id": "small", "name": "Small game", "version": "1.2.0" })
    );
    assert_eq!(
        (&m["target"], &m["entry"], &m["commit"]),
        (
            &json!("web"),
            &json!("web/index.html"),
            &json!("0123456789")
        )
    );
    assert_eq!(m["sdk"]["version"], "9.9.9");
    for f in [
        "game/assets/models/tree.glb",
        "web/index.html",
        "web/play.mjs",
        "web/chunk-a.mjs",
        "web/chunk-b.mjs",
        "kits/game_engine/web/kit.game.engine.wasm",
        "kits/scene_poser/web/poser.wasm",
        "web/player/webgl2/player_bg.wasm",
        "NOTICES.md",
    ] {
        assert!(files.contains_key(f), "{f} is missing");
    }
    let all: Vec<&String> = files.keys().collect();
    for f in [
        "unused",
        "game-plan",
        ".env",
        "dev",
        "core.audio",
        "chunk-c",
        ".d.mts",
    ] {
        assert!(!all.iter().any(|p| p.contains(f)), "{f} is in {all:?}");
    }
    // The player asks for the passport of every model: the project's, or one that says there is none.
    let passport = "game/assets/models/tree.gfmesh.json";
    assert_eq!(json_in(&files, passport), Json::Null);
    put(&dir, "models/tree.gfmesh.json", r#"{"kits":{}}"#);
    let with = unzip(&archive(&run(&root, &dir, "c")));
    assert_eq!(json_in(&with, passport), json!({ "kits": {} }));
    let g = json_in(&files, "game/game.json");
    let text = g.to_string();
    assert!(
        !text.contains("a note"),
        "the notes of the author stay with the author"
    );
    assert!(!text.contains("dev.builder"));
    let order = g["lock"]["order"].as_array().unwrap();
    assert_eq!(order.last().unwrap(), "scene.poser");
    // Lowered for game.engine, and as written for the poser.
    assert!(g["project"]["data"]["scenes"][0].get("nodes").is_none());
    assert_eq!(
        g["project"]["data"]["scene_trees"][0]["nodes"][2]["name"],
        "Tree"
    );
    let play = json_in(&files, "web/play.json");
    assert_eq!(
        play["models"],
        json!({ "models/tree.glb": "../game/assets/models/tree.glb" })
    );
    let kits = json_in(&files, "kits/kit-modules.json");
    assert_eq!(
        kits["kits"]["game.engine"]["page"],
        "web/kit-game.engine.mjs"
    );
    assert!(kits.get("boots").is_none());
}

const SERVER: &str = "server-linux-x86_64";

#[test]
fn an_export_for_a_server_holds_the_game_alone() {
    let root = tmp("server");
    sdk(&root);
    let mut p = project();
    p["data"]["sound"] = json!("sounds/wind.ogg");
    let dir = game(&root, &p);
    put(&dir, "sounds/wind.ogg", b"OggS");
    // A server needs no page: an SDK without its web player serves too.
    std::fs::remove_dir_all(root.join("sdk/player")).unwrap();
    let r = run_for(&root, &dir, "a", &[SERVER]);
    let first = archive(&r);
    assert!(r.archives[0]["file"]
        .as_str()
        .unwrap()
        .ends_with("small-1.2.0-server-linux-x86_64.zip"));
    assert!(first == archive(&run_for(&root, &dir, "b", &[SERVER])));
    let c = checked(&first);
    assert!(c.ok, "{:#?}", c.issues);
    let files = unzip(&first);
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        [
            "NOTICES.md",
            "export.json",
            "game/game.json",
            "game/models/tree.gfmesh.json",
            "game/models/tree.glb",
            "game/present.json"
        ]
    );
    let m = json_in(&files, "export.json");
    assert_eq!(
        (&m["target"], &m["entry"], &m["sdk"]["version"]),
        (&json!(SERVER), &json!("game/game.json"), &json!("9.9.9"))
    );
    assert_eq!(
        json_in(&files, "game/present.json")["models"],
        json!({ "models/tree.glb": "models/tree.glb" })
    );
    let g = json_in(&files, "game/game.json");
    assert_eq!(
        g["lock"]["order"].as_array().unwrap().last().unwrap(),
        "scene.poser"
    );
    // Said each time, and it stops nothing: the players have these rules too.
    let told: Vec<_> = r
        .issues
        .iter()
        .filter(|i| i["code"] == "server_rules_in_client")
        .collect();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["level"], "warning");
}

#[test]
fn both_targets_at_once_or_none() {
    let root = tmp("both");
    sdk(&root);
    let dir = game(&root, &project());
    let r = run_for(&root, &dir, "a", &["web", SERVER, "web"]);
    assert!(r.ok, "{:#?}", r.issues);
    let targets: Vec<_> = r.archives.iter().map(|a| a["target"].clone()).collect();
    assert_eq!(targets, ["web", SERVER]);
    // The one for the players is the one an export for web alone writes.
    assert!(archive(&r) == archive(&run(&root, &dir, "b")));
    let web = run(&root, &dir, "c");
    assert!(!web
        .issues
        .iter()
        .any(|i| i["code"] == "server_rules_in_client"));
    std::fs::remove_file(root.join("sdk/export/page/play.mjs")).unwrap();
    let r = run_for(&root, &dir, "d", &[SERVER, "web"]);
    assert!(!r.ok && r.archives.is_empty() && !root.join("d").exists());
}

#[test]
fn an_archive_that_cannot_be_written_leaves_none() {
    let root = tmp("write-failed");
    sdk(&root);
    let dir = game(&root, &project());
    let list = || -> Vec<String> {
        let mut l: Vec<_> = std::fs::read_dir(root.join("o"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        l.sort();
        l
    };
    // The second one meets a folder: where it goes, then where it is written first.
    for taken in [
        format!("small-1.2.0-{SERVER}.zip"),
        format!("small-1.2.0-{SERVER}.zip.part"),
    ] {
        put(&root, &format!("o/{taken}/mine.txt"), "mine");
        let r = run_for(&root, &dir, "o", &["web", SERVER]);
        assert!(r.archives.is_empty() && codes(&r).contains(&"write_failed"));
        assert_eq!(list(), std::slice::from_ref(&taken));
        assert!(root.join("o").join(&taken).join("mine.txt").is_file());
        std::fs::remove_dir_all(root.join("o").join(taken)).unwrap();
    }
    assert!(run_for(&root, &dir, "o", &["web", SERVER]).ok);
    assert_eq!(list().len(), 2, "nothing is left beside: {:?}", list());
}

#[test]
fn the_folder_of_an_export_removes_nothing_it_did_not_write() {
    let root = tmp("folder");
    sdk(&root);
    let dir = game(&root, &project());
    let run = || {
        export(&ExportOptions {
            project: Some(dir.clone()),
            out: Some(root.join("o")),
            sdk: Some(root.join("sdk")),
            targets: vec!["web".into(), SERVER.into()],
            folder: true,
            ..Default::default()
        })
    };
    // A folder of its owner, where a content is written first or where it goes.
    for taken in ["web.part", &format!("{SERVER}.part"), "web", SERVER] {
        put(&root, &format!("o/{taken}/mine.txt"), "mine");
        let r = run();
        assert!(r.archives.is_empty() && codes(&r).contains(&"write_failed"));
        assert!(root.join("o").join(taken).join("mine.txt").is_file());
        let left = std::fs::read_dir(root.join("o")).unwrap().count();
        assert_eq!(left, 1, "{taken}");
        std::fs::remove_dir_all(root.join("o").join(taken)).unwrap();
    }
    // Twice: the second replaces the folders of the first.
    for _ in 0..2 {
        let r = run();
        assert!(r.ok, "{:#?}", r.issues);
        assert_eq!(std::fs::read_dir(root.join("o")).unwrap().count(), 4);
        assert!(root.join("o").join(SERVER).join("export.json").is_file());
    }
}

#[cfg(unix)]
#[test]
fn an_export_stopped_half_way_says_what_it_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let root = tmp("half-way");
    sdk(&root);
    let dir = game(&root, &project());
    let web = root.join("o/web");
    let mode = |m: u32| std::fs::set_permissions(&web, PermissionsExt::from_mode(m)).unwrap();
    put(&root, "o/web/export.json", "{}");
    mode(0o555);
    // The administrator of the machine writes everywhere: nothing to see then.
    if std::fs::write(web.join("probe"), "").is_ok() {
        return;
    }
    let r = export(&ExportOptions {
        project: Some(dir),
        out: Some(root.join("o")),
        sdk: Some(root.join("sdk")),
        targets: vec!["web".into()],
        folder: true,
        ..Default::default()
    });
    mode(0o755);
    assert!(!r.ok && r.archives.is_empty());
    let said = r.issues.last().unwrap()["message"].as_str().unwrap();
    assert!(
        said.contains("Already replaced") && said.contains("small-1.2.0-web.zip"),
        "{said}"
    );
}

#[test]
fn a_server_archive_changed_after_the_export_is_refused() {
    let root = tmp("server-changed");
    sdk(&root);
    let dir = game(&root, &project());
    let good = unzip(&archive(&run_for(&root, &dir, "a", &[SERVER])));
    let codes_of = |change: &dyn Fn(&mut Files)| -> Vec<String> {
        rewritten(&good, change)
            .issues
            .iter()
            .map(|i| i["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(codes_of(&|_| {}).is_empty());
    for path in ["web/index.html", "kits/a/web/a.wasm", "game/ui/a.mjs"] {
        let add = |f: &mut Files| {
            f.insert(path.into(), WASM.to_vec());
        };
        assert!(codes_of(&add).contains(&"type_refused".into()), "{path}");
    }
    let without = |f: &mut Files| {
        f.remove("game/models/tree.glb");
    };
    assert_eq!(codes_of(&without), ["file_missing"]);
    let noted = |f: &mut Files| {
        let mut g = json_in(f, "game/game.json");
        g["project"]["data"]["studio"] = json!({ "idea": "PRIVATE" });
        f.insert("game/game.json".into(), g.to_string().into_bytes());
    };
    assert_eq!(codes_of(&noted), ["private_in_export"]);
}

/// A project an editor worked on: the idea of its author, the plan, the chat, the drafts and the notes of a rule.
fn worked_on() -> Json {
    let mut p = project();
    p["data"]["studio"] = json!({ "idea": "PRIVATE idea", "goal": "PRIVATE goal", "chat": ["PRIVATE chat"],
        "objects": { "Tree": { "rule": "PRIVATE plan" } }, "publication": { "title": "PRIVATE page" },
        "cover": "models/unused.glb", "plan": "game-plan.json" });
    p["data"]["scripts"] = json!([{ "schema": "gripforge.script/1", "id": "rune_a", "on": "scene:one",
        "rune": { "version": 1, "name": "PRIVATE name" }, "meta": { "ai": "PRIVATE note" }, "rules": [] }]);
    p
}

#[test]
fn the_work_of_the_author_is_never_published() {
    let root = tmp("private");
    sdk(&root);
    let dir = game(&root, &worked_on());
    put(
        &dir,
        "game-plan.json",
        r#"{ "request": "PRIVATE request" }"#,
    );
    let source = std::fs::read(dir.join("project.gripforge")).unwrap();
    let r = run(&root, &dir, "o");
    let good = archive(&r);
    let files = unzip(&good);
    let server = archive(&run_for(&root, &dir, "s", &[SERVER]));
    assert!(checked(&server).ok);
    for files in [&files, &unzip(&server)] {
        for (path, b) in files {
            assert!(!String::from_utf8_lossy(b).contains("PRIVATE"), "{path}");
        }
        // What only the notes name stays with them.
        for f in ["unused", "game-plan"] {
            assert!(!files.keys().any(|p| p.contains(f)), "{f}");
        }
    }
    let data = &json_in(&files, "game/game.json")["project"]["data"];
    assert_eq!(data["scripts"][0]["id"], "rune_a", "the rule itself plays");
    assert_eq!(data["scripts"][0]["on"], "scene:one");
    assert!(checked(&good).ok);
    assert_eq!(
        std::fs::read(dir.join("project.gripforge")).unwrap(),
        source,
        "the project keeps its work"
    );
    assert_eq!(
        r.left_out,
        [
            "data.scenes[].meta",
            "data.scripts[].meta",
            "data.scripts[].rune",
            "data.studio",
            "meta"
        ]
    );
}

/// `files` changed, then written as an export writes it, its manifest right: only what it holds is wrong.
fn rewritten(files: &Files, change: &dyn Fn(&mut Files)) -> Checked {
    let mut f = files.clone();
    change(&mut f);
    let mut m = json_in(&f, "export.json");
    f.remove("export.json");
    let list: Vec<Json> = f
        .iter()
        .map(|(p, b)| json!({ "path": p, "size": b.len(), "sha256": sha256(b) }))
        .collect();
    let bytes: usize = f.values().map(Vec::len).sum();
    m["size"] = json!({ "files": list.len(), "bytes": bytes });
    m["files"] = json!(list);
    f.insert("export.json".into(), m.to_string().into_bytes());
    checked(&zip::write(&f).unwrap())
}

#[test]
fn an_archive_that_holds_the_work_of_its_author_is_refused() {
    let root = tmp("private-check");
    sdk(&root);
    let files = unzip(&archive(&run(&root, &game(&root, &project()), "o")));
    let whole = |change: &dyn Fn(&mut Files)| rewritten(&files, change);
    assert!(whole(&|_| {}).ok);
    for (at, place) in [
        ("/project/data/studio", "data.studio"),
        ("/project/meta", "meta"),
        (
            "/project/data/scene_trees/0/nodes/0/meta",
            "data.scenes[].nodes[].meta",
        ),
    ] {
        let c = whole(&|f| {
            let mut g = json_in(f, "game/game.json");
            let (holder, key) = at.rsplit_once('/').unwrap();
            g.pointer_mut(holder).unwrap()[key] = json!({ "idea": "PRIVATE" });
            f.insert("game/game.json".into(), g.to_string().into_bytes());
        });
        assert_eq!(c.issues.len(), 1, "{:#?}", c.issues);
        assert_eq!(c.issues[0]["code"], "private_in_export");
        let said = c.issues[0]["message"].as_str().unwrap();
        assert!(said.contains(&format!("holds {place},")), "{said}");
        assert!(!said.contains("PRIVATE"), "the note itself is never said");
    }
    let c = whole(&|f| {
        f.insert("game/assets/game-plan.json".into(), b"{}".to_vec());
    });
    assert_eq!(c.issues[0]["code"], "type_refused", "{:#?}", c.issues);
}

/// Who carries the files of the project themselves needs every place, the ones of an included project too.
#[test]
fn the_notes_of_an_included_file_are_said() {
    let root = tmp("private-include");
    sdk(&root);
    let mut p = project();
    p.as_object_mut().unwrap().shift_remove("meta");
    p["data"]["scenes"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("meta");
    p["includes"] = json!([{ "file": "part.gripforge" }]);
    let dir = game(&root, &p);
    let part = json!({ "id": "part", "meta": { "prompt": "PRIVATE" }, "data": { "studio": { "idea": "PRIVATE" } } });
    put_json(&dir, "part.gripforge", &part);
    let r = run(&root, &dir, "o");
    let files = unzip(&archive(&r));
    assert!(!String::from_utf8_lossy(&files["game/game.json"]).contains("PRIVATE"));
    assert_eq!(r.left_out, ["data.studio", "meta"]);
}

/// The lines of a small page: a script asks its files by an address the browser reads from the script.
const LOADS: &str =
    r#"const a=await load("./chunk-c.mjs");import('./chunk-a.mjs');fetch(`../kits/x.json`);"#;

#[test]
fn an_sdk_whose_page_names_a_file_it_does_not_give_exports_nothing() {
    let root = tmp("needs");
    let sdk = sdk(&root);
    let dir = game(&root, &project());
    put(&sdk, "export/page/chunk-b.mjs", LOADS);
    let r = run(&root, &dir, "o");
    // chunk-a is there; chunk-c goes with core.audio, which this game may not have, and kits/x.json is nowhere.
    assert!(!r.ok && r.archives.is_empty());
    assert!(
        codes(&r).iter().all(|c| *c == "sdk_incomplete"),
        "{:#?}",
        r.issues
    );
    let said: Vec<&str> = r
        .issues
        .iter()
        .filter_map(|i| i["message"].as_str())
        .collect();
    assert!(
        said.iter()
            .any(|m| m.contains("web/chunk-b.mjs loads kits/x.json")),
        "{said:?}"
    );
    assert!(!said.iter().any(|m| m.contains("chunk-a")), "{said:?}");
}

/// Whatever the file: each one the page loads, taken out with its line of the manifest, is missed.
#[test]
fn an_archive_without_a_file_its_page_loads_is_refused() {
    let root = tmp("needs-check");
    let sdk = sdk(&root);
    let dir = game(&root, &project());
    put(
        &sdk,
        "export/page/play.mjs",
        r#"import"./chunk-a.mjs";go('./kit-game.engine.mjs')"#,
    );
    let files = unzip(&archive(&run(&root, &dir, "o")));
    let whole = |change: &dyn Fn(&mut Files)| rewritten(&files, change);
    let c = whole(&|_| {});
    assert!(c.ok, "{:#?}", c.issues);
    let mut taken = 0;
    for path in files.keys().filter(|p| {
        p.ends_with(".wasm")
            || p.ends_with(".glb")
            || p.ends_with("api.json")
            || (p.starts_with("web/")
                && p.ends_with(".mjs")
                && !p.ends_with("/play.mjs")
                && !p.ends_with("chunk-b.mjs"))
    }) {
        // A model beside a scene is a file of the game: play.json names it.
        let c = whole(&|f| {
            f.remove(path);
        });
        let missed = c
            .issues
            .iter()
            .any(|i| i["code"] == "needed_file_missing" && i["path"] == path.as_str());
        assert!(missed, "{path}: {:#?}", c.issues);
        taken += 1;
    }
    assert!(taken >= 10, "{taken}");
    // A name the script gives to a function, as a part loaded in a Worker does.
    let c = whole(&|f| {
        f.insert(
            "web/chunk-b.mjs".into(),
            b"await load(`./beside.mjs`)".to_vec(),
        );
    });
    assert_eq!(c.issues.len(), 1, "{:#?}", c.issues);
    assert_eq!(
        (&c.issues[0]["code"], &c.issues[0]["path"]),
        (&json!("needed_file_missing"), &json!("web/beside.mjs"))
    );
}

#[test]
fn a_project_that_cannot_be_exported_says_why() {
    let root = tmp("refused");
    sdk(&root);
    let with = |change: &dyn Fn(&mut Json)| {
        let mut p = project();
        change(&mut p);
        game(&root, &p)
    };
    let model = |path: &'static str| {
        move |p: &mut Json| p["data"]["scenes"][0]["nodes"][2]["model"]["asset"] = json!(path)
    };
    let dir = with(&model("models/none.glb"));
    assert_eq!(codes(&run(&root, &dir, "o")), ["asset_missing"]);
    for path in [
        "../outside.glb",
        "/etc/outside.glb",
        "models\\tree.glb",
        "#kits/x.glb",
    ] {
        let dir = game(&root, &{
            let mut p = project();
            p["data"]["note"] = json!({ "icon": path });
            p
        });
        assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"], "{path}");
    }
    let dir = with(&|_| {});
    put(
        &dir,
        "models/tree.glb",
        "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 1\n",
    );
    assert_eq!(codes(&run(&root, &dir, "o")), ["lfs_pointer"]);
    let dir = with(&|p| p["installed"][1]["version"] = json!("77.0.0"));
    assert_eq!(codes(&run(&root, &dir, "o")), ["kit_version"]);
    let dir = with(&|p| {
        p["installed"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "no.kit" }))
    });
    assert!(codes(&run(&root, &dir, "o")).contains(&"kit_unknown"));
    assert!(!root.join("o").exists(), "a refused export writes nothing");
    for (target, code) in [
        ("linux-x86_64", "target_not_ready"),
        ("toaster", "target_unknown"),
    ] {
        let r = export(&ExportOptions {
            project: Some(dir.clone()),
            sdk: Some(root.join("sdk")),
            targets: vec![target.into()],
            ..Default::default()
        });
        assert_eq!(codes(&r), [code]);
    }
    // A secret written in the config of a kit: a warning of a build, never in an archive given to players.
    let api = "sdk/kits/core_light/kit.api.json";
    let mut light: Json = serde_json::from_slice(&std::fs::read(root.join(api)).unwrap()).unwrap();
    light["configSchema"] = json!({ "type": "object", "properties": { "token": { "type": "string", "x-secret": true } } });
    put_json(&root, api, &light);
    let dir = with(&|p| {
        let all = p["installed"].as_array_mut().unwrap();
        all.iter_mut().find(|k| k["id"] == "core.light").unwrap()["config"] =
            json!({ "token": "abc" });
    });
    assert_eq!(codes(&run(&root, &dir, "o")), ["config_secret_inline"]);
    std::fs::remove_file(root.join("sdk/export/base.json")).unwrap();
    assert_eq!(codes(&run(&root, &dir, "o")), ["sdk_incomplete"]);
}

#[cfg(unix)]
#[test]
fn a_link_of_the_project_is_never_followed() {
    let root = tmp("links");
    sdk(&root);
    put(&root, "secret/tree.glb", GLB);
    let dir = game(&root, &project());
    std::fs::remove_file(dir.join("models/tree.glb")).unwrap();
    std::os::unix::fs::symlink(root.join("secret/tree.glb"), dir.join("models/tree.glb")).unwrap();
    assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"]);
    std::fs::remove_dir_all(dir.join("models")).unwrap();
    std::os::unix::fs::symlink(root.join("secret"), dir.join("models")).unwrap();
    assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"]);
    // Its own .build/, a link: nothing is written through it.
    let dir = game(&root, &project());
    std::fs::create_dir_all(root.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(root.join("elsewhere"), dir.join(".build")).unwrap();
    let r = export(&ExportOptions {
        project: Some(dir.clone()),
        sdk: Some(root.join("sdk")),
        ..Default::default()
    });
    assert_eq!(codes(&r), ["path_refused"]);
    assert!(!root.join("elsewhere/export").exists());
}

/// A key written twice would export what its author did not read: refused, as by a build.
#[test]
fn a_key_written_twice_is_refused() {
    let root = tmp("twice");
    sdk(&root);
    let dir = game(&root, &project());
    let file = dir.join("project.gripforge");
    let text = std::fs::read_to_string(&file).unwrap();
    let twice = text.trim_end().strip_suffix('}').unwrap().to_string() + ", \"id\": \"other\" }";
    std::fs::write(&file, twice).unwrap();
    assert_eq!(codes(&run(&root, &dir, "o")), ["key_duplicate"]);
}

/// A wasm with the section a compiled game code carries.
fn compiled(digest: &[u8]) -> Vec<u8> {
    let name = b"gripforge.sources";
    let mut w = WASM.to_vec();
    w.extend([0, (1 + name.len() + digest.len()) as u8, name.len() as u8]);
    w.extend(name);
    w.extend(digest);
    w
}

/// The receipt `check-compiled --module` writes beside an accepted module (tests/compiled.rs has the real one).
fn receipt(folder: &Path) {
    use sha2::{Digest, Sha256};
    let sum = |f: &str| {
        let hash = Sha256::digest(std::fs::read(folder.join(f)).unwrap());
        hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let module =
        json!({ "kit-modules.json": sum("kit-modules.json"), "game.wasm": sum("game.wasm") });
    put_json(
        folder,
        "compiled-check.json",
        &json!({ "ok": true, "module": module }),
    );
}

#[test]
fn a_project_with_its_own_rust_needs_its_compiled_module() {
    let root = tmp("code");
    sdk(&root);
    let mut p = project();
    p["sources"] = json!(["code/rules.rs"]);
    let dir = game(&root, &p);
    let source =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/game-code/rules.rs"))
            .unwrap();
    put(&dir, "code/rules.rs", &source);
    assert_eq!(codes(&run(&root, &dir, "o")), ["game_main_missing"]);
    let server = run_for(&root, &dir, "o", &[SERVER]);
    assert_eq!(codes(&server), ["target_not_ready"]);
    let module = |digest: &[u8]| {
        put(&root, "built/game.wasm", compiled(digest));
        put_json(
            &root,
            "built/kit-modules.json",
            &json!({ "kits": { "game.main": { "version": "0.1.0", "wasm": "game.wasm" } } }),
        );
        receipt(&root.join("built"));
    };
    let given = || {
        export(&ExportOptions {
            project: Some(dir.clone()),
            out: Some(root.join("o")),
            sdk: Some(root.join("sdk")),
            game_module: Some(root.join("built")),
            ..Default::default()
        })
    };
    let right = gripforge_compiler::sources_digest::digest(&[("code/rules.rs", &source)]);
    #[cfg(unix)]
    {
        // The module or its manifest, brought by the project as a link to a file of the machine: never read.
        module(&right);
        const FILES: [&str; 3] = ["kit-modules.json", "game.wasm", "compiled-check.json"];
        for linked in FILES {
            let web = dir.join(".build/dev/web");
            let _ = std::fs::remove_dir_all(&web);
            std::fs::create_dir_all(&web).unwrap();
            for f in FILES {
                let from = root.join("built").join(f);
                if f == linked {
                    std::os::unix::fs::symlink(from, web.join(f)).unwrap();
                } else {
                    std::fs::copy(from, web.join(f)).unwrap();
                }
            }
            assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"], "{linked}");
        }
        std::fs::remove_dir_all(dir.join(".build")).unwrap();
    }
    module(b"fnv1a64:0000000000000000");
    assert_eq!(codes(&given()), ["game_main_stale"]);
    module(&gripforge_compiler::sources_digest::digest(&[(
        "code/rules.rs",
        &source,
    )]));
    // Nothing says what rustc read to make it, or that was said of another module: not taken.
    put(
        &root,
        "built/game.wasm",
        [compiled(&right), vec![0, 1, 0]].concat(),
    );
    assert_eq!(codes(&given()), ["game_main_unchecked"]);
    std::fs::remove_file(root.join("built/compiled-check.json")).unwrap();
    assert_eq!(codes(&given()), ["game_main_unchecked"]);
    module(&right);
    let zip = archive(&given());
    let files = unzip(&zip);
    assert!(checked(&zip).ok);
    let order = json_in(&files, "game/game.json")["lock"]["order"].clone();
    let order: Vec<&str> = order
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Json::as_str)
        .collect();
    assert_eq!(order[order.len() - 2..], ["scene.poser", "game.main"]);
    assert!(files.contains_key("kits/game_main/web/game.wasm"));
    assert!(
        !files.keys().any(|f| f.ends_with(".rs")),
        "the code of the game is not published"
    );
}

// ---- archives made to harm

/// A file of a zip written by hand: what it says of itself may lie, and it may carry what no export has.
#[derive(Clone)]
struct Raw<'a> {
    name: &'a [u8],
    data: &'a [u8],
    size: u32,
    crc: u32,
    mode: u32,
    flags: u16,
    method: u16,
    /// Extra fields: before the content, in the directory.
    extra: [Vec<u8>; 2],
    /// Absent of the directory.
    hidden: bool,
}

fn raw<'a>(name: &'a str, data: &'a [u8]) -> Raw<'a> {
    Raw {
        name: name.as_bytes(),
        data,
        size: data.len() as u32,
        crc: crc(data),
        mode: 0o100_644,
        flags: 1 << 11,
        method: 0,
        extra: Default::default(),
        hidden: false,
    }
}

fn crc(b: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(b);
    c.sum()
}

/// `before`: the bytes before the first file; `comment`: after the end.
fn raw_zip_in(entries: &[Raw], before: &[u8], comment: &[u8]) -> Vec<u8> {
    let (mut out, mut dir) = (before.to_vec(), Vec::new());
    for e in entries {
        let at = out.len() as u32;
        let mut c = Vec::new();
        for v in [20, e.flags, e.method, 0, 33] {
            c.extend(v.to_le_bytes());
        }
        for v in [e.crc, e.data.len() as u32, e.size] {
            c.extend(v.to_le_bytes());
        }
        c.extend((e.name.len() as u16).to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&c);
        out.extend((e.extra[0].len() as u16).to_le_bytes());
        for part in [e.name, &e.extra[0], e.data] {
            out.extend(part);
        }
        if e.hidden {
            continue;
        }
        dir.extend(b"PK\x01\x02\x14\x03");
        dir.extend(&c);
        dir.extend((e.extra[1].len() as u16).to_le_bytes());
        dir.extend([0; 6]);
        dir.extend((e.mode << 16).to_le_bytes());
        dir.extend(at.to_le_bytes());
        dir.extend(e.name);
        dir.extend(&e.extra[1]);
    }
    let at = out.len() as u32;
    let count = entries.iter().filter(|e| !e.hidden).count() as u16;
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend(count.to_le_bytes());
    }
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend((comment.len() as u16).to_le_bytes());
    out.extend(comment);
    out
}

fn raw_zip(entries: &[Raw]) -> Vec<u8> {
    raw_zip_in(entries, b"", b"")
}

fn refusals(b: &[u8]) -> Vec<String> {
    let c = checked(b);
    assert!(!c.ok);
    c.issues
        .iter()
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_hostile_zip_is_refused_before_anything_is_unpacked() {
    for name in [
        "../up.json",
        "/abs.json",
        "a/../../b.json",
        "a\\b.json",
        "C:/x.json",
        "a//b.json",
        "./a.json",
        "game/nul.json",
        "game/COM1.json",
        "a/b.",
        "a/b ",
        "game/a\nb.json",
        "game/a%2e.json",
        "",
    ] {
        assert_eq!(
            refusals(&raw_zip(&[raw(name, b"{}")])),
            ["path_invalid"],
            "{name:?}"
        );
    }
    let bytes = Raw {
        name: b"game/\xff.json",
        ..raw("", b"{}")
    };
    assert_eq!(refusals(&raw_zip(&[bytes])), ["path_invalid"]);
    for (a, b) in [
        ("game/A.json", "game/a.json"),
        ("game/a.json", "game/a.json"),
        ("game/É.json", "game/é.json"),
        // One file on macOS: composed and decomposed, the long s.
        ("game/\u{e9}.json", "game/e\u{301}.json"),
        ("game/s.json", "game/\u{17f}.json"),
        ("game/a", "game/a/b.json"),
        ("game/A/b.json", "game/a"),
    ] {
        assert_eq!(
            refusals(&raw_zip(&[raw(a, b"1"), raw(b, b"1")])),
            ["duplicate"],
            "{a} {b}"
        );
    }
    assert_eq!(
        refusals(b"not a zip at all, by far too short or not"),
        ["zip_invalid"]
    );
}

/// What programs read differently in one zip: whatever is not exactly what an export writes is refused.
#[test]
fn a_zip_that_could_be_read_in_two_ways_is_refused() {
    let one = raw("game/a.json", b"{}");
    let good = raw_zip(std::slice::from_ref(&one));
    // The one form: what the reading of these bytes accepts, so that each refusal below is about its own change.
    zip::read(good.as_slice(), &Limits::default(), |_, _| {}).unwrap();
    // The field 0x7075 gives a file another name to the programs that read it.
    let other_name = {
        let name = b"web/index.html";
        let mut f = vec![0x75, 0x70, name.len() as u8 + 5, 0, 1];
        f.extend(crc(one.name).to_le_bytes());
        f.extend(name);
        f
    };
    let changed = |change: &dyn Fn(&mut Raw)| {
        let mut e = one.clone();
        change(&mut e);
        raw_zip(&[e])
    };
    let hidden = Raw {
        hidden: true,
        ..raw("web/evil.html", b"<p>")
    };
    // A second whole directory in the comment of the first.
    let second = raw_zip_in(&[raw("web/evil.html", b"<p>")], &good, b"");
    let cases: [(&str, Vec<u8>); 14] = [
        (
            "extra before the content",
            changed(&|e| e.extra[0] = other_name.clone()),
        ),
        (
            "extra in the directory",
            changed(&|e| e.extra[1] = other_name.clone()),
        ),
        (
            "a file absent of the directory",
            raw_zip(&[one.clone(), hidden.clone()]),
        ),
        ("the same, first", raw_zip(&[hidden, one.clone()])),
        (
            "a comment",
            raw_zip_in(std::slice::from_ref(&one), b"", b"note"),
        ),
        (
            "a second directory in the comment",
            raw_zip_in(std::slice::from_ref(&one), b"", &second[good.len()..]),
        ),
        (
            "a program before it",
            raw_zip_in(std::slice::from_ref(&one), b"MZ program", b""),
        ),
        ("bytes after it", [good.as_slice(), b"x"].concat()),
        ("cut", good[..good.len() - 4].to_vec()),
        ("a link", changed(&|e| e.mode = 0o120_777)),
        ("encrypted", changed(&|e| e.flags |= 1)),
        ("sizes after the content", changed(&|e| e.flags |= 8)),
        ("a name that is not said UTF-8", changed(&|e| e.flags = 0)),
        ("another compression", changed(&|e| e.method = 12)),
    ];
    for (what, zip) in cases {
        assert_eq!(refusals(&zip), ["zip_invalid"], "{what}");
    }
}

#[test]
fn a_bomb_is_refused() {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut e, &vec![0; 8 << 20]).unwrap();
    let packed = e.finish().unwrap();
    let bomb = |size| Raw {
        method: 8,
        size,
        crc: crc(&vec![0; 8 << 20]),
        ..raw("game/zero.bin", &packed)
    };
    assert_eq!(refusals(&raw_zip(&[bomb(8 << 20)])), ["bomb"]);
    // It says it is small: unpacking stops at what it says.
    assert_eq!(refusals(&raw_zip(&[bomb(100)])), ["bomb"]);
    // Bytes behind the end of the content, that another program could read.
    let more = [packed.as_slice(), b"more"].concat();
    let behind = Raw {
        method: 8,
        size: 8 << 20,
        ..raw("game/zero.bin", &more)
    };
    let wide = Limits {
        ratio: 5000,
        ..Default::default()
    };
    let code = |b: &[u8]| check(b, &wide, None).issues[0]["code"].clone();
    assert_eq!(code(&raw_zip(&[bomb(8 << 20)])), "manifest_missing");
    assert_eq!(code(&raw_zip(&[behind])), "bomb");
    // Many small files that each pass: stopped on their sum, and never more than one in memory.
    let names: Vec<String> = (0..200).map(|i| format!("game/{i:03}.bin")).collect();
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut e, &vec![0; 1 << 20]).unwrap();
    let mega = e.finish().unwrap();
    let many: Vec<Raw> = names
        .iter()
        .map(|n| Raw {
            method: 8,
            size: 1 << 20,
            crc: crc(&vec![0; 1 << 20]),
            ..raw(n, &mega)
        })
        .collect();
    assert_eq!(refusals(&raw_zip(&many)), ["bomb"]);
    let small = Limits {
        files: 1,
        file_bytes: 4,
        total_bytes: 6,
        ratio: 200,
    };
    let codes = |entries: &[Raw]| {
        check(raw_zip(entries).as_slice(), &small, None)
            .issues
            .iter()
            .map(|i| i["code"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        codes(&[raw("game/a.json", b"123"), raw("game/b.json", b"1")]),
        ["too_many_files"]
    );
    assert_eq!(codes(&[raw("game/a.json", b"12345")]), ["too_large"]);
}

#[test]
fn an_archive_that_is_not_what_its_manifest_says_is_refused() {
    let root = tmp("changed");
    sdk(&root);
    let good = archive(&run(&root, &game(&root, &project()), "o"));
    let files = unzip(&good);
    let changed = |change: &dyn Fn(&mut Files)| {
        let mut f = files.clone();
        change(&mut f);
        refusals(&zip::write(&f).unwrap())
    };
    let tree = "game/assets/models/tree.glb";
    let has = |codes: Vec<String>, code: &str| {
        assert!(codes.iter().any(|c| c == code), "{code} not in {codes:?}")
    };
    has(
        changed(&|f| {
            f.insert(tree.into(), b"glTF\x02\0\0\0other".to_vec());
        }),
        "hash_differs",
    );
    has(
        changed(&|f| {
            f.insert(tree.into(), b"glTF longer than it was".to_vec());
        }),
        "size_differs",
    );
    has(
        changed(&|f| {
            f.remove(tree);
        }),
        "file_missing",
    );
    has(
        changed(&|f| {
            f.insert("game/assets/more.json".into(), b"{}".to_vec());
        }),
        "file_not_listed",
    );
    has(
        changed(&|f| {
            f.remove("export.json");
        }),
        "manifest_missing",
    );
    has(
        changed(&|f| {
            f.remove("web/index.html");
        }),
        "entry_missing",
    );
    for (path, bytes) in [
        ("game/run.exe", b"MZ".as_slice()),
        ("web/other.html", b"<p>"),
        ("web/a.php", b"x"),
        ("bin/x.json", b"{}"),
        ("top.json", b"{}"),
        ("game/a.png", b"<script>"),
        ("game/a.json", b"\x7fELF"),
        ("game/a.svg", b"<svg><SCRIPT>1</SCRIPT></svg>"),
        ("game/a.gltf", b"version https://git-lfs.github.com/spec/v1"),
    ] {
        has(
            changed(&|f| {
                f.insert(path.into(), bytes.to_vec());
            }),
            "type_refused",
        );
    }
    let manifest = |change: &dyn Fn(&mut Json)| {
        changed(&|f| {
            let mut m = json_in(f, "export.json");
            change(&mut m);
            f.insert("export.json".into(), m.to_string().into_bytes());
        })
    };
    assert_eq!(
        manifest(&|m| m["schema"] = json!("other/1")),
        ["manifest_invalid"]
    );
    assert_eq!(
        manifest(&|m| m["game"]["name"] = json!("")),
        ["manifest_invalid"]
    );
    assert_eq!(
        manifest(&|m| m["game"]["id"] = json!("another")),
        ["manifest_invalid"]
    );
    assert_eq!(
        manifest(&|m| m["target"] = json!("macos-arm64")),
        ["target_not_ready"]
    );
    assert_eq!(
        manifest(&|m| m["kits"][0]["id"] = json!("no.kit")),
        ["manifest_invalid"]
    );
    // A development kit put back by hand.
    has(
        changed(&|f| {
            let mut k = json_in(f, "kits/kit-modules.json");
            k["kits"]["dev.builder"] = json!({});
            f.insert("kits/kit-modules.json".into(), k.to_string().into_bytes());
        }),
        "dev_in_export",
    );
}

/// Against the SDK it was made with, the files that are not that SDK's are named; without it, the check only says that the
/// archive is whole.
#[test]
fn the_page_the_player_and_the_kits_are_compared_with_the_sdk() {
    let root = tmp("twin");
    let sdk = sdk(&root);
    let good = archive(&run(&root, &game(&root, &project()), "o"));
    let against = |b: &[u8]| check(b, &Limits::default(), Some(&sdk));
    let c = against(&good);
    assert!(c.ok, "{:#?}", c.issues);
    assert_eq!(
        c.sdk.unwrap(),
        json!({ "version": "9.9.9", "commit": "abc", "differs": [] })
    );
    let files = unzip(&good);
    for (path, bytes) in [
        ("web/index.html", b"another page".as_slice()),
        ("web/play.mjs", b"y"),
        ("web/more.mjs", b"x"),
        ("web/player/presenter.html", b"y"),
        ("web/player/renderer-manifest.json", b"{}"),
        ("web/player/webgl2/player_bg.wasm", b"\0asm\x01\0\0\0more"),
        (
            "kits/game_engine/web/kit.game.engine.wasm",
            b"\0asm\x01\0\0\0more",
        ),
        ("kits/tool/tool.mjs", b"x"),
    ] {
        let mut f = files.clone();
        f.insert(path.into(), bytes.to_vec());
        // Its manifest made again: whole, and not the one of the SDK.
        let mut m = json_in(&f, "export.json");
        f.remove("export.json");
        let total: usize = f.values().map(Vec::len).sum();
        m["size"] = json!({ "files": f.len(), "bytes": total });
        m["files"] = f
            .iter()
            .map(|(p, b)| json!({ "path": p, "size": b.len(), "sha256": sha256(b) }))
            .collect();
        f.insert("export.json".into(), m.to_string().into_bytes());
        let zip = zip::write(&f).unwrap();
        assert!(checked(&zip).ok, "{path}: {:#?}", checked(&zip).issues);
        let c = against(&zip);
        assert_eq!(c.sdk.unwrap()["differs"], json!([path]));
        assert_eq!(c.issues[0]["code"], "sdk_differs");
    }
    // An address that leads out of the export: refused with no SDK given.
    let play = |at: &str, v: Json| {
        let mut j = json_in(&files, "web/play.json");
        j[at] = v;
        ("web/play.json", j)
    };
    let mut kits = json_in(&files, "kits/kit-modules.json");
    kits["kits"]["game.engine"]["page"] = json!("https://evil.test/page.mjs");
    for (path, j) in [
        play("player", json!("https://evil.test/player/")),
        play("kitModules", json!("//evil.test/kits.json")),
        play("models", json!({ "a": "../game/assets/../../x.glb" })),
        ("kits/kit-modules.json", kits),
    ] {
        let mut f = files.clone();
        f.insert(path.into(), j.to_string().into_bytes());
        let c = checked(&zip::write(&f).unwrap());
        let said = json!([path, "file_invalid"]);
        assert!(
            c.issues
                .iter()
                .any(|i| json!([i["path"], i["code"]]) == said),
            "{:#?}",
            c.issues
        );
    }
    put_json(
        &root,
        "sdk/sdk.json",
        &json!({ "version": "9.9.8", "commit": "abc" }),
    );
    let c = against(&good);
    assert_eq!((c.ok, &c.issues[0]["code"]), (false, &json!("sdk_other")));
}

/// The builds for a memory shared between threads: only when they are asked.
#[test]
fn the_shared_memory_is_left_out_unless_asked() {
    let root = tmp("shared");
    sdk(&root);
    let dir = game(&root, &project());
    let made = |shared_memory| {
        let r = export(&ExportOptions {
            project: Some(dir.clone()),
            out: Some(root.join("o")),
            sdk: Some(root.join("sdk")),
            shared_memory,
            ..Default::default()
        });
        let c = check(
            archive(&r).as_slice(),
            &Limits::default(),
            Some(&root.join("sdk")),
        );
        assert!(c.ok, "{:#?}", c.issues);
        unzip(&archive(&r))
    };
    let renderers = "web/player/renderer-manifest.json";
    for (asked, files) in [(false, made(false)), (true, made(true))] {
        assert_eq!(files.keys().any(|f| f.contains("shared")), asked);
        let kits = json_in(&files, "kits/kit-modules.json");
        assert_eq!(kits["kits"]["game.engine"].get("shared").is_some(), asked);
        assert_eq!(json_in(&files, renderers).get("shared").is_some(), asked);
    }
}

/// How dev.builder places the lights and the cameras of the game being made is how the poser places them in the export.
#[test]
fn the_posing_options_of_the_project_go_with_the_game() {
    use gripforge_scene_format::code::Options;
    let root = tmp("posing");
    sdk(&root);
    for config in [json!({ "lights": false, "lookAhead": 4.5 }), json!({})] {
        let mut p = project();
        // A light nobody places is refused: none here.
        p["data"]["scenes"][0]["nodes"]
            .as_array_mut()
            .unwrap()
            .remove(0);
        let all = p["installed"].as_array_mut().unwrap();
        all.iter_mut().find(|k| k["id"] == "dev.builder").unwrap()["config"] = config;
        let g = json_in(
            &unzip(&archive(&run(&root, &game(&root, &p), "o"))),
            "game/game.json",
        );
        let installed = g["project"]["installed"].as_array().unwrap();
        let poser = installed.iter().find(|k| k["id"] == "scene.poser").unwrap();
        let as_dev = json!({ "installed": [{ "id": "dev.builder", "config": poser["config"] }] });
        let (made, tried) = (Options::of(&as_dev), Options::of(&p));
        assert_eq!(
            (made.lights, made.cameras, made.look_ahead),
            (tried.lights, tried.cameras, tried.look_ahead)
        );
    }
}

#[test]
fn the_command_line() {
    let run = |argv: &[&str]| {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        let (mut out, mut err) = (String::new(), String::new());
        let code = gripforge_compiler::cli::main(&argv, &mut |s| out.push_str(s), &mut |s| {
            err.push_str(s)
        });
        (code, out, err)
    };
    let root = tmp("cli");
    sdk(&root);
    let dir = game(&root, &project());
    let at = |p: &str| root.join(p).to_string_lossy().into_owned();
    let (code, out, _) = run(&[
        "export",
        &dir.to_string_lossy(),
        "--sdk",
        &at("sdk"),
        "--out",
        &at("o"),
        "--folder",
        "--json",
    ]);
    assert_eq!(code, 0, "{out}");
    let file = at("o/small-1.2.0-web.zip");
    assert!(root.join("o/web/export.json").is_file());
    let (code, out, _) = run(&["export", "--check", &file, "--sdk", &at("sdk"), "--json"]);
    let said: Json = serde_json::from_str(&out).unwrap();
    assert_eq!((code, &said["proves"]), (0, &json!("integrity")), "{out}");
    assert!(said["note"]
        .as_str()
        .unwrap()
        .contains("not enough to publish"));
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(said["sha256"], json!(sha256(&bytes)));
    let (code, _, err) = run(&["export", "--check", &file]);
    assert!(code == 0 && err.contains("does not say who made"), "{err}");
    assert_eq!(run(&["export", "--check", &at("sdk/sdk.json")]).0, 1);
    assert_eq!(run(&["export", "--check", &at("none.zip")]).0, 1);
    for wrong in [
        &["export", "--what"][..],
        &["export", "a", "b"],
        &["export", "--commit", "main"],
        &["export", "a", "--check", "b"],
        &["export", "--out"],
    ] {
        assert_eq!(run(wrong).0, 2, "{wrong:?}");
    }
    // A folder that is no export is never replaced.
    put(&root, "mine/web/kept.txt", "kept");
    let (code, _, err) = run(&[
        "export",
        &dir.to_string_lossy(),
        "--sdk",
        &at("sdk"),
        "--out",
        &at("mine"),
        "--folder",
    ]);
    assert_eq!(code, 1, "{err}");
    assert!(root.join("mine/web/kept.txt").is_file());
}

/// The accessors of the kits, that a check reads and an export does not.
fn accessors(sdk: &Path) {
    let room = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room/kits");
    for id in KITS {
        let at = format!("{}/access/rust", id.replace('.', "_"));
        let mut left = vec![PathBuf::from(at)];
        while let Some(p) = left.pop() {
            if room.join(&p).is_dir() {
                let all = std::fs::read_dir(room.join(&p)).unwrap();
                left.extend(all.map(|e| p.join(e.unwrap().file_name())));
            } else if room.join(&p).is_file() {
                put(
                    &sdk.join("kits"),
                    p.to_str().unwrap(),
                    std::fs::read(room.join(&p)).unwrap(),
                );
            }
        }
    }
}

/// The shared files of the made-up SDK: a model with its passport, one without, a sound, and what must be refused.
fn shared(sdk: &Path) {
    accessors(sdk);
    // A kit that finds a model by the name its config gives.
    let api = "kits/core_camera/kit.api.json";
    let mut camera: Json = serde_json::from_slice(&std::fs::read(sdk.join(api)).unwrap()).unwrap();
    camera["configSchema"] =
        json!({ "type": "object", "properties": { "layers": { "type": "array" } } });
    // It also stands for the one that gives a node its collisions.
    camera["expose"].as_array_mut().unwrap().push(
        json!({ "id": "core.camera.collision", "for": ["scene"], "at": "node", "nodeType": "collision", "nodeTypes": ["collision"],
            "props": { "shape": { "type": "string" }, "asset": { "type": "string" } },
            "create": "core.camera.elementCreate", "remove": "core.camera.elementRemove" }),
    );
    put_json(sdk, api, &camera);
    for folder in ["characters/mannequin", "sounds", "decor"] {
        let at = format!("shared/{folder}");
        put(
            sdk,
            &format!("{at}/LICENSE.txt"),
            format!("licence of {folder}\n"),
        );
        put(
            sdk,
            &format!("{at}/CREDITS.md"),
            format!("made for {folder}\n"),
        );
    }
    put(sdk, "shared/characters/mannequin/mannequin.glb", GLB);
    put(
        sdk,
        "shared/characters/mannequin/mannequin.gfmesh.json",
        r#"{"kits":{}}"#,
    );
    put(sdk, "shared/characters/mannequin/unnamed.glb", GLB);
    put(sdk, "shared/decor/tree/tree.glb", GLB);
    put(sdk, "shared/sounds/step.ogg", b"OggS");
    put(
        sdk,
        "shared/sounds/pointer.ogg",
        "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 1\n",
    );
    put(sdk, "shared/alone/alone.glb", GLB);
    // Half of its terms: the ones of `decor` are not taken for it.
    put(sdk, "shared/decor/half/half.glb", GLB);
    put(sdk, "shared/decor/half/LICENSE.txt", "another licence\n");
    put(sdk, "shared/decor/parts.gltf", "{}");
    put(sdk, "shared/sounds/rules.json", "{}");
    put(sdk, "secret.glb", GLB);
}

/// What `--check` answers with the kits of the made-up SDK, as `sdk check` asks it: the codes of its errors.
fn checked_project(root: &Path, dir: &Path, lenient: bool) -> Vec<String> {
    let r = gripforge_compiler::build::build(&gripforge_compiler::build::BuildOptions {
        project: Some(dir.to_path_buf()),
        kits_path: Some(root.join("sdk/kits")),
        check: true,
        lenient,
        ..Default::default()
    });
    let errors: Vec<String> = r
        .issues
        .iter()
        .filter(|i| i["level"] == "error")
        .map(|i| i["code"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(r.ok, errors.is_empty(), "{:#?}", r.issues);
    errors
}

const MANNEQUIN: &str = "#shared/characters/mannequin/mannequin.glb";

/// The small game with a shared model, named twice, one a kit names in its config too, and a sound.
fn borrower() -> Json {
    let mut p = project();
    let nodes = p["data"]["scenes"][0]["nodes"].as_array_mut().unwrap();
    for name in ["Player", "Guard"] {
        nodes.push(json!({ "name": name, "type": "model", "model": { "asset": MANNEQUIN } }));
    }
    nodes.push(json!({ "name": "Oak", "type": "model", "model": { "asset": "#shared/decor/tree/tree.glb" } }));
    let kits = p["installed"].as_array_mut().unwrap();
    let kit = kits.iter_mut().find(|k| k["id"] == "core.camera").unwrap();
    kit["config"] = json!({ "layers": [{ "slot": "#shared/decor/tree/tree.glb" }] });
    p["data"]["sounds"] =
        json!({ "step": "#shared/sounds/step.ogg", "#shared/sounds/step.ogg": 1 });
    p
}

#[test]
fn a_shared_file_goes_with_the_game_that_names_it() {
    let root = tmp("shared");
    shared(&sdk(&root));
    let dir = game(&root, &borrower());
    assert!(checked_project(&root, &dir, false).is_empty());
    let first = archive(&run(&root, &dir, "a"));
    assert!(checked(&first).ok);
    let files = unzip(&first);
    let taken: Vec<&str> = files
        .keys()
        .filter_map(|p| p.strip_prefix("game/assets/shared/"))
        .collect();
    assert_eq!(
        taken,
        [
            "characters/mannequin/mannequin.gfmesh.json",
            "characters/mannequin/mannequin.glb",
            "decor/tree/tree.gfmesh.json",
            "decor/tree/tree.glb",
            "sounds/step.ogg"
        ]
    );
    let passport = |m: &str| json_in(&files, &format!("game/assets/shared/{m}.gfmesh.json"));
    assert_eq!(
        passport("characters/mannequin/mannequin"),
        json!({ "kits": {} })
    );
    assert_eq!(passport("decor/tree/tree"), Json::Null);
    // The game names its own files: nothing in it leads back to the SDK.
    let g = json_in(&files, "game/game.json");
    assert!(!g.to_string().contains("#shared"), "{g:#}");
    assert_eq!(
        g["project"]["data"]["sounds"],
        json!({ "step": "shared/sounds/step.ogg", "shared/sounds/step.ogg": 1 })
    );
    let play = json_in(&files, "web/play.json");
    assert_eq!(
        play["models"]["shared/characters/mannequin/mannequin.glb"],
        "../game/assets/shared/characters/mannequin/mannequin.glb"
    );
    // The config of a kit and the node it looks for still have the same words.
    let kits = g["project"]["installed"].as_array().unwrap();
    let camera = kits.iter().find(|k| k["id"] == "core.camera").unwrap();
    assert_eq!(
        camera["config"]["layers"][0]["slot"],
        "shared/decor/tree/tree.glb"
    );
    // The licence and the credits, once each.
    let notices = String::from_utf8(files["NOTICES.md"].clone()).unwrap();
    for folder in ["characters/mannequin", "sounds", "decor"] {
        for said in [
            format!("licence of {folder}\n"),
            format!("made for {folder}\n"),
        ] {
            assert_eq!(notices.matches(&said).count(), 1, "{said} in {notices}");
        }
    }
    let server = archive(&run_for(&root, &dir, "s", &[SERVER]));
    assert!(checked(&server).ok);
    assert!(unzip(&server).contains_key("game/shared/characters/mannequin/mannequin.glb"));
    // A game that names nothing of it takes nothing of it.
    let dir = game(&root, &project());
    let files = unzip(&archive(&run(&root, &dir, "c")));
    assert!(!files.keys().any(|p| p.contains("shared")));
    assert!(!String::from_utf8_lossy(&files["NOTICES.md"]).contains("Shared"));
}

#[test]
fn a_collision_drawn_from_a_shared_model_asks_for_the_passport_of_this_model() {
    let root = tmp("shared-collision");
    shared(&sdk(&root));
    let mut p = project();
    let nodes = p["data"]["scenes"][0]["nodes"].as_array_mut().unwrap();
    let mesh = |asset: &str| json!({ "name": "Body", "type": "collision", "collision": { "shape": "mesh", "asset": asset } });
    for (name, asset) in [
        ("Guard", MANNEQUIN),
        ("Other", "#shared/characters/mannequin/unnamed.glb"),
        ("Crate", "library/crate/crate.glb"),
    ] {
        nodes.push(json!({ "name": name, "type": "model", "model": { "asset": asset }, "children": [mesh(asset)] }));
    }
    let dir = game(&root, &p);
    put(&dir, "library/crate/crate.glb", GLB);
    assert_eq!(checked_project(&root, &dir, false), [""; 0]);
    let files = unzip(&archive(&run(&root, &dir, "o")));
    let g = json_in(&files, "game/game.json");
    let data = &g["project"]["data"];
    let nodes = data["scene_trees"][0]["nodes"].as_array().unwrap();
    let archetypes = data["archetypes"].as_array().unwrap();
    // `library/<id>/<file>` is an asset of the project, known by its id: a shared file is never put there, where the
    // physics would take the name of a folder (`characters`) for the one of the model.
    for (name, asset) in [
        ("Guard", "shared/characters/mannequin/mannequin.glb"),
        ("Other", "shared/characters/mannequin/unnamed.glb"),
        ("Crate", "library/crate/crate.glb"),
    ] {
        let node = nodes.iter().find(|n| n["name"] == name).unwrap();
        assert_eq!(node["model"]["asset"], asset);
        assert_eq!(node["children"][0]["collision"]["asset"], asset);
        let id = format!("gfscene_{}", name.to_lowercase());
        let archetype = archetypes.iter().find(|a| a["id"] == id.as_str()).unwrap();
        assert_eq!(archetype["asset"]["slot"], asset);
        let passport = asset.replace(".glb", ".gfmesh.json");
        assert!(
            files.contains_key(&format!("game/assets/{passport}")),
            "{passport}"
        );
    }
}

#[test]
fn the_name_of_a_shared_file_is_never_left_out_without_a_word() {
    let root = tmp("shared-words");
    let sdk = sdk(&root);
    shared(&sdk);
    // As long as the game takes it, passport included, then one more byte.
    let long = |n: usize| {
        let around = "game/assets/shared/decor//.gfmesh.json".len();
        format!(
            "decor/{}/{}.glb",
            "a".repeat(100),
            "b".repeat(240 - around - 100 + n)
        )
    };
    let kept = ["decor/my old tree.glb".to_string(), long(0)];
    for path in kept.iter().chain([&long(1)]) {
        put(&sdk, &format!("shared/{path}"), GLB);
    }
    let mut p = project();
    p["data"]["props"] = json!(kept.each_ref().map(|k| format!("#shared/{k}")));
    let dir = game(&root, &p);
    assert!(checked_project(&root, &dir, false).is_empty());
    let files = unzip(&archive(&run(&root, &dir, "o")));
    for path in &kept {
        assert!(
            files.contains_key(&format!("game/assets/shared/{path}")),
            "{path}"
        );
    }
    p["data"]["props"] = json!([format!("#shared/{}", long(1))]);
    let dir = game(&root, &p);
    assert_eq!(checked_project(&root, &dir, false), ["path_refused"]);
    assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"]);
}

#[test]
fn check_and_export_refuse_the_same_names_of_shared_files() {
    let root = tmp("shared-refused");
    shared(&sdk(&root));
    let note = |name: &str| {
        let mut p = project();
        p["data"]["note"] = json!({ "file": name });
        game(&root, &p)
    };
    for (name, code) in [
        ("#shared/characters/nobody/nobody.glb", "asset_missing"),
        ("#shared/../secret.glb", "path_refused"),
        ("#shared/sounds/../../secret.glb", "path_refused"),
        ("#shared/sounds/./step.ogg", "path_refused"),
        ("#shared//secret.glb", "path_refused"),
        ("#shared/", "path_refused"),
        ("#shared/sounds/rules.json", "path_refused"),
        ("#shared/sounds/pointer.ogg", "lfs_pointer"),
        ("#shared/alone/alone.glb", "shared_unlicensed"),
        ("#shared/decor/half/half.glb", "shared_unlicensed"),
        ("#shared/decor/parts.gltf", "path_refused"),
        ("#Shared/decor/tree/tree.glb", "path_refused"),
        ("./#shared/decor/tree/tree.glb", "path_refused"),
        ("#Shared/decor/my tree.glb", "path_refused"),
        ("#shared\\decor\\tree\\tree.glb", "path_refused"),
    ] {
        let dir = note(name);
        assert_eq!(checked_project(&root, &dir, false), [code], "check {name}");
        assert_eq!(codes(&run(&root, &dir, "o")), [code], "export {name}");
    }
    // A missing file is told and left out when it is asked so, in both.
    let dir = note("#shared/characters/nobody/nobody.glb");
    assert!(checked_project(&root, &dir, true).is_empty());
    let r = export(&ExportOptions {
        project: Some(dir),
        out: Some(root.join("l")),
        sdk: Some(root.join("sdk")),
        lenient: true,
        ..Default::default()
    });
    assert_eq!(
        r.issues
            .iter()
            .filter(|i| i["code"] == "asset_missing")
            .count(),
        1
    );
    archive(&r);
    // The file of the project and the one of the SDK would have the same place.
    let mut p = borrower();
    p["data"]["note"] = json!("shared/sounds/step.ogg");
    let dir = game(&root, &p);
    put(&dir, "shared/sounds/step.ogg", b"OggS mine");
    assert_eq!(checked_project(&root, &dir, false), ["shared_name_taken"]);
    assert_eq!(codes(&run(&root, &dir, "o")), ["shared_name_taken"]);
    // So would one that only differs by its capitals, on some systems.
    p["data"]["note"] = json!("Shared/Sounds/step.ogg");
    let dir = game(&root, &p);
    put(&dir, "Shared/Sounds/step.ogg", b"OggS mine");
    assert_eq!(checked_project(&root, &dir, false), ["shared_name_taken"]);
    assert_eq!(codes(&run(&root, &dir, "o")), ["shared_name_taken"]);
    // What no player gets is not judged: the notes of the author, a kit switched off.
    let mut p = project();
    p["meta"]["idea"] = json!("#shared/characters/nobody/nobody.glb");
    let nodes = p["data"]["scenes"][0]["nodes"].as_array_mut().unwrap();
    nodes.retain(|n| n["type"] != "camera");
    let kits = p["installed"].as_array_mut().unwrap();
    let off = kits.iter_mut().find(|k| k["id"] == "core.camera").unwrap();
    off["enabled"] = json!(false);
    off["config"] = json!({ "layers": [{ "slot": "#shared/characters/nobody/nobody.glb" }] });
    let dir = game(&root, &p);
    assert_eq!(checked_project(&root, &dir, false), [""; 0]);
    archive(&run(&root, &dir, "m"));
}

#[cfg(unix)]
#[test]
fn a_link_among_the_shared_files_is_not_followed() {
    let root = tmp("shared-link");
    let sdk = sdk(&root);
    shared(&sdk);
    std::os::unix::fs::symlink(
        root.join("sdk/secret.glb"),
        sdk.join("shared/decor/way.glb"),
    )
    .unwrap();
    let mut p = project();
    p["data"]["note"] = json!("#shared/decor/way.glb");
    let dir = game(&root, &p);
    assert_eq!(checked_project(&root, &dir, false), ["path_refused"]);
    assert_eq!(codes(&run(&root, &dir, "o")), ["path_refused"]);
}
