//! What a project may read: the one place where a path a project gives becomes a file of the disk.
//!
//! A project may come from anyone (a check of what a stranger sends, a build machine). The files it names (`includes`,
//! scene files, the game's code, the folder of an asset HUD), the kits it brings and the links it holds stay in its own
//! folder. The one way to read elsewhere is a folder given by who runs the compiler (`--root <dir>`,
//! [`crate::build::BuildOptions::roots`]), never by the project.
//!
//! Two rules, both needed: the text of the path ([`shape_error`]: relative, with `/`, no drive, no NUL) and the real
//! place of the file, links resolved ([`Reach::at`]). The code of a refusal is [`REFUSED`]; it names the field and the
//! path as written, says the same thing whether the file is there or not, and never shows what a file holds.

use crate::project::{absolute, BuildError};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// The code of a path that leaves the project.
pub const REFUSED: &str = "path_refused";
const OUTSIDE: &str = "leaves the folder of the project";
const NOT_PLAIN: &str = "is not a plain file";

/// The folders a project may read: its own, and the ones the caller gave.
#[derive(Debug, Clone)]
pub struct Reach {
    /// The folder of the project, absolute, as given (the messages show it).
    dir: PathBuf,
    /// The same, links resolved.
    base: PathBuf,
    /// Every folder that may be read, links resolved: `base` first.
    roots: Vec<PathBuf>,
}

impl Reach {
    /// The folder of the project alone.
    pub fn project(dir: &Path) -> Reach {
        let dir = absolute(dir);
        let base = dir.canonicalize().unwrap_or_else(|_| normalize(&dir));
        Reach {
            roots: vec![base.clone()],
            dir,
            base,
        }
    }

    /// The folder of the project and the folders the caller gave. One that is not there is an error, never left out
    /// without a word: every path under it would be refused.
    pub fn with(dir: &Path, given: &[PathBuf]) -> Result<Reach, BuildError> {
        let mut r = Reach::project(dir);
        for g in given {
            match g.canonicalize() {
                Ok(real) if real.is_dir() => r.roots.push(real),
                _ => {
                    return Err(BuildError::new(
                        "root_missing",
                        Some(g),
                        format!("--root {} is not a folder", g.display()),
                        "give a folder that is there: the project may read the files under it",
                    ))
                }
            }
        }
        Ok(r)
    }

    /// The folder of the project, as given.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file a path of the project names (relative to its folder, or from a root alias `#tests/…`), links resolved:
    /// `Ok(None)` when nothing is there, `Err` why it is refused.
    pub fn declared(&self, path: &str) -> Result<Option<PathBuf>, &'static str> {
        if let Some(why) = shape_error(path) {
            return Err(why);
        }
        self.at(&if path.starts_with('#') {
            gripforge_scene_format::path::on_disk(&self.dir, path)
        } else {
            self.base.join(path)
        })
    }

    /// The same for a place of the disk already made from the project (a file found in its folder, a kit it brings).
    pub fn at(&self, file: &Path) -> Result<Option<PathBuf>, &'static str> {
        let real = real(file)
            .filter(|r| self.roots.iter().any(|root| r.starts_with(root)))
            .ok_or(OUTSIDE)?;
        match std::fs::metadata(&real) {
            Err(_) => Ok(None),
            // A pipe or a device would never end; a folder is said by who reads it.
            Ok(m) if m.is_file() || m.is_dir() => Ok(Some(real)),
            Ok(_) => Err(NOT_PLAIN),
        }
    }

    /// The first file or folder under `top` that a link takes out of reach (`top` itself too), the folders named in
    /// `skip` left out. A folder is read once, whatever the links that lead to it.
    pub fn first_out(&self, top: &Path, skip: &[&str]) -> Option<PathBuf> {
        fn walk(
            r: &Reach,
            p: &Path,
            skip: &[&str],
            seen: &mut BTreeSet<PathBuf>,
        ) -> Option<PathBuf> {
            let real = match r.at(p) {
                Err(_) => return Some(p.to_path_buf()),
                Ok(None) => return None,
                Ok(Some(real)) => real,
            };
            if !real.is_dir() || !seen.insert(real) {
                return None;
            }
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|d| d.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            inside.sort();
            inside
                .iter()
                .filter(|q| {
                    !q.file_name()
                        .is_some_and(|n| skip.iter().any(|s| n.to_string_lossy() == *s))
                })
                .find_map(|q| walk(r, q, skip, seen))
        }
        walk(self, top, skip, &mut BTreeSet::new())
    }
}

/// Why the text of a path is refused, wherever it leads, or `None`. A `..` is judged by where it leads ([`Reach::at`]):
/// an included file may name the folder beside its own.
pub fn shape_error(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return Some("is empty");
    }
    if path.contains('\0') {
        return Some("holds a NUL character");
    }
    let drive =
        |s: &str| s.as_bytes().get(1) == Some(&b':') && s.as_bytes()[0].is_ascii_alphabetic();
    if path.starts_with('/') || path.contains('\\') || path.split('/').any(drive) {
        return Some("is an absolute or Windows path");
    }
    None
}

/// The refusal of `path`, written in `field` of `file` (`None`: the project file).
pub fn refused(file: Option<&str>, field: &str, path: &str, why: &str) -> BuildError {
    let mut i = json!({ "level": "error", "code": REFUSED });
    if let Some(f) = file {
        i["file"] = json!(f);
    }
    i["field"] = json!(field);
    i["message"] = json!(format!("{path:?} {why}: it is not read"));
    i["fix"] = json!("keep the file in the folder of the project and write its path relative, with / (a link may not lead out of it); who runs the compiler may allow another folder with --root <dir>");
    BuildError(i)
}

/// `p` absolute, without `.` nor `..` (by its text: the folders may not exist yet).
pub(crate) fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in absolute(p).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// Where `file` really is: its links resolved, up to the last folder that is there when it is not. `None`: a link on the
/// way leads to nothing, so nobody can say where the file would be.
fn real(file: &Path) -> Option<PathBuf> {
    let mut at = normalize(file);
    let mut rest = Vec::new();
    loop {
        if let Ok(mut r) = at.canonicalize() {
            r.extend(rest.iter().rev());
            return Some(r);
        }
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
        rest.push(at.file_name()?.to_os_string());
        at.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_of_a_path() {
        for ok in [
            "a.gripforge",
            "./a/b.json",
            "../a.json",
            "#tests/a.json",
            "a:b/é.json",
            "salle:1.json",
        ] {
            // `a:b` starts like a drive: only one letter then `:`.
            assert_eq!(shape_error(ok).is_some(), ok.starts_with("a:"), "{ok}");
        }
        for bad in [
            "",
            "/etc/x",
            "//host/x",
            "\\\\host\\x",
            "a\\b",
            "C:x",
            "c:/x",
            "./C:/x",
            "a\0b",
        ] {
            assert!(shape_error(bad).is_some(), "{bad:?}");
        }
    }

    #[test]
    fn a_folder_the_caller_gives_that_is_not_there_is_said() {
        let d = std::env::temp_dir();
        let e = Reach::with(&d, &[d.join("gfc-no-such-root")])
            .unwrap_err()
            .0;
        assert_eq!(e["code"], "root_missing");
    }
}
