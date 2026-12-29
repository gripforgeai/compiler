//! What an export takes in an SDK: the kits already built (`kit-modules.json` and its files), the web player, and the
//! export base (`export/base.json`: the page and the generic poser). Only read, never built.

use super::issue;
use crate::project::{read_json, BuildError};
use serde_json::{json, Map, Value as Json};
use std::path::{Path, PathBuf};

const BASE: &str = "gripforge.export-base/1";
const KIT_MODULES: &str = "gripforge.kit-modules/1";
const OTHER_SDK: &str = "take another version of the SDK";

/// Assets by id: the ones of `hud`, the ones of `hudLibraries`.
type Hud = (Map<String, Json>, Map<String, Json>);

pub(crate) struct Sdk {
    pub root: PathBuf,
    /// sdk.json.
    pub info: Json,
    /// The kit.api.json of its kits.
    pub apis: Vec<Json>,
    /// The folder of the built kits, and its kit-modules.json.
    pub modules: PathBuf,
    pub manifest: Json,
    pub player: PathBuf,
    /// export/base.json.
    pub base: Json,
    /// The builds for a shared memory are taken too (`--shared-memory`).
    pub shared: bool,
}

fn json_of(file: &Path, schema: Option<&str>) -> Result<Json, Vec<Json>> {
    let missing = |m: String| {
        vec![issue("sdk_incomplete", Some(file), m, "take an SDK that can export (its folder export/ holds the page and the poser), and give its folder with --sdk")]
    };
    if !file.is_file() {
        return Err(missing(format!("the SDK has no {}", file.display())));
    }
    let j = read_json(file, "file_not_json").map_err(|BuildError(i)| vec![i])?;
    match schema {
        Some(s) if j["schema"] != s => Err(missing(format!(
            "{} says {}, this version reads {s}",
            file.display(),
            j["schema"]
        ))),
        _ => Ok(j),
    }
}

