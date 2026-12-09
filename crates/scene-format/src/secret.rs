//! The secret keys of a kit's config: a key whose schema says `"x-secret": true` (in the `configSchema` of the
//! kit.api.json, at any depth of `properties` or `items`) never holds its value in project.gripforge, which goes whole
//! into every package. It holds only a **reference** the server resolves at launch: `{ "env": "GF_TICKET_KEY" }`, the
//! name of an environment variable (module-kits docs/design/sides.md § 3.3, decision Q15 = A: refused, not warned).
//!
//! The check is [`check`], called by `registry::check_config` for every installed kit: one error
//! `config_secret_inline` per secret key holding anything but a well-formed reference. The issue names the kit, the
//! key and the reference to write; **it never repeats the value** (an issue is printed, logged, sent to an AI).
//! Readers: gripforge-build (`--check`, `pack`: an error stops the build) and the reference reader of the kits
//! repository (`tools/parity`), the same function.

use crate::Issue;
use serde_json::Value as Json;

/// The keyword of a config schema that marks a secret key.
pub const KEYWORD: &str = "x-secret";

/// The one key of a reference: the name of the environment variable that holds the value on the server.
pub const ENV: &str = "env";

/// Whether `schema` marks a secret key (`"x-secret": true`).
pub fn is_secret(schema: &Json) -> bool {
    schema.get(KEYWORD) == Some(&Json::Bool(true))
}

/// Whether `name` is a well-formed environment variable name: `[A-Z_][A-Z0-9_]*`.
pub fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_uppercase() || c == '_')
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The variable a value refers to, when it is a well-formed reference `{ "env": "NAME" }` (that key alone).
pub fn reference(value: &Json) -> Option<&str> {
    let o = value.as_object()?;
    if o.len() != 1 {
        return None;
    }
    o.get(ENV)?.as_str().filter(|n| is_env_name(n))
}

/// The variable a fix proposes for `kit`'s key `path` (`core.net`, `ticketKey` → `GF_CORE_NET_TICKET_KEY`).
pub fn suggested_env(kit: &str, path: &str) -> String {
    // Words split on every non-alphanumeric character and before a capital that follows a small letter or a digit.
    let mut out = String::from("GF_");
    let mut prev_lower = false;
    for c in kit.chars().chain(['.']).chain(path.chars()) {
        if !c.is_ascii_alphanumeric() {
            if !out.ends_with('_') {
                out.push('_');
            }
            prev_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    out.trim_end_matches('_').to_string()
}

/// The secret keys of `kit`'s config `given`, checked against its `schema`: one error per secret key holding a value
/// (or a malformed reference). An absent or null key is fine (the kit has no secret, or gets it another way).
pub fn check(kit: &str, schema: &Json, given: &Json) -> Vec<Issue> {
    let mut out = Vec::new();
    walk(kit, schema, given, "", &mut out);
    out
}

fn walk(kit: &str, schema: &Json, given: &Json, path: &str, out: &mut Vec<Issue>) {
    if let (Some(props), Some(values)) = (
        schema.get("properties").and_then(Json::as_object),
        given.as_object(),
    ) {
        for (k, sub) in props {
            let Some(v) = values.get(k) else { continue };
            let here = if path.is_empty() {
                k.clone()
            } else {
                format!("{path}.{k}")
            };
            if is_secret(sub) {
                if !v.is_null() && reference(v).is_none() {
                    out.push(refused(kit, &here, v));
                }
            } else {
                walk(kit, sub, v, &here, out);
            }
        }
    }
    if let (Some(items), Some(values)) = (schema.get("items"), given.as_array()) {
        for (i, v) in values.iter().enumerate() {
            let here = format!("{path}[{i}]");
            if is_secret(items) {
                if !v.is_null() && reference(v).is_none() {
                    out.push(refused(kit, &here, v));
                }
            } else {
                walk(kit, items, v, &here, out);
            }
        }
    }
}

/// The error for a secret key that holds something else than a reference; what it holds is described by its kind
/// only, never written.
fn refused(kit: &str, path: &str, v: &Json) -> Issue {
    let what = match v {
        Json::Object(o) if o.contains_key(ENV) => {
            "a malformed reference (one key env, a variable name in capitals, digits and _)"
        }
        Json::Object(_) => "an object that is not a reference",
        _ => "a value written in the project",
    };
    let env = suggested_env(kit, path);
    Issue::error(
        "config_secret_inline",
        format!(
            "{kit}: config {path} is a secret (x-secret) and holds {what}: a secret never goes in project.gripforge, which every package carries"
        ),
        format!(
            "write \"{last}\": {{ \"{ENV}\": \"{env}\" }} and give the value to the server at launch (the environment variable {env})",
            last = path.rsplit('.').next().unwrap_or(path)
        ),
    )
    .at("", &format!("installed.{kit}.config.{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_reference_is_one_env_key_naming_a_variable() {
        assert_eq!(
            reference(&json!({ "env": "GF_TICKET_KEY" })),
            Some("GF_TICKET_KEY")
        );
        assert_eq!(reference(&json!({ "env": "_X1" })), Some("_X1"));
        for bad in [
            json!({ "env": "" }),
            json!({ "env": "1X" }),
            json!({ "env": "gf" }),
            json!({ "env": "A", "b": 1 }),
            json!("A"),
        ] {
            assert_eq!(reference(&bad), None, "{bad}");
        }
    }

    #[test]
    fn the_suggested_variable_is_the_kit_and_the_key_in_capitals() {
        assert_eq!(
            suggested_env("core.net", "ticketKey"),
            "GF_CORE_NET_TICKET_KEY"
        );
        assert_eq!(
            suggested_env("net.rooms", "launch.ticketKey"),
            "GF_NET_ROOMS_LAUNCH_TICKET_KEY"
        );
        assert_eq!(suggested_env("a.b", "keys[0]"), "GF_A_B_KEYS_0");
    }
}
