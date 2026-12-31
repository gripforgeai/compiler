//! `gripforge project build` as a function: project.gripforge → strict check by the common core → the game.json of the
//! built game (scenes lowered for game.engine, dev.builder left out, the game's module in the lock) → the Rust of each
//! scene by the generator (`init_scene.rs`) → the crate of the game's module (`module.rs`, `lib.rs`, `Cargo.toml`), with
//! the game's code the project declares in `sources` taken by path (crate::sources). Everything lands in `<out>`
//! (default `.build/` beside the project); nothing is compiled here, the creator's files are never written.
//!
//!   .build/game.json        what the players load (no scene file read at run time)
//!   .build/game/            the crate of the game's module, compiled by the game's own build
//!   .build/build.json       the report (gripforge.build-report/1): issues, steps, times, files
//!   (read)  .build/hud/<id>/  the asset HUD the project built itself (webui/): named by its slot in game.json (crate::hud)
//!
//! Never panics for a problem of the project: every problem is an issue of the result (file, scene, element,
//! property, what is expected).

use crate::access::resolve;
use crate::crate_gen::{sdk_of, write_crate, GAME_MODULE};
use crate::json::pretty;
use crate::project::{
    project_file, project_files_in, project_kits, read_project, read_project_in, BuildError,
};
use crate::reach::{normalize, refused, with_roots, Reach};
use serde_json::{json, Map, Value as Json};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What a build is asked.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// The project file or its folder (default: the current folder).
    pub project: Option<PathBuf>,
    /// The output folder (default `.build/` beside the project).
    pub out: Option<PathBuf>,
    /// The folder of the kits (`<kit>/kit.api.json` and its accessor `<kit>/access/rust`), instead of the kits downloaded
    /// into the project (`kits/`, `.gripforge/kits/`): the kits of the sources, for the demos of the kits repository.
    pub kits_path: Option<PathBuf>,
    /// Folders out of the project it may read (its included files, its scene files), given by who runs the compiler
    /// (`--root`), never by the project; empty: its own folder only (crate::reach).
    pub roots: Vec<PathBuf>,
    /// A kits SDK checkout the generated crate takes its SDK crates from (else git at `sdk_rev`).
    pub sdk: Option<PathBuf>,
    /// The revision of the kits SDK the generated crate takes by git.
    pub sdk_rev: Option<String>,
    /// The tolerant validator's warnings stay warnings (like the development mode).
    pub lenient: bool,
    /// Only the strict check: nothing written.
    pub check: bool,
    /// The module of the game's code for the development mode (`<out>/dev/game`): the game's code only, no scene
    /// posed (dev.builder poses them), no game.json. Refused without `sources`.
    pub dev: bool,
    /// Sends the GLB without a compressed copy to the public texture route (off by default: the build stays offline).
    pub compress_textures: bool,
    /// The route (default [`crate::textures::DEFAULT_URL`]).
    pub compress_textures_url: Option<String>,
    /// The targets the kits installed are checked for (`kit_required`, `--target`); empty: the targets a build makes
    /// ([`crate::core::DEFAULT_TARGETS`]).
    pub targets: Vec<String>,
}

/// What a build answers.
#[derive(Debug, Clone, Default)]
pub struct BuildResult {
    pub ok: bool,
    pub issues: Vec<Json>,
    pub steps: Vec<Json>,
    pub artifacts: Map<String, Json>,
    pub project_name: Option<String>,
    pub project: Option<PathBuf>,
    pub out: Option<PathBuf>,
    /// The texture compression report (`--compress-textures`).
    pub textures: Option<Json>,
}

fn failed(issues: Vec<Json>, steps: Vec<Json>, file: Option<&Path>) -> BuildResult {
    BuildResult {
        ok: false,
        issues,
        steps,
        project_name: file
            .and_then(|f| f.file_name())
            .map(|n| n.to_string_lossy().into_owned()),
        project: file.map(Path::to_path_buf),
        ..Default::default()
    }
}

