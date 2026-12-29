//! `gripforge-build export` and `export --check` (src/export): a small project put on a made-up SDK (the kits of the
//! example room, a few bytes for each built file), read back by the check; what an export refuses; and archives made to
//! harm, each refused for its own reason. No real player here: an export is played where a real SDK is.
//!
//!   cargo test --test export

use gripforge_compiler::export::check::check;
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
        &json!({ "backends": ["webgpu", "webgl2"] }),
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
    export(&ExportOptions {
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

fn json_in(files: &Files, path: &str) -> Json {
    serde_json::from_slice(&files[path]).unwrap()
}

#[test]
fn an_export_holds_the_game_and_only_what_it_uses() {
    let root = tmp("whole");
    sdk(&root);
    let dir = game(&root, &project());
    let first = archive(&run(&root, &dir, "a"));
    let files = zip::read(&first, &Limits::default()).unwrap();
    let c = check(&first, &Limits::default());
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
    let with = zip::read(&archive(&run(&root, &dir, "c")), &Limits::default()).unwrap();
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
    let module = |digest: &[u8]| {
        put(&root, "built/game.wasm", compiled(digest));
        put_json(
            &root,
            "built/kit-modules.json",
            &json!({ "kits": { "game.main": { "version": "0.1.0", "wasm": "game.wasm" } } }),
        );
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
    module(b"fnv1a64:0000000000000000");
    assert_eq!(codes(&given()), ["game_main_stale"]);
    module(&gripforge_compiler::sources_digest::digest(&[(
        "code/rules.rs",
        &source,
    )]));
    let zip = archive(&given());
    let files = zip::read(&zip, &Limits::default()).unwrap();
    assert!(check(&zip, &Limits::default()).ok);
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

/// One entry of a zip written by hand: every field may lie.
struct Raw<'a> {
    name: &'a [u8],
    data: &'a [u8],
    size: u32,
    mode: u32,
    flags: u16,
    method: u16,
}

fn raw<'a>(name: &'a str, data: &'a [u8]) -> Raw<'a> {
    Raw {
        name: name.as_bytes(),
        data,
        size: data.len() as u32,
        mode: 0o100_644,
        flags: 0,
        method: 0,
    }
}

fn crc(b: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(b);
    c.sum()
}

fn raw_zip(entries: &[Raw], same_place: bool) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for e in entries {
        let at = if same_place { 0 } else { out.len() as u32 };
        let mut c = Vec::new();
        for v in [e.flags, e.method, 0, 33] {
            c.extend(v.to_le_bytes());
        }
        for v in [crc(e.data), e.data.len() as u32, e.size] {
            c.extend(v.to_le_bytes());
        }
        c.extend((e.name.len() as u16).to_le_bytes());
        c.extend([0, 0]);
        out.extend(b"PK\x03\x04\x14\0");
        out.extend(&c);
        out.extend(e.name);
        out.extend(e.data);
        dir.extend(b"PK\x01\x02\x14\x03\x14\0");
        dir.extend(&c);
        dir.extend([0; 6]);
        dir.extend((e.mode << 16).to_le_bytes());
        dir.extend(at.to_le_bytes());
        dir.extend(e.name);
    }
    let at = out.len() as u32;
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend((entries.len() as u16).to_le_bytes());
    }
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn refusals(b: &[u8]) -> Vec<String> {
    let c = check(b, &Limits::default());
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
            refusals(&raw_zip(&[raw(name, b"{}")], false)),
            ["path_invalid"],
            "{name:?}"
        );
    }
    let link = Raw {
        mode: 0o120_777,
        ..raw("game/link.json", b"/etc/passwd")
    };
    assert_eq!(refusals(&raw_zip(&[link], false)), ["link"]);
    let pipe = Raw {
        mode: 0o010_644,
        ..raw("game/pipe.json", b"")
    };
    assert_eq!(refusals(&raw_zip(&[pipe], false)), ["link"]);
    let secret = Raw {
        flags: 1,
        ..raw("game/a.json", b"{}")
    };
    assert_eq!(refusals(&raw_zip(&[secret], false)), ["encrypted"]);
    let other = Raw {
        method: 12,
        ..raw("game/a.json", b"{}")
    };
    assert_eq!(refusals(&raw_zip(&[other], false)), ["zip_unsupported"]);
    let bytes = Raw {
        name: b"game/\xff.json",
        ..raw("", b"{}")
    };
    assert_eq!(refusals(&raw_zip(&[bytes], false)), ["path_invalid"]);
    for (a, b) in [
        ("game/A.json", "game/a.json"),
        ("game/a.json", "game/a.json"),
        ("game/É.json", "game/é.json"),
        ("game/a", "game/a/b.json"),
        ("game/A/b.json", "game/a"),
    ] {
        assert_eq!(
            refusals(&raw_zip(&[raw(a, b"1"), raw(b, b"1")], false)),
            ["duplicate"],
            "{a} {b}"
        );
    }
    // Two names on the same bytes.
    let twice = raw_zip(
        &[raw("game/a.json", b"{}"), raw("game/a.json", b"{}")],
        true,
    );
    assert!(refusals(&twice).contains(&"duplicate".to_string()));
    assert_eq!(
        refusals(b"not a zip at all, by far too short or not"),
        ["zip_invalid"]
    );
    let good = raw_zip(&[raw("game/a.json", b"{}")], false);
    assert_eq!(refusals(&good[..good.len() - 4]), ["zip_invalid"]);
    // A program with a zip behind it.
    assert_eq!(
        refusals(&[b"MZ program".as_slice(), &good].concat()),
        ["zip_invalid"]
    );
}

#[test]
fn a_bomb_is_refused() {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut e, &vec![0; 8 << 20]).unwrap();
    let packed = e.finish().unwrap();
    let bomb = |size| Raw {
        method: 8,
        size,
        ..raw("game/zero.bin", &packed)
    };
    assert_eq!(refusals(&raw_zip(&[bomb(8 << 20)], false)), ["bomb"]);
    // It says it is small: unpacking stops at what it says.
    assert_eq!(refusals(&raw_zip(&[bomb(100)], false)), ["bomb"]);
    let small = Limits {
        files: 1,
        file_bytes: 4,
        total_bytes: 6,
        ratio: 200,
    };
    let codes = |entries: &[Raw]| {
        check(&raw_zip(entries, false), &small)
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
    let files = zip::read(&good, &Limits::default()).unwrap();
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
    assert_eq!(run(&["export", "--check", &file]).0, 0);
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
