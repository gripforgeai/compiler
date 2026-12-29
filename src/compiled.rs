//! `gripforge-build check-compiled`: after cargo compiled the game, what did rustc read? rustc writes beside each crate
//! it compiles a `.d` file (its dep-info) with every file it opened (`include!`, `include_str!`, `include_bytes!`, the
//! modules, `#[path]`, a file of `debugger_visualizer`) and every variable of the environment it was asked (`env!`,
//! `option_env!`), whatever macro or link led there. The compiled game is refused when a file out of the project, the
//! kits and the dependencies is in one, or a variable of the machine.
//!
//! What a `.d` does not hold, and how it is closed here:
//!   - the files the assembler reads (`.incbin`): the text of every file the project gave to rustc is searched for the
//!     assembler ([`crate::rust_reads::assembler`]);
//!   - what a procedural macro or a build script reads by itself: that is code run on the machine. The game's crate has
//!     none; a crate the project brings (a kit in its folder) is a warning, an error when the caller gives the kits.
//!
//! Nothing is compiled nor run here. A variable is named, its value never shown.

use crate::build::crate_dir;
use crate::crate_gen::LIBRARY;
use crate::json::pretty;
use crate::project::{absolute, find_kits_dir, project_file, BuildError};
use crate::rust_reads::{assembler, PACKAGE};
use serde_json::{json, Value as Json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: gripforge-build check-compiled [<project.gripforge | folder>] --target-dir <dir>... [--out <dir>] [--dev] [--kits-path <dir>] [--sdk <dir>] [--allow-dir <dir>]... [--allow-env <NAME>]... [--module <dir>] [--json]
         after cargo: refuses the compiled game when rustc read a file out of the project, the kits and the dependencies, or a
         variable of the machine. --target-dir: where cargo wrote, a new folder out of the project. --out, --dev,
         --kits-path, --sdk: as given to the build. --module: the folder of the module made of it (kit-modules.json); accepted, it
         gets the receipt an export asks for.";

/// What the caller says of the compilation.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub project: Option<PathBuf>,
    /// The folders cargo wrote in, out of the project: what is in it may have come with it. No default.
    pub targets: Vec<PathBuf>,
    pub out: Option<PathBuf>,
    pub dev: bool,
    pub kits_path: Option<PathBuf>,
    pub sdk: Option<PathBuf>,
    /// Other folders the dependencies may be read from (never the code of the project).
    pub dirs: Vec<PathBuf>,
    /// Other variables the dependencies may read (never the code of the project).
    pub env: Vec<String>,
}

/// The receipt of an accepted game, beside the module made of what was compiled: the SHA-256 of `kit-modules.json` and of
/// the files it names. An export takes no module without it. It is a step nobody can forget, not a signature: a project may
/// bring a module and its receipt, but then nothing of this machine is in them.
pub const RECEIPT: &str = "compiled-check.json";

/// The files of a module folder and their SHA-256, or the one that cannot be read.
fn sums(folder: &Path) -> Result<Json, String> {
    let read = |name: &str| {
        std::fs::read(folder.join(name)).map_err(|e| format!("{name} cannot be read: {e}"))
    };
    let manifest = read("kit-modules.json")?;
    let m: Json =
        serde_json::from_slice(&manifest).map_err(|e| format!("kit-modules.json: {e}"))?;
    let mut out = json!({ "kit-modules.json": crate::export::sha256(&manifest) });
    fn names<'a>(entry: &'a Json, out: &mut Vec<&'a str>) {
        for (k, v) in entry.as_object().into_iter().flatten() {
            match v {
                Json::String(s) if k == "wasm" || k == "api" => out.push(s),
                Json::Object(_) => names(v, out),
                _ => {}
            }
        }
    }
    let mut files = Vec::new();
    names(&m["kits"], &mut files);
    for f in files {
        if crate::export::zip::path_problem(f).is_some() {
            return Err(format!("{f:?} is not a file of the folder"));
        }
        out[f] = json!(crate::export::sha256(&read(f)?));
    }
    Ok(out)
}

/// Why the module in `folder` has no right receipt, or `None`.
pub fn unchecked(folder: &Path) -> Option<String> {
    let receipt = std::fs::read(folder.join(RECEIPT))
        .ok()
        .and_then(|b| serde_json::from_slice::<Json>(&b).ok());
    let Some(receipt) = receipt else {
        return Some(format!("there is no {RECEIPT} beside it"));
    };
    match sums(folder) {
        Err(why) => Some(why),
        Ok(now) if receipt["ok"] == true && receipt["module"] == now => None,
        Ok(_) => Some(format!("{RECEIPT} is of another module")),
    }
}

/// What a `.d` of rustc holds.
#[derive(Debug, Default, PartialEq)]
pub struct DepInfo {
    /// What rustc wrote: this list, the module, the library.
    pub outputs: Vec<String>,
    pub files: Vec<String>,
    /// The variables asked, and whether they were set.
    pub env: Vec<(String, bool)>,
}

