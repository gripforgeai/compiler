//! The game's code may name its files, macros and methods as it wants: none is taken for a name of what the build writes
//! in the same crate. A name taken either stops the compilation, or puts out the check that a source is still the one
//! gripforge-build read. Each name is compiled by cargo on the SDK of this repository (sdk/), native and wasm.
//!
//!   cargo test --test names -- --ignored     (the network for the dependencies of the SDK, the wasm target; job `game`)

use gripforge_compiler::build::{build, BuildOptions, BuildResult};
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};
use std::process::Command;

const RULES: &str = "use gripforge_kit_guest::{KitModule, Kx};
pub struct Rules;
impl KitModule for Rules {
    fn id(&self) -> &'static str { \"game.main\" }
    fn setup(&self, _: &mut Kx) {}
}
";

/// The macros the generated crate writes or could, the build's, the SDK's and Rust's.
const MACROS: &[&str] = &[
    "assert",
    "include_bytes",
    "env",
    "concat",
    "cfg",
    "panic",
    "matches",
    "stringify",
    "format_args",
    "compile_error",
    "thread_local",
    "export_kit",
    "common_memory",
    "export_calls",
    "contracts_section",
    "differ",
    "path",
    "used",
    "no_mangle",
    "allow",
    "cfg_attr",
    "derive",
];

/// Those the build itself refuses in the code (crate::rust_reads): a macro that reads a file.
const REFUSED: &[&str] = &["include_bytes"];

/// Files of the game, all in one: types and functions of Rust that are not keywords, and names of the generated code.
const FILES: &[&str] = &[
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "f64",
    "bool",
    "str",
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Vec",
    "String",
    "Box",
    "Default",
    "Drop",
    "drop",
    "same",
    "exports",
    "mem",
    "calls",
    "native",
    "typed",
    "KitModule",
    "Kx",
    "Json",
    "Posed",
    "Game",
    "GAME",
    "POSED",
    "sources",
    "sources_digest",
    "gripforge_abi",
    "GRIPFORGE_SOURCES",
];

/// A method of its own for each hook, of another form.
fn methods() -> String {
    let hooks = "services services_for validate setup ready update late_update update_idle teardown on_event on_timer \
        action condition spawn call call_typed save load component on_var callback scene_enter scene_exit id";
    let all: String = hooks
        .split_whitespace()
        .map(|h| format!("    pub fn {h}(&self, _: [u8; 3]) -> [u8; 3] {{ [0; 3] }}\n"))
        .collect();
    format!("{RULES}impl Rules {{\n{all}}}\n")
}

