//! `gripforge-build export --check <file.zip>`: is this archive an export, and only that? Made for an archive someone
//! sends as much as for one of ours: nothing is written on the disk, nothing in it is run, and every reason to refuse it
//! is said. It proves that the archive is whole and holds what its manifest lists; it does not prove who made it.

use super::zip::{self, Limits};
use super::{sha256, Files, LATER, LFS, MANIFEST, SCHEMA, TARGETS, WEB_ENTRY};
use crate::core::{DEBUG_KIT, DEV_KITS};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

/// The largest manifest read.
const MANIFEST_BYTES: usize = 16 << 20;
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
fn listed(m: &Json, files: &Files, out: &mut Issues) {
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
        let Some(b) = files.get(path).filter(|_| path != MANIFEST) else {
            out.add("file_missing", path, "in the manifest, not in the archive");
            continue;
        };
        total += b.len() as u64;
        if f["size"].as_u64() != Some(b.len() as u64) {
            out.add(
                "size_differs",
                path,
                format!("the manifest says {}, it is {}", f["size"], b.len()),
            );
        }
        if f["sha256"].as_str() != Some(sha256(b).as_str()) {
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

fn json_file(path: &str, files: &Files, out: &mut Issues) -> Option<Json> {
    match files.get(path).map(|b| serde_json::from_slice::<Json>(b)) {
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

/// The game and its kits: what the manifest says is what the game plays, and no tool of development is there.
fn game(m: &Json, files: &Files, out: &mut Issues) {
    let ids = |v: Option<&Json>| -> BTreeSet<String> {
        v.and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str().or_else(|| k["id"].as_str()).map(str::to_string))
            .collect()
    };
    let (Some(game), Some(modules)) = (
        json_file("game/game.json", files, out),
        json_file("kits/kit-modules.json", files, out),
    ) else {
        return;
    };
    if json_file("web/play.json", files, out)
        .is_some_and(|p| p["schema"] != "gripforge.export-play/1")
    {
        out.add(
            "file_invalid",
            "web/play.json",
            "not the settings of the page of an export",
        );
    }
    if game["project_id"] != m["game"]["id"] && game["project"]["id"] != m["game"]["id"] {
        out.add(
            "manifest_invalid",
            MANIFEST,
            "it names another game than game/game.json",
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
    for id in lock.iter().filter(|k| !built.contains(*k)) {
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

/// Checks the archive `b`.
pub fn check(b: &[u8], limits: &Limits) -> Checked {
    let mut out = Issues(Vec::new());
    let files = match zip::read(b, limits) {
        Ok(f) => f,
        Err(all) => {
            for r in all {
                out.add(r.code, &r.path, r.message);
            }
            return Checked {
                ok: false,
                issues: out.0,
                manifest: None,
                files: 0,
                unpacked: 0,
            };
        }
    };
    let unpacked = files.values().map(|b| b.len() as u64).sum();
    let count = files.len();
    for (path, b) in &files {
        if let Some(why) = kind(path, b) {
            out.add("type_refused", path, why);
        }
    }
    let head = files
        .get(MANIFEST)
        .filter(|b| b.len() <= MANIFEST_BYTES)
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
    if m["entry"] != WEB_ENTRY || !files.contains_key(WEB_ENTRY) {
        out.add("entry_missing", WEB_ENTRY, "the page the export opens on");
    }
    listed(&m, &files, &mut out);
    game(&m, &files, &mut out);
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
    }
}
