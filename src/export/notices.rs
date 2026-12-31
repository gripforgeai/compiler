//! NOTICES.md: who made what the archive carries, from what the kits, the interfaces and the project say themselves.

use super::{game::Game, sdk::Sdk};
use serde_json::Value as Json;
use std::fmt::Write;

/// The files of a project that hold its credits, looked for beside the project file.
const CREDITS: &[&str] = &["CREDITS.md", "LICENSE", "LICENSE.md"];

fn author(p: &Json) -> String {
    let a = &p["source"]["author"];
    a["name"]
        .as_str()
        .or_else(|| a.as_str())
        .unwrap_or("not said")
        .to_string()
}

pub(crate) fn notices(game: &Game, sdk: &Sdk, modules: &Json) -> Result<String, Vec<Json>> {
    let mut t = format!(
        "# {} {}\n\nMade with GripForge, SDK {}.\n\n## Kits\n\n",
        game.name,
        game.version,
        sdk.info["version"].as_str().unwrap_or("?")
    );
    for k in &game.kits {
        let _ = writeln!(t, "- {k} {}", sdk.version_of(k).unwrap_or("?"));
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = |p: &Json| {
        let license = p["source"]["license"]
            .as_str()
            .unwrap_or("licence not said");
        lines.push(format!(
            "- {} {}: {license}, {}",
            p["id"].as_str().unwrap_or("?"),
            p["version"].as_str().unwrap_or("?"),
            author(p)
        ));
    };
    game.assets.passports.iter().for_each(&mut line);
    for list in ["hud", "hudLibraries"] {
        for id in modules[list].as_object().into_iter().flat_map(|o| o.keys()) {
            line(&sdk.passport(&sdk.manifest[list][id])?);
        }
    }
    lines.sort();
    lines.dedup();
    if !lines.is_empty() {
        let _ = write!(t, "\n## Interface\n\n{}\n", lines.join("\n"));
    }
    // The third parties of the player and of the kits, when the SDK carries their notices.
    for f in ["NOTICES.md", "THIRD-PARTY-NOTICES.md"] {
        if let Ok(s) = std::fs::read_to_string(sdk.root.join(f)) {
            let _ = write!(t, "\n## GripForge\n\n{}\n", s.trim());
        }
    }
    for (folder, terms) in &game.shared.terms {
        let _ = write!(t, "\n## Shared files of the SDK: {folder}\n\n{terms}\n");
    }
    for f in CREDITS {
        let at = game.dir.join(f);
        // A link is not read: nothing out of the project goes in the export.
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file()) {
            if let Ok(s) = std::fs::read_to_string(&at) {
                let _ = write!(t, "\n## {f} of the game\n\n{}\n", s.trim());
            }
        }
    }
    Ok(t)
}
