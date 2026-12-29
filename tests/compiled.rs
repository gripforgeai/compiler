//! What rustc read, checked after the compilation (src/compiled.rs). rustc itself compiles each trap, with the options
//! and from the folder cargo gives it: a new rustc that would no longer say something turns this red.
//!
//!   cargo test --test compiled
#![cfg(unix)]

use gripforge_compiler::cli::main as cli;
use gripforge_compiler::compiled::{check, dep_info, unchecked, Checked, Options, RECEIPT};
use std::path::{Path, PathBuf};
use std::process::Command;

fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// `<tmp>/game`: a project, its generated crate cut to one source; `<tmp>/secret*`: out of it.
fn game(name: &str, code: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("gfc-compiled-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let game = base.join("game");
    write(&base.join("secret.txt"), "marker");
    write(&base.join("secret.rs"), "pub const M: u8 = 1;");
    write(&game.join("project.gripforge"), "{}");
    write(&game.join("a file.txt"), "own");
    std::os::unix::fs::symlink(".", game.join("up")).unwrap();
    std::os::unix::fs::symlink("../secret.txt", game.join("link.txt")).unwrap();
    write(&game.join("rules.rs"), code);
    write(
        &game.join(".build/game/src/lib.rs"),
        "#[path = \"../../../rules.rs\"] pub mod rules;",
    );
    game
}

/// Compiles the crate `name` of `src` as cargo does; what rustc says when it refuses.
fn compile(game: &Path, name: &str, src: &str) {
    let krate = game.join(".build/game");
    let deps = target(game).join("debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    let o = Command::new(std::env::var("RUSTC").unwrap_or("rustc".into()))
        .args([
            "--edition=2021",
            "--crate-type=cdylib,rlib",
            "--emit=dep-info,link",
        ])
        .args(["--crate-name", name, src, "--out-dir"])
        .arg(&deps)
        .current_dir(&krate)
        .env("CARGO_PKG_VERSION", "1.0.0")
        .env("GF_TEST_TOKEN", "marker")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

/// Where cargo writes: beside the project, never in it.
fn target(game: &Path) -> PathBuf {
    game.parent().unwrap().join("target")
}

fn checked(game: &Path) -> Checked {
    check(&Options {
        project: Some(game.into()),
        targets: vec![target(game)],
        ..Default::default()
    })
}

fn codes(c: &Checked) -> Vec<&str> {
    c.issues
        .iter()
        .map(|i| i["code"].as_str().unwrap())
        .collect()
}

#[test]
fn what_rustc_read_out_of_the_project_refuses_the_game() {
    let outside = "compiled_reads_outside";
    let env = "compiled_reads_environment";
    let traps = [
        (
            r#"pub const A: &str = include_str!("../secret.txt");"#,
            outside,
        ),
        (
            r#"pub const A: &[u8] = include_bytes!("link.txt");"#,
            outside,
        ),
        (
            r#"pub const A: &str = include_str!("up/../secret.txt");"#,
            outside,
        ),
        (r#"include!("../secret.rs");"#, outside),
        (r#"#[path = "../secret.rs"] pub mod m;"#, outside),
        (
            r#"#![debugger_visualizer(gdb_script_file = "../secret.txt")]"#,
            outside,
        ),
        (
            "#!/*\npub const A: &str = include_str!(\"../secret.txt\");",
            outside,
        ),
        (
            "pub const A: &str = include_str\u{200e}!(\"../secret.txt\");",
            outside,
        ),
        // What a reading of the text does not see: a macro that is handed the name.
        (
            r#"macro_rules! m { ($i:ident) => { $i!("../secret.rs"); } } m!(include);"#,
            outside,
        ),
        (
            r#"macro_rules! m { ($i:ident) => { $i!("GF_TEST_TOKEN") } } pub const A: &str = m!(env);"#,
            env,
        ),
        (
            r#"use core::env as e; pub const A: &str = e!("GF_TEST_TOKEN");"#,
            env,
        ),
        (
            r#"pub const A: Option<&str> = option_env!("GF_TEST_TOKEN");"#,
            env,
        ),
        (r#"core::arch::global_asm!("");"#, "compiled_assembler"),
        (
            r#"use core::arch::asm as z; pub fn f() { unsafe { z!("") } }"#,
            "compiled_assembler",
        ),
    ];
    for (i, (trap, code)) in traps.iter().enumerate() {
        let game = game(&format!("trap-{i}"), trap);
        compile(&game, "gfkit_game_main", "src/lib.rs");
        let c = checked(&game);
        assert!(!c.ok && codes(&c).contains(code), "{trap}: {:?}", c.issues);
        assert!(
            !format!("{:?}", c.issues).contains("marker"),
            "the value is shown"
        );
    }
}

/// A project may bring a list that says all is well, with nothing compiled: only what cargo wrote out of it counts, and
/// a list goes with the module it names.
#[test]
fn a_list_without_its_module_proves_nothing() {
    let game = game("planted", "");
    let list = |at: &Path, module: &str| {
        let src = game.join(".build/game/src/lib.rs");
        let (d, src) = (at.join("gfkit_game_main.d"), src.display());
        write(
            &d,
            &format!("{}: {src}\n\n{module}: {src}\n\n{src}:\n", d.display()),
        );
    };
    let brought = game.join(".build/game/target");
    let deps = brought.join("debug/deps");
    list(&deps, &deps.join("libgfkit_game_main.so").to_string_lossy());
    write(&deps.join("libgfkit_game_main.so"), "");
    let by = |targets: Vec<PathBuf>| {
        check(&Options {
            project: Some(game.clone()),
            targets,
            ..Default::default()
        })
    };
    assert!(!by(vec![]).ok, "no folder given");
    assert!(!by(vec![brought.clone()]).ok, "a folder of the project");
    std::os::unix::fs::symlink(&brought, game.parent().unwrap().join("link")).unwrap();
    assert!(
        !by(vec![game.parent().unwrap().join("link")]).ok,
        "by a link too"
    );
    // Compiled elsewhere, as it should: the one brought is refused all the same, cargo could have taken it.
    compile(&game, "gfkit_game_main", "src/lib.rs");
    assert_eq!(codes(&checked(&game)), ["crate_file_foreign"]);
    std::fs::remove_dir_all(&brought).unwrap();
    assert!(checked(&game).ok);

    // The list names no module, one that is not there, one elsewhere, one from before it (a compilation that failed).
    let deps = target(&game).join("debug/deps");
    let module = deps.join("libgfkit_game_main.so");
    let elsewhere = game.join("x.so");
    write(&elsewhere, "");
    let gone = deps.join("gone.so");
    for named in ["/t/libgfkit_game_main.rlib".into(), gone.clone(), elsewhere] {
        list(&deps, &named.to_string_lossy());
        write(&module, "");
        assert_eq!(codes(&checked(&game)), ["compiled_unproven"], "{named:?}");
    }
    list(&deps, &module.to_string_lossy());
    write(&module, "");
    assert!(checked(&game).ok);
    std::fs::File::options()
        .append(true)
        .open(&module)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert_eq!(codes(&checked(&game)), ["compiled_unproven"]);
}

/// The lexer that splits the Rust of a game is the one of the rustc that compiles it: raised together.
#[test]
fn the_lexer_is_the_one_of_the_rustc_that_is_pinned() {
    // For another rustc: the version of ra-ap-rustc_lexer whose src/lib.rs is compiler/rustc_lexer/src/lib.rs at the
    // tag of that rustc (compare the two files), then both versions here and in Cargo.toml.
    const PAIR: (&str, &str) = ("1.99.0", "0.174.0");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
    for f in ["rust-toolchain.toml", "sdk/rust-toolchain.toml"] {
        let channel = format!("channel = \"{}\"", PAIR.0);
        assert!(
            read(f).lines().any(|l| l == channel),
            "{f} is no longer rustc {}: raise ra-ap-rustc_lexer with it",
            PAIR.0
        );
    }
    let locked = format!("name = \"ra-ap-rustc_lexer\"\nversion = \"{}\"\n", PAIR.1);
    assert!(
        read("Cargo.lock").replace('\r', "").contains(&locked),
        "ra-ap-rustc_lexer is no longer the one of rustc {}",
        PAIR.0
    );
}

#[test]
fn a_game_that_reads_its_own_files_is_accepted() {
    let game = game(
        "own",
        r#"pub const A: &str = include_str!("a file.txt"); pub const V: &str = env!("CARGO_PKG_VERSION");
        pub const N: Option<&str> = option_env!("GF_TEST_NOT_SET"); pub fn f(env: u8, asm: u8) -> u8 { env + asm }"#,
    );
    // Nothing compiled yet: nothing proved.
    assert_eq!(codes(&checked(&game)), ["compiled_unproven"]);
    compile(&game, "gfkit_game_main", "src/lib.rs");
    let c = checked(&game);
    assert!(c.ok && c.issues.is_empty(), "{:?}", c.issues);
    assert_eq!((c.crates, c.game, c.files), (1, 1, 3));

    // By the command line too.
    let run = |more: &[&str]| {
        let mut a = vec![
            "check-compiled".to_string(),
            game.to_string_lossy().into_owned(),
        ];
        if !more.contains(&"--target-dir") {
            a.extend([
                "--target-dir".into(),
                target(&game).to_string_lossy().into_owned(),
            ]);
        }
        a.extend(more.iter().map(|s| s.to_string()));
        cli(&a, &mut |_| {}, &mut |_| {})
    };
    assert_eq!(run(&["--json"]), 0);
    assert_eq!(run(&["--target-dir", "/no/such/folder"]), 1);
    assert_eq!(run(&["--nope"]), 2);
    let alone = [
        "check-compiled".to_string(),
        game.to_string_lossy().into_owned(),
    ];
    assert_eq!(
        cli(&alone, &mut |_| {}, &mut |_| {}),
        2,
        "--target-dir is asked"
    );

    // Each folder given has to prove the game: one that says nothing is not covered by another.
    let own = target(&game);
    let own = own.to_str().unwrap();
    assert_eq!(run(&["--target-dir", own, "--target-dir", "/no/such"]), 1);

    // The receipt of the module made of it: written when it is accepted, gone when the module or the game is refused.
    let web = game.parent().unwrap().join("web");
    let given = ["--module", web.to_str().unwrap()];
    assert_eq!(run(&given), 1, "no module there");
    write(&web.join("g.wasm"), "wasm");
    let entry =
        r#"{ "kits": { "game.main": { "wasm": "g.wasm", "shared": { "wasm": "g.wasm" } } } }"#;
    write(&web.join("kit-modules.json"), entry);
    assert!(unchecked(&web).is_some());
    assert_eq!(run(&given), 0);
    assert_eq!(unchecked(&web), None);
    write(&web.join("g.wasm"), "other");
    assert!(unchecked(&web).is_some(), "another module");
    assert_eq!(run(&given), 0);
    assert_eq!(
        run(&[given[0], given[1], "--target-dir", "/no/such"]),
        1,
        "refused"
    );
    assert!(!web.join(RECEIPT).exists());

    // The code changed since: what is there was compiled from something else (a compilation that failed leaves it).
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let touch = |at| {
        std::fs::File::options()
            .append(true)
            .open(game.join("rules.rs"))
            .unwrap()
            .set_modified(at)
            .unwrap()
    };
    touch(later);
    assert_eq!(codes(&checked(&game)), ["compiled_unproven"]);
    touch(std::time::UNIX_EPOCH);

    // A crate of the project's folder: code of its own, said; refused when the caller gives the kits.
    write(&game.join("kits/one/lib.rs"), "pub fn f() {}");
    compile(
        &game,
        "gfkit_one",
        game.join("kits/one/lib.rs").to_str().unwrap(),
    );
    let c = checked(&game);
    assert!(
        c.ok && codes(&c) == ["compiled_project_crate"],
        "{:?}",
        c.issues
    );
    assert_eq!(
        run(&["--kits-path", game.parent().unwrap().to_str().unwrap()]),
        0,
        "the kits are the caller's"
    );
    assert_eq!(run(&["--kits-path", "/no/such/folder"]), 1);

    // A name the list of rustc cannot write without doubt.
    write(&game.join("a\nb"), "");
    assert_eq!(codes(&checked(&game)), ["compiled_unproven"]);
}

#[test]
fn a_list_that_is_not_what_rustc_writes_is_refused() {
    let good = "/t/a.d: src/lib.rs a\\ b\n\n/t/a.rlib: src/lib.rs a\\ b\n\nsrc/lib.rs:\na\\ b:\n\n# env-dep:X=1\n# env-dep:Y\n";
    let i = dep_info(good).unwrap().unwrap();
    assert_eq!(i.files, ["src/lib.rs", "a b"]);
    assert_eq!(i.env, [("X".to_string(), true), ("Y".to_string(), false)]);
    assert_eq!(dep_info("/t/a.rlib: /x/lib.rs\n"), Ok(None), "cargo's own");
    for bad in [
        "",
        "/t/a.d: src/lib.rs hidden\n\nsrc/lib.rs:\n",
        "/t/a.d: src/lib.rs\n",
        "/t/a.d: src/lib.rs\n\nsrc/lib.rs:\n# other\n",
    ] {
        assert!(dep_info(bad).is_err(), "{bad:?}");
    }
}
