//! The files of a project that go with its game: the ones its data name, and nothing else. A path the project gives keeps
//! its place under `game/assets/`. Everything read is a plain file inside the project: a link, a path that climbs, a Git
//! LFS pointer is refused, never followed nor copied.

use super::{issue, zip::path_problem, Files, LFS};
use crate::project::BuildError;
use crate::reach::Reach;
use gripforge_scene_format::{expand::SCENE_FILES, private};
use serde_json::{json, Map, Value as Json};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub const MODELS: &[&str] = &["glb"];
pub const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp", "ktx2", "hdr", "exr"];
/// The other files a game names in its data.
const OTHERS: &[&str] = &[
    "gltf", "bin", "ogg", "mp3", "wav", "flac", "m4a", "svg", "woff", "woff2", "ttf", "otf", "wgsl",
];
/// What the folder of an interface may hold.
const UI: &[&str] = &["mjs", "js", "css", "json", "wasm"];

/// What the player reads for a model that has no passport: it always asks for the file, and a file that is not there is
/// an error in the console of the browser.
pub(crate) const NO_PASSPORT: &[u8] = b"null\n";

/// The passport of a model, the file beside it: `crate.glb` → `crate.gfmesh.json`.
pub(crate) fn passport_of(model: &str) -> String {
    let stem = model.rsplit_once('.').map_or(model, |(s, _)| s);
    format!("{stem}.gfmesh.json")
}

/// The files of the project an export carries.
#[derive(Debug, Default)]
pub(crate) struct Assets {
    /// By their path under `game/assets/`.
    pub files: Files,
    /// The paths the game's data give to a model, to an image: what the player binds to a slot.
    pub models: Vec<String>,
    pub images: Vec<String>,
    /// The passports of the interfaces of the project (their credits, the libraries they require).
    pub passports: Vec<Json>,
}

/// A folder of the project whose files go in the export: an asset HUD, a fragment of the game.
#[derive(Debug, Clone)]
pub(crate) struct Folder {
    pub from: String,
    pub to: String,
}

pub(crate) fn refused(file: &Path, why: String) -> Json {
    issue(
        "path_refused",
        Some(file),
        why,
        "keep every file of the game in the folder of its project, as a plain file (no link, no .. and no absolute path)",
    )
}

fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default()
}

/// A path of the project in its normal form (`./` dropped), or why it is refused.
pub(crate) fn path_in_project(p: &str) -> Result<String, String> {
    let q = p.trim_start_matches("./");
    match path_problem(q) {
        Some(why) => Err(format!("{p}: {why}")),
        None => Ok(q.to_string()),
    }
}

/// The file `p`, inside `root` without a link on the way.
pub(crate) fn inside(root: &Path, p: &Path) -> Result<PathBuf, String> {
    let rel = p
        .strip_prefix(root)
        .map_err(|_| format!("{} is out of the project", p.display()))?;
    let mut at = root.to_path_buf();
    for c in rel.components() {
        let Component::Normal(part) = c else {
            return Err(format!("{} climbs out of the project", rel.display()));
        };
        at.push(part);
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{} goes through a link", rel.display()));
        }
    }
    Ok(at)
}

/// Reads a file of the project, or says why it cannot go in the export.
fn take(dir: &Path, path: &str) -> Result<Vec<u8>, Json> {
    let clean = path_in_project(path).map_err(|m| refused(Path::new(path), m))?;
    let f = inside(dir, &dir.join(clean)).map_err(|m| refused(Path::new(path), m))?;
    let bytes = std::fs::read(&f).map_err(|e| {
        issue(
            "asset_missing",
            Some(&f),
            format!("{path} cannot be read: {e}"),
            "put the file back in the project, or stop naming it",
        )
    })?;
    if bytes.starts_with(LFS) {
        return Err(issue(
            "lfs_pointer",
            Some(&f),
            format!("{path} is a Git LFS pointer, not the file itself"),
            "download the big files of the project (git lfs pull), then export again",
        ));
    }
    Ok(bytes)
}

/// Every text of a JSON value, its keys too.
fn texts<'a>(v: &'a Json, out: &mut BTreeSet<&'a str>) {
    match v {
        Json::String(s) => {
            out.insert(s);
        }
        Json::Array(a) => a.iter().for_each(|x| texts(x, out)),
        Json::Object(o) => o.iter().for_each(|(k, x)| {
            out.insert(k);
            texts(x, out);
        }),
        _ => {}
    }
}

/// Every text under `v` with the field it is written in (a key: the field it names).
fn texts_at(v: &Json, at: &str, out: &mut Vec<(String, String)>) {
    match v {
        Json::String(s) => out.push((at.to_string(), s.clone())),
        Json::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, x)| texts_at(x, &format!("{at}[{i}]"), out)),
        Json::Object(o) => {
            for (k, x) in o {
                let field = if at.is_empty() {
                    k.clone()
                } else {
                    format!("{at}.{k}")
                };
                out.push((field.clone(), k.clone()));
                texts_at(x, &field, out);
            }
        }
        _ => {}
    }
}

