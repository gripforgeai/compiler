//! The game of a project as an export carries it: the game.json the build writes (`core::pack`, the same check and the
//! same lowering), without a development kit nor the debugger, its scenes posed by the generic poser of the SDK or by the
//! game's own compiled code.

use super::{assets, issue, sdk::Sdk, server, ExportOptions};
use crate::core::{DEBUG_KIT, DEV_KITS, GAME_MODULE};
use crate::library::{self, Library};
use crate::project::{
    absolute, project_file, project_files_in, read_json, read_project_in, BuildError,
};
use crate::reach::Reach;
use gripforge_scene_format::expand::{SCENE_FILES, SCENE_FILE_ISSUES};
use gripforge_scene_format::private;
/// Where the exported game.json keeps its scenes as the project wrote them, for the poser (its `SCENE_DOCS`).
pub use gripforge_scene_format::private::SCENE_TREES;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

/// The development kit that poses the scenes while the game is made: its config goes to the poser.
const POSED_BY: &str = "dev.builder";
/// The custom section of a compiled game code with the digest of its sources (crate::crate_gen).
const SOURCES_SECTION: &str = "gripforge.sources";

/// The compiled code of the game: its entry of kit-modules.json and the folder of its files.
pub(crate) struct Code {
    pub id: String,
    pub entry: Json,
    pub dir: PathBuf,
}

pub(crate) struct Game {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The folder of the project.
    pub dir: PathBuf,
    /// The game.json, the HUD folders of the project already written at their place in the export.
    pub json: Json,
    /// The kits of its lock, without the modules that pose it.
    pub kits: Vec<String>,
    /// The physics of the run.
    pub physics: String,
    pub code: Option<Code>,
    /// The files of the project the game uses.
    pub assets: assets::Assets,
    /// The ones it takes in the library of the SDK.
    pub library: Library,
    pub warnings: Vec<Json>,
    /// The places of the project left with its author ([`private::take_out`]).
    pub left_out: Vec<String>,
}

fn has(list: &[&str], v: &Json) -> bool {
    v.as_str()
        .or_else(|| v.get("id").and_then(Json::as_str))
        .is_some_and(|id| list.contains(&id))
}

/// The content of the custom section `name` of a wasm.
fn custom_section<'a>(b: &'a [u8], name: &str) -> Option<&'a [u8]> {
    fn leb(b: &[u8], at: &mut usize) -> Option<usize> {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let x = *b.get(*at)?;
            *at += 1;
            v |= ((x & 0x7f) as usize) << shift;
            if x & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
    }
    let mut at = b.starts_with(b"\0asm").then_some(8)?;
    while at < b.len() {
        let id = b[at];
        at += 1;
        let size = leb(b, &mut at)?;
        let end = at.checked_add(size)?;
        if id == 0 {
            let n = leb(b, &mut at)?;
            if b.get(at..at + n)? == name.as_bytes() {
                return b.get(at + n..end);
            }
        }
        at = end;
    }
    None
}

