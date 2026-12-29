//! `gripforge-build export --check <file.zip>`: is this archive whole? A check of INTEGRITY: a file cut, damaged, missing or
//! added is said. It does not say who made the archive, and an accepted one is no reason to publish it: whoever publishes
//! a game exports it from its project, with an SDK of theirs. With an SDK (`--sdk`), the page, the player and the kits are
//! also compared with that SDK's ([`super::twin`]). Nothing is written on the disk, nothing in the archive is run, and its files
//! are read one at a time.

use super::web::{PLACES, PLAY_SCHEMA};
use super::zip::{self, Limits};
use super::{needs, server, sha256, twin, LATER, LFS, MANIFEST, SCHEMA, TARGETS, WEB_ENTRY};
use crate::core::{DEBUG_KIT, DEV_KITS};
use gripforge_scene_format::private;
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::Path;

/// The documents the check reads, kept while the other files go by, and the largest one read.
const READ: &[&str] = &[
    MANIFEST,
    server::ENTRY,
    server::PRESENT,
    "kits/kit-modules.json",
    "web/play.json",
    twin::RENDERERS,
    "web/player/player-package.json",
    "web/player/present-modules.json",
];
const READ_BYTES: usize = 64 << 20;
/// The kinds of files each part of an archive may hold.
const DATA: &[&str] = &[
    "json", "glb", "gltf", "bin", "png", "jpg", "jpeg", "webp", "ktx2", "hdr", "exr", "svg", "ogg",
    "mp3", "wav", "flac", "m4a", "woff", "woff2", "ttf", "otf", "wgsl", "txt",
];
const CODE: &[&str] = &["mjs", "js", "css", "wasm"];
/// The two pages of an archive: no other one is opened by a browser.
const PAGES: &[&str] = &[WEB_ENTRY, "web/player/presenter.html"];
/// What a file must start with to be what its name says.
const MAGIC: &[(&str, &[&[u8]])] = &[
    ("wasm", &[b"\0asm"]),
    ("glb", &[b"glTF"]),
    ("png", &[b"\x89PNG\r\n\x1a\n"]),
    ("jpg", &[b"\xff\xd8\xff"]),
    ("jpeg", &[b"\xff\xd8\xff"]),
    ("webp", &[b"RIFF"]),
    ("wav", &[b"RIFF", b"RF64"]),
    ("ktx2", &[b"\xabKTX 20\xbb\r\n\x1a\n"]),
    ("ogg", &[b"OggS"]),
    ("flac", &[b"fLaC", b"ID3"]),
    ("woff", &[b"wOFF"]),
    ("woff2", &[b"wOF2"]),
];
/// How a program of a system starts: ELF, Windows, macOS, a script.
const PROGRAMS: &[&[u8]] = &[
    b"\x7fELF",
    b"MZ",
    b"\xcf\xfa\xed\xfe",
    b"\xce\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"#!",
];

/// What the check says of an archive.
#[derive(Debug)]
pub struct Checked {
    pub ok: bool,
    /// `{ code, path, message }`, every one a refusal.
    pub issues: Vec<Json>,
    /// Its manifest without the list of its files, when it could be read.
    pub manifest: Option<Json>,
    pub files: usize,
    pub unpacked: u64,
    /// With an SDK: `{ version, differs }`, the files that are not the ones of that SDK.
    pub sdk: Option<Json>,
}

/// What is kept of the files of an archive.
#[derive(Default)]
pub(crate) struct Seen {
    /// Path → size, SHA-256.
    pub files: BTreeMap<String, (u64, String)>,
    /// The content of the ones [`READ`] names.
    pub docs: BTreeMap<String, Vec<u8>>,
    /// The files each script of the page names ([`needs::addresses`]).
    pub scripts: BTreeMap<String, BTreeSet<String>>,
}

struct Issues(Vec<Json>);

impl Issues {
    fn add(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.0.push(
            json!({ "level": "error", "code": code, "path": path, "message": message.into() }),
        );
    }
}

