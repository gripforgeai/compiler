//! What the compiler reads from the disk: the project file (`project.gripforge`, or the only `*.gripforge` of a
//! folder), the `.gripforge` files it includes (`includes`, read as the development mode reads them), the scene files
//! it still names (sub-scenes carried in `data.scene_files` need none), and the catalog of the kits (every `kits/<kit>/kit.api.json`). The core
//! ([`crate::core`]) never touches the disk: it gets all of it in one request. Every path the project gives goes through
//! [`crate::reach`]: a project reads its own folder, and the folders its caller gives.

use crate::reach::{refused, shape_error, Reach};
use gripforge_scene_format::{include, private};
use serde_json::{json, Map, Value as Json};
use std::path::{Path, PathBuf};

/// Where a project keeps the kits it uses (their `kit.api.json`), relative to its folder, looked at in this order.
pub const PROJECT_KITS: &[&str] = &["kits", ".gripforge/kits"];

/// The command a user runs to put the kits of a project in it.
pub const INSTALL_KITS: &str = "gripforge game-attach <project folder>";

/// A problem of the build said as an issue (code, message, fix) rather than a panic.
#[derive(Debug, Clone)]
pub struct BuildError(pub Json);

impl BuildError {
    /// An error issue.
    pub fn new(code: &str, file: Option<&Path>, message: String, fix: &str) -> Self {
        let mut i = json!({ "level": "error", "code": code });
        if let Some(f) = file {
            i["file"] = json!(f.to_string_lossy());
        }
        i["message"] = json!(message);
        i["fix"] = json!(fix);
        BuildError(i)
    }
}

/// The project file a path names: the file, or in a folder `project.gripforge`, else its only `*.gripforge`. Refused
/// when it is a link out of its folder: the project is what its folder holds.
pub fn project_file(path: Option<&Path>) -> Result<PathBuf, BuildError> {
    let file = named_file(path)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    match Reach::project(file.parent().unwrap_or(Path::new("."))).at(&file) {
        Ok(_) => Ok(file),
        Err(why) => Err(refused(None, &name, &name, why)),
    }
}

fn named_file(path: Option<&Path>) -> Result<PathBuf, BuildError> {
    let p = absolute(path.unwrap_or(Path::new(".")));
    if !p.exists() {
        return Err(BuildError::new(
            "project_missing",
            Some(&p),
            format!("{} does not exist", p.display()),
            "give the path of project.gripforge or of its folder",
        ));
    }
    if !p.is_dir() {
        return Ok(p);
    }
    if p.join("project.gripforge").exists() {
        return Ok(p.join("project.gripforge"));
    }
    let mut all: Vec<String> = std::fs::read_dir(&p)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|f| f.ends_with(".gripforge"))
                .collect()
        })
        .unwrap_or_default();
    all.sort();
    if all.len() == 1 {
        return Ok(p.join(&all[0]));
    }
    let message = if all.is_empty() {
        format!("{} holds no project.gripforge", p.display())
    } else {
        format!(
            "{} holds several .gripforge files ({})",
            p.display(),
            all.join(", ")
        )
    };
    Err(BuildError::new(
        "project_missing",
        Some(&p),
        message,
        "name the project file itself, or write project.gripforge in the folder",
    ))
}

/// A path made absolute against the current folder (not resolved through links).
pub fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    }
}

/// A JSON file (a kit's kit.api.json), or a build error that says where it is not JSON (line and column).
pub fn read_json(file: &Path, code: &str) -> Result<Json, BuildError> {
    parsed(
        file,
        code,
        serde_json::from_str(&read_text(file, file, code)?),
    )
}

/// A project file, a file it includes or a scene file it names: JSON with comments, read by the format's one reader
/// (`gripforge_scene_format::parse_project`), or a build error that says where it is not (line and column).
pub fn read_project(file: &Path, code: &str) -> Result<Json, BuildError> {
    read_project_in(file, file, code, None, &mut Vec::new())
}