/// Reads a `.d`: `Ok(None)` when it is one of cargo's (a summary for other tools, without the variables), `Err` when it
/// is not what rustc writes: each output and its files on one line, then each file alone, then the variables.
pub fn dep_info(text: &str) -> Result<Option<DepInfo>, &'static str> {
    let mut lines = text.lines().filter(|l| !l.is_empty());
    let first = lines.next().ok_or("is empty")?;
    if !first.contains(".d: ") && !first.ends_with(".d:") {
        return Ok(None);
    }
    let (mut rules, mut files, mut info) = (vec![first], Vec::new(), DepInfo::default());
    for l in lines {
        if let Some(v) = l.strip_prefix("# env-dep:") {
            let (name, set) = v.split_once('=').map_or((v, false), |(n, _)| (n, true));
            info.env.push((name.into(), set));
        } else if l.starts_with('#') {
            return Err("holds a line this version does not know");
        } else if let Some(f) = l.strip_suffix(':').filter(|f| !f.contains(": ")) {
            files.push(f);
        } else {
            rules.push(l);
        }
    }
    // The two lists rustc writes are the same: a name made to look like another line would part them.
    let all = format!(": {}", files.join(" "));
    if files.is_empty() || !rules.iter().all(|r| r.ends_with(&all)) {
        return Err("does not list its files as rustc does");
    }
    let plain = |f: &str| f.replace("\\ ", " ");
    info.files = files.iter().map(|f| plain(f)).collect();
    let output = |r: &&str| plain(&r[..r.len() - all.len()]);
    info.outputs = rules.iter().map(output).collect();
    Ok(Some(info))
}

/// The variables cargo gives every crate, made from its Cargo.toml and its folders.
fn of_cargo(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "CARGO_CRATE_NAME",
        "CARGO_MANIFEST_DIR",
        "CARGO_MANIFEST_PATH",
        "CARGO_PRIMARY_PACKAGE",
        "OUT_DIR",
    ];
    name.starts_with(PACKAGE) || NAMES.contains(&name)
}

/// What the check answers.
#[derive(Debug, Default)]
pub struct Checked {
    pub ok: bool,
    pub issues: Vec<Json>,
    /// The crates read, and those of the game among them.
    pub crates: usize,
    pub game: usize,
    pub files: usize,
    /// The compiled modules of the game a list goes with: what is accepted is these files, and no other.
    pub modules: Vec<PathBuf>,
}

/// The `.d` files under `dir`.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() && e.file_name() != "incremental" => walk(&p, found),
            Ok(t) if t.is_file() && p.extension().is_some_and(|x| x == "d") => found.push(p),
            _ => {}
        }
    }
}

/// A name of the project a `.d` cannot write without doubt: rustc escapes the spaces only.
fn doubtful(dir: &Path, skip: &[PathBuf]) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|e| {
            let (p, name) = (e.path(), e.file_name());
            let bad = |c: char| c.is_control() || (c == '\\' && !cfg!(windows));
            if name.to_string_lossy().contains(bad) {
                return Some(p);
            }
            let inside = e.file_type().is_ok_and(|t| t.is_dir()) && !skip.contains(&p);
            inside.then(|| doubtful(&p, skip)).flatten()
        })
}

