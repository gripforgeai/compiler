//! The asset HUD a project brings itself, named by its slot in the built game.json: a slot of core.webui's config `hud`
//! that names an asset (`"asset": "<id>@<range>"`) and no folder of its own (`file`) gets, written relative to the
//! game.json, the first folder of the project that holds that asset (`passport.json`). First what the project builds
//! itself from its npm interface, `<project>/.build/hud/<id>/` (`webui/`, built by Vite before: the CLI, or module-kits
//! `build.mjs --project`; npm never runs here); then the copy the project carries beside the file that declares the
//! slot, `<its folder>/hud/<id>/` (referenced, never copied); else the slot is left to the assets the kits bring. The
//! same rules, at parity, as module-kits' build of a project (`tools/kit-modules/game-hud.mjs`, `gameHud`) and
//! dev.builder on the page (`kits/dev_builder/present/web/dev-hud.mjs`: `hudSlotsOf`, `projectFolders`,
//! `projectHudFiles`). The asset themes of core.webui's config (`themePreset: "<id>@<range>"`, `themes`) are found by
//! the same rule (key `theme:<id>`, `theme_slots_of`), their folder written in `themes` as `{ asset, file }`.

use crate::project::BuildError;
use crate::reach::{normalize, refused, Reach};
use serde_json::Value as Json;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// Where a project's npm interface is built, under the project's folder (module-kits `tools/project-ui/project.mjs`).
pub const HUD_BUILT: &str = ".build/hud";

/// The slots of ONE project document that name an asset and no folder, `(key, spec)`, and the files it includes
/// (module-kits dev-hud.mjs `hudSlotsOf`).
pub fn hud_slots_of(doc: &Json) -> (Vec<(String, String)>, Vec<String>) {
    let own = |key: &str, e: &Json| -> Option<(String, String)> {
        let asset = e.get("asset")?.as_str()?;
        let file = e.get("file");
        if file.is_some_and(|f| !f.is_null() && f != false) {
            return None;
        }
        Some((key.to_string(), asset.to_string()))
    };
    if let Some(list) = doc.get("hud").and_then(Json::as_array) {
        let slots = list
            .iter()
            .filter_map(|e| own(e.get("slot").and_then(Json::as_str).unwrap_or(""), e))
            .collect();
        return (slots, Vec::new());
    }
    let webui = doc
        .get("installed")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .find(|k| k["id"] == "core.webui" && k["enabled"] != false);
    let mut slots: Vec<(String, String)> = webui
        .and_then(|w| w.pointer("/config/hud"))
        .and_then(Json::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, e)| own(k, e))
        .collect();
    slots.extend(theme_slots_of(webui.and_then(|w| w.get("config"))));
    let includes = doc
        .get("includes")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|i| i.get("file").and_then(Json::as_str).map(String::from))
        .collect();
    (slots, includes)
}

/// The prefix of the key of an asset theme among the slots (`theme:<id>`): not a slot of the HUD, a theme of
/// core.webui (module-kits dev-hud.mjs `THEME_KEY`).
pub const THEME_KEY: &str = "theme:";

/// The id of an asset theme's spec (`<id>@<range>`), when it names an asset: two dotted words at least.
fn theme_id(spec: &str) -> Option<&str> {
    let id = spec.split('@').next().unwrap_or("");
    let word = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
    };
    let first = id.bytes().next();
    (id.contains('.')
        && first.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.split('.').all(word))
    .then_some(id)
}

