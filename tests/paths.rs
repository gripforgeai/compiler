//! A project reads the files of its own folder, and nothing else (src/reach.rs): one trapped project per kind of path.
//! Each is refused at `--check`, at the build and at `--resolve`, with the code `path_refused` (`source_outside` for the
//! game's code), the field that names the path, and never a word of the file it aimed at.
//!
//!   cargo test --test paths

use gripforge_compiler::build::{build, resolved, BuildOptions, BuildResult};
use gripforge_compiler::report::report;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

/// What the files outside the project hold: it may appear nowhere.
const SECRET: &str = "gf_outside_marker";

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &q);
        } else {
            std::fs::copy(&p, &q).unwrap();
        }
    }
}

fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// `<tmp>/game` (the example room) and, beside it, `<tmp>/outside` with files a project may not read.
fn room(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("gfc-paths-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let game = base.join("game");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room"),
        &game,
    );
    let out = base.join("outside");
    write(
        &out.join("part.gripforge"),
        &json!({ "id": SECRET, "variables": { SECRET: 1 } }).to_string(),
    );
    write(
        &out.join("scene.json"),
        &json!({ "nodes": [{ "name": SECRET, "type": "shape", "shape": { "shape": "box" } }] })
            .to_string(),
    );
    write(&out.join("secret.txt"), &format!("{SECRET}:x:0:0\n"));
    write(
        &out.join("rules.rs"),
        &format!("pub struct {SECRET};\nimpl KitModule for {SECRET} {{}}\n"),
    );
    (game, out)
}

fn edit(game: &Path, change: impl FnOnce(&mut Json)) {
    let f = game.join("project.gripforge");
    let mut p: Json = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    change(&mut p);
    std::fs::write(&f, serde_json::to_string_pretty(&p).unwrap()).unwrap();
}

/// A `core.webui` among the kits the project brings.
fn web_kit(game: &Path) {
    let api = json!({ "schema": "gripforge.kit-api/1", "id": "core.webui", "version": "1.0.0", "requires": [], "dependencies": [],
        "provides": [], "methods": [], "events": [], "hooks": [], "views": [], "shared": [] });
    write(&game.join("kits/core_webui/kit.api.json"), &api.to_string());
    write(
        &game.join("kits/core_webui/access/rust/Cargo.toml"),
        "[package]\nname = \"gripforge-kit-access-core-webui\"\nversion = \"1.0.0\"\n",
    );
}

fn asked(game: &Path, check: bool) -> BuildResult {
    build(&BuildOptions {
        project: Some(game.to_path_buf()),
        check,
        ..Default::default()
    })
}

/// Refused at the check and at the build with `code` on `field`; the project's `.build/` never gets a word of the outside.
fn refused(game: &Path, code: &str, field: &str) {
    for check in [true, false] {
        let r = asked(game, check);
        let said = report(&r).to_string();
        assert!(!said.contains(SECRET), "the content is shown: {said}");
        assert!(!r.ok, "accepted (check: {check}): {said}");
        assert!(
            r.issues.iter().any(|i| i["code"] == code
                && i["level"] == "error"
                && i["field"].as_str().is_some_and(|f| f.starts_with(field))
                && i["fix"].is_string()),
            "{code} on {field} (check: {check}): {said}"
        );
        assert!(!game.join(".build/game.json").exists(), "nothing written");
    }
}

/// The same refusal by `--resolve`.
fn unresolved(game: &Path, field: &str) {
    let a = resolved(&BuildOptions {
        project: Some(game.to_path_buf()),
        ..Default::default()
    });
    let said = a.to_string();
    assert!(!said.contains(SECRET), "the content is shown: {said}");
    assert_eq!(a["ok"], false, "{said}");
    assert_eq!(a["issues"][0]["code"], "path_refused", "{said}");
    assert!(
        a["issues"][0]["field"]
            .as_str()
            .is_some_and(|f| f.starts_with(field)),
        "{said}"
    );
}

/// The ways to write a path that leaves the project; `there` is a file of `<tmp>/outside`.
fn ways_out(out: &Path, there: &str) -> Vec<String> {
    vec![
        format!("../outside/{there}"),
        format!("./a/../../outside/{there}"),
        out.join(there).to_string_lossy().into_owned(),
        format!("..\\outside\\{there}"),
        format!("C:/outside/{there}"),
        format!("./C:/outside/{there}"),
        format!("\\\\host\\share\\{there}"),
        format!("//host/share/{there}"),
        format!("{there}\0.json"),
    ]
}