/// What a check says early: the files and the folders of an interface the data name out of `reach`. A build does not read
/// them and writes their path as it is, an export refuses them ([`collect`]): warnings, each path once. `project` is
/// resolved, `scenes` are the scene files it names; what an export leaves out is not looked at.
pub(crate) fn outside(
    reach: &Reach,
    project: &Json,
    scenes: &Map<String, Json>,
    left_out: &[&str],
) -> Vec<Json> {
    let mut project = project.clone();
    if let Some(a) = project.get_mut("installed").and_then(Json::as_array_mut) {
        let out = |k: &Json| k["id"].as_str().is_some_and(|id| left_out.contains(&id));
        a.retain(|k| k["enabled"] != false && !out(k));
    }
    private::take_out(&mut project);
    let mut found: Vec<(Option<&str>, String, String)> = Vec::new();
    let mut add = |file, doc: &Json| {
        let mut all = Vec::new();
        texts_at(doc, "", &mut all);
        all.retain(|(_, s)| named(s).is_some() && !private::is_private_file(s) && !s.contains(' '));
        found.extend(all.into_iter().map(|(field, s)| (file, field, s)));
    };
    add(None, &project);
    for (path, doc) in scenes {
        if doc.get("nodes").is_some() && doc.get("installed").is_none() {
            // The notes of a scene are taken out where a project carries its scenes.
            let mut carried = json!({ "data": { SCENE_FILES: { "it": doc } } });
            private::take_out(&mut carried);
            add(Some(path.as_str()), &carried["data"][SCENE_FILES]["it"]);
        }
    }
    let mut game = json!({ "project": project });
    for f in hud_folders(&mut game, &[]) {
        found.push((None, "installed.core.webui.config".into(), f.from));
    }
    let mut seen = BTreeSet::new();
    let mut said = Vec::new();
    for (file, field, path) in found {
        let Err(why) = reach.declared(&path) else {
            continue;
        };
        if seen.insert(path.clone()) {
            let BuildError(mut i) = crate::reach::refused(file, &field, &path, why);
            i["level"] = json!("warning");
            i["message"] = json!(format!("{path:?} {why}: an export refuses it"));
            said.push(i);
        }
    }
    said
}

/// The path a text of the data gives to a file of the game, or `None` for any other text.
fn named(s: &str) -> Option<String> {
    let e = extension(s);
    let known = [MODELS, IMAGES, OTHERS]
        .iter()
        .any(|l| l.contains(&e.as_str()));
    // An address is read at run time, never packed; a sentence is not a path.
    if !known || s.contains("://") || s.starts_with("data:") || s.len() > 240 || s.contains('\n') {
        return None;
    }
    Some(e)
}

/// The slots of the interface that show a folder of the project (`given`: crate::hud): written under `hud/<id>/` in the
/// export, wherever the project keeps them. The fragments of the game (`origin: "game"`) keep their folder.
pub(crate) fn hud_folders(game: &mut Json, given: &[(String, String)]) -> Vec<Folder> {
    let mut out: Vec<Folder> = Vec::new();
    let Some(config) = game
        .pointer_mut("/project/installed")
        .and_then(Json::as_array_mut)
        .and_then(|i| i.iter_mut().find(|k| k["id"] == "core.webui"))
        .and_then(|k| k.get_mut("config"))
    else {
        return out;
    };
    for (_, from) in given {
        let from = from.trim_end_matches('/').to_string();
        let id = from.rsplit('/').next().unwrap_or(&from).to_string();
        out.push(Folder {
            to: format!("hud/{id}"),
            from,
        });
    }
    let mut place = |file: Option<&mut Json>| {
        let Some(Json::String(f)) = file else { return };
        let from = f.trim_end_matches('/').to_string();
        if from.is_empty() || from.contains("://") {
            return;
        }
        let to = out.iter().find(|x| x.from == from).map(|x| x.to.clone());
        let to = to.unwrap_or_else(|| {
            out.push(Folder {
                from: from.clone(),
                to: from.clone(),
            });
            from
        });
        *f = format!("{to}/");
    };
    if let Some(slots) = config.get_mut("hud").and_then(Json::as_object_mut) {
        slots.values_mut().for_each(|s| place(s.get_mut("file")));
    }
    if let Some(themes) = config.get_mut("themes").and_then(Json::as_array_mut) {
        themes.iter_mut().for_each(|t| place(t.get_mut("file")));
    }
    for f in config
        .get("fragments")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        let f = f.get("web").filter(|w| w.is_object()).unwrap_or(f);
        if f["origin"] != "game" {
            continue;
        }
        if let Some((folder, _)) = f["ui"].as_str().and_then(|u| u.rsplit_once('/')) {
            out.push(Folder {
                from: folder.to_string(),
                to: folder.to_string(),
            });
        }
    }
    out
}