/// The room with `rules.rs` and the other sources (`(path, text)`), generated on sdk/.
fn game(name: &str, rules: &str, others: &[(String, String)], dev: bool) -> (PathBuf, BuildResult) {
    let d = std::env::temp_dir().join(format!("gfc-names-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("code")).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let room = root.join("examples/room");
    let project = std::fs::read_to_string(room.join("project.gripforge")).unwrap();
    let mut p: Json = serde_json::from_str(&project).unwrap();
    let mut sources = vec!["rules.rs".to_string()];
    std::fs::write(d.join("rules.rs"), rules).unwrap();
    for (path, text) in others {
        std::fs::write(d.join(path), text).unwrap();
        sources.push(path.clone());
    }
    p["sources"] = json!(sources);
    std::fs::write(d.join("project.gripforge"), p.to_string()).unwrap();
    let r = build(&BuildOptions {
        project: Some(d.clone()),
        kits_path: Some(room.join("kits")),
        sdk: Some(root.join("sdk")),
        dev,
        ..Default::default()
    });
    (d, r)
}

/// What cargo says of the crate, native then wasm (linked): the module, or the errors.
fn cargo(krate: &Path, wasm: bool) -> Result<Vec<u8>, String> {
    let target = std::env::temp_dir().join(format!("gfc-names-{}-target", std::process::id()));
    let mut c = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()));
    c.args(["build", "--quiet", "--target-dir"])
        .arg(&target)
        .current_dir(krate);
    let file = if wasm {
        c.args(["--target", "wasm32-unknown-unknown"]);
        "wasm32-unknown-unknown/debug/gfkit_game_main.wasm".to_string()
    } else {
        format!(
            "debug/{}gfkit_game_main{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        )
    };
    let o = c.output().unwrap();
    if o.status.success() {
        return Ok(std::fs::read(target.join(file)).unwrap());
    }
    Err(String::from_utf8_lossy(&o.stderr).into_owned())
}

/// The game compiles and says its sources, its module is one the hosts can start; a source changed since the build is
/// refused. What is wrong, in one line.
fn faults(name: &str, rules: &str, others: &[(String, String)], dev: bool) -> Vec<String> {
    let mut out = Vec::new();
    let (d, r) = game(name, rules, others, dev);
    if !r.ok && REFUSED.iter().any(|m| name.ends_with(&format!("-{m}"))) {
        return out; // Said before cargo.
    }
    assert!(r.ok, "{name}: {:?}", r.issues);
    let krate = d.join(if dev {
        ".build/dev/game"
    } else {
        ".build/game"
    });
    let text = |s: &str| std::fs::read(d.join(s)).unwrap();
    let read: Vec<(&str, Vec<u8>)> = std::iter::once("rules.rs")
        .chain(others.iter().map(|(p, _)| p.as_str()))
        .map(|p| (p, text(p)))
        .collect();
    let pairs: Vec<(&str, &[u8])> = read.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let digest = gripforge_compiler::sources_digest::digest(&pairs);
    let first = |e: &str| {
        let line = e.lines().find(|l| l.starts_with("error"));
        line.unwrap_or(e).to_string()
    };
    for wasm in [false, true] {
        let on = if wasm { "wasm" } else { "native" };
        let starts: &[u8] = if wasm {
            b"gf_calls_init"
        } else {
            b"gfkit_native_load"
        };
        match cargo(&krate, wasm) {
            Err(e) => out.push(format!("{name}, {on}: does not compile: {}", first(&e))),
            Ok(m) => {
                for (what, bytes) in [("its digest", digest.as_slice()), ("its start", starts)] {
                    if !m.windows(bytes.len()).any(|w| w == bytes) {
                        out.push(format!("{name}, {on}: {what} is not in the module"));
                    }
                }
            }
        }
    }
    std::fs::write(d.join("rules.rs"), format!("{rules}// changed since\n")).unwrap();
    match cargo(&krate, false) {
        Ok(_) => out.push(format!(
            "{name}: A CHANGED SOURCE IS COMPILED UNDER THE OLD DIGEST"
        )),
        Err(e) if e.contains("rules.rs changed since gripforge-build read it") => {}
        Err(e) => out.push(format!(
            "{name}: a changed source is not said: {}",
            first(&e)
        )),
    }
    std::fs::remove_dir_all(&d).unwrap();
    out
}

#[test]
#[ignore = "cargo on sdk/ (network, wasm target): the job `game` runs it"]
fn no_name_of_the_game_is_taken_for_one_of_the_build() {
    let mut out = faults("nothing", RULES, &[], true);
    let mut every = String::from(RULES);
    for m in MACROS {
        // One argument, what compiles in place of `assert!(…, "…")`; and any.
        let one = format!("{RULES}#[macro_export]\nmacro_rules! {m} {{ ($x:expr) => {{}}; }}\n");
        let any = format!("#[macro_export]\nmacro_rules! {m} {{ ($($t:tt)*) => {{}}; }}\n");
        // Not exported, but let out of its file by the file itself.
        let out_of = format!("#![macro_use]\n{RULES}macro_rules! {m} {{ ($($t:tt)*) => {{}}; }}\n");
        out.extend(faults(&format!("macro-one-{m}"), &one, &[], true));
        out.extend(faults(
            &format!("macro-any-{m}"),
            &format!("{RULES}{any}"),
            &[],
            true,
        ));
        out.extend(faults(&format!("macro-use-{m}"), &out_of, &[], true));
        if !REFUSED.contains(m) {
            every.push_str(&any);
        }
    }
    let files: Vec<(String, String)> = FILES
        .iter()
        .map(|f| (format!("code/{f}.rs"), "pub fn nothing() {}\n".to_string()))
        .collect();
    let crates: String = ["core", "std", "alloc", "gripforge_kit_access"]
        .map(|c| format!("pub mod {c} {{}}\n"))
        .concat();
    let crates = format!("{RULES}{crates}");
    out.extend(faults("modules-core-std", &crates, &[], true));
    out.extend(faults("methods", &methods(), &[], true));
    // All of them in the module of a built game, which poses its scenes too.
    let all = methods() + &every[RULES.len()..];
    out.extend(faults("all", &all, &files, false));
    let target = std::env::temp_dir().join(format!("gfc-names-{}-target", std::process::id()));
    let _ = std::fs::remove_dir_all(target);
    assert!(out.is_empty(), "{} faults:\n{}", out.len(), out.join("\n"));
}

/// The names a file cannot take, since the crate has them: said before anything is written.
#[test]
fn a_file_named_as_a_crate_or_as_the_module_of_the_build_is_refused() {
    for name in [
        "core",
        "std",
        "alloc",
        "gripforge_kit_guest",
        "gripforge_built",
    ] {
        let file = (format!("code/{name}.rs"), "pub fn nothing() {}\n".into());
        let (d, r) = game(&format!("taken-{name}"), RULES, &[file], true);
        assert!(!r.ok, "{name}");
        assert_eq!(r.issues[0]["code"], "source_name_invalid", "{:?}", r.issues);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