/// The asset themes core.webui's config offers without a folder, as slots `("theme:<id>", spec)`: each entry of
/// `themes` (`"<id>@<range>"`, or `{ asset }` without `file`), then `themePreset` when it names an asset; once each
/// (module-kits dev-hud.mjs `themeSlotsOf`).
pub fn theme_slots_of(config: Option<&Json>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let listed = config
        .and_then(|c| c.get("themes"))
        .and_then(Json::as_array)
        .into_iter()
        .flatten();
    for e in listed.chain(config.and_then(|c| c.get("themePreset"))) {
        let spec = match e {
            Json::String(s) => Some(s.as_str()),
            Json::Object(o) if o.get("file").is_none_or(|f| f.is_null() || f == false) => {
                o.get("asset").and_then(Json::as_str)
            }
            _ => None,
        };
        let Some((spec, id)) = spec.and_then(|s| theme_id(s).map(|id| (s, id))) else {
            continue;
        };
        let key = format!("{THEME_KEY}{id}");
        if !out.iter().any(|(k, _)| *k == key) {
            out.push((key, spec.to_string()));
        }
    }
    out
}

/// The folders of the project where the asset `id` of a slot is looked for, in order, as absolute paths: the build of
/// webui/ under `project_dir`, then the copy beside the declaring file in `from_dir` (module-kits `projectFolders`).
pub fn project_folders(project_dir: &Path, from_dir: &Path, id: &str) -> [PathBuf; 2] {
    [
        project_dir.join(HUD_BUILT).join(id),
        from_dir.join("hud").join(id),
    ]
}

/// The slots of the project file `file` and the files it includes, read from the disk: `(key, spec, folder of the file)`.
/// A file out of `reach` is not read (the reading of the project refuses it: crate::project). An error: the `package.json`
/// that places an include written from the root leads out of the project.
fn slots(
    reach: &Reach,
    file: &Path,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<(String, String, PathBuf)>,
) -> Result<(), BuildError> {
    let file = normalize(file);
    if !matches!(reach.at(&file), Ok(Some(_))) || !seen.insert(file.clone()) {
        return Ok(());
    }
    let Ok(doc) = std::fs::read_to_string(&file)
        .map(|t| serde_json::from_str::<Json>(&t).unwrap_or(Json::Null))
    else {
        return Ok(());
    };
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let (mine, includes) = hud_slots_of(&doc);
    out.extend(mine.into_iter().map(|(k, s)| (k, s, dir.clone())));
    // An include written from the root (`#tests/…`) is read where the format reads it (`path::on_disk`, the one rule
    // of a reader of a disk), as module-kits' build (game-hud.mjs `includedFile`) and the page (dev-hud.mjs, `dataUrl`).
    for inc in includes {
        let at = if inc.starts_with('#') {
            reach.aliased(&dir, &inc).map_err(|why| {
                let named = file.strip_prefix(normalize(reach.dir())).ok();
                let named = named.map(|f| f.to_string_lossy().replace('\\', "/"));
                refused(named.as_deref(), "includes", &inc, why)
            })?
        } else {
            dir.join(&inc)
        };
        slots(reach, &at, seen, out)?;
    }
    Ok(())
}

/// Refuses a slot whose asset would be looked for out of `reach`: an id that climbs (`../x`), a folder that is a link.
pub fn check(reach: &Reach, project_file: &Path) -> Result<(), BuildError> {
    let mut found = Vec::new();
    slots(reach, project_file, &mut BTreeSet::new(), &mut found)?;
    for (key, spec, from_dir) in found {
        let id = spec.split('@').next().unwrap_or(&spec);
        for folder in project_folders(reach.dir(), &from_dir, id) {
            // By its text first: `hud/../../x` leaves the project whether `hud/` is there or not.
            let why = match reach.at(&folder) {
                Err(why) => why,
                Ok(_) => match reach.at(&folder.join("passport.json")) {
                    Err(why) => why,
                    Ok(_) => continue,
                },
            };
            let field = match key.strip_prefix(THEME_KEY) {
                Some(_) => "installed.core.webui.config.themes".to_string(),
                None => format!("installed.core.webui.config.hud.{key}.asset"),
            };
            return Err(refused(None, &field, &spec, why));
        }
    }
    Ok(())
}