/// Why a file has not its place in an archive for the web, by its path and its content.
fn kind(path: &str, b: &[u8]) -> Option<String> {
    if PAGES.contains(&path) || path == "NOTICES.md" || path == MANIFEST {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let e = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default();
    let place = path.split('/').next().unwrap_or("");
    let known = DATA.contains(&e.as_str())
        || CODE.contains(&e.as_str())
        || (name == "LICENSE" && place != "web");
    if !matches!(place, "game" | "kits" | "web") || !path.contains('/') {
        return Some("no file of an archive for the web has this place".into());
    }
    if private::is_private_file(path) {
        return Some("the plan of the author, never published".into());
    }
    if !known {
        return Some("a kind of file no export holds".into());
    }
    if let Some((_, starts)) = MAGIC.iter().find(|(k, _)| *k == e) {
        if !starts.iter().any(|s| b.starts_with(s)) {
            return Some(format!("its content is not a .{e}"));
        }
    }
    if PROGRAMS.iter().any(|p| b.starts_with(p)) {
        return Some("a program".into());
    }
    if e == "svg" {
        let t = String::from_utf8_lossy(b).to_lowercase();
        if ["<script", "javascript:", "<foreignobject", "<!entity"]
            .iter()
            .any(|x| t.contains(x))
        {
            return Some("a drawing that holds code".into());
        }
    }
    if b.starts_with(LFS) {
        return Some("a Git LFS pointer, not the file itself".into());
    }
    None
}

/// The manifest against the files: each listed once, with its size and its hash, and none beside.
fn listed(m: &Json, files: &BTreeMap<String, (u64, String)>, out: &mut Issues) {
    let mut seen: BTreeMap<&str, ()> = BTreeMap::new();
    let mut total = 0u64;
    for f in m["files"].as_array().into_iter().flatten() {
        let Some(path) = f["path"].as_str() else {
            out.add("manifest_invalid", MANIFEST, "a file without a path");
            continue;
        };
        if seen.insert(path, ()).is_some() {
            out.add("manifest_invalid", path, "listed twice");
        }
        let Some((size, hash)) = files.get(path).filter(|_| path != MANIFEST) else {
            out.add("file_missing", path, "in the manifest, not in the archive");
            continue;
        };
        total += size;
        if f["size"].as_u64() != Some(*size) {
            out.add(
                "size_differs",
                path,
                format!("the manifest says {}, it is {size}", f["size"]),
            );
        }
        if f["sha256"].as_str() != Some(hash) {
            out.add(
                "hash_differs",
                path,
                "its content is not the one of the manifest",
            );
        }
    }
    for path in files
        .keys()
        .filter(|p| *p != MANIFEST && !seen.contains_key(p.as_str()))
    {
        out.add(
            "file_not_listed",
            path,
            "in the archive, not in the manifest",
        );
    }
    if m["size"]["files"].as_u64() != Some(seen.len() as u64)
        || m["size"]["bytes"].as_u64() != Some(total)
    {
        out.add(
            "size_differs",
            MANIFEST,
            "its total is not the one of its files",
        );
    }
}

fn json_file(path: &str, seen: &Seen, out: &mut Issues) -> Option<Json> {
    match seen
        .docs
        .get(path)
        .map(|b| serde_json::from_slice::<Json>(b))
    {
        Some(Ok(j)) => Some(j),
        Some(Err(e)) => {
            out.add("file_invalid", path, format!("not JSON: {e}"));
            None
        }
        None => {
            out.add("file_missing", path, "an export always holds it");
            None
        }
    }
}

/// Is `v` an address under `folder`: relative, going up nowhere?
fn within(v: &Json, folder: &str) -> bool {
    v.as_str()
        .and_then(|s| s.strip_prefix(folder))
        .is_some_and(|s| {
            !s.contains([':', '\\']) && !s.starts_with('/') && !s.split('/').any(|p| p == "..")
        })
}

/// What only the archive for a server says: files a server reads, and nothing else; each model a file of the archive.
fn served(seen: &Seen, out: &mut Issues) {
    for path in seen.files.keys() {
        if path != MANIFEST
            && path != "NOTICES.md"
            && !(within(&json!(path), "game/") && server::serves(path))
        {
            out.add(
                "type_refused",
                path,
                "no server reads it: it has no place in this archive",
            );
        }
    }
    let Some(p) = json_file(server::PRESENT, seen, out) else {
        return;
    };
    for (slot, file) in p["models"].as_object().into_iter().flatten() {
        let there = file
            .as_str()
            .is_some_and(|f| seen.files.contains_key(&format!("game/{f}")));
        if !there {
            out.add(
                "file_missing",
                slot,
                "a model of the game is not in the archive",
            );
        }
    }
}

/// The game and its kits: what the manifest says is what the game plays, and no tool of development is there. The archive for
/// a server has no page and no kit of its own.
fn game(m: &Json, seen: &Seen, out: &mut Issues) {
    let serves = m["target"] == server::TARGET;
    let ids = |v: Option<&Json>| -> BTreeSet<String> {
        v.and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str().or_else(|| k["id"].as_str()).map(str::to_string))
            .collect()
    };
    let Some(game) = json_file(server::ENTRY, seen, out) else {
        return;
    };
    let modules = if serves {
        Json::Null
    } else {
        match json_file("kits/kit-modules.json", seen, out) {
            Some(m) => m,
            None => return,
        }
    };
    if serves {
        served(seen, out);
    } else if let Some(p) = json_file("web/play.json", seen, out) {
        let slots = |k: &str| {
            p[k].as_object()
                .is_some_and(|o| o.values().all(|v| within(v, PLACES[1].1)))
        };
        if p["schema"] != PLAY_SCHEMA || !slots("models") || !slots("textures") {
            out.add(
                "file_invalid",
                "web/play.json",
                "not the settings of the page of an export",
            );
        }
        for (key, at) in PLACES.iter().filter(|(k, at)| p[k] != **at) {
            let message = format!("`{key}` is {}, an export writes `{at}`", p[key]);
            out.add("file_invalid", "web/play.json", message);
        }
    }
    for (id, k) in modules["kits"].as_object().into_iter().flatten() {
        for key in ["page", "wasm", "api"].iter().filter(|x| !k[**x].is_null()) {
            if !within(&k[key], "") {
                let message = format!("`{key}` of {id} is not a file of the export: {}", k[key]);
                out.add("file_invalid", "kits/kit-modules.json", message);
            }
        }
    }
    if game["project_id"] != m["game"]["id"] && game["project"]["id"] != m["game"]["id"] {
        out.add(
            "manifest_invalid",
            MANIFEST,
            "it names another game than game/game.json",
        );
    }
    for place in private::find(&game["project"]) {
        out.add(
            "private_in_export",
            "game/game.json",
            format!("it holds {place}, a note of its author: export the project again"),
        );
    }
    let lock = ids(game.pointer("/lock/order"));
    let installed = ids(game.pointer("/project/installed"));
    if lock != installed {
        out.add(
            "file_invalid",
            "game/game.json",
            "its lock and its installed kits differ",
        );
    }
    let mut built: BTreeSet<String> = BTreeSet::new();
    for k in ["kits", "declared"] {
        built.extend(
            modules[k]
                .as_object()
                .into_iter()
                .flat_map(|o| o.keys().cloned()),
        );
    }
    for id in lock.iter().filter(|k| !serves && !built.contains(*k)) {
        out.add("kit_missing", id, "a kit of the game is not in the archive");
    }
    let said = ids(m.get("kits"));
    for id in said.iter().filter(|k| !lock.contains(*k)) {
        out.add(
            "manifest_invalid",
            id,
            "a kit of the manifest is not one of the game",
        );
    }
    let mut dev: Vec<&str> = DEV_KITS.to_vec();
    dev.push(DEBUG_KIT);
    for id in dev
        .into_iter()
        .filter(|d| built.contains(*d) || lock.contains(*d))
    {
        out.add(
            "dev_in_export",
            id,
            "a tool of development is never published",
        );
    }
}