/// Builds (or only checks) a project.
pub fn build(o: &BuildOptions) -> BuildResult {
    let mut steps = Vec::new();
    let file = match project_file(o.project.as_deref()) {
        Ok(f) => f,
        Err(BuildError(i)) => return failed(vec![i], steps, None),
    };
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let t0 = Instant::now();
    // The keys written twice, in the project and the files it includes: a build accepts no guess.
    let mut twice = Vec::new();
    let read = (|| -> Result<_, BuildError> {
        let reach = with_roots(&dir, &o.roots)?;
        let project = read_project_in(&file, &file, "file_not_json", None, &mut twice)?;
        let files = project_files_in(&project, &reach, &mut twice)?;
        crate::hud::check(&reach, &file)?;
        let folders = project_kits(o.kits_path.as_deref(), &reach)?;
        let kits: Vec<Json> = folders.iter().map(|(_, k)| k.clone()).collect();
        Ok((reach, project, files, kits, folders))
    })();
    let (reach, project, files, kits, folders) = match read {
        Ok(r) => r,
        Err(BuildError(i)) => return failed(vec![i], steps, Some(&file)),
    };
    steps.push(json!({ "name": "read", "ms": t0.elapsed().as_millis() as u64, "kits": kits.len(), "files": files.len() }));
    let incompatible: Vec<Json> = kits.iter().filter(|k| k["schema"] != "gripforge.kit-api/1").map(|k| json!({
        "level": "error", "code": "kits_incompatible", "field": format!("kits.{}.schema", k["id"].as_str().unwrap_or("?")),
        "message": format!("the kit {} describes itself with {}, this compiler reads gripforge.kit-api/1", k["id"].as_str().unwrap_or("(no id)"), k["schema"]),
        "fix": "use kits made for gripforge.kit-api/1, or a version of gripforge-build made for these kits" })).collect();
    if !incompatible.is_empty() {
        return failed(incompatible, steps, Some(&file));
    }

    let t0 = Instant::now();
    let op = if o.check { "check" } else { "code" };
    let targets: Vec<&str> = if o.targets.is_empty() {
        crate::core::DEFAULT_TARGETS.to_vec()
    } else {
        o.targets.iter().map(String::as_str).collect()
    };
    let mut answer = crate::core::run(
        &json!({ "op": op, "project": project, "files": files, "kits": kits, "lenient": o.lenient, "targets": targets }),
    );
    steps.push(json!({ "name": if o.check { "check" } else { "check+generate" }, "ms": t0.elapsed().as_millis() as u64, "errors": answer["errors"].as_u64().unwrap_or(0), "targets": targets }));
    let mut issues: Vec<Json> = answer["issues"].as_array().cloned().unwrap_or_default();
    let guessed = !o.lenient && !twice.is_empty();
    if guessed {
        for i in &mut twice {
            i["level"] = json!("error");
            i["promoted"] = json!(true);
        }
    }
    issues.append(&mut twice);
    let mut r = failed(issues, steps, Some(&file));
    if answer["ok"] != true || guessed {
        return r;
    }
    // The accessor of each kit of the built game: its lock (a build), else the kits the project installs (a check);
    // the development kits are left out of the game, game.main is this crate.
    let ids = |v: Option<&Json>| -> Vec<String> {
        v.and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str().or_else(|| k["id"].as_str()))
            .filter(|k| *k != GAME_MODULE && !crate::core::DEV_KITS.contains(k))
            .map(String::from)
            .collect()
    };
    let wanted = match answer.pointer("/game/lock/order") {
        Some(order) => ids(Some(order)),
        None => ids(project.get("installed")),
    };
    let accessors = match resolve(&folders, &wanted) {
        Ok(f) => f,
        Err(mut i) => {
            r.issues.append(&mut i);
            return r;
        }
    };
    steps_access(&mut r, &accessors);
    // The game's code the project declares (`sources`): its files there, inside the project, one module of the game,
    // before anything is written.
    let mut beside = Vec::new();
    let code = match crate::sources::game_code(&project, &file, &dir, &mut beside) {
        Ok(c) => c,
        Err(mut i) => {
            r.issues.append(&mut i);
            return r;
        }
    };
    r.issues.extend(beside);
    // What the data name out of the project: said here, before an export refuses it.
    if !o.dev {
        let read = |p: &str| files.get(p).cloned();
        let whole = gripforge_scene_format::include::resolve_project(&project, &read).0;
        let mut left: Vec<&str> = crate::core::DEV_KITS.to_vec();
        left.extend([crate::core::DEBUG_KIT, GAME_MODULE]);
        r.issues
            .extend(crate::export::outside(&reach, &whole, &files, &left));
    }
    // `--dev`: the module of the game's code for the development mode; a project without code has nothing to compile.
    if o.dev && code.is_none() {
        r.issues.push(json!({ "level": "error", "code": "dev_without_sources", "field": "sources",
            "message": "--dev builds the module of the game's code, and the project declares no sources",
            "fix": "declare the game's code in sources (docs/sources.md), or build without --dev" }));
        return r;
    }
    r.ok = true;
    if o.check {
        return r;
    }

    let out = crate::project::absolute(&o.out.clone().unwrap_or_else(|| dir.join(".build")));
    if let Some(BuildError(i)) = written_out(o, &reach, &out) {
        r.ok = false;
        r.issues.push(i);
        return r;
    }
    let crate_dir = crate_dir(&out, o.dev);
    if let Some(f) = crate::crate_gen::foreign(&crate_dir) {
        r.ok = false;
        r.issues.push(json!({ "level": "error", "code": "crate_file_foreign", "file": f.to_string_lossy(),
            "message": format!("{} is in the folder of the generated crate, and no build writes it: cargo could compile or run it", f.display()),
            "fix": format!("remove {} (all of it is generated again)", crate_dir.display()) }));
        return r;
    }
    // The asset HUD the project brings itself (its build of webui/, its carried copy): the folder of the slot, as
    // module-kits' build of a project and dev.builder do (crate::hud).
    if !o.dev {
        let own_hud = crate::hud::own_hud_files_in(&reach, &file, &out, &mut answer["game"]);
        if !own_hud.is_empty() {
            r.artifacts.insert(
                "ownHud".into(),
                json!(own_hud
                    .iter()
                    .map(|(k, f)| json!({ "slot": k, "file": f }))
                    .collect::<Vec<_>>()),
            );
        }
    }
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&out)?;
        if o.dev {
            // The development mode plays project.gripforge itself (dev.builder poses the scenes): no game.json, only
            // the crate of the game's code, in `<out>/dev/game` (the CLI compiles it: docs/sources.md).
            let sdk = sdk_of(o.sdk.as_deref(), o.sdk_rev.as_deref());
            let files = write_crate(
                &crate_dir,
                project["id"].as_str().unwrap_or("game"),
                project["version"].as_str().unwrap_or("0.1.0"),
                &sdk,
                &accessors,
                crate::crate_gen::Code {
                    generated: &[],
                    entry: "",
                    game: code.as_ref(),
                    dev: true,
                },
            )?;
            r.artifacts
                .insert("crate".into(), json!(crate_dir.to_string_lossy()));
            r.artifacts.insert("files".into(), json!(files));
            if let Some(c) = &code {
                r.artifacts
                    .insert("gameModule".into(), json!(c.entry_path()));
            }
            return Ok(());
        }
        std::fs::write(
            out.join("game.json"),
            format!("{}\n", pretty(&answer["game"])),
        )?;
        r.artifacts.insert(
            "game".into(),
            json!(out.join("game.json").to_string_lossy()),
        );
        let generated: Vec<(String, String)> = answer["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                (
                    f["path"].as_str().unwrap_or("").to_string(),
                    f["text"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        let sdk = sdk_of(o.sdk.as_deref(), o.sdk_rev.as_deref());
        let id = project["id"].as_str().unwrap_or("game");
        let version = project["version"].as_str().unwrap_or("0.1.0");
        let files = write_crate(
            &crate_dir,
            id,
            version,
            &sdk,
            &accessors,
            crate::crate_gen::Code {
                generated: &generated,
                entry: answer["entry"].as_str().unwrap_or("init_scene::enter"),
                game: code.as_ref(),
                dev: false,
            },
        )?;
        r.artifacts
            .insert("crate".into(), json!(crate_dir.to_string_lossy()));
        r.artifacts.insert("files".into(), json!(files));
        if let Some(c) = &code {
            r.artifacts.insert(
                "sources".into(),
                json!(c
                    .sources
                    .iter()
                    .map(|s| s.file.to_string_lossy())
                    .collect::<Vec<_>>()),
            );
            r.artifacts
                .insert("gameModule".into(), json!(c.entry_path()));
        }
        Ok(())
    })();
    if let Err(e) = written {
        r.ok = false;
        r.issues.push(json!({ "level": "error", "code": "write_failed", "file": out.to_string_lossy(),
            "message": format!("the build cannot be written in {}: {e}", out.display()), "fix": "check the folder given by --out and its rights" }));
        return r;
    }
    if o.compress_textures {
        let t0 = Instant::now();
        let url = o
            .compress_textures_url
            .as_deref()
            .unwrap_or(crate::textures::DEFAULT_URL);
        let (rep, issues) = crate::textures::compress(&reach, &out, url);
        r.steps.push(json!({ "name": "textures", "ms": t0.elapsed().as_millis() as u64, "compressed": rep["compressed"] }));
        r.issues.extend(issues);
        r.textures = Some(rep);
    }
    r.out = Some(out.clone());
    let report = crate::report::report(&r);
    let _ = std::fs::write(out.join("build.json"), format!("{}\n", pretty(&report)));
    r
}