/// The compiled code of a project that declares `sources`, checked to be the one of the files it declares now; `None` for
/// a project without code.
fn code(
    o: &ExportOptions,
    project: &Json,
    file: &Path,
    dir: &Path,
    target: &str,
) -> Result<Option<Code>, Vec<Json>> {
    let mut said = Vec::new();
    let Some(found) = crate::sources::game_code(project, file, dir, &mut said)? else {
        return Ok(None);
    };
    if target == server::TARGET {
        return Err(vec![issue(
            "target_not_ready",
            Some(file),
            "the project has its own Rust (sources), and this version takes it compiled for the web only: no server for this game yet".into(),
            "export for web; for a server, write these rules in the data of the project",
        )]);
    }
    let folder = o
        .game_module
        .as_deref()
        .map(absolute)
        .unwrap_or_else(|| dir.join(".build/dev/web"));
    const FIX: &str = "compile the game's code (gripforge-build --dev, then the CLI: .build/dev/web/kit-modules.json), or give the folder of its compiled module with --game-module <dir>";
    let missing = |m: String| vec![issue("game_main_missing", Some(&folder), m, FIX)];
    let manifest = folder.join("kit-modules.json");
    if !manifest.is_file() {
        return Err(missing("the project has its own Rust (sources), an export compiles nothing, and its compiled module is not there".into()));
    }
    // The folder is read whole into an archive: no link in it leads out of the project, or of the folder the caller gave.
    let given: Vec<PathBuf> = o
        .game_module
        .is_some()
        .then(|| folder.clone())
        .into_iter()
        .collect();
    let reach = Reach::with(dir, &given).map_err(|BuildError(i)| vec![i])?;
    if let Some(p) = reach.first_out(&folder, &[]) {
        return Err(vec![assets::refused(&p, "leads out of the project".into())]);
    }
    let m = read_json(&manifest, "file_not_json").map_err(|BuildError(i)| vec![i])?;
    let kits = m["kits"].as_object().cloned().unwrap_or_default();
    let (Some((id, entry)), 1) = (kits.iter().next(), kits.len()) else {
        return Err(missing(format!(
            "the folder of the game's code holds one module, this one lists {}",
            kits.len()
        )));
    };
    let wasm = entry["wasm"]
        .as_str()
        .filter(|w| super::zip::path_problem(w).is_none())
        .and_then(|w| std::fs::read(folder.join(w)).ok())
        .ok_or_else(|| missing(format!("the module {id} names a file that is not there")))?;
    if let Some(why) = crate::compiled::unchecked(&folder) {
        return Err(vec![issue(
            "game_main_unchecked",
            Some(&folder),
            format!("nothing proves what the compiler read to make this module: {why}"),
            "compile the game again with the command of the SDK (sdk compile), or run gripforge-build check-compiled --module <dir> after cargo",
        )]);
    }
    let mut read = Vec::new();
    for s in &found.sources {
        let path = gripforge_scene_format::sources::normal(&s.declared)
            .unwrap_or_else(|| s.declared.clone());
        let bytes = std::fs::read(&s.file).map_err(|e| {
            vec![issue(
                "source_missing",
                Some(&s.file),
                format!("{path} cannot be read: {e}"),
                "write the file, or take it out of sources",
            )]
        })?;
        read.push((path, bytes));
    }
    let frames: Vec<(&str, &[u8])> = read
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    let now = crate::sources_digest::digest(&frames);
    let built = custom_section(&wasm, SOURCES_SECTION).unwrap_or(b"none");
    if built != now {
        return Err(vec![issue(
            "game_main_stale",
            Some(&folder),
            format!(
                "the compiled module ({}) is not the code the project declares now ({})",
                String::from_utf8_lossy(built),
                String::from_utf8_lossy(&now)
            ),
            FIX,
        )]);
    }
    Ok(Some(Code {
        id: id.clone(),
        entry: entry.clone(),
        dir: folder,
    }))
}

/// Puts the module `id` last in the game: installed and locked, as the build puts `game.main`.
fn add_module(game: &mut Json, id: &str, version: &str, config: Option<Json>) {
    if let Some(a) = game
        .pointer_mut("/project/installed")
        .and_then(Json::as_array_mut)
    {
        let mut entry = json!({ "id": id, "version": version, "enabled": true });
        if let Some(c) = config {
            entry["config"] = c;
        }
        a.push(entry);
    }
    if let Some(a) = game.pointer_mut("/lock/order").and_then(Json::as_array_mut) {
        a.push(json!(id));
    }
    if let Some(k) = game.pointer_mut("/lock/kits").and_then(Json::as_object_mut) {
        k.insert(
            id.into(),
            json!({ "version": version, "enabled": true, "dependencies": {} }),
        );
    }
}

