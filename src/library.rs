//! The library of the SDK: models, images and sounds a project uses by their name there, `#library/<path>`, without a copy
//! in its folder. The check and the export judge these names here, with the same words; an export takes in the files that
//! are named, and nothing else, at `game/assets/library/<path>`: the game no longer needs the SDK.
//!
//! The library is `library/` in the SDK that is given: beside its kits for a check (`--kits-path`), in `--sdk` for an
//! export; else in the SDK this binary was delivered in. Never a folder of the project, unlike the other root aliases.

use crate::core::{DEBUG_KIT, DEV_KITS, GAME_MODULE};
use crate::export::assets::{inside, known, passport_of, texts, Files, LFS, MODELS, NO_PASSPORT};
use crate::export::zip::{folded, path_problem};
use crate::project::{absolute, BuildError};
use gripforge_scene_format::expand::SCENE_FILES;
use gripforge_scene_format::path::root_alias_error;
use gripforge_scene_format::{include, private};
use serde_json::{json, Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What a name of the library starts with.
const ALIAS: &str = "#library/";
/// The folder of the library, in the SDK and in the assets of an exported game.
const FOLDER: &str = "library";
/// The licence of the files of a folder and where they come from: in it, or in a folder above it in the library.
const TERMS: [&str; 2] = ["LICENSE.txt", "CREDITS.md"];

/// What a project takes in the library.
#[derive(Debug, Default)]
pub(crate) struct Library {
    /// The files, by their path under `game/assets/`, with the passport of each model.
    pub files: Files,
    /// The licence and the credits of these files, by folder: once each, however many files it gives.
    pub terms: BTreeMap<String, String>,
    /// What is wrong; only warnings when the project can go on.
    pub issues: Vec<Json>,
    /// The names, and what each becomes in the exported game.
    names: BTreeMap<String, String>,
}

/// The library for the kits of `kits`, else the one of the SDK this binary is in.
pub(crate) fn beside(kits: Option<&Path>) -> Option<PathBuf> {
    let sdk = match kits {
        Some(k) => absolute(k).parent().map(Path::to_path_buf),
        None => crate::export::own_sdk(),
    };
    sdk.map(|s| s.join(FOLDER))
}

/// `name` as the library reads it, when it is one of its names written another way: `./` before it, capitals, `\`.
fn meant(name: &str) -> Option<String> {
    let own = name.trim_start_matches("./").replace('\\', "/");
    let (alias, path) = own.split_at_checked(ALIAS.len())?;
    let same = alias.eq_ignore_ascii_case(ALIAS) && known(path).is_some();
    (same && !name.starts_with(ALIAS)).then(|| format!("{ALIAS}{path}"))
}

fn issue(code: &str, file: Option<&Path>, message: String, fix: &str) -> Json {
    BuildError::new(code, file, message, fix).0
}

/// The data a game keeps of a project: neither the notes of its author, nor its kits for development or switched off.
fn kept(project: &Json, files: &Map<String, Json>) -> Json {
    let read = |p: &str| files.get(p).cloned();
    let mut p = include::resolve_project(project, &read).0;
    if let Some(kits) = p.get_mut("installed").and_then(Json::as_array_mut) {
        kits.retain(|k| {
            let id = k["id"].as_str().or_else(|| k.as_str()).unwrap_or("");
            k["enabled"] != false
                && !DEV_KITS.contains(&id)
                && ![DEBUG_KIT, GAME_MODULE].contains(&id)
        });
    }
    // The path of every file read counts; of an included project, already merged, only its path does.
    let scenes = files.iter().map(|(path, doc)| {
        let scene = doc.get("nodes").is_some() && doc.get("installed").is_none();
        (path.clone(), if scene { doc.clone() } else { Json::Null })
    });
    if p["data"].is_null() {
        p["data"] = json!({});
    }
    if let Some(d) = p["data"].as_object_mut() {
        match d.get_mut(SCENE_FILES).and_then(Json::as_object_mut) {
            Some(all) => all.extend(scenes),
            None => {
                d.insert(SCENE_FILES.into(), Json::Object(scenes.collect()));
            }
        }
    }
    if let Some(o) = p.as_object_mut() {
        o.shift_remove("includes");
    }
    private::take_out(&mut p);
    p
}

/// Reads what the project names in the library `root` (`None`: there is no SDK). `files`: the files read beside the
/// project, by the path it gives them.
pub(crate) fn read(
    project: &Json,
    files: &Map<String, Json>,
    root: Option<&Path>,
    lenient: bool,
) -> Library {
    let mut l = Library::default();
    let data = kept(project, files);
    let mut all = BTreeSet::new();
    texts(&data, &mut all);
    // One place in the game for the names every system takes for the same.
    let own: BTreeSet<String> = all
        .iter()
        .filter(|s| known(s).is_some())
        .map(|s| folded(s.trim_start_matches("./")))
        .collect();
    for (name, good) in all.iter().filter_map(|s| Some((s, meant(s)?))) {
        l.issues.push(issue(
            "path_refused",
            Some(Path::new(name)),
            format!("{name} is not how a file of the library of the SDK is named"),
            &format!("write {good}"),
        ));
        l.names.insert(name.to_string(), good[1..].to_string());
    }
    for name in all.iter().filter(|s| s.starts_with(ALIAS)) {
        let Some(root) = root else {
            l.issues.push(issue(
                "sdk_missing",
                None,
                format!("{name} is a file of the library of the SDK, and no SDK was given"),
                "run the gripforge-build of the SDK (<sdk>/bin/gripforge-build), or give the kits of an SDK (--kits-path <sdk>/kits)",
            ));
            return l;
        };
        let to = &name[1..];
        if own.contains(&folded(to)) {
            l.issues.push(issue(
                "library_name_taken",
                Some(Path::new(name)),
                format!("the project names {to}, a file of its own, and {name}, the one of the SDK: both have the same place in the game"),
                "keep one of the two, or move the file of the project to another folder",
            ));
        } else if let Err(mut i) = l.take(root, name, to) {
            if lenient && i["code"] == "asset_missing" {
                i["level"] = json!("warning");
            }
            l.issues.push(i);
        }
        l.names.insert(name.to_string(), to.to_string());
    }
    l
}

impl Library {
    /// Takes the file `name`, that goes to `to`, with its terms.
    fn take(&mut self, root: &Path, name: &str, to: &str) -> Result<(), Json> {
        let path = &name[ALIAS.len()..];
        let refused = |why: String| {
            issue(
                "path_refused",
                Some(Path::new(name)),
                why,
                "name a model, an image or a sound of the library of the SDK: #library/<its path under library/>",
            )
        };
        if let Some(why) = root_alias_error(name) {
            return Err(refused(format!("{name} {why}")));
        }
        if let Some(why) = path_problem(path) {
            return Err(refused(format!("{name}: {why}")));
        }
        let Some(kind) = known(path) else {
            return Err(refused(format!(
                "{name} is not a model, an image or a sound: a project reads no other file of the library"
            )));
        };
        if kind == "gltf" {
            return Err(refused(format!(
                "{name} is a .gltf, that reads other files the game would not get: the library gives .glb models"
            )));
        }
        let model = MODELS.contains(&kind.as_str());
        let longest = if model { passport_of(to) } else { to.into() };
        if let Some(why) = path_problem(&format!("game/assets/{longest}")) {
            return Err(refused(format!("{name}, in the exported game: {why}")));
        }
        self.files.insert(to.into(), bytes(root, name, path)?);
        if model {
            let beside = passport_of(path);
            let passport = match std::fs::symlink_metadata(root.join(&beside)) {
                Ok(_) => bytes(root, &format!("{ALIAS}{beside}"), &beside)?,
                Err(_) => NO_PASSPORT.into(),
            };
            self.files.insert(format!("{FOLDER}/{beside}"), passport);
        }
        let (folder, terms) = terms(root, path).ok_or_else(|| {
            issue(
                "library_unlicensed",
                Some(&root.join(path)),
                format!("{name} has no {} beside it in the SDK, or one without the other: nothing says for sure who made it and what is allowed", TERMS.join(" and ")),
                "take another version of the SDK, or use a file of your own",
            )
        })?;
        self.terms.insert(folder, terms);
        Ok(())
    }

    /// Is it the place of a file the library did not give? Its issue is already said.
    pub fn lacks(&self, path: &str) -> bool {
        !self.files.contains_key(path) && self.names.values().any(|to| to == path)
    }

    /// Writes in the data of the game the place its files have there.
    pub fn place(&self, v: &mut Json) {
        match v {
            Json::String(s) => {
                if let Some(to) = self.names.get(s) {
                    *s = to.clone();
                }
            }
            Json::Array(a) => a.iter_mut().for_each(|x| self.place(x)),
            Json::Object(o) => {
                o.values_mut().for_each(|x| self.place(x));
                if o.keys().any(|k| self.names.contains_key(k)) {
                    // The keys keep their order.
                    *o = std::mem::take(o)
                        .into_iter()
                        .map(|(k, x)| (self.names.get(&k).cloned().unwrap_or(k), x))
                        .collect();
                }
            }
            _ => {}
        }
    }
}

/// The file `path` of the library, a plain one.
fn bytes(root: &Path, name: &str, path: &str) -> Result<Vec<u8>, Json> {
    const FIX: &str = "check the name (library/ of the SDK lists what it has), or take another version of the SDK";
    let file = inside(root, &root.join(path))
        .map_err(|m| issue("path_refused", Some(Path::new(name)), m, FIX))?;
    let b = std::fs::read(&file).map_err(|e| {
        let message = format!("{name} cannot be read in the library of the SDK: {e}");
        issue("asset_missing", Some(&file), message, FIX)
    })?;
    if b.starts_with(LFS) {
        return Err(issue(
            "lfs_pointer",
            Some(&file),
            format!("{name} is a Git LFS pointer, not the file itself"),
            "download the big files of the SDK (git lfs pull), or take a published SDK",
        ));
    }
    Ok(b)
}

/// The nearest folder that has [`TERMS`], from the one of `path` up to the library, and their text. One without the other is
/// none: the terms of a folder above may not be the ones of this file.
fn terms(root: &Path, path: &str) -> Option<(String, String)> {
    let mut at = path;
    while let Some((folder, _)) = at.rsplit_once('/') {
        let text = |f: &str| {
            let file = inside(root, &root.join(folder).join(f)).ok()?;
            let t = std::fs::read_to_string(file).ok()?;
            (!t.trim().is_empty()).then(|| t.trim().to_string())
        };
        if TERMS
            .iter()
            .any(|f| std::fs::symlink_metadata(root.join(folder).join(f)).is_ok())
        {
            let [Some(license), Some(credits)] = TERMS.map(text) else {
                return None;
            };
            return Some((folder.into(), format!("{credits}\n\n{license}")));
        }
        at = folder;
    }
    None
}