pub fn check(o: &Options) -> Checked {
    let mut r = Checked::default();
    let file = match project_file(o.project.as_deref()) {
        Ok(f) => f,
        Err(BuildError(i)) => {
            r.issues.push(i);
            return r;
        }
    };
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| absolute(p));
    let dir = real(file.parent().unwrap_or(Path::new(".")));
    let out = o.out.clone().unwrap_or_else(|| dir.join(".build"));
    let game = real(&crate_dir(&out, o.dev));
    let targets: Vec<PathBuf> = o.targets.iter().map(|t| real(t)).collect();
    let error = |code: &str, at: &Path, message: String, fix: &str| json!({ "level": "error", "code": code, "file": at.to_string_lossy(), "message": message, "fix": fix });
    const AGAIN: &str = "compile the game again in a new folder out of the project, with the rustc of rust-toolchain.toml, and give it by --target-dir";
    if let Some(t) = targets.iter().find(|t| t.starts_with(&dir)) {
        r.issues.push(error(
            "compiled_unproven",
            t,
            format!(
                "{} is in the folder of the project: what is there may have come with it",
                t.display()
            ),
            AGAIN,
        ));
        return r;
    }
    // cargo takes what it finds in a `target/`: one that came with the project is not what was compiled here.
    let brought = game.join("target");
    if game.starts_with(&dir) && brought.symlink_metadata().is_ok() {
        r.issues.push(error("crate_file_foreign", &brought, format!("{} is in the folder of the project, where cargo is not asked to write: it may have come with it", brought.display()),
            "remove it, and compile again with --target-dir, out of the project"));
        return r;
    }
    if let Some(p) = doubtful(&dir, &targets) {
        r.issues.push(error(
            "compiled_unproven",
            &p,
            format!(
                "{p:?} has a sign in its name that the list of files rustc writes does not keep"
            ),
            "rename it, and compile again",
        ));
        return r;
    }

    // What the project brings itself: its files, the crate generated from it, what cargo makes of them.
    let mut own = vec![dir.clone(), game.clone()];
    own.extend(targets.iter().cloned());
    // What is not its choice: the kits and the SDK of the caller, the sources of the packages cargo fetched.
    let mut given: Vec<PathBuf> = [&o.kits_path, &o.sdk]
        .into_iter()
        .flatten()
        .chain(&o.dirs)
        .map(|p| real(p))
        .collect();
    if let (None, Some(k)) = (&o.kits_path, find_kits_dir(&dir)) {
        given.extend(Some(real(&k)).filter(|k| !k.starts_with(&dir)));
    }
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
            Some(PathBuf::from(home).join(".cargo"))
        });
    if let Some(h) = home {
        given.extend(["registry/src", "git/checkouts"].map(|d| real(&h.join(d))));
    }
    let within = |p: &Path, dirs: &[PathBuf]| dirs.iter().any(|d| p.starts_with(d));

    let mut found = Vec::new();
    targets.iter().for_each(|t| walk(t, &mut found));
    found.sort();
    let mut brought = BTreeSet::new();
    let mut proven: BTreeSet<PathBuf> = BTreeSet::new();
    for d in &found {
        let read = std::fs::read_to_string(d).map_err(|_| "cannot be read");
        let info = match read.as_deref().map_err(|e| *e).and_then(dep_info) {
            Ok(Some(i)) => i,
            Ok(None) => continue,
            Err(why) => {
                r.issues.push(error(
                    "compiled_unproven",
                    d,
                    format!("{} {why}", d.display()),
                    AGAIN,
                ));
                continue;
            }
        };
        r.crates += 1;
        r.files += info.files.len();
        let name = d.file_name().unwrap_or_default().to_string_lossy();
        let the_game = name.starts_with(LIBRARY);
        r.game += usize::from(the_game);
        if the_game {
            proven.extend(targets.iter().filter(|t| d.starts_with(t)).cloned());
            // The module the list names: there, beside it, and written after it (a compilation that fails leaves the
            // list without the module, or with a former one).
            let date = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
            let module = info.outputs.iter().map(|f| game.join(f)).find(|p| {
                p.extension()
                    .is_some_and(|x| ["wasm", "so", "dylib", "dll"].iter().any(|e| x == *e))
                    && p.is_file()
                    && p.parent().map(real) == d.parent().map(real)
                    && date(p) >= date(d)
            });
            match module {
                Some(m) => r.modules.push(m),
                None => r.issues.push(error("compiled_unproven", d, format!("the module that {} goes with is not beside it, or is older: the compilation did not end", d.display()), AGAIN)),
            }
        }
        // rustc runs in the folder of the generated crate for it, and gives the others by their whole path.
        let files: Vec<(&String, Option<PathBuf>)> = info
            .files
            .iter()
            .map(|f| (f, game.join(f).canonicalize().ok()))
            .collect();
        let of_project = |p: &Path| {
            p.starts_with(&dir)
                && !within(p, &given)
                && !p.starts_with(&game)
                && !within(p, &targets)
        };
        let project = the_game
            || files
                .iter()
                .any(|(_, p)| p.as_deref().is_some_and(of_project));
        if project && !the_game {
            brought.insert(name.trim_end_matches(".d").to_string());
        }
        for (f, p) in &files {
            let Some(p) = p else {
                r.issues.push(error(
                    "compiled_unproven",
                    d,
                    format!("rustc read {f:?}, which is not there any more"),
                    AGAIN,
                ));
                continue;
            };
            if !(within(p, &own) || (!project && within(p, &given))) {
                r.issues.push(error("compiled_reads_outside", d, format!("rustc read {f:?}, which is out of {}", if project { "the project" } else { "the project, the kits and the dependencies" }),
                    "do not use what was compiled; the code of a game reads the files of its project only (a folder of dependencies kept elsewhere: --allow-dir)"));
            }
        }
        let date = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
        let newer = |p: &&PathBuf| date(p) > date(d);
        if let Some(p) = files
            .iter()
            .filter_map(|(_, p)| p.as_ref())
            .find(newer)
            .filter(|_| the_game)
        {
            r.issues.push(error(
                "compiled_unproven",
                d,
                format!("{} changed after this was compiled", p.display()),
                AGAIN,
            ));
        }
        for (v, set) in &info.env {
            let allowed = of_cargo(v) || (!project && o.env.contains(v));
            if *set && !allowed {
                r.issues.push(error("compiled_reads_environment", d, format!("the variable {v} of the machine was written into the compiled code"),
                    "do not use what was compiled; run cargo with only the variables it needs (a variable a dependency needs: --allow-env)"));
            }
        }
        // rustc says nothing of what the assembler reads: every text the project gave it is searched.
        if project {
            let texts: Vec<(&String, String)> = files
                .iter()
                .filter_map(|(f, p)| Some((*f, std::fs::read_to_string(p.as_ref()?).ok()?)))
                .collect();
            if let Some((i, w)) = assembler(texts.iter().map(|(_, t)| t.as_str())) {
                r.issues.push(error("compiled_assembler", d, format!("{:?} uses {w}: the assembler can read any file, and rustc does not say which", texts[i].0),
                    "do not use what was compiled; write the code without the assembler"));
            }
        }
    }
    for t in targets.iter().filter(|t| !proven.contains(*t)) {
        r.issues.push(error("compiled_unproven", t, format!("no list of files of the game ({LIBRARY}*.d) in {}: nothing proves what was compiled", t.display()), AGAIN));
    }
    if !brought.is_empty() {
        let names = brought.into_iter().collect::<Vec<_>>().join(", ");
        r.issues.push(json!({ "level": if o.kits_path.is_some() { "error" } else { "warning" }, "code": "compiled_project_crate", "file": dir.to_string_lossy(),
            "message": format!("crates of the folder of the project were compiled with the game ({names}): a build script or a procedural macro of theirs is code that ran, and what it read is written nowhere"),
            "fix": "for a project received from someone else, give the kits (--kits-path, to the build and to this check)" }));
    }
    r.ok = !r.issues.iter().any(|i| i["level"] == "error");
    r
}

