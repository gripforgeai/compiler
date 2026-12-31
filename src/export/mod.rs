//! `gripforge-build export`: a project put on binaries already built. It compiles nothing. From a project folder and an
//! SDK (the kits, the player and the export base it holds, all built), it writes one archive per target, in the format
//! `gripforge.export/1`:
//!
//!   export.json        the manifest: the game, the target, the entry page, the SDK, the kits, the size and SHA-256 of
//!                      every other file
//!   game/game.json     the game packed (its scenes lowered, no development kit), `game/assets/` its own files, at the
//!                      paths the project gives them
//!   kits/              only the kits of the game: `kits/<kit>/web/`, the asset HUD they show, `kits/kit-modules.json`
//!   web/               the page (`web/index.html`), its scripts and the web player, WebGPU and WebGL2
//!   NOTICES.md         licences and credits
//!
//! The same project and the same SDK give the same bytes. [`check`] reads such an archive back: is it whole?
//! For the server of a match, `server-linux-x86_64`, the archive holds the game alone ([`server`]). The desktop targets have
//! their place in the format ([`LATER`]) and are refused here for now.

mod assets;
pub(crate) use assets::outside;
pub mod check;
pub mod cli;
mod game;
pub mod needs;
mod notices;
mod sdk;
pub mod server;
mod twin;
mod web;
pub mod zip;

use crate::project::BuildError;
use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = "gripforge.export/1";
/// The targets this version writes.
pub const TARGETS: &[&str] = &["web", server::TARGET];
/// The targets the format names and no version writes yet: `bin/<target>/` is theirs.
pub const LATER: &[&str] = &[
    "linux-x86_64",
    "windows-x86_64",
    "macos-x86_64",
    "macos-arm64",
];
/// The manifest of an archive.
pub const MANIFEST: &str = "export.json";
/// The page an archive for the web opens on.
pub const WEB_ENTRY: &str = "web/index.html";
/// The file a Git LFS pointer starts like.
pub const LFS: &[u8] = b"version https://git-lfs.github.com/spec/";

/// What an export is asked.
#[derive(Debug, Default, Clone)]
pub struct ExportOptions {
    pub project: Option<PathBuf>,
    /// The folder the archives are written in; default `<project>/.build/export`.
    pub out: Option<PathBuf>,
    /// The SDK; default: the one this binary is in (`<sdk>/bin/gripforge-build`).
    pub sdk: Option<PathBuf>,
    pub targets: Vec<String>,
    /// The version of the game; without it `meta.version` of the project, else 0.1.0.
    pub version: Option<String>,
    /// The commit of the project, written in the manifest when it is given.
    pub commit: Option<String>,
    /// The folder of the compiled code of the game (its kit-modules.json); default `<project>/.build/dev/web`.
    pub game_module: Option<PathBuf>,
    /// Also writes the content of each archive in `<out>/<target>/`.
    pub folder: bool,
    /// Also carries the builds for a memory shared between threads (the page must then be served isolated).
    pub shared_memory: bool,
    pub lenient: bool,
}

/// What an export made.
#[derive(Debug, Default)]
pub struct ExportResult {
    pub ok: bool,
    pub issues: Vec<Json>,
    /// One per target: `{ target, file, bytes, sha256, files, unpacked }`.
    pub archives: Vec<Json>,
    /// What stayed with the author of the project (its notes, its plan): the places, never a value.
    pub left_out: Vec<String>,
}

/// The files of an archive, by path: written in this order.
pub(crate) type Files = BTreeMap<String, Vec<u8>>;

pub(crate) fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn issue(code: &str, file: Option<&Path>, message: String, fix: &str) -> Json {
    BuildError::new(code, file, message, fix).0
}

/// The SDK this binary was delivered in: `<sdk>/bin/gripforge-build` beside `<sdk>/sdk.json`.
fn own_sdk() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let root = exe.parent()?.parent()?.to_path_buf();
    root.join("sdk.json").is_file().then_some(root)
}