#[test]
fn an_include_stays_in_the_project() {
    let (_, out) = room("include-ways");
    for (i, way) in ways_out(&out, "part.gripforge").iter().enumerate() {
        let (game, _) = room(&format!("include-{i}"));
        edit(&game, |p| {
            p["includes"] = json!([{ "file": way, "as": "x" }])
        });
        refused(&game, "path_refused", "includes[0].file");
        unresolved(&game, "includes[0].file");
    }
}

#[test]
fn an_include_of_an_included_file_stays_in_the_project() {
    let (game, _) = room("include-nested");
    edit(&game, |p| {
        p["includes"] = json!([{ "file": "parts/a.gripforge", "as": "a" }])
    });
    write(
        &game.join("parts/a.gripforge"),
        &json!({ "includes": [{ "file": "../../outside/part.gripforge" }] }).to_string(),
    );
    refused(&game, "path_refused", "includes[0].file");
    let r = asked(&game, true);
    assert_eq!(
        r.issues[0]["file"], "parts/a.gripforge",
        "the file that names it: {}",
        r.issues[0]
    );
}

#[test]
fn a_scene_file_stays_in_the_project() {
    let (_, out) = room("scene-ways");
    for (i, way) in ways_out(&out, "scene.json").iter().enumerate() {
        let (game, _) = room(&format!("scene-{i}"));
        edit(&game, |p| {
            let n = p["data"]["scenes"].as_array().unwrap().len();
            assert_eq!(n, 2);
            p["data"]["scenes"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "stolen", "role": "level", "file": way }));
        });
        refused(&game, "path_refused", "data.scenes[2].file");
        unresolved(&game, "data.scenes[2].file");
    }
}

#[test]
fn an_instanced_scene_stays_in_the_project() {
    let (game, _) = room("sub-scene");
    edit(&game, |p| {
        p["data"]["scenes"][1]["nodes"]
            .as_array_mut()
            .unwrap()
            .insert(
                0,
                json!({ "name": "Stolen", "type": "scene", "scene": "../outside/scene.json" }),
            );
    });
    refused(&game, "path_refused", "data.scenes[1].nodes[0].scene");
}

/// A file the project does not see is refused in the same words, there or not: the answer says nothing of the disk.
#[test]
fn a_refusal_does_not_say_whether_the_file_is_there() {
    let said = |there: &str| {
        let (game, _) = room("oracle");
        edit(&game, |p| {
            p["includes"] = json!([{ "file": format!("../outside/{there}") }])
        });
        asked(&game, true).issues[0]
            .to_string()
            .replace(there, "<file>")
    };
    assert_eq!(said("part.gripforge"), said("no-such.gripforge"));
}