/// [`own_hud_files_in`] for a project that reads its own folder only.
pub fn own_hud_files(project_file: &Path, out: &Path, game: &mut Json) -> Vec<(String, String)> {
    let dir = normalize(project_file.parent().unwrap_or(Path::new(".")));
    own_hud_files_in(&Reach::project(&dir), project_file, out, game)
}

/// Gives each such slot of `game` (changed in place) its folder, relative to `out` (the folder of game.json); answers
/// the slots given, `(key, file)`. A folder out of `reach` is never given ([`check`] says it).
pub fn own_hud_files_in(
    reach: &Reach,
    project_file: &Path,
    out: &Path,
    game: &mut Json,
) -> Vec<(String, String)> {
    let mut given: Vec<(String, String)> = Vec::new();
    let project_dir = normalize(project_file.parent().unwrap_or(Path::new(".")));
    let mut found = Vec::new();
    // What was found before a refusal is all there is to give: `check` said it.
    let _ = slots(reach, project_file, &mut BTreeSet::new(), &mut found);
    let Some(config) = game
        .pointer_mut("/project/installed")
        .and_then(Json::as_array_mut)
        .and_then(|i| {
            i.iter_mut()
                .find(|k| k["id"] == "core.webui" && k["enabled"] != false)
        })
        .and_then(|w| w.get_mut("config"))
        .filter(|c| c.is_object())
    else {
        return given;
    };
    for (key, spec, from_dir) in found {
        if given.iter().any(|(k, _)| *k == key) {
            continue;
        }
        let id = spec.split('@').next().unwrap_or(&spec);
        let folder = || {
            project_folders(&project_dir, &from_dir, id)
                .into_iter()
                .find(|f| {
                    let passport = reach.at(&f.join("passport.json"));
                    matches!(passport, Ok(Some(p)) if p.is_file())
                })
                .map(|f| format!("{}/", relative(&normalize(&f), &normalize(out))))
        };
        // An asset theme: its folder goes in `themes` as `{ asset, file }` (core.webui's theme-assets.mjs reads it there).
        if key.starts_with(THEME_KEY) {
            let themes = config["themes"].as_array().cloned().unwrap_or_default();
            let named = |e: &Json| {
                e.as_str()
                    .or_else(|| e.get("asset").and_then(Json::as_str))
                    .and_then(|s| s.split('@').next())
                    == Some(id)
            };
            if themes
                .iter()
                .any(|e| named(e) && e.get("file").is_some_and(|f| !f.is_null() && f != false))
            {
                continue;
            }
            let Some(file) = folder() else { continue };
            let mut kept: Vec<Json> = themes.into_iter().filter(|e| !named(e)).collect();
            kept.push(serde_json::json!({ "asset": spec, "file": file }));
            config["themes"] = Json::Array(kept);
            given.push((key, file));
            continue;
        }
        let Some(slot) = config
            .get_mut("hud")
            .and_then(|h| h.get_mut(&key))
            .filter(|s| s.is_object())
        else {
            continue;
        };
        if slot.get("file").is_some_and(|f| !f.is_null() && f != false) {
            continue;
        }
        let Some(file) = folder() else { continue };
        slot["file"] = Json::String(file.clone());
        given.push((key, file));
    }
    given
}

