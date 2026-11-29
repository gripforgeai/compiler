//! The `requires` a project or a scene used to write, no longer read (decision of Damien 29/11: the author of a project
//! writes `installed` only; what a kit needs lives in ITS kit.api.json, checked by `kit_required`, crate::kits, the one
//! check). An old file that still writes it is read without error, with one warning per file ([`REQUIRES_UNUSED`]).
//! Also the version ranges every reader shares ([`satisfies`]: the minimum compiler of a kit, crate::kits).

use crate::issue::Issue;

/// The stable code of a `requires` still written by a project, a scene or an included project: a warning, never
/// promoted by the strict build.
pub const REQUIRES_UNUSED: &str = "requires_unused";

/// The warning of a `requires` still written in `file` (a project, an included project, a scene file, `#<id>` for a
/// scene inline in the project).
pub fn unused(file: &str) -> Issue {
    Issue::warning(
        REQUIRES_UNUSED,
        "the field requires is not read any more: the kits of a game are its installed list, what a kit needs is in its kit.api.json",
        "remove requires; list every kit of the game in installed of the project",
    )
    .in_file(file)
    .at("", "requires")
}

/// Whether a kit id is well formed: `domain.name` in lowercase (`core.physics`, `asset.meta`).
pub fn is_kit_id(s: &str) -> bool {
    let mut parts = s.split('.');
    let first = parts.next().unwrap_or("");
    let ok = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    ok(first)
        && first.starts_with(|c: char| c.is_ascii_lowercase())
        && s.contains('.')
        && parts.all(ok)
}

fn nums(s: &str) -> Option<Vec<u64>> {
    let core = s.split(['-', '+']).next()?;
    let v: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    v.filter(|v| !v.is_empty() && v.len() <= 3)
}

fn padded(v: &[u64]) -> [u64; 3] {
    [
        v.first().copied().unwrap_or(0),
        v.get(1).copied().unwrap_or(0),
        v.get(2).copied().unwrap_or(0),
    ]
}

/// `(operator, numbers)` of a range.
fn parse_range(r: &str) -> Option<(&str, Vec<u64>)> {
    let r = r.trim();
    if r == "*" || r.is_empty() {
        return Some(("*", Vec::new()));
    }
    for op in [">=", "^", "~", "="] {
        if let Some(rest) = r.strip_prefix(op) {
            return nums(rest.trim()).map(|n| (op, n));
        }
    }
    nums(r).map(|n| ("=", n))
}

/// Whether a range can be read (`^1`, `~1.2`, `>=1.4.0`, `1.2.3`, `*`).
pub fn is_range(r: &str) -> bool {
    parse_range(r).is_some()
}

/// Whether a version (`1.22.0`) is inside a range (`^1`, `~1.2`, `>=1.4.0`, `1.2.3`, `*`).
pub fn satisfies(version: &str, range: &str) -> bool {
    let (Some(v), Some((op, want))) = (nums(version), parse_range(range)) else {
        return false;
    };
    let (v, w) = (padded(&v), padded(&want));
    match op {
        "*" => true,
        ">=" => v >= w,
        "=" => (0..want.len()).all(|i| v[i] == w[i]),
        "~" => v >= w && v[0] == w[0] && (want.len() < 2 || v[1] == w[1]),
        // ^: the first non-zero number of the range is kept.
        _ => {
            let lead = want
                .iter()
                .position(|n| *n != 0)
                .unwrap_or(want.len().saturating_sub(1));
            v >= w && (0..=lead.min(2)).all(|i| v[i] == w[i])
        }
    }
}
