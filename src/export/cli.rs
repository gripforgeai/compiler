//! `gripforge-build export …`: the command line of the export and of the check of an archive. Exit code: 0 made or
//! accepted, 1 refused, 2 a wrong command line.

use super::{check, export, zip::Limits, ExportOptions};
use crate::json::pretty;
use serde_json::json;
use std::path::PathBuf;

pub const USAGE: &str = "usage: gripforge-build export [<project.gripforge | folder>] [--target web] [--out <dir>] [--sdk <dir>] [--version <x.y.z>] [--commit <sha>] [--game-module <dir>] [--folder] [--lenient] [--json]
       gripforge-build export --check <file.zip> [--json]";

/// What the command line asks: an export, or the check of an archive.
#[derive(Debug, Default)]
pub struct Args {
    pub options: ExportOptions,
    pub check: Option<PathBuf>,
    pub json: bool,
    pub help: bool,
}

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(x) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{x} needs a value"));
        let o = &mut a.options;
        match x.as_str() {
            "--target" => o.targets.extend(value()?.split(',').map(str::to_string)),
            "--out" => o.out = Some(value()?.into()),
            "--sdk" => o.sdk = Some(value()?.into()),
            "--version" => o.version = Some(value()?),
            "--commit" => {
                let c = value()?;
                if !(7..=64).contains(&c.len()) || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!("--commit: {c} is not a commit"));
                }
                o.commit = Some(c.to_lowercase());
            }
            "--game-module" => o.game_module = Some(value()?.into()),
            "--folder" => o.folder = true,
            "--lenient" => o.lenient = true,
            "--check" => a.check = Some(value()?.into()),
            "--json" => a.json = true,
            "--help" | "-h" => a.help = true,
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s if o.project.is_none() => o.project = Some(s.into()),
            s => return Err(format!("one project only (got {s} too)")),
        }
    }
    if a.check.is_some() && a.options.project.is_some() {
        return Err("--check reads an archive, no project".into());
    }
    Ok(a)
}

pub fn main(argv: &[String], out: &mut dyn FnMut(&str), err: &mut dyn FnMut(&str)) -> i32 {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            err(&format!("gripforge-build export: {e}"));
            err(USAGE);
            return 2;
        }
    };
    if a.help {
        out(USAGE);
        return 0;
    }
    if let Some(file) = &a.check {
        // Its size first: a file larger than any export is not even read.
        let read = std::fs::metadata(file).and_then(|m| {
            if m.len() > Limits::default().total_bytes {
                return Err(std::io::Error::other("larger than any export"));
            }
            std::fs::read(file)
        });
        let bytes = match read {
            Ok(b) => b,
            Err(e) => {
                err(&format!("gripforge-build export: {}: {e}", file.display()));
                return 1;
            }
        };
        let c = check::check(&bytes, &Limits::default());
        if a.json {
            out(&pretty(
                &json!({ "ok": c.ok, "issues": c.issues, "manifest": c.manifest, "bytes": bytes.len(),
                "sha256": super::sha256(&bytes), "files": c.files, "unpacked": c.unpacked }),
            ));
        } else {
            for i in &c.issues {
                err(&format!(
                    "{} {}: {}",
                    i["code"].as_str().unwrap_or(""),
                    i["path"].as_str().unwrap_or(""),
                    i["message"].as_str().unwrap_or("")
                ));
            }
            err(&if c.ok {
                format!(
                    "{}: an export, {} files, {:.1} MB unpacked",
                    file.display(),
                    c.files,
                    c.unpacked as f64 / 1e6
                )
            } else {
                format!("{}: refused, {} reason(s)", file.display(), c.issues.len())
            });
        }
        return i32::from(!c.ok);
    }
    let t0 = std::time::Instant::now();
    let r = export(&a.options);
    let ms = t0.elapsed().as_millis() as u64;
    if a.json {
        out(&pretty(
            &json!({ "ok": r.ok, "issues": r.issues, "archives": r.archives, "ms": ms }),
        ));
    } else {
        for i in &r.issues {
            err(&crate::report::line(i, "export"));
        }
        for x in &r.archives {
            err(&format!(
                "{}: {:.1} MB, {} files, sha256 {} ({ms} ms)",
                x["file"].as_str().unwrap_or(""),
                x["bytes"].as_f64().unwrap_or(0.) / 1e6,
                x["files"],
                x["sha256"].as_str().unwrap_or("")
            ));
        }
        if !r.ok {
            err("export: nothing written; fix what is said above and export again");
        }
    }
    i32::from(!r.ok)
}