/// A model, an image or the folder of an interface out of the project: a build does not read it, an export refuses it. The
/// check says it, as a warning (a demo of a repository names shared models), with or without `--root`: an export has none.
#[test]
fn the_check_says_what_an_export_would_refuse() {
    let (game, out) = room("named-out");
    web_kit(&game);
    let warned = |roots: Vec<PathBuf>| {
        let r = build(&BuildOptions {
            project: Some(game.clone()),
            check: true,
            roots,
            ..Default::default()
        });
        assert!(r.ok, "{:?}", r.issues);
        let one = |i: &Json| {
            assert_eq!(i["level"], "warning", "{i}");
            assert_eq!(i["code"], "path_refused", "{i}");
            let text = |k: &str| i[k].as_str().unwrap_or("").to_string();
            assert!(text("message").contains("the export will refuse it"), "{i}");
            (text("file"), text("field"), text("message"))
        };
        r.issues.iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(warned(vec![]), [], "its own models are said nothing of");
    edit(&game, |p| {
        p["data"]["looks"] = json!({ "a": "../outside/a.glb", "b": "../outside/a.glb", "c": "models/no-such.glb",
            "said": "See ../outside/a.png", "far": "https://example.org/a.png" });
        // The notes of the author go in no game.
        p["data"]["studio"] = json!({ "drawn": "../outside/note.png" });
        p["data"]["scenes"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "more", "role": "level", "file": "more.json" }));
        p["installed"].as_array_mut().unwrap().push(
            json!({ "id": "core.webui", "config": { "hud": { "game/x": { "file": "../outside/hud/" } } } }),
        );
    });
    write(
        &game.join("more.json"),
        r#"{ "nodes": [{ "name": "Sky", "type": "model", "model": { "asset": "models/crate.glb" }, "kits": { "game.engine": { "icon": "../outside/sky.png" } } }] }"#,
    );
    let said = warned(vec![]);
    for (file, field, path) in [
        ("", "data.looks.a", "../outside/a.glb"),
        (
            "more.json",
            "nodes[0].kits.game.engine.icon",
            "../outside/sky.png",
        ),
        ("", "installed.core.webui.config", "../outside/hud"),
    ] {
        let there = said
            .iter()
            .filter(|s| s.0 == file && s.1 == field && s.2.contains(path));
        assert_eq!(there.count(), 1, "{path}: {said:?}");
    }
    assert_eq!(said.len(), 3, "{said:?}");
    assert_eq!(warned(vec![out]), said, "an export has no --root");
    // The other refusals of an export: a name some system does not take, a link, even inside the project.
    edit(&game, |p| {
        p["data"]["looks"] = json!({ "a": "models/what?.glb" });
        p["data"]["scenes"].as_array_mut().unwrap().pop();
        p["installed"].as_array_mut().unwrap().pop();
    });
    assert_eq!(warned(vec![]).len(), 1);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("crate.glb", game.join("linked.glb")).unwrap();
        edit(&game, |p| p["data"]["looks"] = json!({ "a": "linked.glb" }));
        assert_eq!(warned(vec![]).len(), 1);
        // A name with a space behind a link out: the same words, the file there or not.
        std::os::unix::fs::symlink("../elsewhere", game.join("away")).unwrap();
        edit(&game, |p| {
            p["data"]["looks"] = json!({ "a": "away/a b.glb" })
        });
        let absent = warned(vec![]);
        std::fs::create_dir_all(game.join("../elsewhere")).unwrap();
        std::fs::write(game.join("../elsewhere/a b.glb"), "witness").unwrap();
        assert_eq!(absent.len(), 1, "{absent:?}");
        assert_eq!(warned(vec![]), absent);
    }
}

/// The package.json of a project is a file of the project: a link out of it is refused, not followed, with the path as
/// written. A link that stays in the project is read.
#[cfg(unix)]
#[test]
fn the_package_json_of_a_project_is_its_own() {
    let (game, out) = room("alias-link");
    let text = r##"{ "imports": { "#tests/*": "./shared/*" } }"##;
    write(&out.join("package.json"), text);
    write(&game.join("config/package.json"), text);
    write(
        &game.join("shared/part.gripforge"),
        "{ \"variables\": { \"lamp\": true } }",
    );
    edit(&game, |p| {
        p["includes"] = json!([{ "file": "#tests/part.gripforge", "as": "x" }])
    });
    let link = |to: &str| {
        let at = game.join("package.json");
        let _ = std::fs::remove_file(&at);
        std::os::unix::fs::symlink(to, at).unwrap();
    };
    link("../outside/package.json");
    refused(&game, "path_refused", "includes[0].file");
    unresolved(&game, "includes[0].file");
    let said = asked(&game, true).issues[0].to_string();
    assert!(said.contains("#tests/part.gripforge"), "{said}");
    link("config/package.json");
    let r = asked(&game, true);
    assert!(r.ok, "{:?}", r.issues);
    // The interface of an included file reads the package.json beside that file first.
    write(
        &game.join("parts/a.gripforge"),
        r##"{ "includes": [{ "file": "#tests/part.gripforge" }] }"##,
    );
    edit(&game, |p| {
        p["includes"] = json!([{ "file": "parts/a.gripforge", "as": "a" }])
    });
    let r = asked(&game, true);
    assert!(r.ok, "{:?}", r.issues);
    std::os::unix::fs::symlink(
        "../../outside/package.json",
        game.join("parts/package.json"),
    )
    .unwrap();
    refused(&game, "path_refused", "includes");
    assert_eq!(
        asked(&game, true).issues[0]["file"],
        "parts/a.gripforge",
        "the file that names it"
    );
}

