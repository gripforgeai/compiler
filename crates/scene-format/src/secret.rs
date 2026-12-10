//! The secret keys of a kit's config: a key whose schema says `"x-secret": true` (in the `configSchema` of the
//! kit.api.json, at any depth: see [`check`]) should not hold its value in project.gripforge, which goes whole
//! into every package. Recommended: a **reference** the server resolves at launch: `{ "env": "GF_TICKET_KEY" }`, the
//! name of an environment variable (module-kits docs/design/sides.md § 3.3, decision of Damien of 09/12: recommended, never forbidden: a warning, never promoted).
//!
//! The check is [`check`], called by `registry::check_config` for every installed kit: one warning
//! `config_secret_inline` per secret key holding anything but a well-formed reference. The issue names the kit, the
//! key and the reference to write; **it never repeats the value** (an issue is printed, logged, sent to an AI).
//! Readers: gripforge-build (`--check`, `pack`: kept a warning, never promoted, `core::LENIENT`) and the reference reader of the kits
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

/// The secret keys of `kit`'s config `given`, checked against its `schema`: one warning per secret key holding a value
/// (or a malformed reference). An absent or null key is fine (the kit has no secret, or gets it another way).
///
/// A key is secret when its schema says `"x-secret": true` itself, beside or behind its `$ref` (`#/$defs/…`,
/// `#/definitions/…` of the config schema, a chain of them followed to its end), or in a branch of its `oneOf` /
/// `anyOf` / `allOf` (one secret branch makes the whole key secret: the prudent side). The walk goes down
/// `properties`, `additionalProperties` (the keys `properties` does not name), `patternProperties` (every key, under
/// every pattern: no regular expression here, the prudent side again), `items`, the branches and the references,
/// along the values the project gives: at any depth the schema can say it. Each pair (schema node, value) is walked
/// once, `x-secret` read before: a `$ref` loop, even one that branches, ends at once. A kit that declares no secret is
/// not walked; one that does, with a value deeper than [`MAX_DEPTH`], is said (`config_secret_unchecked`, a warning): never
/// accepted without a word.
pub fn check(kit: &str, schema: &Json, given: &Json) -> Vec<Issue> {
    if !declares_secret(schema, 0) {
        return Vec::new();
    }
    let mut out: Vec<Issue> = Vec::new();
    let mut walked = Walked::new();
    let mut w = Walk {
        kit,
        root: schema,
        walked: &mut walked,
        out: &mut out,
    };
    w.walk(schema, given, "", 0);
    // A key reached by two branches is said once.
    let mut said = std::collections::BTreeSet::new();
    out.retain(|i| said.insert(i.field.clone()));
    out
}

/// Deeper than this in the value, a config is not walked further: refused when its kit declares a secret.
pub const MAX_DEPTH: usize = 64;

/// The schema nodes and values already walked, by address: both live for the whole check.
type Walked = std::collections::HashSet<(*const Json, *const Json)>;

/// Whether a schema says `"x-secret": true` anywhere in it.
fn declares_secret(v: &Json, depth: usize) -> bool {
    match v {
        _ if depth > 256 => true,
        Json::Object(o) => is_secret(v) || o.values().any(|x| declares_secret(x, depth + 1)),
        Json::Array(a) => a.iter().any(|x| declares_secret(x, depth + 1)),
        _ => false,
    }
}

/// A schema node and the nodes its `$ref` chain names (`#/$defs/name`, `#/definitions/name`), to its end; a node met
/// twice ends the chain (a loop).
fn chain<'a>(root: &'a Json, schema: &'a Json) -> Vec<&'a Json> {
    let mut out = vec![schema];
    let mut here = schema;
    while let Some(next) = here
        .get("$ref")
        .and_then(Json::as_str)
        .and_then(|r| r.strip_prefix('#'))
        .and_then(|pointer| root.pointer(pointer))
    {
        if out.iter().any(|s| std::ptr::eq(*s, next)) {
            break;
        }
        out.push(next);
        here = next;
    }
    out
}

/// One walk of a kit's config.
struct Walk<'a> {
    kit: &'a str,
    root: &'a Json,
    walked: &'a mut Walked,
    out: &'a mut Vec<Issue>,
}

impl<'a> Walk<'a> {
    fn walk(&mut self, schema: &'a Json, given: &'a Json, path: &str, depth: usize) {
        if given.is_null() {
            return;
        }
        let nodes = chain(self.root, schema);
        // x-secret first, on the node, beside its $ref and along the chain: never hidden by a node walked before.
        if !path.is_empty() && nodes.iter().any(|s| is_secret(s)) {
            if reference(given).is_none() {
                self.out.push(refused(self.kit, path, given));
            }
            return;
        }
        if !self
            .walked
            .insert((schema as *const Json, given as *const Json))
        {
            return;
        }
        if depth > MAX_DEPTH {
            self.out.push(too_deep(self.kit, path));
            return;
        }
        let child = |k: &str| {
            if path.is_empty() {
                k.to_string()
            } else {
                format!("{path}.{k}")
            }
        };
        for s in nodes {
            if let Some(values) = given.as_object() {
                let props = s.get("properties").and_then(Json::as_object);
                let patterns = s.get("patternProperties").and_then(Json::as_object);
                for (k, v) in values {
                    match props.and_then(|p| p.get(k)) {
                        Some(sub) => self.walk(sub, v, &child(k), depth + 1),
                        None => {
                            if let Some(extra) =
                                s.get("additionalProperties").filter(|a| a.is_object())
                            {
                                self.walk(extra, v, &child(k), depth + 1);
                            }
                        }
                    }
                    for sub in patterns.into_iter().flat_map(|p| p.values()) {
                        self.walk(sub, v, &child(k), depth + 1);
                    }
                }
            }
            if let (Some(items), Some(values)) = (s.get("items"), given.as_array()) {
                for (i, v) in values.iter().enumerate() {
                    self.walk(items, v, &format!("{path}[{i}]"), depth + 1);
                }
            }
            for k in ["oneOf", "anyOf", "allOf"] {
                for b in s.get(k).and_then(Json::as_array).into_iter().flatten() {
                    self.walk(b, given, path, depth);
                }
            }
        }
    }
}

/// The warning for a value deeper than the walk goes, in the config of a kit that declares a secret.
fn too_deep(kit: &str, path: &str) -> Issue {
    Issue::warning(
        "config_secret_unchecked",
        format!(
            "{kit}: config {path} is deeper than {MAX_DEPTH} levels: the secret keys (x-secret) of {kit} cannot be checked there (a warning: the build goes on)"
        ),
        format!("write {path} with at most {MAX_DEPTH} levels"),
    )
    .at("", &format!("installed.{kit}.config.{path}"))
}

/// The warning for a secret key that holds something else than a reference; what it holds is described by its kind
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
    Issue::warning(
        "config_secret_inline",
        format!(
            "{kit}: config {path} is a secret (x-secret) and holds {what}: it goes into every package with project.gripforge; recommended: a reference read by the server at launch"
        ),
        format!(
            "recommended: write \"{last}\": {{ \"{ENV}\": \"{env}\" }} and give the value to the server at launch (the environment variable {env})",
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
