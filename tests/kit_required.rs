//! The build checks the kits the project installs against what they need (`kit_required`), with the SAME function as
//! the readers that start a game (gripforge_scene_format::kits::check_required: the web and native gateways, the page's
//! wasm, dev.builder), for the targets of the build: `--target <target>` (repeatable), else the targets a build makes
//! ([`gripforge_compiler::core::DEFAULT_TARGETS`]: `bevy-web` and `bevy`). On the example room, whose game.engine needs
//! core.scene and core.render on Bevy (targets `bevy`, `bevy-web`) and nothing more as a server.

use gripforge_compiler::cli::main as cli;
use gripforge_compiler::core::DEFAULT_TARGETS;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

fn room_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room")
}

fn room() -> Json {
    serde_json::from_str(&std::fs::read_to_string(room_dir().join("project.gripforge")).unwrap())
        .unwrap()
}

/// The room without one kit of its `installed` list.
fn room_without(id: &str) -> Json {
    let mut p = room();
    p["installed"]
        .as_array_mut()
        .unwrap()
        .retain(|k| k["id"] != json!(id));
    p
}

fn project_dir(project: &Json) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "gfc-kit-required-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("project.gripforge"), project.to_string()).unwrap();
    d
}

/// `gripforge-build <dir> --kits-path <room kits> <extra…>`: (exit code, stderr).
fn run(dir: &Path, extra: &[&str]) -> (i32, String) {
    let kits = room_dir().join("kits");
    let mut argv: Vec<String> = vec![
        dir.to_string_lossy().into_owned(),
        "--kits-path".into(),
        kits.to_string_lossy().into_owned(),
    ];
    argv.extend(extra.iter().map(|s| s.to_string()));
    let mut err = String::new();
    let code = cli(&argv, &mut |_| {}, &mut |s| {
        err.push_str(s);
        err.push('\n');
    });
    (code, err)
}

/// The message of the gateways, word for word: the kit, what it lacks, the target.
fn lack(target: &str) -> String {
    format!("kit_required: game.engine a besoin de core.render (cible {target})")
}

#[test]
fn the_default_targets_are_the_ones_a_build_makes() {
    assert_eq!(DEFAULT_TARGETS, &["bevy-web", "bevy"]);
}

#[test]
fn a_project_without_core_render_fails_the_check_for_bevy_web() {
    let d = project_dir(&room_without("core.render"));
    let (code, err) = run(&d, &["--check", "--target", "bevy-web"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(&lack("bevy-web")), "{err}");
    assert!(
        err.contains("ajoute-le dans \"installed\" du project.gripforge"),
        "{err}"
    );
    assert!(!err.contains("cible bevy)"), "only the target asked: {err}");
}

#[test]
fn a_project_without_core_render_passes_the_check_for_the_server() {
    let d = project_dir(&room_without("core.render"));
    let (code, err) = run(&d, &["--check", "--target", "server"]);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("kit_required"), "{err}");
}

#[test]
fn without_target_the_check_judges_every_default_target() {
    let d = project_dir(&room_without("core.render"));
    let (code, err) = run(&d, &["--check"]);
    assert_eq!(code, 1, "{err}");
    for target in DEFAULT_TARGETS {
        assert!(err.contains(&lack(target)), "{target}: {err}");
    }
}

#[test]
fn the_target_option_repeats() {
    let d = project_dir(&room_without("core.render"));
    let (code, err) = run(&d, &["--check", "--target", "server", "--target", "bevy"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(&lack("bevy")), "{err}");
    assert!(!err.contains("cible server"), "{err}");
}

#[test]
fn the_build_refuses_a_lack_and_writes_nothing() {
    let d = project_dir(&room_without("core.render"));
    let out = d.join("out");
    let (code, err) = run(&d, &["--out", out.to_str().unwrap()]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(&lack("bevy-web")), "{err}");
    assert!(!out.join("game.json").exists());
}

#[test]
fn a_complete_project_passes_the_check_and_the_build_for_every_target() {
    let d = project_dir(&room());
    for t in ["bevy-web", "bevy", "server"] {
        let (code, err) = run(&d, &["--check", "--target", t]);
        assert_eq!(code, 0, "{t}: {err}");
    }
    let (code, err) = run(&d, &["--check"]);
    assert_eq!(code, 0, "{err}");
    let out = d.join("out");
    let (code, err) = run(&d, &["--out", out.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(out.join("game.json").exists());
}

#[test]
fn the_json_report_carries_the_kit_required_error() {
    let d = project_dir(&room_without("core.render"));
    let kits = room_dir().join("kits");
    let argv: Vec<String> = vec![
        d.to_string_lossy().into_owned(),
        "--kits-path".into(),
        kits.to_string_lossy().into_owned(),
        "--check".into(),
        "--json".into(),
        "--target".into(),
        "bevy-web".into(),
    ];
    let mut out = String::new();
    let code = cli(&argv, &mut |s| out.push_str(s), &mut |_| {});
    assert_eq!(code, 1);
    let report: Json = serde_json::from_str(&out).unwrap();
    let issue = report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "kit_required")
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(issue["level"], "error");
    assert_eq!(issue["field"], "installed");
    assert!(issue["message"]
        .as_str()
        .unwrap()
        .starts_with(&lack("bevy-web")));
}