/// The manifest of an archive over its `files` (export.json left out: it cannot hold its own hash).
pub(crate) fn manifest(head: Json, files: &Files) -> Json {
    let mut m = head;
    let bytes: u64 = files.values().map(|b| b.len() as u64).sum();
    m["size"] = json!({ "files": files.len(), "bytes": bytes });
    m["files"] = files
        .iter()
        .map(|(path, b)| json!({ "path": path, "size": b.len(), "sha256": sha256(b) }))
        .collect();
    m
}

/// A file name part of the archive's name: letters, digits, `.`, `_`, `-`.
fn slug(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let t = t.trim_matches(['.', '-']).to_string();
    if t.is_empty() {
        "game".into()
    } else {
        t
    }
}

/// Exports a project.
pub fn export(o: &ExportOptions) -> ExportResult {
    let mut r = ExportResult::default();
    let mut targets = if o.targets.is_empty() {
        vec!["web".to_string()]
    } else {
        o.targets.clone()
    };
    let mut met = std::collections::BTreeSet::new();
    targets.retain(|t| met.insert(t.clone()));
    for t in &targets {
        if LATER.contains(&t.as_str()) {
            r.issues.push(issue(
                "target_not_ready",
                None,
                format!("the target {t} has its place in {SCHEMA}, and this version does not write it yet"),
                "export for web, or for server-linux-x86_64",
            ));
        } else if !TARGETS.contains(&t.as_str()) {
            r.issues.push(issue(
                "target_unknown",
                None,
                format!("{t} is not a target of an export"),
                "export for web, or for server-linux-x86_64",
            ));
        }
    }
    let Some(root) = o.sdk.clone().or_else(own_sdk) else {
        r.issues.push(issue(
            "sdk_missing",
            None,
            "an export takes the kits and the player already built of an SDK, and none was given".into(),
            "run the gripforge-build of the SDK (<sdk>/bin/gripforge-build), or give --sdk <folder of the SDK>",
        ));
        return r;
    };
    if !r.issues.is_empty() {
        return r;
    }
    // Every archive is made before the first one is written.
    let made = (|| {
        let web = targets.iter().any(|t| t == "web");
        let mut sdk = sdk::Sdk::open(&crate::project::absolute(&root), web)?;
        sdk.shared = o.shared_memory;
        let mut made = Vec::new();
        for t in &targets {
            let game = game::read(o, &sdk, t)?;
            let files = match t.as_str() {
                server::TARGET => server::assemble(&game, &sdk, o)?,
                _ => web::assemble(&game, &sdk, o)?,
            };
            made.push((t.as_str(), game, files));
        }
        Ok::<_, Vec<Json>>(made)
    })();
    let made = match made {
        Ok(x) => x,
        Err(issues) => {
            r.issues.extend(issues);
            return r;
        }
    };
    for (t, game, _) in &made {
        for w in &game.warnings {
            if !r.issues.contains(w) {
                r.issues.push(w.clone());
            }
        }
        if *t == server::TARGET {
            r.issues.push(server::told());
        }
        r.left_out.extend(game.left_out.iter().cloned());
    }
    r.left_out.sort();
    r.left_out.dedup();
    let dir = made[0].1.dir.clone();
    let out = crate::project::absolute(&o.out.clone().unwrap_or_else(|| dir.join(".build/export")));
    // Its own `.build/` may be a link to elsewhere: never written through. A folder given by --out is the caller's.
    if o.out.is_none() && crate::reach::Reach::project(&dir).at(&out).is_err() {
        r.issues
            .push(assets::refused(&out, "it goes through a link".into()));
        return r;
    }
    // Every archive is whole beside its place before the first one takes it: a disk that fills up leaves none.
    let mut ready: Vec<Ready> = Vec::new();
    let written = made.iter().try_for_each(|(target, game, files)| {
        let name = format!("{}-{}-{target}.zip", slug(&game.id), slug(&game.version));
        ready.push(Ready::new(&out, &name, target, o.folder)?);
        ready.last_mut().map_or(Ok(()), |a| a.write(files))
    });
    let mut placed: Vec<String> = Vec::new();
    let done = written.and_then(|()| ready.iter().try_for_each(|a| a.place(&mut placed)));
    match done {
        Ok(()) => r.archives = ready.into_iter().map(|a| a.said).collect(),
        Err(e) => {
            ready.iter().for_each(Ready::forget);
            r.issues.push(issue(
                "write_failed",
                Some(&out),
                match placed.as_slice() {
                    [] => format!("the export cannot be written: {e}"),
                    // Too late to go back: what they replaced is gone.
                    p => format!(
                        "the export stopped half way: {e}. Already replaced by the new one: {}",
                        p.join(", ")
                    ),
                },
                "check the folder given by --out, its rights and the free space",
            ));
            return r;
        }
    }
    r.ok = true;
    r
}