/// The files of a folder of an interface: the ones its passport lists, else every one of a kind an interface has. The
/// tests, the previews and the notes of its making stay out.
fn folder(dir: &Path, f: &Folder, a: &mut Assets) -> Result<(), Vec<Json>> {
    let root = dir.join(&f.from);
    // `.build/hud/` is where the project builds its interface: read there, never written under that name.
    let from = f.from.strip_prefix(".build/").unwrap_or(&f.from);
    path_in_project(from).map_err(|m| vec![refused(&root, m)])?;
    inside(dir, &root).map_err(|m| vec![refused(&root, m)])?;
    if !root.is_dir() {
        return Err(vec![issue(
            "hud_not_built",
            Some(&root),
            format!("the interface {} is not there", f.from),
            "build the interface of the project first (its webui/ folder), then export again",
        )]);
    }
    let mut list = Vec::new();
    let passport = take_in(dir, &f.from, "passport.json").ok();
    if let Some(p) = passport
        .as_deref()
        .and_then(|b| serde_json::from_slice::<Json>(b).ok())
    {
        list.push("passport.json".to_string());
        for x in p["files"].as_array().into_iter().flatten() {
            list.extend(x["path"].as_str().map(str::to_string));
        }
        a.passports.push(p);
    } else {
        walk(&root, "", &mut list);
    }
    let mut wrong = Vec::new();
    for p in list {
        let e = extension(&p);
        let ui = [UI, MODELS, IMAGES, OTHERS]
            .iter()
            .any(|l| l.contains(&e.as_str()));
        if p.starts_with("tests/")
            || p == "preview.json"
            || p == "provenance.json"
            || gripforge_scene_format::private::is_private_file(&p)
            || !(ui || p == "LICENSE")
        {
            continue;
        }
        match take_in(dir, &f.from, &p) {
            Ok(b) => {
                a.files.insert(format!("{}/{p}", f.to), b);
            }
            Err(i) => wrong.push(i),
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong)
    }
}

/// [`take`] in a folder that may start by `.build/`.
fn take_in(dir: &Path, folder: &str, path: &str) -> Result<Vec<u8>, Json> {
    path_in_project(path).map_err(|m| refused(Path::new(path), m))?;
    inside(dir, &dir.join(folder)).map_err(|m| refused(Path::new(folder), m))?;
    take(&dir.join(folder), path)
}

/// The files under `root`, hidden ones left out, sorted.
fn walk(root: &Path, under: &str, out: &mut Vec<String>) {
    let mut names: Vec<_> = std::fs::read_dir(root.join(under))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    for n in names {
        let p = if under.is_empty() {
            n
        } else {
            format!("{under}/{n}")
        };
        if root.join(&p).is_dir() {
            walk(root, &p, out);
        } else {
            out.push(p);
        }
    }
}

/// The files the data of the game name, and the folders of its interface.
pub(crate) fn collect(
    dir: &Path,
    data: &Json,
    folders: &[Folder],
    lenient: bool,
    warnings: &mut Vec<Json>,
) -> Result<Assets, Vec<Json>> {
    let mut a = Assets::default();
    let mut wrong = Vec::new();
    for f in folders {
        if let Err(mut e) = folder(dir, f, &mut a) {
            wrong.append(&mut e);
        }
    }
    let mut all = BTreeSet::new();
    texts(data, &mut all);
    for s in all {
        let Some(kind) = named(s) else { continue };
        if gripforge_scene_format::private::is_private_file(s) {
            continue;
        }
        let clean = match path_in_project(s) {
            Ok(p) => p,
            // A sentence that ends like a file name is no path.
            Err(_) if s.contains(' ') => continue,
            Err(m) => {
                wrong.push(refused(Path::new(s), m));
                continue;
            }
        };
        if clean.contains(' ') && !dir.join(&clean).is_file() {
            continue;
        }
        match take(dir, &clean) {
            Ok(b) => {
                a.files.insert(clean.clone(), b);
                if MODELS.contains(&kind.as_str()) {
                    a.models.push(s.to_string());
                    // Its passport (its collisions, its author) goes with it, when it has one.
                    let beside = passport_of(&clean);
                    let has = std::fs::symlink_metadata(dir.join(&beside)).is_ok();
                    match if has {
                        take(dir, &beside)
                    } else {
                        Ok(NO_PASSPORT.into())
                    } {
                        Ok(b) => {
                            a.files.insert(beside, b);
                        }
                        Err(i) => wrong.push(i),
                    }
                } else if IMAGES.contains(&kind.as_str()) {
                    a.images.push(s.to_string());
                }
            }
            // A file an interface carries is named from its own folder.
            Err(i)
                if i["code"] == "asset_missing"
                    && a.files.keys().any(|k| k.ends_with(&format!("/{clean}"))) => {}
            Err(mut i) if i["code"] == "asset_missing" && lenient => {
                i["level"] = "warning".into();
                warnings.push(i);
            }
            Err(i) => wrong.push(i),
        }
    }
    if wrong.is_empty() {
        Ok(a)
    } else {
        Err(wrong)
    }
}