/// An alias of the root is read where the package.json of the project says, never out of the project.
#[test]
fn the_package_json_of_a_project_does_not_open_the_disk() {
    let (game, out) = room("alias");
    for target in ["../outside/*".to_string(), format!("{}/*", out.display())] {
        write(
            &game.join("package.json"),
            &json!({ "imports": { "#tests/*": target } }).to_string(),
        );
        edit(&game, |p| {
            p["includes"] = json!([{ "file": "#tests/part.gripforge", "as": "x" }])
        });
        refused(&game, "path_refused", "includes[0].file");
    }
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_link_of_the_project_does_not_lead_out_of_it() {
        // The file itself, a folder on the way, a link that leads nowhere yet.
        for (i, (at, to, path)) in [
            ("part.gripforge", "part.gripforge", "part.gripforge"),
            ("lib", "", "lib/part.gripforge"),
            ("part.gripforge", "not-there", "part.gripforge"),
            ("lib", "", "lib/not-there"),
        ]
        .into_iter()
        .enumerate()
        {
            let (game, out) = room(&format!("link-{i}"));
            symlink(out.join(to), game.join(at)).unwrap();
            edit(&game, |p| {
                p["includes"] = json!([{ "file": path, "as": "x" }])
            });
            refused(&game, "path_refused", "includes[0].file");
        }
        let (game, out) = room("link-scene");
        symlink(out.join("scene.json"), game.join("s.json")).unwrap();
        edit(&game, |p| {
            p["data"]["scenes"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "stolen", "file": "s.json" }))
        });
        refused(&game, "path_refused", "data.scenes[2].file");
    }

    /// A link that stays in the project is a file of the project.
    #[test]
    fn a_link_inside_the_project_is_followed() {
        let (game, _) = room("link-in");
        write(&game.join("parts/a.gripforge"), "{ \"variables\": {} }");
        symlink("parts/a.gripforge", game.join("b.gripforge")).unwrap();
        edit(&game, |p| {
            p["includes"] = json!([{ "file": "b.gripforge", "as": "b" }])
        });
        let r = asked(&game, true);
        assert!(r.ok, "{:?}", r.issues);
    }

    #[test]
    fn the_project_file_is_not_a_link_out_of_its_folder() {
        let (game, out) = room("link-project");
        std::fs::remove_file(game.join("project.gripforge")).unwrap();
        symlink(out.join("part.gripforge"), game.join("project.gripforge")).unwrap();
        refused(&game, "path_refused", "project.gripforge");
    }

    #[test]
    fn the_kits_a_project_brings_stay_in_the_project() {
        // A whole kit, its description, the manifest of its accessor, a file of its accessor.
        for (i, at) in [
            "kits/core_light",
            "kits/core_light/kit.api.json",
            "kits/core_light/access/rust/Cargo.toml",
            "kits/core_light/access/rust/src/lib.rs",
        ]
        .into_iter()
        .enumerate()
        {
            let (game, out) = room(&format!("link-kit-{i}"));
            let moved = out.join("moved");
            std::fs::rename(game.join(at), &moved).unwrap();
            symlink(&moved, game.join(at)).unwrap();
            refused(&game, "path_refused", "kits/core_light");
        }
    }

    /// What a build writes stays in the project too: a `.build` the project brings does not lead elsewhere.
    #[test]
    fn a_build_folder_brought_by_the_project_does_not_lead_out_of_it() {
        for (i, at) in [".build", ".build/game", ".build/game.json"]
            .into_iter()
            .enumerate()
        {
            let (game, out) = room(&format!("link-build-{i}"));
            let to = out.join("target");
            if at.ends_with(".json") {
                write(&to, "kept");
            } else {
                std::fs::create_dir_all(&to).unwrap();
            }
            std::fs::create_dir_all(game.join(at).parent().unwrap()).unwrap();
            symlink(&to, game.join(at)).unwrap();
            let r = asked(&game, false);
            assert!(!r.ok, "{at}: accepted");
            assert_eq!(r.issues.last().unwrap()["code"], "path_refused");
            if at.ends_with(".json") {
                assert_eq!(std::fs::read_to_string(&to).unwrap(), "kept", "{at}");
            } else {
                assert_eq!(std::fs::read_dir(&to).unwrap().count(), 0, "{at}");
            }
        }
    }

    /// `--compress-textures` sends the models of the project to a service: never a file its links lead to.
    #[test]
    fn a_model_out_of_the_project_is_not_sent_to_the_texture_service() {
        use std::io::{Read, Write};
        let (game, out) = room("link-glb");
        write(&out.join("deep/secret.glb"), SECRET);
        symlink(out.join("deep/secret.glb"), game.join("a.glb")).unwrap();
        symlink(out.join("deep"), game.join("models")).unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ended = stop.clone();
        let calls = std::thread::spawn(move || {
            let mut n = 0;
            while !ended.load(std::sync::atomic::Ordering::SeqCst) {
                if let Ok((mut s, _)) = l.accept() {
                    n += 1;
                    s.set_nonblocking(false).unwrap();
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all(b"HTTP/1.1 500 no\r\ncontent-length: 0\r\n\r\n");
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            n
        });
        let r = build(&BuildOptions {
            project: Some(game.clone()),
            compress_textures: true,
            compress_textures_url: Some(url),
            ..Default::default()
        });
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(calls.join().unwrap(), 0, "nothing is sent");
        assert!(r.ok, "the build goes on: {:?}", r.issues);
        assert!(
            r.issues
                .iter()
                .any(|i| i["code"] == "path_refused" && i["level"] == "warning"),
            "{:?}",
            r.issues
        );
    }
}

/// The id of an asset HUD is a name under `hud/`: it does not climb out of the project.
#[test]
fn an_asset_hud_stays_in_the_project() {
    let (game, out) = room("hud");
    write(&out.join("panel/passport.json"), "{}");
    web_kit(&game);
    edit(&game, |p| {
        p["installed"].as_array_mut().unwrap().push(
            json!({ "id": "core.webui", "config": { "hud": { "game/x": { "asset": "../../outside/panel@^1" } } } }),
        )
    });
    refused(
        &game,
        "path_refused",
        "installed.core.webui.config.hud.game/x",
    );
}

const HEAD: &str = "use gripforge_kit_guest::*;\npub struct Rules;\nimpl KitModule for Rules {}\n";

/// The game's Rust is compiled later: what it makes the compiler read is a file of the project too.
#[test]
fn the_code_of_the_game_reads_the_files_of_the_project_only() {
    let traps = [
        r#"const A: &str = include_str!("../outside/secret.txt");"#,
        r#"const A: &[u8] = include_bytes!("/etc/hostname");"#,
        r#"include!("../outside/rules.rs");"#,
        r##"const A: &str = include_str!(r#"../outside/secret.txt"#);"##,
        r#"const A: &str = include_str!("\x2e\x2e/outside/secret.txt");"#,
        r#"const A: &str = include_str!(concat!("..", "/outside/secret.txt"));"#,
        r#"use core::include_str as text; const A: &str = text!("../outside/secret.txt");"#,
        r#"macro_rules! m { ($i:ident) => { $i!("../outside/secret.txt") } } const A: &str = m!(include_str);"#,
        // Blanks of the language that are not blanks elsewhere; a first line that is no comment.
        "const A: &str = include_str\u{200e}!\u{200f}(\u{200e}\"../outside/secret.txt\");",
        // A `..` after a link climbs from where the link leads.
        r#"const A: &str = include_str!("up/../outside/secret.txt");"#,
        // Behind what a short reading of Rust takes for the start of a string.
        r#"const Q: char = '"'; const A: &str = include_str!("../outside/secret.txt"); const R: char = '"';"#,
        r##"const Q: &str = r"\"; const A: &str = include_str!("../outside/secret.txt"); const R: &str = r"\";"##,
        r#"core::arch::global_asm!(".incbin \"/etc/hostname\"");"#,
        r#"macro_rules! m { ($n:ident) => { #[path = "../outside/rules.rs"] mod $n; } } m!(stolen);"#,
    ];
    for (i, trap) in traps.iter().enumerate() {
        let (game, _) = room(&format!("rust-{i}"));
        write(&game.join("rules.rs"), &format!("{HEAD}{trap}\n"));
        edit(&game, |p| p["sources"] = json!(["rules.rs"]));
        refused(&game, "source_outside", "sources[0]");
    }
    // A first line `#!` is no Rust, whatever it opens.
    let (game, _) = room("rust-shebang");
    edit(&game, |p| p["sources"] = json!(["rules.rs"]));
    for (first, trap, code) in [
        (
            "#!/*",
            r#"const A: &str = include_str!("../outside/secret.txt");"#,
            "source_outside",
        ),
        (
            "\u{feff}#!/*",
            r#"const A: &str = env!("HOME");"#,
            "source_environment",
        ),
    ] {
        write(
            &game.join("rules.rs"),
            &format!("{first}\n{trap}\n// */\n{HEAD}"),
        );
        refused(&game, code, "sources[0]");
    }
    // Through a file of the project that the code includes.
    let (game, _) = room("rust-through");
    write(
        &game.join("rules.rs"),
        &format!("{HEAD}include!(\"more/table.in\");\n"),
    );
    write(
        &game.join("more/table.in"),
        r#"const A: &str = include_str!("../../outside/secret.txt");"#,
    );
    edit(&game, |p| p["sources"] = json!(["rules.rs"]));
    refused(&game, "source_outside", "sources[0]");
    // A module of a file elsewhere: refused as any `mod x;`, also where a quote hides it.
    for trap in [
        r#"#[path = "../outside/rules.rs"] mod stolen;"#,
        r#"const Q: char = '"'; #[path = "../outside/rules.rs"] mod stolen; const R: char = '"';"#,
        "mod r#stolen;",
    ] {
        write(&game.join("rules.rs"), &format!("{HEAD}{trap}\n"));
        refused(&game, "source_mod_undeclared", "sources[0]");
    }
}

/// Nor the environment of the machine that compiles it: a token there would end in the module of the game.
#[test]
fn the_code_of_the_game_does_not_read_the_environment() {
    let traps = [
        r#"const A: &str = env!("HOME");"#,
        r#"const A: &str = std::env!["HOME"];"#,
        r#"const A: Option<&str> = option_env!("HOME");"#,
        r#"const A: &str = concat!("a", env ! { r"HOME" });"#,
        r#"const A: &str = env!(concat!("HO", "ME"));"#,
        r#"use std::option_env as e; const A: Option<&str> = e!("HOME");"#,
        "const A: &str = env\u{200f}!(\"HOME\");",
        // Not cargo's: only what starts with CARGO_PKG_ says the package.
        r#"const A: Option<&str> = option_env!("CARGO_REGISTRY_TOKEN");"#,
    ];
    for (i, trap) in traps.iter().enumerate() {
        let (game, _) = room(&format!("env-{i}"));
        write(&game.join("rules.rs"), &format!("{HEAD}{trap}\n"));
        edit(&game, |p| p["sources"] = json!(["rules.rs"]));
        refused(&game, "source_environment", "sources[0]");
    }
    let (game, _) = room("env-own");
    write(
        &game.join("rules.rs"),
        &format!(
            r#"{HEAD}
use std::env;
const V: &str = env!("CARGO_PKG_VERSION");
const N: Option<&str> = option_env!("CARGO_PKG_NAME");
pub fn f(env: &str) -> bool {{ env == "env!(\"HOME\")" && env::args().count() > 0 }}
"#
        ),
    );
    edit(&game, |p| p["sources"] = json!(["rules.rs"]));
    let r = asked(&game, true);
    assert!(r.ok, "{:?}", r.issues);
}

/// What the code of a game may do: read a text of its project, use the words `include` and `asm` as names.
#[test]
fn the_code_of_the_game_still_reads_its_own_files() {
    let (game, _) = room("rust-own");
    write(&game.join("code/data/table.txt"), "1 2 3");
    write(&game.join("code/more.in"), "const M: u8 = 1;");
    write(
        &game.join("code/rules.rs"),
        &format!(
            r##"{HEAD}
const T: &str = include_str!("data/table.txt");
const B: &[u8] = include_bytes!(r"data/table.txt",);
include!("more.in");
mod inline {{ pub fn f<'a>(include: &'a str) -> char {{ let asm = 'x'; let _ = (include, "include_str!(\"/etc/x\")"); asm }} }}
// include_str!("/etc/hostname") in a comment
"##
        ),
    );
    edit(&game, |p| p["sources"] = json!(["code/rules.rs"]));
    let r = asked(&game, true);
    assert!(r.ok, "{:?}", r.issues);
}

