//! What a project may read: the one place where a path a project gives becomes a file of the disk. The one rule of every
//! reader of a disk (gripforge-build, the native player of the kits repository).
//!
//! A project may come from anyone (a check of what a stranger sends, a build machine). The files it names (`includes`,
//! scene files, the game's code, the folder of an asset HUD), the kits it brings and the links it holds stay in its own
//! folder. The one way to read elsewhere is a folder given by who runs the reader (`--root <dir>`), never by the project.
//!
//! Two rules, both needed: the text of the path ([`shape_error`]: relative, with `/`, no drive, no NUL) and the real
//! place of the file, links resolved ([`Reach::at`]). The code of a refusal is [`REFUSED`]; it names the
//! path as written ([`refusal`]), says the same thing whether the file is there or not, and never shows what a file holds.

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

    /// The folder of the project and the folders the caller gave. One that is not there is the error (that folder), never
    /// left out without a word: every path under it would be refused.
    pub fn with(dir: &Path, given: &[PathBuf]) -> Result<Reach, PathBuf> {
        let mut r = Reach::project(dir);
        for g in given {
            match g.canonicalize() {
                Ok(real) if real.is_dir() => r.roots.push(real),
                _ => return Err(g.clone()),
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
            self.aliased(&self.dir, path)?
        } else {
            self.base.join(path)
        })
    }

    /// Where a root alias (`#tests/…`) written in a file of the folder `from` leads, not judged yet ([`Reach::at`]).
    /// The `package.json` that says it is a file like the others: one of the project, or of a folder the caller
    /// gave, that is a link out of reach is refused. Anywhere else above the project it is the repository's, not the project's
    /// to choose: only where its alias leads counts.
    pub fn aliased(&self, from: &Path, path: &str) -> Result<PathBuf, &'static str> {
        let from = normalize(from);
        // Two real places are compared: a folder that may be read is often written by a link that leads to it. What is written
        // under it counts too, whatever a link on the way leads to.
        let readable =
            |d: &Path| real(d).is_some_and(|d| self.roots.iter().any(|r| d.starts_with(r)));
        let ours = |d: &&Path| d.ancestors().any(readable);
        for d in from.ancestors().filter(ours) {
            self.at(&d.join("package.json"))?;
        }
        Ok(crate::path::on_disk(&from, path))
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

    /// The first file or folder under `top` that a link takes out of reach (`top` itself too), the folders of `skip`
    /// (paths under `top`, each at its exact place) left out. A folder is read once, whatever the links that lead to it.
    pub fn first_out(&self, top: &Path, skip: &[&str]) -> Option<PathBuf> {
        let skip: Vec<PathBuf> = skip.iter().map(|s| top.join(s)).collect();
        let mut seen = BTreeSet::new();
        // A link is resolved; what is plainly in a folder already accepted is in reach.
        let mut left = vec![(top.to_path_buf(), true)];
        while let Some((p, link)) = left.pop() {
            if link {
                match self.at(&p) {
                    Err(_) => return Some(p),
                    Ok(None) => continue,
                    Ok(Some(real)) => {
                        if !real.is_dir() || !seen.insert(real) {
                            continue;
                        }
                    }
                }
            }
            let mut inside: Vec<_> = std::fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            inside.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
            for e in inside {
                let (q, kind) = (e.path(), e.file_type());
                let link = !kind.as_ref().is_ok_and(|k| k.is_dir() || k.is_file());
                if (link || kind.is_ok_and(|k| k.is_dir())) && !skip.contains(&q) {
                    left.push((q, link));
                }
            }
        }
        None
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

/// What a refusal says of `path`, as written.
pub fn refusal(path: &str, why: &str) -> String {
    format!("{path:?} {why}: it is not read")
}

/// How a refused path is put right.
pub const FIX: &str = "keep the file in the folder of the project and write its path relative, with / (a link may not lead out of it); who runs the compiler may allow another folder with --root <dir>";

/// `p` absolute against the current folder, links and `..` kept.
pub fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    }
}

/// `p` absolute, without `.` nor `..` (by its text: the folders may not exist yet).
pub fn normalize(p: &Path) -> PathBuf {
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

/// Where `file` really is, read as the system does: one name after the other, each link followed before the `..` that
/// comes after it (`link/../x` is beside what the link names, not beside the link). What is not there is taken as
/// written. `None`: a link on the way leads to nothing, so nobody can say where the file would be.
fn real(file: &Path) -> Option<PathBuf> {
    let mut at = PathBuf::new();
    for c in absolute(file).components() {
        match c {
            Component::CurDir => continue,
            Component::ParentDir => {
                at.pop();
                continue;
            }
            c => at.push(c.as_os_str()),
        }
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            at = at.canonicalize().ok()?;
        }
    }
    // In the form `canonicalize` gives the folders that may be read (on Windows it is another one), as far as it is there.
    for there in at.ancestors() {
        if let (Ok(real), Ok(rest)) = (there.canonicalize(), at.strip_prefix(there)) {
            return Some(real.components().chain(rest.components()).collect());
        }
    }
    Some(at)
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

    /// `link/../x` is beside what the link names, as the system reads it.
    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_before_the_climb_after_it() {
        let d = std::env::temp_dir().join(format!("gfc-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("game/a/b")).unwrap();
        std::fs::write(d.join("secret"), "").unwrap();
        std::fs::write(d.join("game/a/near"), "").unwrap();
        let link =
            |to: &str, at: &str| std::os::unix::fs::symlink(to, d.join("game").join(at)).unwrap();
        link(".", "up");
        link("a/b", "deep");
        let r = Reach::project(&d.join("game"));
        assert!(r.declared("up/../secret").is_err());
        assert!(r.declared("deep/../near").unwrap().is_some());
        assert_eq!(r.declared("not/there/../x"), Ok(None));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The `package.json` of a folder the caller gave is held to the same rule as the project's.
    #[cfg(unix)]
    #[test]
    fn a_package_json_that_is_a_link_is_refused_under_a_given_folder_too() {
        let d = std::env::temp_dir().join(format!("gfc-given-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in ["game", "shared/parts", "outside"] {
            std::fs::create_dir_all(d.join(f)).unwrap();
        }
        let d = d.canonicalize().unwrap();
        std::fs::write(
            d.join("outside/package.json"),
            r##"{ "imports": { "#tests/*": "./x/*" } }"##,
        )
        .unwrap();
        let r = Reach::with(&d.join("game"), &[d.join("shared")]).unwrap();
        let from = d.join("shared/parts");
        assert!(r.aliased(&from, "#tests/a").is_ok());
        // The given folder, reached by a link: the same folder, the same answer.
        std::os::unix::fs::symlink("shared", d.join("alias")).unwrap();
        let by_link = Reach::with(&d.join("game"), &[d.join("alias")]).unwrap();
        let from_link = d.join("alias/parts");
        assert!(by_link.aliased(&from_link, "#tests/a").is_ok());
        std::os::unix::fs::symlink("../outside/package.json", d.join("shared/package.json"))
            .unwrap();
        let said = r.aliased(&from, "#tests/a");
        let said_by_link = by_link.aliased(&from_link, "#tests/a");
        std::fs::remove_dir_all(&d).unwrap();
        assert!(said.is_err(), "{said:?}");
        assert_eq!(said_by_link, said);
    }

    #[test]
    fn a_folder_the_caller_gives_that_is_not_there_is_said() {
        let d = std::env::temp_dir();
        let missing = d.join("gfc-no-such-root");
        assert_eq!(
            Reach::with(&d, std::slice::from_ref(&missing)).unwrap_err(),
            missing
        );
    }
}