/// Takes out of the game the kits `out` names.
fn remove_kits(game: &mut Json, out: &[&str]) {
    for at in ["/project/installed", "/lock/order"] {
        if let Some(a) = game.pointer_mut(at).and_then(Json::as_array_mut) {
            a.retain(|v| !has(out, v));
        }
    }
    if let Some(k) = game.pointer_mut("/lock/kits").and_then(Json::as_object_mut) {
        for id in out {
            k.shift_remove(*id);
        }
    }
}

/// Reads, checks and packs the project of `o` for `target`.
pub(crate) fn read(o: &ExportOptions, sdk: &Sdk, target: &str) -> Result<Game, Vec<Json>> {
    let one = |BuildError(i)| vec![i];
    let file = project_file(o.project.as_deref()).map_err(one)?;
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    assets::inside(&dir, &file).map_err(|m| vec![assets::refused(&file, m)])?;
    // The keys written twice, in the project and the files it includes: refused as by a build.
    let mut twice = Vec::new();
    let project = read_project_in(&file, &file, "file_not_json", None, &mut twice).map_err(one)?;
    let reach = Reach::project(&dir);
    crate::hud::check(&reach, &file).map_err(one)?;
    let files = project_files_in(&project, &reach, &mut twice).map_err(one)?;
    if !twice.is_empty() && !o.lenient {
        for i in &mut twice {
            i["level"] = json!("error");
        }
        return Err(twice);
    }
    // The included and scene files are read into the game.json: they must be files of the project too.
    let wrong: Vec<Json> = files
        .keys()
        .filter_map(|p| {
            let why = assets::path_in_project(p)
                .and_then(|p| assets::inside(&dir, &dir.join(p)).map(|_| ()));
            why.err().map(|m| assets::refused(Path::new(p), m))
        })
        .collect();
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let code = code(o, &project, &file, &dir, target)?;
    let serves = target == server::TARGET;
    let host = if serves {
        server::SERVER_TARGET
    } else {
        "bevy-web"
    };
    let answer = crate::core::run(
        &json!({ "op": "pack", "project": project, "files": files, "kits": sdk.apis,
        "lenient": o.lenient, "targets": [host] }),
    );
    let mut issues = answer["issues"].as_array().cloned().unwrap_or_default();
    issues.append(&mut twice);
    for i in &mut issues {
        if i["code"] == "config_secret_inline" {
            // A warning of a build, a refusal here: what goes in the archive is public.
            i["level"] = json!("error");
        }
        if i["code"] == "kit_unknown" {
            i["message"] = json!(format!(
                "{} (in the SDK {})",
                i["message"].as_str().unwrap_or(""),
                sdk.root.display()
            ));
        }
    }
    let (errors, mut warnings): (Vec<Json>, Vec<Json>) =
        issues.into_iter().partition(|i| i["level"] == "error");
    if !errors.is_empty() {
        return Err(errors.into_iter().chain(warnings).collect());
    }
    let mut game = answer["game"].clone();
    // The scenes as written, for the poser: resolved (includes, variables) like the lowered ones.
    let read = |p: &str| files.get(p).cloned();
    let resolved = gripforge_scene_format::include::resolve_project(&project, &read).0;
    let mut scene_files = gripforge_scene_format::build::carried(&resolved);
    for (path, doc) in &files {
        // A scene file has nodes; an included project file is already merged.
        if doc.get("nodes").is_some() && doc.get("installed").is_none() {
            scene_files.insert(path.clone(), doc.clone());
        }
    }
    let off: Vec<String> = game
        .pointer("/project/installed")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter(|k| k["enabled"] == false)
        .filter_map(|k| k["id"].as_str().map(str::to_string))
        .collect();
    // How dev.builder places the scenes (`lights`, `cameras`, `lookAhead`) is the game's: the poser does the same with it.
    let posing = resolved["installed"]
        .as_array()
        .and_then(|a| a.iter().find(|k| k["id"] == POSED_BY))
        .map(|k| k["config"].clone())
        .filter(Json::is_object);
    let mut out: Vec<&str> = DEV_KITS.to_vec();
    out.extend([DEBUG_KIT, GAME_MODULE]);
    out.extend(off.iter().map(String::as_str));
    remove_kits(&mut game, &out);
    if let Some(p) = game["project"].as_object_mut() {
        p.shift_remove("includes");
    }
    if let Some(d) = game
        .pointer_mut("/project/data")
        .and_then(Json::as_object_mut)
    {
        d.shift_remove(SCENE_FILE_ISSUES);
        let trees = resolved
            .pointer("/data/scenes")
            .cloned()
            .unwrap_or(json!([]));
        d.insert(SCENE_TREES.into(), trees);
        d.insert(SCENE_FILES.into(), Json::Object(scene_files));
    }
    // The scenes as written bring their notes back.
    let mut left_out: Vec<String> =
        serde_json::from_value(answer["leftOut"].clone()).unwrap_or_default();
    left_out.extend(private::take_out(&mut game["project"]));
    left_out.sort();
    left_out.dedup();
    let kits: Vec<String> = game
        .pointer("/lock/order")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|k| k.as_str().map(str::to_string))
        .collect();
    let mut wrong = Vec::new();
    for id in &kits {
        let locked = game
            .pointer(&format!("/lock/kits/{id}/version"))
            .and_then(Json::as_str);
        let has = if serves {
            sdk.api_version(id)
        } else {
            sdk.version_of(id)
        };
        match (has, locked) {
            (None, _) => wrong.push(issue("kit_not_built", None, format!("the SDK has no built module of the kit {id} for {target}"), "take the kit out of the project, or export with an SDK that has it")),
            (Some(has), Some(asked)) if has != asked => wrong.push(issue("kit_version", None, format!("the project asks {id} {asked}, the SDK has {has}"), "change the version in the project (installed), or export with the SDK of that version")),
            _ => {}
        }
    }
    let library = library::read(&project, &files, Some(&sdk.root.join("library")), o.lenient);
    for i in &library.issues {
        let refused = i["level"] == "error";
        if refused { &mut wrong } else { &mut warnings }.push(i.clone());
    }
    library.place(&mut game["project"]);
    let hud = crate::hud::own_hud_files(&file, &dir, &mut game);
    let slots = assets::hud_folders(&mut game, &hud);
    // The project holds its scenes as written too; what only its notes name stays out with them.
    let assets = match assets::collect(
        &dir,
        &game["project"],
        &slots,
        &library,
        o.lenient,
        &mut warnings,
    ) {
        Ok(a) => a,
        Err(mut e) => {
            wrong.append(&mut e);
            Default::default()
        }
    };
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let physics = project
        .pointer("/run/physics")
        .and_then(Json::as_str)
        // What the player of the SDK gives a project that says nothing.
        .unwrap_or("rapier")
        .to_string();
    game["physics"] = json!(physics);
    let (poser, poser_version) = sdk.poser()?;
    // The poser before the game's code: a code finds its scene posed, as in the development mode.
    add_module(&mut game, &poser, &poser_version, posing);
    if let Some(c) = &code {
        add_module(
            &mut game,
            &c.id,
            c.entry["version"].as_str().unwrap_or("0.1.0"),
            None,
        );
    }
    let module = code.as_ref().map_or(poser, |c| c.id.clone());
    game["build"]["gameModule"] = json!(module);
    let text = |k: &str, or: &str| project[k].as_str().unwrap_or(or).to_string();
    let id = text("id", "game");
    // The format of a project has no version of the game: the one asked, else the one its author notes under `meta`.
    let noted = project.pointer("/meta/version").and_then(Json::as_str);
    let version = o
        .version
        .as_deref()
        .or(noted)
        .unwrap_or("0.1.0")
        .to_string();
    Ok(Game {
        name: text("name", &id),
        version,
        id,
        dir,
        json: game,
        kits,
        physics,
        code,
        assets,
        library,
        warnings,
        left_out,
    })
}