/// `env` and `include` are plain names too, in a game that defines macros as in any other.
#[test]
fn env_and_include_are_free_names() {
    let (game, _) = room("names");
    write(
        &game.join("rules.rs"),
        &format!(
            r#"{HEAD}
use std::env;
use std::env as environment;
macro_rules! twice {{ ($e:expr) => {{ $e + $e }} }}
pub struct S {{ env: u8, include: u8 }}
pub fn include(env: u8) -> u8 {{ let include = twice!(env); include }}
pub fn f(s: &S) -> u8 {{ let env = twice!(s.env); env + include(s.include) + env::args().count() as u8 + environment::args().count() as u8 }}
"#
        ),
    );
    edit(&game, |p| p["sources"] = json!(["rules.rs"]));
    let r = asked(&game, true);
    assert!(r.ok, "{:?}", r.issues);
}

/// A project may bring a `.build/`: a link at any place of it is not written through, and a file cargo would run or
/// compile is not kept beside the generated crate.
#[cfg(unix)]
#[test]
fn a_build_folder_the_project_brings_is_not_trusted() {
    for at in [
        "textures/hud",
        "textures/web",
        "textures/native",
        "textures/target",
        "game/target",
        "dev/web",
    ] {
        let (game, out) = room(&format!("brought-{}", at.replace('/', "-")));
        let link = game.join(".build").join(at);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&out, &link).unwrap();
        let r = asked(&game, false);
        assert!(
            r.issues.iter().any(|i| i["code"] == "path_refused"),
            "{at}: {:?}",
            r.issues
        );
    }
    for at in [
        "build.rs",
        ".cargo/config.toml",
        "src/main.rs",
        "src/bin/x.rs",
        "benches/x.rs",
        "target",
    ] {
        let (game, _) = room(&format!("foreign-{}", at.replace('/', "-")));
        let file = game.join(".build/game").join(at);
        write(&file, "fn main() {}");
        let r = asked(&game, false);
        assert!(
            !r.ok && r.issues.iter().any(|i| i["code"] == "crate_file_foreign"),
            "{at}: {:?}",
            r.issues
        );
        assert!(file.is_file(), "never removed");
    }
    // What cargo left there, and a second build: nothing to say, and no build script by default.
    let (game, _) = room("again");
    write(&game.join(".build/game/Cargo.lock"), "");
    write(&game.join(".build/game/target/debug/x"), "");
    for _ in 0..2 {
        let r = asked(&game, false);
        assert!(r.ok, "{:?}", r.issues);
    }
    let toml = std::fs::read_to_string(game.join(".build/game/Cargo.toml")).unwrap();
    assert!(toml.contains("\nbuild = false\n"), "{toml}");
}

