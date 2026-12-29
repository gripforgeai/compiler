//! The command line of `gripforge-build` (`gripforge project build`): [`main`] answers the exit code (0 built or
//! checked, 1 the project has errors, 2 a wrong command line) and writes through `out` / `err`, so that the tests run
//! it in process.
//!
//!   gripforge-build [<project.gripforge | folder>] [--out <dir>] [--kits-path <dir>] [--root <dir>]... [--sdk <dir>] [--sdk-rev <rev>]
//!                   [--check | --resolve] [--target <target>]... [--dev] [--lenient] [--json] [--compress-textures | --no-compress-textures] [--compress-textures-url <url>]
//!   gripforge-build export …    a playable archive from an SDK already built, nothing compiled (crate::export)
//!   gripforge-build check-compiled …   after cargo: what rustc read to compile the game (crate::compiled)

use crate::build::{build, BuildOptions};
use serde_json::Value as Json;
use std::path::PathBuf;

pub const USAGE: &str = "usage: gripforge-build [<project.gripforge | folder>] [--out <dir>] [--kits-path <dir>] [--root <dir>]... [--sdk <dir>] [--sdk-rev <rev>] [--check | --resolve] [--target <target>]... [--dev] [--lenient] [--json] [--compress-textures | --no-compress-textures] [--compress-textures-url <url>]\n       gripforge-build export --help\n       gripforge-build check-compiled --help";

/// What a command line asks.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub project: Option<String>,
    pub out: Option<String>,
    pub kits_path: Option<String>,
    /// `--root <dir>`, repeatable: the folders out of the project it may read (crate::reach).
    pub roots: Vec<String>,
    pub sdk: Option<String>,
    pub sdk_rev: Option<String>,
    pub check: bool,
    pub resolve: bool,
    pub dev: bool,
    pub lenient: bool,
    pub json: bool,
    pub compress_textures: bool,
    pub compress_textures_url: Option<String>,
    /// `--target <target>`, repeatable: the targets the kits installed are checked for (`kit_required`); none: the
    /// targets a build makes (`bevy-web`, `bevy`: crate::core::DEFAULT_TARGETS).
    pub targets: Vec<String>,
    pub help: bool,
    pub version: bool,
}

/// The options of a command line, or what is wrong with it.
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(x) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match x.as_str() {
            "--out" => a.out = Some(value(x)?),
            "--kits-path" => a.kits_path = Some(value(x)?),
            "--root" => a.roots.push(value(x)?),
            "--sdk" => a.sdk = Some(value(x)?),
            "--sdk-rev" => a.sdk_rev = Some(value(x)?),
            "--check" => a.check = true,
            "--target" => a.targets.push(value(x)?),
            "--resolve" => a.resolve = true,
            "--dev" => a.dev = true,
            "--lenient" => a.lenient = true,
            "--json" => a.json = true,
            "--compress-textures" => a.compress_textures = true,
            "--no-compress-textures" => a.compress_textures = false,
            "--compress-textures-url" => a.compress_textures_url = Some(value(x)?),
            "--help" | "-h" => a.help = true,
            "--version" | "-V" => a.version = true,
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => match &a.project {
                None => a.project = Some(s.to_string()),
                Some(p) => return Err(format!("one project only (got {p} and {s})")),
            },
        }
    }
    Ok(a)
}

/// Runs the command; answers its exit code.
pub fn main(argv: &[String], out: &mut dyn FnMut(&str), err: &mut dyn FnMut(&str)) -> i32 {
    if let Some(("export", rest)) = argv.split_first().map(|(a, r)| (a.as_str(), r)) {
        return crate::export::cli::main(rest, out, err);
    }
    if let Some(("check-compiled", rest)) = argv.split_first().map(|(a, r)| (a.as_str(), r)) {
        return crate::compiled::main(rest, out, err);
    }
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            err(&format!("gripforge-build: {e}"));
            err(USAGE);
            return 2;
        }
    };
    if a.help {
        out(USAGE);
        return 0;
    }
    if a.version {
        out(crate::core::COMPILER_VERSION);
        return 0;
    }
    if a.resolve {
        // The project resolved and the tolerant validator's issues, as JSON: what the development mode of the kits
        // makes of it (the parity test of the kits repository compares the two).
        let answer = crate::build::resolved(&BuildOptions {
            project: a.project.map(PathBuf::from),
            kits_path: a.kits_path.map(PathBuf::from),
            roots: a.roots.into_iter().map(PathBuf::from).collect(),
            ..Default::default()
        });
        out(&crate::json::pretty(&answer));
        return if answer["ok"] == true { 0 } else { 1 };
    }
    let r = build(&BuildOptions {
        project: a.project.map(PathBuf::from),
        out: a.out.map(PathBuf::from),
        kits_path: a.kits_path.map(PathBuf::from),
        roots: a.roots.into_iter().map(PathBuf::from).collect(),
        sdk: a.sdk.map(PathBuf::from),
        sdk_rev: a.sdk_rev,
        lenient: a.lenient,
        check: a.check,
        dev: a.dev,
        compress_textures: a.compress_textures,
        compress_textures_url: a.compress_textures_url,
        targets: a.targets,
    });
    let name = r.project_name.clone().unwrap_or_else(|| "project".into());
    if a.json {
        out(&crate::json::pretty(&crate::report::report(&r)));
    } else {
        for i in &r.issues {
            err(&crate::report::line(i, &name));
        }
        let errors = r.issues.iter().filter(|i| i["level"] == "error").count();
        let warnings = r.issues.len() - errors;
        if r.ok {
            let what = if a.check {
                "checked".to_string()
            } else {
                format!(
                    "generated in {}",
                    r.out
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                )
            };
            let steps: Vec<String> = r
                .steps
                .iter()
                .map(|s| format!("{} {} ms", s["name"].as_str().unwrap_or(""), s["ms"]))
                .collect();
            // The targets the kits were checked for (kit_required), said: the default ones when none was given.
            let targets = r
                .steps
                .iter()
                .find_map(|s| s["targets"].as_array())
                .map(|t| {
                    t.iter()
                        .filter_map(Json::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            err(&format!(
                "{name}: {what} ({warnings} warning(s)), kits checked for {targets} — {}",
                steps.join(", ")
            ));
        } else {
            err(&format!("{name}: {errors} error(s), {warnings} warning(s) — nothing generated; fix the project and build again"));
        }
    }
    if r.ok {
        0
    } else {
        1
    }
}
