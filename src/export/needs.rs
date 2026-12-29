//! The files an export loads once opened, named by the scripts of its page and by the documents the page, or the server of a
//! match, reads: each must be in the archive.
//! The export refuses to write without one of them (the SDK is at fault, not the game), the check refuses an archive cut of one.
//! Nothing is run: a relative address written whole in a script (`import('./a.mjs')`, `load('./a.mjs')`) is seen, an address
//! computed at run time is not.

use super::web::{MIXER, PLAYER};
use super::{server, Files, WEB_ENTRY};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// The documents the page, or a server, reads its files from.
pub const DOCS: &[&str] = &[
    "kits/kit-modules.json",
    "web/play.json",
    "web/player/player-package.json",
    "web/player/present-modules.json",
    server::PRESENT,
];
/// What a script of the page can load, by its extension.
const LOADED: &[&str] = &["mjs", "js", "wasm", "json", "css", "woff", "woff2", "html"];

/// Is it a script of the page? The player beside it names files it does without (its other builds): its documents say its own.
pub fn is_script(path: &str) -> bool {
    path.strip_prefix("web/")
        .is_some_and(|f| !f.contains('/') && (f.ends_with(".mjs") || f.ends_with(".js")))
}

/// The relative addresses written whole in a script: a text that starts with `./` or `../` and names a file.
pub fn addresses(script: &[u8]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (i, q) in script.iter().enumerate() {
        if !matches!(q, b'"' | b'\'' | b'`') {
            continue;
        }
        let rest = &script[i + 1..];
        if !rest.starts_with(b"./") && !rest.starts_with(b"../") {
            continue;
        }
        let end = rest
            .iter()
            .position(|b| !(b.is_ascii_alphanumeric() || b"/._-~@".contains(b)));
        let Some(end) = end.filter(|e| rest[*e] == *q) else {
            continue;
        };
        let text = String::from_utf8_lossy(&rest[..end]);
        if text
            .rsplit_once('.')
            .is_some_and(|(_, e)| LOADED.contains(&e))
        {
            out.insert(text.into_owned());
        }
    }
    out
}

/// The path in the archive of the address `to` written in the file `from`, or `None` when it leaves the archive.
fn from_file(from: &str, to: &str) -> Option<String> {
    let mut at: Vec<&str> = from.split('/').collect();
    at.pop();
    for part in to.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                at.pop()?;
            }
            p => at.push(p),
        }
    }
    Some(at.join("/"))
}

/// `%20` and its like, as an address writes the name of a file.
fn plain(address: &str) -> String {
    let b = address.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .filter(|_| b[i] == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What the archive `files` for `target` loads and does not hold.
pub fn of(target: &str, files: &Files) -> Vec<(String, String)> {
    let scripts = files
        .iter()
        .filter(|(p, _)| is_script(p))
        .map(|(p, b)| (p.clone(), addresses(b)))
        .collect();
    let docs = DOCS
        .iter()
        .filter_map(|p| Some((p.to_string(), serde_json::from_slice(files.get(*p)?).ok()?)))
        .collect();
    missing(target, &|p| files.contains_key(p), &scripts, &docs)
}

/// What an archive for `target` loads and `has` does not know, as (the file that names it, the missing file). `scripts`: their
/// [`addresses`]; `docs`: the [`DOCS`] that could be read.
pub fn missing(
    target: &str,
    has: &dyn Fn(&str) -> bool,
    scripts: &BTreeMap<String, BTreeSet<String>>,
    docs: &BTreeMap<String, Json>,
) -> Vec<(String, String)> {
    let mut asked: BTreeSet<(String, String)> = BTreeSet::new();
    let mut ask = |by: &str, to: &str| {
        let path = from_file(by, to).unwrap_or_else(|| to.to_string());
        asked.insert((by.to_string(), path));
    };
    // Its builds for a shared memory are carried only when they are asked.
    let page = target != server::TARGET;
    for f in PLAYER
        .iter()
        .filter(|f| page && !f.contains("player-shared"))
    {
        ask(WEB_ENTRY, &format!("player/{f}"));
    }
    for (by, list) in scripts {
        list.iter().for_each(|to| ask(by, to));
    }
    for (by, d) in docs {
        let named = |v: &Json| v.as_str().map(str::to_string);
        match by.as_str() {
            "kits/kit-modules.json" => {
                let one = ["core", "sceneFormat", "hudPlan"].iter().map(|k| &d[*k]);
                let ports = d["ports"].as_array().into_iter().flatten();
                let kits = ["kits", "declared"]
                    .iter()
                    .filter_map(|k| d[*k].as_object())
                    .flat_map(|o| o.values());
                for e in one.chain(ports).chain(kits) {
                    let files = [
                        &e["wasm"],
                        &e["api"],
                        &e["shared"]["wasm"],
                        &e["pic"]["wasm"],
                    ];
                    files
                        .into_iter()
                        .filter_map(named)
                        .for_each(|f| ask(by, &f));
                    // The page parts are beside the page: their address starts at the root of the archive.
                    if let Some(f) = named(&e["page"]) {
                        ask(by, &format!("../{f}"));
                    }
                }
                let huds = ["hud", "hudLibraries"]
                    .iter()
                    .filter_map(|k| d[*k].as_object())
                    .flat_map(|o| o.values());
                huds.filter_map(|e| named(&e["path"]))
                    .for_each(|p| ask(by, &format!("{p}passport.json")));
                if d["kits"].get("core.audio").is_some()
                    || d["declared"].get("core.audio").is_some()
                {
                    ask(by, MIXER);
                }
            }
            "web/play.json" | server::PRESENT => {
                for k in ["models", "textures"] {
                    let list = d[k].as_object().into_iter().flat_map(|o| o.values());
                    list.filter_map(named).for_each(|f| ask(by, &plain(&f)));
                }
            }
            "web/player/player-package.json" => {
                let list = d["files"].as_object().into_iter().flat_map(|o| o.keys());
                list.for_each(|f| ask(by, f));
            }
            _ => {
                let list = d["modules"].as_array().into_iter().flatten();
                list.filter_map(|m| named(&m["wasm"]))
                    .for_each(|f| ask(by, &f));
            }
        }
    }
    asked.into_iter().filter(|(_, p)| !has(p)).collect()
}