impl Sdk {
    /// `web`: its web player is needed too.
    pub fn open(root: &Path, web: bool) -> Result<Sdk, Vec<Json>> {
        let info = json_of(&root.join("sdk.json"), None)?;
        let modules = root.join("target/base-room-web");
        let player = root.join("player/web/dist/web");
        let apis = crate::project::kit_catalog(Some(&root.join("kits")))
            .map_err(|BuildError(i)| vec![i])?;
        let sdk = Sdk {
            info,
            apis,
            manifest: json_of(&modules.join("kit-modules.json"), Some(KIT_MODULES))?,
            base: json_of(&root.join("export/base.json"), Some(BASE))?,
            modules,
            player,
            root: root.to_path_buf(),
            shared: false,
        };
        if !web {
            return Ok(sdk);
        }
        // An export plays wherever WebGPU is missing: never without WebGL2.
        let backends = json_of(&sdk.player.join("renderer-manifest.json"), None)?;
        for b in ["webgpu", "webgl2"] {
            let has = backends["backends"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == b));
            if !has {
                return Err(vec![issue(
                    "player_incomplete",
                    Some(&sdk.player),
                    format!("the web player of the SDK has no {b}"),
                    OTHER_SDK,
                )]);
            }
        }
        Ok(sdk)
    }

    /// The entry of a kit: built, or declared (a kit with only a presentation).
    pub fn entry(&self, id: &str) -> Option<&Json> {
        self.manifest["kits"]
            .get(id)
            .or_else(|| self.manifest["declared"].get(id))
    }

    pub fn version_of(&self, id: &str) -> Option<&str> {
        self.entry(id)?["version"].as_str()
    }

    /// The version of a kit by its kit.api.json, whatever it was built for.
    pub fn api_version(&self, id: &str) -> Option<&str> {
        let api = self.apis.iter().find(|a| a["id"] == id)?;
        api["version"].as_str()
    }

    pub fn poser(&self) -> Result<(String, String), Vec<Json>> {
        let p = &self.base["poser"];
        match (p["id"].as_str(), p["entry"]["version"].as_str()) {
            (Some(id), Some(v)) => Ok((id.into(), v.into())),
            _ => Err(vec![issue("sdk_without_poser", Some(&self.root), "the export base of the SDK has no poser: nothing would pose the scenes of the game".into(), OTHER_SDK)]),
        }
    }

    pub fn read(&self, file: &Path) -> Result<Vec<u8>, Vec<Json>> {
        let bad = |m: String| vec![issue("sdk_incomplete", Some(file), m, OTHER_SDK)];
        let b = std::fs::read(file)
            .map_err(|e| bad(format!("a file of the SDK cannot be read: {e}")))?;
        if b.starts_with(super::LFS) {
            return Err(bad("a file of the SDK is a Git LFS pointer".into()));
        }
        Ok(b)
    }

    /// The kits whose presentation the player loads for the kits `order`: theirs, and those of the kits they require on
    /// the web, in turn (a recommendation is never added).
    pub fn presented(&self, order: &[String]) -> Vec<String> {
        let built: Vec<&str> = self.manifest["present"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .collect();
        let mut out = order.to_vec();
        let mut at = 0;
        while at < out.len() {
            let api = self.apis.iter().find(|a| a["id"] == out[at].as_str());
            for d in api
                .and_then(|a| a["dependencies"].as_array())
                .into_iter()
                .flatten()
            {
                let required = d.get("recommended").is_none() && d["optional"] != true;
                let here = d["targets"]
                    .as_array()
                    .is_none_or(|t| t.iter().any(|x| x == "bevy-web"));
                if let Some(k) = d["kit"]
                    .as_str()
                    .filter(|k| required && here && built.contains(k))
                {
                    if !out.iter().any(|x| x == k) {
                        out.push(k.to_string());
                    }
                }
            }
            at += 1;
        }
        out
    }

    /// The asset HUD the game shows among the ones the SDK carries, and the libraries they require: `{ id: entry }` of
    /// `hud` and of `hudLibraries`. `own`: the passports of the interfaces the project brings itself.
    pub fn hud(&self, game: &Json, kits: &[String], own: &[Json]) -> Result<Hud, Vec<Json>> {
        let id_of = |spec: &str| spec.split('@').next().unwrap_or(spec).to_string();
        let config = game
            .pointer("/project/installed")
            .and_then(Json::as_array)
            .and_then(|a| a.iter().find(|k| k["id"] == "core.webui"))
            .map(|k| k["config"].clone());
        let (mut hud, mut libraries) = (Map::new(), Map::new());
        let Some(config) = config else {
            return Ok((hud, libraries));
        };
        let slots = config["hud"].as_object().cloned().unwrap_or_default();
        // What a kit recommends may be missing of the SDK: the page says it and plays on, as the SDK's own player does. What the
        // project names must be there.
        let (mut recommended, mut wanted): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for kit in kits {
            for h in self.manifest["kits"][kit]["hudAssets"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let key = format!("{kit}/{}", h["slot"].as_str().unwrap_or("main"));
                let said = slots.get(&key);
                let shown = match said {
                    Some(Json::Bool(false) | Json::Null) => false,
                    // Another asset, or a folder of the game, takes its place.
                    Some(s) if s["asset"].is_string() || s["file"].is_string() => false,
                    Some(_) => true,
                    None => h["auto"] != false,
                };
                recommended.extend(h["default"].as_str().filter(|_| shown).map(id_of));
            }
        }
        for s in slots.values().filter(|s| !s["file"].is_string()) {
            wanted.extend(s["asset"].as_str().map(id_of));
        }
        wanted.extend(
            crate::hud::theme_slots_of(Some(&config))
                .into_iter()
                .map(|(_, spec)| id_of(&spec)),
        );
        let mut wrong = Vec::new();
        for id in recommended {
            if let Some(e) = self.manifest["hud"].get(&id) {
                hud.insert(id, e.clone());
            }
        }
        for id in wanted {
            match self.manifest["hud"].get(&id) {
                Some(e) => {
                    hud.insert(id, e.clone());
                }
                None => wrong.push(issue("hud_missing", None, format!("the interface {id} is neither in the project nor in the SDK"), "build the interface of the project first (its webui/ folder), or take another one")),
            }
        }
        if !wrong.is_empty() {
            return Err(wrong);
        }
        let mut passports = own.to_vec();
        for e in hud.values() {
            passports.push(self.passport(e)?);
        }
        while let Some(p) = passports.pop() {
            for id in p
                .pointer("/kits/hud/requires")
                .and_then(Json::as_object)
                .into_iter()
                .flat_map(Map::keys)
            {
                if let Some(e) = self.manifest["hudLibraries"]
                    .get(id)
                    .filter(|_| !libraries.contains_key(id))
                {
                    passports.push(self.passport(e)?);
                    libraries.insert(id.clone(), e.clone());
                }
            }
        }
        // In one order whatever way they were found.
        hud.sort_keys();
        libraries.sort_keys();
        Ok((hud, libraries))
    }

    pub fn passport(&self, entry: &Json) -> Result<Json, Vec<Json>> {
        let f = self
            .modules
            .join(entry["path"].as_str().unwrap_or(""))
            .join("passport.json");
        serde_json::from_slice(&self.read(&f)?).map_err(|e| {
            vec![issue(
                "sdk_incomplete",
                Some(&f),
                format!("not JSON: {e}"),
                OTHER_SDK,
            )]
        })
    }

    /// `{ version, commit, compiler }` for the manifest of an export.
    pub fn said(&self) -> Json {
        json!({ "version": self.info["version"], "commit": self.info["commit"], "compiler": self.info["compiler"]["source"] })
    }
}