/// Who runs the compiler may open other folders (`--root`): what is under them is read, by `..`, by an alias of the
/// root or by a link; the rest of the disk stays closed.
#[test]
fn the_caller_opens_another_folder_and_only_that_one() {
    use gripforge_compiler::cli::main as cli;
    let (game, out) = room("root");
    let base = game.parent().unwrap().to_path_buf();
    write(
        &base.join("shared/part.gripforge"),
        "{ \"variables\": { \"lamp\": true } }",
    );
    write(
        &base.join("package.json"),
        r##"{ "imports": { "#tests/*": "./shared/*" } }"##,
    );
    let run = |file: &str, roots: &[&Path]| {
        edit(&game, |p| {
            p["includes"] = json!([{ "file": file, "as": "x" }])
        });
        let mut argv = vec![game.to_string_lossy().into_owned(), "--check".into()];
        for r in roots {
            argv.extend(["--root".into(), r.to_string_lossy().into_owned()]);
        }
        let mut err = String::new();
        let exit = cli(&argv, &mut |_| {}, &mut |s| err.push_str(s));
        (exit, err)
    };
    let shared = base.join("shared");
    for file in ["../shared/part.gripforge", "#tests/part.gripforge"] {
        let (exit, err) = run(file, &[]);
        assert!(exit == 1 && err.contains("path_refused"), "{file}: {err}");
        assert!(err.contains("--root"), "the way out is said: {err}");
        let (exit, err) = run(file, &[&shared]);
        assert_eq!(exit, 0, "{file}: {err}");
    }
    let (exit, err) = run("../outside/part.gripforge", &[&shared]);
    assert!(exit == 1 && err.contains("path_refused"), "{err}");
    let (exit, _) = run("../outside/part.gripforge", &[&shared, &out]);
    assert_eq!(exit, 0, "several folders");
    let (exit, err) = run("../shared/part.gripforge", &[&base.join("nowhere")]);
    assert!(exit == 1 && err.contains("root_missing"), "{err}");
    // An absolute path stays refused: a project is not written for one machine.
    let (exit, err) = run(&shared.join("part.gripforge").to_string_lossy(), &[&shared]);
    assert!(exit == 1 && err.contains("path_refused"), "{err}");
}