/// The crate a build writes in `out`: of the game, or of its code alone for the development mode (`--dev`).
pub fn crate_dir(out: &Path, dev: bool) -> PathBuf {
    out.join(if dev { "dev/game" } else { "game" })
}

/// `gripforge-build --resolve`: the project read as a build reads it (its included files, its scene files, the kits'
/// kit.api.json), answered by the core's `resolve` (`{ ok, project, resolveIssues, issues }`, nothing promoted,
/// nothing written), or `{ ok: false, issues }` with the problem of the reading.
pub fn resolved(o: &BuildOptions) -> Json {
    let read = (|| -> Result<_, BuildError> {
        let file = project_file(o.project.as_deref())?;
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let reach = with_roots(&dir, &o.roots)?;
        let project = read_project(&file, "file_not_json")?;
        let files = project_files_in(&project, &reach, &mut Vec::new())?;
        let kits: Vec<Json> = project_kits(o.kits_path.as_deref(), &reach)?
            .into_iter()
            .map(|(_, k)| k)
            .collect();
        Ok((project, files, kits))
    })();
    match read {
        Ok((project, files, kits)) => crate::core::run(
            &json!({ "op": "resolve", "project": project, "files": files, "kits": kits }),
        ),
        Err(BuildError(i)) => json!({ "ok": false, "issues": [i] }),
    }
}

