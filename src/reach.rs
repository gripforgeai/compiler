//! What a project may read: the rule is the format's ([`gripforge_scene_format::reach`]); here, how a build says it.

use crate::project::BuildError;
pub use gripforge_scene_format::reach::{normalize, shape_error, Reach, REFUSED};
use gripforge_scene_format::reach::{refusal, FIX};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The folder of the project and the ones the caller gave (`--root <dir>`, [`crate::build::BuildOptions::roots`]).
pub fn with_roots(dir: &Path, given: &[PathBuf]) -> Result<Reach, BuildError> {
    Reach::with(dir, given).map_err(|g| {
        BuildError::new(
            "root_missing",
            Some(&g),
            format!("--root {} is not a folder", g.display()),
            "give a folder that is there: the project may read the files under it",
        )
    })
}

/// The refusal of `path`, written in `field` of `file` (`None`: the project file).
pub fn refused(file: Option<&str>, field: &str, path: &str, why: &str) -> BuildError {
    let mut i = json!({ "level": "error", "code": REFUSED });
    if let Some(f) = file {
        i["file"] = json!(f);
    }
    i["field"] = json!(field);
    i["message"] = json!(refusal(path, why));
    i["fix"] = json!(FIX);
    BuildError(i)
}