/// [`read_project`], the file said `shown` in an error; its keys written twice go in `said`, `named` the file they are
/// in (`None`: the project file).
pub fn read_project_in(
    file: &Path,
    shown: &Path,
    code: &str,
    named: Option<&str>,
    said: &mut Vec<Json>,
) -> Result<Json, BuildError> {
    let text = read_text(file, shown, code)?;
    let v = parsed(shown, code, gripforge_scene_format::parse_project(&text))?;
    for field in gripforge_scene_format::jsontext::duplicate_keys(&text) {
        let mut i = json!({ "level": "warning", "code": "key_duplicate" });
        if let Some(f) = named {
            i["file"] = json!(f);
        }
        i["message"] = json!(format!(
            "{field} is written twice in the same object: only the last one is read"
        ));
        i["field"] = json!(field);
        i["fix"] = json!("keep one of the two");
        said.push(i);
    }
    Ok(v)
}

/// The text of `file`, said `shown` when it cannot be read.
fn read_text(file: &Path, shown: &Path, code: &str) -> Result<String, BuildError> {
    std::fs::read_to_string(file).map_err(|e| {
        BuildError::new(
            code,
            Some(shown),
            format!("{} cannot be read: {e}", shown.display()),
            "check the path and its rights",
        )
    })
}

fn parsed(file: &Path, code: &str, r: serde_json::Result<Json>) -> Result<Json, BuildError> {
    r.map_err(|e| {
        BuildError::new(
            code,
            Some(file),
            format!(
                "{} is not JSON (line {}, column {}): {e}",
                file.display(),
                e.line(),
                e.column()
            ),
            "fix the JSON syntax (commas, quotes, brackets; comments are // or /* */, no comma after the last item) at that place",
        )
    })
}