/// `target` relative to `base` (both normalized), with `/` separators.
fn relative(target: &Path, base: &Path) -> String {
    let t: Vec<Component> = target.components().collect();
    let b: Vec<Component> = base.components().collect();
    let common = t.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out: PathBuf = std::iter::repeat_n("..", b.len() - common).collect();
    for c in &t[common..] {
        out.push(c.as_os_str());
    }
    out.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asset(dir: &Path, id: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("passport.json"),
            format!(r#"{{"id":"{id}","version":"1.0.0"}}"#),
        )
        .unwrap();
    }

    /// A project with a slot of its own file and one of an included file, both naming an asset without `file`.
    fn project(name: &str) -> (PathBuf, Json) {
        let d = std::env::temp_dir().join(format!("gfc-hud-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("parts")).unwrap();
        let hud = json!({ "demo.npm/colors": { "asset": "demo.npm.colors@^1" }, "demo.npm/own": { "asset": "demo.npm.colors@^1", "file": "own/" }, "demo.npm/none": { "asset": "demo.npm.none@^1" } });
        let doc = json!({ "id": name, "includes": [{ "file": "parts/hud.gripforge" }], "installed": [{ "id": "core.webui", "config": { "hud": hud } }] });
        std::fs::write(d.join("project.gripforge"), doc.to_string()).unwrap();
        let part = json!({ "installed": [{ "id": "core.webui", "config": { "hud": { "game/side": { "asset": "demo.npm.side@^1" } } } }] });
        std::fs::write(d.join("parts/hud.gripforge"), part.to_string()).unwrap();
        let mut merged = hud.clone();
        merged["game/side"] = json!({ "asset": "demo.npm.side@^1" });
        (
            d,
            json!({ "project": { "installed": [{ "id": "game.engine" }, { "id": "core.webui", "config": { "hud": merged } }] } }),
        )
    }

    #[test]
    fn the_projects_build_of_webui_then_its_copy_beside_the_declaring_file_relative_to_game_json() {
        let (d, mut g) = project("order");
        asset(&d.join("hud/demo.npm.colors"), "demo.npm.colors");
        asset(&d.join(".build/hud/demo.npm.colors"), "demo.npm.colors");
        asset(&d.join("parts/hud/demo.npm.side"), "demo.npm.side");
        let given = own_hud_files(&d.join("project.gripforge"), &d.join(".build"), &mut g);
        assert_eq!(
            given,
            vec![("demo.npm/colors".to_string(), "hud/demo.npm.colors/".to_string()), ("game/side".to_string(), "../parts/hud/demo.npm.side/".to_string())],
            "the build of webui/ first (.build/hud/<id>/), the copy beside the included file for its slot"
        );
        let hud = &g["project"]["installed"][1]["config"]["hud"];
        assert_eq!(
            hud["demo.npm/own"]["file"], "own/",
            "a slot with its own folder is left as it is"
        );
        assert!(
            hud["demo.npm/none"].get("file").is_none(),
            "an asset the project does not bring is left to the kits"
        );
    }

    #[test]
    fn an_include_written_from_the_root_is_read_from_the_root() {
        let d = std::env::temp_dir().join(format!("gfc-hud-{}-alias", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("tests/parts")).unwrap();
        std::fs::create_dir_all(d.join("games/one")).unwrap();
        std::fs::write(
            d.join("package.json"),
            r##"{"imports":{"#tests/*":"./tests/*"}}"##,
        )
        .unwrap();
        let part = json!({ "installed": [{ "id": "core.webui", "config": { "hud": { "game/side": { "asset": "demo.npm.side@^1" } } } }] });
        std::fs::write(d.join("tests/parts/hud.gripforge"), part.to_string()).unwrap();
        let doc = json!({ "id": "alias", "includes": [{ "file": "#tests/parts/hud.gripforge" }], "installed": [{ "id": "core.webui", "config": { "hud": {} } }] });
        let project = d.join("games/one/project.gripforge");
        std::fs::write(&project, doc.to_string()).unwrap();
        asset(&d.join("tests/parts/hud/demo.npm.side"), "demo.npm.side");
        let mut g = json!({ "project": { "installed": [{ "id": "core.webui", "config": { "hud": { "game/side": { "asset": "demo.npm.side@^1" } } } }] } });
        let out = d.join("games/one/.build");
        assert!(
            own_hud_files(&project, &out, &mut g).is_empty(),
            "the root is above the project: read when the caller gives it only"
        );
        let reach =
            crate::reach::with_roots(&d.join("games/one"), std::slice::from_ref(&d)).unwrap();
        let given = own_hud_files_in(&reach, &project, &out, &mut g);
        assert_eq!(
            given,
            vec![(
                "game/side".to_string(),
                "../../../tests/parts/hud/demo.npm.side/".to_string()
            )],
            "the copy beside the included file, found from the root alias of the package.json"
        );
    }

    #[test]
    fn the_carried_copy_alone_nothing_brought_nothing_given_and_another_out_folder() {
        let (d, mut g) = project("carried");
        asset(&d.join("hud/demo.npm.colors"), "demo.npm.colors");
        let given = own_hud_files(&d.join("project.gripforge"), &d.join("dist/web"), &mut g);
        assert_eq!(
            given,
            vec![(
                "demo.npm/colors".to_string(),
                "../../hud/demo.npm.colors/".to_string()
            )]
        );
        let (d, mut g) = project("none");
        assert!(own_hud_files(&d.join("project.gripforge"), &d.join(".build"), &mut g).is_empty());
    }

    /// The asset themes of core.webui's config (`themePreset: "<id>@<range>"`, `themes`), found by the same rule as a
    /// slot's asset and written in `themes` as `{ asset, file }` (module-kits dev-hud.mjs `themeSlotsOf`, `projectHudFiles`).
    #[test]
    fn the_asset_themes_of_the_config_get_their_folder_in_themes() {
        let d = std::env::temp_dir().join(format!("gfc-hud-{}-themes", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let config = json!({ "themePreset": "core.webui.theme-neon@^1", "themes": ["core.webui.theme-pixel@^1", "blue", { "asset": "core.webui.theme-x@^1", "file": "own/" }, "core.webui.theme-none@^1"] });
        let doc =
            json!({ "id": "themes", "installed": [{ "id": "core.webui", "config": config }] });
        std::fs::write(d.join("project.gripforge"), doc.to_string()).unwrap();
        assert_eq!(
            hud_slots_of(&doc).0,
            vec![
                (
                    "theme:core.webui.theme-pixel".to_string(),
                    "core.webui.theme-pixel@^1".to_string()
                ),
                (
                    "theme:core.webui.theme-none".to_string(),
                    "core.webui.theme-none@^1".to_string()
                ),
                (
                    "theme:core.webui.theme-neon".to_string(),
                    "core.webui.theme-neon@^1".to_string()
                ),
            ],
            "themes then themePreset, an embedded name and a theme with its folder left out"
        );
        asset(
            &d.join("hud/core.webui.theme-neon"),
            "core.webui.theme-neon",
        );
        asset(
            &d.join(".build/hud/core.webui.theme-pixel"),
            "core.webui.theme-pixel",
        );
        let mut g =
            json!({ "project": { "installed": [{ "id": "core.webui", "config": config }] } });
        let given = own_hud_files(&d.join("project.gripforge"), &d.join(".build"), &mut g);
        assert_eq!(
            given,
            vec![
                (
                    "theme:core.webui.theme-pixel".to_string(),
                    "hud/core.webui.theme-pixel/".to_string()
                ),
                (
                    "theme:core.webui.theme-neon".to_string(),
                    "../hud/core.webui.theme-neon/".to_string()
                ),
            ]
        );
        let c = &g["project"]["installed"][0]["config"];
        assert_eq!(
            c["themes"],
            json!(["blue", { "asset": "core.webui.theme-x@^1", "file": "own/" }, "core.webui.theme-none@^1",
                { "asset": "core.webui.theme-pixel@^1", "file": "hud/core.webui.theme-pixel/" },
                { "asset": "core.webui.theme-neon@^1", "file": "../hud/core.webui.theme-neon/" }]),
            "the folder in themes, a theme the project does not bring left to the kits"
        );
        assert_eq!(
            c["themePreset"], "core.webui.theme-neon@^1",
            "the choice stays one line"
        );
    }
}