/// A build writes in the folder of the project by default: a `.build/` the project brings, with links to elsewhere, would
/// have it write there. The refusal, or `None`. A folder the caller gives (`--out`) is the caller's own.
fn written_out(o: &BuildOptions, reach: &Reach, out: &Path) -> Option<BuildError> {
    let out = &normalize(out);
    let dir = normalize(reach.dir());
    if !out.starts_with(&dir) {
        return None;
    }
    let reach = match &o.out {
        Some(given) if given.exists() => {
            let roots: Vec<PathBuf> = o.roots.iter().chain([given]).cloned().collect();
            with_roots(reach.dir(), &roots).ok()?
        }
        _ => reach.clone(),
    };
    // The interfaces alone are never written there by a build: crate::hud checks them where it reads them.
    let first = reach.first_out(out, &["hud"])?;
    let at = first.strip_prefix(&dir).unwrap_or(&first);
    let at = at.to_string_lossy().replace('\\', "/");
    Some(refused(None, &at, &at, "leaves the folder of the project"))
}

/// The accessors found, in the steps of the report (kit, version, folder).
fn steps_access(r: &mut BuildResult, accessors: &[crate::access::Access]) {
    r.steps.push(json!({ "name": "access", "ms": 0, "access": accessors.iter().map(|f| json!({
        "kit": f.kit, "version": f.version, "crate": f.krate, "path": f.dir.to_string_lossy() })).collect::<Vec<_>>() }));
}