/// The files the resolution of the project asks for (its `includes`, at any depth), read beside it: the resolution of
/// core/scene-format (`include::resolve_with_files`) called again with the files it says `missing`, until it asks for
/// nothing new, as the development mode calls it (devGame, core/gateway-web/dev-project.mjs `resolveProject` of the
/// kits repository). A path from a root alias (`#tests/…`) is read from the root (`path::on_disk`). A file that is not
/// there is left out: the resolution says `include_missing` with the entry. A path out of reach is refused.
pub fn included_files(
    project: &Json,
    reach: &Reach,
    said: &mut Vec<Json>,
) -> Result<Map<String, Json>, BuildError> {
    let mut files = Map::new();
    let mut tried = std::collections::BTreeSet::new();
    check_written("", project)?;
    loop {
        let out = include::resolve_with_files(project, &files);
        let ask: Vec<String> = out["missing"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .filter(|m| !tried.contains(*m))
            .map(str::to_string)
            .collect();
        if ask.is_empty() {
            return Ok(files);
        }
        for m in ask {
            if let Some(v) = read_named(project, &files, reach, &m, said)? {
                check_written(&m, &v)?;
                files.insert(m.clone(), v);
            }
            tried.insert(m);
        }
    }
}

/// Every file a build reads beside the project: its included files ([`included_files`]), then the scene files the
/// project resolved names ([`scene_files`]). `dir`, the folder of the project, is all it may read;
/// [`project_files_in`] takes the folders the caller gives.
pub fn project_files(project: &Json, dir: &Path) -> Result<Map<String, Json>, BuildError> {
    project_files_in(project, &Reach::project(dir), &mut Vec::new())
}

/// [`project_files`], within `reach`; the keys written twice in these files go in `said`.
pub fn project_files_in(
    project: &Json,
    reach: &Reach,
    said: &mut Vec<Json>,
) -> Result<Map<String, Json>, BuildError> {
    let mut files = included_files(project, reach, said)?;
    let read = |p: &str| files.get(p).cloned();
    let (resolved, _) = include::resolve_project(project, &read);
    let scenes = scene_files_in(project, &resolved, &files, reach, said)?;
    for (k, v) in scenes {
        files.entry(k).or_insert(v);
    }
    Ok(files)
}

/// The scene files a project still names (`data.scenes[].file`, scene nodes' `scene`), read from beside it.
pub fn scene_files(project: &Json, dir: &Path) -> Result<Map<String, Json>, BuildError> {
    let reach = Reach::project(dir);
    scene_files_in(project, project, &Map::new(), &reach, &mut Vec::new())
}

/// The scene files `project` names once its includes are resolved. `written` and `included`: the files as written, to
/// say where a refused path is.
fn scene_files_in(
    written: &Json,
    project: &Json,
    included: &Map<String, Json>,
    reach: &Reach,
    said: &mut Vec<Json>,
) -> Result<Map<String, Json>, BuildError> {
    let mut files = Map::new();
    let carried = project
        .pointer("/data/scene_files")
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default();
    let scenes = project
        .pointer("/data/scenes")
        .cloned()
        .unwrap_or(Json::Null);
    let mut todo: Vec<String> = Vec::new();
    for s in scenes.as_array().into_iter().flatten() {
        if let Some(f) = s.get("file").and_then(Json::as_str) {
            todo.push(f.to_string());
        }
    }
    walk(&scenes, &mut todo);
    for v in carried.values() {
        walk(v, &mut todo);
    }
    let mut known = included.clone();
    while let Some(path) = todo.pop() {
        if files.contains_key(&path) || carried.contains_key(&path) {
            continue;
        }
        let Some(v) = read_named(written, &known, reach, &path, said)? else {
            continue; // the core says scene_file_missing, with the node that names it
        };
        walk(&v, &mut todo);
        known.insert(path.clone(), v.clone());
        files.insert(path, v);
    }
    Ok(files)
}

/// The file at `path`, asked for by the project or by one of the `files` read for it: `None` when it is not there.
fn read_named(
    project: &Json,
    files: &Map<String, Json>,
    reach: &Reach,
    path: &str,
    said: &mut Vec<Json>,
) -> Result<Option<Json>, BuildError> {
    match reach.declared(path) {
        Ok(None) => Ok(None),
        Ok(Some(real)) => {
            // Said as the project names it, read where it really is.
            let shown = gripforge_scene_format::path::on_disk(reach.dir(), path);
            read_project_in(&real, &shown, "file_not_json", Some(path), said).map(Some)
        }
        Err(why) => {
            let all =
                std::iter::once(("", project)).chain(files.iter().map(|(k, v)| (k.as_str(), v)));
            for (at, doc) in all {
                let named = written_paths(doc)
                    .into_iter()
                    .find(|(_, w)| w == path || include::join(include::dir_of(at), w) == path);
                if let Some((field, w)) = named {
                    return Err(refused(some(at), &field, &w, why));
                }
            }
            Err(refused(None, "data.scenes", path, why))
        }
    }
}

/// The key of a file read for the project, `None` for the project itself.
fn some(at: &str) -> Option<&str> {
    (!at.is_empty()).then_some(at)
}

/// The text of every path a document gives to a file to read, before the resolution joins it to a folder (`/etc/x`
/// becomes `etc/x` there). The instanced scenes are left to [`Reach::declared`]: they are read as written.
fn check_written(at: &str, doc: &Json) -> Result<(), BuildError> {
    for (field, w) in written_paths(doc) {
        if !field.ends_with(".scene") && !w.is_empty() {
            if let Some(why) = shape_error(&w) {
                return Err(refused(some(at), &field, &w, why));
            }
        }
    }
    Ok(())
}

/// The files a document names to be read, `(field, path)`: `includes[].file`, `data.scenes[].file`, and the `scene` of
/// the nodes, wherever they are.
fn written_paths(doc: &Json) -> Vec<(String, String)> {
    fn nodes(v: &Json, at: &str, out: &mut Vec<(String, String)>) {
        match v {
            Json::Array(a) => a
                .iter()
                .enumerate()
                .for_each(|(i, x)| nodes(x, &format!("{at}[{i}]"), out)),
            Json::Object(o) => {
                if o.get("type").and_then(Json::as_str) == Some("scene") {
                    if let Some(s) = o.get("scene").and_then(Json::as_str) {
                        out.push((format!("{at}.scene"), s.to_string()));
                    }
                }
                for (k, x) in o {
                    let sep = if at.is_empty() { "" } else { "." };
                    nodes(x, &format!("{at}{sep}{k}"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (list, at) in [
        (doc.get("includes"), "includes"),
        (doc.pointer("/data/scenes"), "data.scenes"),
    ] {
        let entries = list.and_then(Json::as_array).into_iter().flatten();
        for (i, e) in entries.enumerate() {
            if let Some(f) = e.get("file").and_then(Json::as_str) {
                out.push((format!("{at}[{i}].file"), f.to_string()));
            }
        }
    }
    nodes(doc, "", &mut out);
    out
}

/// Every `scene` of a node of type `scene` under `v`, in the order met (pushed so that the first is read first). A note of
/// the author ([`private::SCENE`]) opens nothing: what only it names would be carried to the players.
fn walk(v: &Json, todo: &mut Vec<String>) {
    let mut found = Vec::new();
    fn visit(v: &Json, found: &mut Vec<String>) {
        match v {
            Json::Array(a) => a.iter().for_each(|x| visit(x, found)),
            Json::Object(o) => {
                if o.get("type").and_then(Json::as_str) == Some("scene") {
                    if let Some(s) = o.get("scene").and_then(Json::as_str) {
                        found.push(s.to_string());
                    }
                }
                o.iter()
                    .filter(|(k, _)| !private::SCENE.contains(&k.as_str()))
                    .for_each(|(_, x)| visit(x, found));
            }
            _ => {}
        }
    }
    visit(v, &mut found);
    todo.extend(found.into_iter().rev());
}

/// The folder of the kits of a project: `<dir>/kits`, else `<dir>/.gripforge/kits`, else a `kits/` folder above it
/// (a workspace holding several games); None when there is none.
pub fn find_kits_dir(from: &Path) -> Option<PathBuf> {
    let has_kits = |k: &Path| {
        k.is_dir()
            && std::fs::read_dir(k)
                .map(|r| r.flatten().any(|e| e.path().join("kit.api.json").exists()))
                .unwrap_or(false)
    };
    let d = absolute(from);
    if let Some(k) = PROJECT_KITS.iter().map(|p| d.join(p)).find(|k| has_kits(k)) {
        return Some(k);
    }
    let mut up = d;
    while up.pop() {
        if has_kits(&up.join("kits")) {
            return Some(up.join("kits"));
        }
    }
    None
}

/// The kits of a build: the folder the caller gives (`--kits-path`), else the one found from the project
/// ([`find_kits_dir`]). The kits the project brings stay in reach, with everything their accessor holds: it is compiled
/// into the game. A folder the caller gives, or a workspace above the project, is not the project's to choose.
pub fn project_kits(
    given: Option<&Path>,
    reach: &Reach,
) -> Result<Vec<(PathBuf, Json)>, BuildError> {
    if let Some(k) = given {
        return kit_folders(Some(k));
    }
    let found = find_kits_dir(reach.dir());
    if let Some(k) = found.as_deref().filter(|k| k.starts_with(reach.dir())) {
        let mut kits: Vec<PathBuf> = std::fs::read_dir(k)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        kits.sort();
        for kit in kits {
            let out = [
                kit.join("kit.api.json"),
                kit.join(crate::access::ACCESS_DIR),
            ]
            .iter()
            .find_map(|p| reach.first_out(p, &["target"]));
            if let Some(out) = out {
                let at = out.strip_prefix(reach.dir()).unwrap_or(&out);
                let at = at.to_string_lossy().replace('\\', "/");
                return Err(refused(None, &at, &at, "leaves the folder of the project"));
            }
        }
    }
    kit_folders(found.as_deref())
}

/// The kit.api.json of every kit of a folder (`<dir>/<any folder>/kit.api.json`), sorted by folder.
pub fn kit_catalog(dir: Option<&Path>) -> Result<Vec<Json>, BuildError> {
    Ok(kit_folders(dir)?.into_iter().map(|(_, k)| k).collect())
}

/// Every kit of a folder with its own folder (where its accessor is, `<kit>/access/rust`), sorted by folder.
pub fn kit_folders(dir: Option<&Path>) -> Result<Vec<(PathBuf, Json)>, BuildError> {
    let Some(dir) = dir else {
        return Err(BuildError::new("kits_missing", None, "the project has no kits: no kits/ or .gripforge/kits/ folder holding <kit>/kit.api.json beside it".into(), &format!("install the kits of the project ({INSTALL_KITS}), or give --kits-path <folder holding <kit>/kit.api.json>")));
    };
    if !dir.exists() {
        return Err(BuildError::new(
            "kits_missing",
            Some(dir),
            format!("the folder of the kits {} does not exist", dir.display()),
            "give --kits-path <folder holding <kit>/kit.api.json>",
        ));
    }
    let dir = absolute(dir);
    let mut names: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    names.sort();
    names
        .into_iter()
        .filter(|p| p.join("kit.api.json").exists())
        .map(|p| {
            let api = read_json(&p.join("kit.api.json"), "file_not_json")?;
            Ok((p, api))
        })
        .collect()
}
