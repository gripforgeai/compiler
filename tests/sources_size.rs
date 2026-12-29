//! The digest of the game's code costs rustc next to nothing, whatever the size of the sources, and a source changed
//! between gripforge-build and cargo is never compiled under the digest of another. rustc compiles what the build wrote.
//!
//!   cargo test --test sources_size -- --nocapture     (the times)
#![cfg(unix)]

use gripforge_compiler::build::{build, BuildOptions};
use gripforge_compiler::sources_digest::digest;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};
use std::process::Command;

const RULES: &str = "use gripforge_kit_guest::*;\npub struct Rules;\nimpl KitModule for Rules {}\n";

/// The room with two sources: `rules.rs`, and `code/big.rs` of `size` bytes, a comment. Generated (`--dev`).
fn game(name: &str, size: usize) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gfc-size-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("code")).unwrap();
    let room = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/room");
    let mut p: Json =
        serde_json::from_str(&std::fs::read_to_string(room.join("project.gripforge")).unwrap())
            .unwrap();
    p["sources"] = json!(["rules.rs", "code/big.rs"]);
    std::fs::write(d.join("project.gripforge"), p.to_string()).unwrap();
    std::fs::write(d.join("rules.rs"), RULES).unwrap();
    std::fs::write(d.join("code/big.rs"), big(size)).unwrap();
    let r = build(&BuildOptions {
        project: Some(d.clone()),
        kits_path: Some(room.join("kits")),
        dev: true,
        ..Default::default()
    });
    assert!(r.ok, "{:?}", r.issues);
    d
}

fn big(size: usize) -> String {
    let line = "// a comment is enough: 0123456789 abcdefghijklmnopqrstuvwxyz\n";
    let mut t = line.repeat(size / line.len() + 1);
    t.truncate(size - 1);
    t + "\n"
}

/// Compiles the digest as the build wrote it, and `big.rs` with it (the rest of lib.rs asks for the SDK): the library,
/// or what rustc says.
fn compile(d: &Path) -> Result<Vec<u8>, String> {
    let src = d.join(".build/dev/game/src");
    let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap();
    let from = lib.find("// The digest of the game's code").unwrap();
    let to = lib.find("::gripforge_kit_guest::export_kit!").unwrap();
    let cut = format!(
        "#[path = \"../../../../code/big.rs\"]\npub mod big;\n{}",
        &lib[from..to]
    );
    std::fs::write(src.join("cut.rs"), cut).unwrap();
    let out = d.join("cut.so");
    let o = Command::new(std::env::var("RUSTC").unwrap_or("rustc".into()))
        .args(["--edition=2021", "--crate-type=cdylib", "src/cut.rs", "-o"])
        .arg(&out)
        .current_dir(src.parent().unwrap())
        .output()
        .unwrap();
    if o.status.success() {
        return Ok(std::fs::read(out).unwrap());
    }
    Err(String::from_utf8_lossy(&o.stderr).into_owned())
}

fn holds(lib: &[u8], what: &[u8]) -> bool {
    lib.windows(what.len()).any(|w| w == what)
}

/// What the readers compute from the files as they are now.
fn now(d: &Path) -> [u8; 24] {
    let read = |p: &str| std::fs::read(d.join(p)).unwrap();
    digest(&[
        ("rules.rs", &read("rules.rs")),
        ("code/big.rs", &read("code/big.rs")),
    ])
}

#[test]
fn the_size_of_the_sources_never_stops_a_compilation() {
    for size in [100_000, 500_000, 2_000_000, 10_000_000] {
        let d = game(&size.to_string(), size);
        let t = std::time::Instant::now();
        let lib =
            compile(&d).unwrap_or_else(|e| panic!("{size} bytes: {}", &e[..e.len().min(600)]));
        println!("{size} bytes: {:?}", t.elapsed());
        assert!(holds(&lib, &now(&d)), "{size}: the module says its sources");
        assert!(
            !holds(&lib, b"a comment is enough"),
            "{size}: their text is not in it"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// Changed after the build: whatever the place and the length, no module says the digest of what it was not compiled from.
#[test]
fn a_source_changed_before_cargo_is_never_compiled_under_another_digest() {
    let d = game("changed", 5_000);
    let file = d.join("code/big.rs");
    let (was, before) = (std::fs::read(&file).unwrap(), now(&d));
    assert!(holds(&compile(&d).unwrap(), &before));
    let mut others: Vec<Vec<u8>> = [2, 1023, 1024, 2500, 4096, 4998]
        .iter()
        .map(|i| {
            let mut b = was.clone();
            b[*i] = if b[*i] == b'\n' { b' ' } else { b'#' };
            b[0] = b'/';
            b
        })
        .collect();
    others.push([was.as_slice(), b"\n"].concat());
    others.push(was[..62].to_vec());
    for (i, b) in others.iter().enumerate() {
        std::fs::write(&file, b).unwrap();
        // Put back at once, the file would hide it: the module alone has to tell.
        let said = compile(&d).expect_err("compiled from other bytes than those of its digest");
        assert!(
            said.contains("code/big.rs changed since gripforge-build read it"),
            "{i}: {said}"
        );
    }
    std::fs::write(&file, &was).unwrap();
    assert!(
        holds(&compile(&d).unwrap(), &before),
        "put back: it compiles again"
    );
}