/// Every file the page loads is there.
fn loaded(seen: &Seen, out: &mut Issues) {
    let docs = needs::DOCS
        .iter()
        .filter_map(|p| {
            Some((
                p.to_string(),
                serde_json::from_slice(seen.docs.get(*p)?).ok()?,
            ))
        })
        .collect();
    for (by, file) in needs::missing(&|p| seen.files.contains_key(p), &seen.scripts, &docs) {
        out.add(
            "needed_file_missing",
            &file,
            format!("{by} loads it, and it is not in the archive: export the project again, with another SDK if it is refused"),
        );
    }
}

/// Checks the archive `b`, against the SDK of the folder `sdk` when one is given.
pub fn check(b: impl BufRead, limits: &Limits, sdk: Option<&Path>) -> Checked {
    let mut out = Issues(Vec::new());
    let (mut seen, mut unpacked) = (Seen::default(), 0);
    let read = zip::read(b, limits, |path, b| {
        if let Some(why) = kind(path, &b) {
            out.add("type_refused", path, why);
        }
        unpacked += b.len() as u64;
        let said = (b.len() as u64, sha256(&b));
        seen.files.insert(path.to_string(), said);
        if needs::is_script(path) {
            seen.scripts.insert(path.to_string(), needs::addresses(&b));
        }
        if READ.contains(&path) && b.len() <= READ_BYTES {
            seen.docs.insert(path.to_string(), b);
        }
    });
    let count = seen.files.len();
    if let Err(all) = read {
        out.0.clear();
        for r in all {
            out.add(r.code, &r.path, r.message);
        }
        return Checked {
            ok: false,
            issues: out.0,
            manifest: None,
            files: 0,
            unpacked: 0,
            sdk: None,
        };
    }
    let head = seen
        .docs
        .get(MANIFEST)
        .and_then(|b| serde_json::from_slice::<Json>(b).ok())
        .filter(Json::is_object);
    let Some(m) = head else {
        out.add(
            "manifest_missing",
            MANIFEST,
            "no manifest at the root of the archive, or it cannot be read",
        );
        return Checked {
            ok: false,
            issues: out.0,
            manifest: None,
            files: count,
            unpacked,
            sdk: None,
        };
    };
    if m["schema"] != SCHEMA {
        out.add(
            "manifest_invalid",
            MANIFEST,
            format!("its schema is {}, {SCHEMA} is read", m["schema"]),
        );
    }
    for k in ["id", "name", "version"] {
        if m["game"][k]
            .as_str()
            .is_none_or(|s| s.trim().is_empty() || s.len() > 200)
        {
            out.add(
                "manifest_invalid",
                MANIFEST,
                format!("game.{k} is not said"),
            );
        }
    }
    match m["target"].as_str() {
        Some(t) if TARGETS.contains(&t) => {}
        Some(t) if LATER.contains(&t) => out.add(
            "target_not_ready",
            MANIFEST,
            format!("the target {t} is not read yet"),
        ),
        _ => out.add("manifest_invalid", MANIFEST, "its target is not known"),
    }
    let entry = if m["target"] == server::TARGET {
        server::ENTRY
    } else {
        WEB_ENTRY
    };
    if m["entry"] != entry || !seen.files.contains_key(entry) {
        out.add("entry_missing", entry, "what the export opens on");
    }
    listed(&m, &seen.files, &mut out);
    game(&m, &seen, &mut out);
    // An archive for a server has no page: `game` looks at the files it loads.
    if m["target"] != server::TARGET {
        loaded(&seen, &mut out);
    }
    let sdk = sdk.map(|root| {
        let (said, wrong) = twin::compare(root, &m, &seen);
        for (code, path, message) in wrong {
            out.add(code, &path, message);
        }
        said
    });
    let mut said = m;
    if let Some(o) = said.as_object_mut() {
        o.shift_remove("files");
    }
    Checked {
        ok: out.0.is_empty(),
        issues: out.0,
        manifest: Some(said),
        files: count,
        unpacked,
        sdk,
    }
}