pub fn main(argv: &[String], out: &mut dyn FnMut(&str), err: &mut dyn FnMut(&str)) -> i32 {
    let (mut o, mut as_json, mut wrong) = (Options::default(), false, None);
    let mut module: Option<PathBuf> = None;
    let mut it = argv.iter();
    while let Some(x) = it.next() {
        let mut value = || {
            let v = it.next().cloned();
            if v.is_none() {
                wrong = Some(format!("{x} needs a value"));
            }
            v.unwrap_or_default()
        };
        match x.as_str() {
            "--target-dir" => o.targets.push(value().into()),
            "--out" => o.out = Some(value().into()),
            "--dev" => o.dev = true,
            "--kits-path" => o.kits_path = Some(value().into()),
            "--sdk" => o.sdk = Some(value().into()),
            "--allow-dir" => o.dirs.push(value().into()),
            "--allow-env" => o.env.push(value()),
            "--module" => module = Some(value().into()),
            "--json" => as_json = true,
            "--help" | "-h" => {
                out(USAGE);
                return 0;
            }
            s if s.starts_with('-') => wrong = Some(format!("unknown option {s}")),
            s if o.project.is_none() => o.project = Some(s.into()),
            s => wrong = Some(format!("one project only (got {s} too)")),
        }
    }
    if let Some(e) = wrong {
        err(&format!("gripforge-build check-compiled: {e}"));
        err(USAGE);
        return 2;
    }
    if o.targets.is_empty() {
        err("gripforge-build check-compiled: --target-dir is needed: the folder cargo wrote in, out of the project");
        err(USAGE);
        return 2;
    }
    let mut r = check(&o);
    let mut answer = json!({ "schema": "gripforge.compiled-check/1", "ok": r.ok, "crates": r.crates, "game": r.game, "files": r.files, "modules": r.modules });
    if let Some(m) = &module {
        let receipt = m.join(RECEIPT);
        // An older receipt never stays beside a module that was refused.
        let _ = std::fs::remove_file(&receipt);
        let sealed = r.ok.then(|| {
            answer["module"] = sums(m)?;
            std::fs::write(&receipt, pretty(&answer)).map_err(|e| e.to_string())
        });
        if let Some(Err(why)) = sealed {
            r.ok = false;
            r.issues.push(json!({ "level": "error", "code": "compiled_unproven", "file": m.to_string_lossy(),
                "message": format!("the module cannot get its receipt: {why}"), "fix": "give the folder of kit-modules.json, made of what was compiled" }));
        }
    }
    if as_json {
        answer["ok"] = json!(r.ok);
        answer["issues"] = json!(r.issues);
        out(&pretty(&answer));
    } else {
        for i in &r.issues {
            err(&crate::report::line(i, "check-compiled"));
        }
        err(&format!(
            "check-compiled: {}, {} crate(s), {} file(s) read by rustc",
            if r.ok { "accepted" } else { "refused" },
            r.crates,
            r.files
        ));
    }
    i32::from(!r.ok)
}