/// An archive written beside its place (`<name>.part`, and `<target>.part/` for its content), then put there.
struct Ready {
    part: PathBuf,
    file: PathBuf,
    /// The folder of its content, when it is asked.
    folder: Option<(PathBuf, PathBuf)>,
    said: Json,
}

impl Ready {
    /// The places of an archive; refuses one that something else has taken.
    fn new(out: &Path, name: &str, target: &str, folder: bool) -> std::io::Result<Ready> {
        let taken = |at: &Path, is: &str| {
            Err(std::io::Error::other(format!(
                "{} is there and is {is}: nothing was removed",
                at.display()
            )))
        };
        let file = out.join(name);
        if file.is_dir() {
            return taken(&file, "a folder");
        }
        let folder = folder.then(|| (out.join(format!("{target}.part")), out.join(target)));
        if let Some((part, dir)) = &folder {
            // Only a folder an export wrote is replaced.
            if dir.exists() && !dir.join(MANIFEST).is_file() {
                return taken(dir, "no export");
            }
            // Of a stopped export, or not: nothing in it says so. Its owner removes it.
            if part.symlink_metadata().is_ok() {
                return taken(part, "in the way (remove it if a stopped export left it)");
            }
        }
        std::fs::create_dir_all(out)?;
        Ok(Ready {
            part: out.join(format!("{name}.part")),
            file,
            folder,
            said: json!({ "target": target }),
        })
    }

    fn write(&mut self, files: &Files) -> std::io::Result<()> {
        let bytes = zip::write(files)?;
        std::fs::write(&self.part, &bytes)?;
        let a = &mut self.said;
        a["file"] = json!(self.file.to_string_lossy());
        a["bytes"] = json!(bytes.len());
        a["sha256"] = json!(sha256(&bytes));
        a["files"] = json!(files.len());
        a["unpacked"] = json!(files.values().map(|b| b.len() as u64).sum::<u64>());
        if let Some((part, dir)) = &self.folder {
            for (path, b) in files {
                let f = part.join(path);
                if let Some(d) = f.parent() {
                    std::fs::create_dir_all(d)?;
                }
                std::fs::write(f, b)?;
            }
            a["folder"] = json!(dir.to_string_lossy());
        }
        Ok(())
    }

    /// Puts the archive in its place; `placed` gets what is no longer the old one.
    fn place(&self, placed: &mut Vec<String>) -> std::io::Result<()> {
        std::fs::rename(&self.part, &self.file)?;
        placed.push(self.file.to_string_lossy().into_owned());
        if let Some((part, dir)) = &self.folder {
            if dir.exists() {
                std::fs::remove_dir_all(dir)?;
            }
            std::fs::rename(part, dir)?;
            placed.push(dir.to_string_lossy().into_owned());
        }
        Ok(())
    }

    /// Removes what this export wrote beside: `new` refused a folder that was there before.
    fn forget(&self) {
        let _ = std::fs::remove_file(&self.part);
        if let Some((part, _)) = &self.folder {
            let _ = std::fs::remove_dir_all(part);
        }
    }
}
