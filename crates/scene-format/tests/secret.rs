//! A secret config key (`"x-secret": true` in a kit's configSchema): never a value in project.gripforge, only a
//! reference the server reads at launch (`{ "env": "GF_…" }`). Refused as an error, never a warning (Q15 = A of
//! module-kits docs/design/sides.md), and the value is never written in the issue.

use gripforge_scene_format::{project, Registry};
use serde_json::{json, Value as Json};

const FAKE: &str = "not-a-real-key-only-a-test-value";

fn reg() -> Registry {
    let mut reg = Registry::base();
    reg.add_kit_api(&json!({ "id": "core.net", "configSchema": { "type": "object", "additionalProperties": false,
        "properties": {
            "port": { "type": "integer", "default": 27015 },
            "ticketKey": { "x-secret": true, "oneOf": [
                { "type": "string", "maxLength": 64 },
                { "type": "object", "required": ["env"], "additionalProperties": false,
                  "properties": { "env": { "type": "string" } } } ] },
            "launch": { "type": ["object", "null"], "properties": {
                "ticketKey": { "x-secret": true, "type": ["string", "object"] } } } } } }));
    reg
}

fn issues(config: Json) -> Vec<gripforge_scene_format::Issue> {
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "core.net", "config": config }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let none = |_: &str| None;
    project::validate_project(&p, &none, &reg())
}

fn secret_issues(config: Json) -> Vec<gripforge_scene_format::Issue> {
    issues(config)
        .into_iter()
        .filter(|i| i.code == "config_secret_inline")
        .collect()
}

#[test]
fn a_secret_written_in_the_project_is_a_warning_that_names_the_kit_the_key_and_the_reference_to_write(
) {
    let got = secret_issues(json!({ "ticketKey": FAKE, "port": 7777 }));
    assert_eq!(got.len(), 1, "{got:?}");
    let i = &got[0];
    assert!(
        !i.is_error(),
        "a warning (recommended, never forbidden): {i:?}"
    );
    assert_eq!(i.field, "installed.core.net.config.ticketKey");
    assert!(
        i.message.contains("core.net") && i.message.contains("ticketKey"),
        "{i:?}"
    );
    assert!(
        i.fix.contains("{ \"env\": \"GF_CORE_NET_TICKET_KEY\" }"),
        "{i:?}"
    );
    for text in [&i.message, &i.fix] {
        assert!(!text.contains(FAKE), "the value leaks in the issue: {i:?}");
    }
}

#[test]
fn a_reference_to_an_environment_variable_is_accepted_and_not_said_of_the_wrong_type() {
    let all = issues(json!({ "ticketKey": { "env": "GF_TICKET_KEY" } }));
    assert!(
        !all.iter().any(|i| i.field.ends_with("ticketKey")),
        "{all:?}"
    );
    assert!(issues(json!({ "ticketKey": null }))
        .iter()
        .all(|i| !i.is_error()));
    assert!(issues(json!({})).iter().all(|i| !i.is_error()));
}

#[test]
fn a_malformed_reference_is_said_too() {
    for bad in [
        json!({ "env": "" }),
        json!({ "env": "gf ticket" }),
        json!({ "env": 3 }),
        json!({ "env": "GF_TICKET_KEY", "value": FAKE }),
        json!({ "file": "/etc/key" }),
        json!(42),
        json!([FAKE]),
    ] {
        let got = secret_issues(json!({ "ticketKey": bad.clone() }));
        assert_eq!(got.len(), 1, "{bad}: {got:?}");
        assert!(!got[0].is_error());
        assert!(
            !got[0].message.contains(FAKE) && !got[0].fix.contains(FAKE),
            "{got:?}"
        );
    }
}

#[test]
fn a_secret_inside_an_object_key_is_refused_at_its_own_path() {
    let got = secret_issues(json!({ "launch": { "match": "m1", "ticketKey": FAKE } }));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].field, "installed.core.net.config.launch.ticketKey");
    assert!(secret_issues(
        json!({ "launch": { "match": "m1", "ticketKey": { "env": "GF_KEY" } } })
    )
    .is_empty());
    assert!(secret_issues(json!({ "launch": null })).is_empty());
}

/// `x-secret` where a schema can put it: a branch of `oneOf` / `anyOf` / `allOf`, behind a `$ref` to `$defs`, under
/// `additionalProperties`, in the `items` of an array of objects. Each written value is refused at its own path.
#[test]
fn a_secret_is_seen_wherever_the_schema_puts_it() {
    let mut reg = Registry::base();
    reg.add_kit_api(&json!({ "id": "test.deep", "configSchema": { "type": "object",
        "$defs": { "key": { "type": "string", "x-secret": true } },
        "properties": {
            "branch": { "oneOf": [ { "type": "string", "x-secret": true }, { "type": "object" } ] },
            "any": { "anyOf": [ { "type": "object", "properties": { "pw": { "x-secret": true } } } ] },
            "all": { "allOf": [ { "type": "object", "properties": { "pw": { "x-secret": true } } } ] },
            "byRef": { "$ref": "#/$defs/key" },
            "tokens": { "type": "object", "properties": { "open": { "type": "string" } },
                        "additionalProperties": { "type": "string", "x-secret": true } },
            "list": { "type": "array", "items": { "type": "object", "properties": { "pw": { "$ref": "#/$defs/key" } } } } } } }));
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "test.deep", "config": {
            "branch": FAKE, "any": { "pw": FAKE }, "all": { "pw": FAKE }, "byRef": FAKE,
            "tokens": { "open": "fine", "service": FAKE, "other": { "env": "GF_OTHER" } },
            "list": [{ "pw": { "env": "GF_LIST" } }, { "pw": FAKE }] } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let none = |_: &str| None;
    let mut got: Vec<String> = project::validate_project(&p, &none, &reg)
        .into_iter()
        .filter(|i| i.code == "config_secret_inline")
        .inspect(|i| assert!(!i.message.contains(FAKE) && !i.fix.contains(FAKE), "{i:?}"))
        .map(|i| i.field)
        .collect();
    got.sort();
    let at = |k: &str| format!("installed.test.deep.config.{k}");
    assert_eq!(
        got,
        [
            at("all.pw"),
            at("any.pw"),
            at("branch"),
            at("byRef"),
            at("list[1].pw"),
            at("tokens.service")
        ]
    );
}

/// A `$ref` loop that branches (`$defs.fan = { anyOf: [3 × { $ref fan }] }`) is walked once per schema and value, never
/// 3^depth times: the check of a project ends at once, and a secret beside the loop is still seen.
#[test]
fn a_branching_ref_loop_is_walked_once_and_ends_at_once() {
    let mut reg = Registry::base();
    reg.add_kit_api(&json!({ "id": "test.loop", "configSchema": { "type": "object",
        "$defs": { "fan": { "type": "object",
            "properties": { "pw": { "x-secret": true }, "next": { "$ref": "#/$defs/fan" } },
            "anyOf": [ { "$ref": "#/$defs/fan" }, { "$ref": "#/$defs/fan" }, { "$ref": "#/$defs/fan" } ] } },
        "properties": { "tree": { "$ref": "#/$defs/fan" } } } }));
    let mut tree = json!({ "pw": FAKE });
    for _ in 0..40 {
        tree = json!({ "next": tree });
    }
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "test.loop", "config": { "tree": tree } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let none = |_: &str| None;
    let t = std::time::Instant::now();
    let got: Vec<String> = project::validate_project(&p, &none, &reg)
        .into_iter()
        .filter(|i| i.code == "config_secret_inline")
        .map(|i| i.field)
        .collect();
    assert!(
        t.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        t.elapsed()
    );
    // 40 levels down, the secret is still seen.
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].ends_with(".pw"), "{got:?}");
    let mut shallow = json!({ "pw": FAKE });
    for _ in 0..5 {
        shallow = json!({ "next": shallow });
    }
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "test.loop", "config": { "tree": shallow } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let got: Vec<String> = project::validate_project(&p, &none, &reg)
        .into_iter()
        .filter(|i| i.code == "config_secret_inline")
        .map(|i| i.field)
        .collect();
    assert_eq!(
        got,
        ["installed.test.loop.config.tree.next.next.next.next.next.pw"]
    );
}

/// `patternProperties`: the walk knows no regular expression, so a key that `properties` does not name is walked under
/// every pattern's schema (prudent: a secret pattern makes such a key secret).
#[test]
fn a_secret_under_pattern_properties_is_refused() {
    let mut reg = Registry::base();
    reg.add_kit_api(&json!({ "id": "test.pat", "configSchema": { "type": "object",
        "properties": { "keys": { "type": "object", "patternProperties": { "^k_": { "type": "string", "x-secret": true } } } } } }));
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": "test.pat", "config": { "keys": { "k_a": FAKE } } }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let none = |_: &str| None;
    let got: Vec<String> = project::validate_project(&p, &none, &reg)
        .into_iter()
        .filter(|i| i.code == "config_secret_inline")
        .map(|i| i.field)
        .collect();
    assert_eq!(got, ["installed.test.pat.config.keys.k_a"]);
}

fn secret_fields(api: Json, config: Json) -> Vec<(String, &'static str)> {
    let mut reg = Registry::base();
    let id = api["id"].as_str().unwrap().to_string();
    reg.add_kit_api(&api);
    let p = json!({ "id": "t",
        "installed": [{ "id": "game.engine" }, { "id": id, "config": config }],
        "data": { "scenes": [{ "id": "a", "role": "level", "nodes": [] }] } });
    let none = |_: &str| None;
    let mut got: Vec<(String, &'static str)> = project::validate_project(&p, &none, &reg)
        .into_iter()
        .filter(|i| i.code.starts_with("config_secret"))
        .inspect(|i| assert!(!i.message.contains(FAKE) && !i.fix.contains(FAKE), "{i:?}"))
        .map(|i| (i.field, i.code))
        .collect();
    got.sort();
    got
}

/// A chain of `$ref` (c1 → c2 → c3, `x-secret` on c3) is followed to its end.
#[test]
fn a_chain_of_refs_is_followed_to_its_end() {
    let api = json!({ "id": "test.chain", "configSchema": { "type": "object",
        "$defs": { "c1": { "$ref": "#/$defs/c2" }, "c2": { "$ref": "#/$defs/c3" }, "c3": { "type": "string", "x-secret": true } },
        "properties": { "key": { "$ref": "#/$defs/c1" } } } });
    assert_eq!(
        secret_fields(api, json!({ "key": FAKE })),
        [(
            "installed.test.chain.config.key".to_string(),
            "config_secret_inline"
        )]
    );
}

/// `x-secret` written beside a `$ref` is read, even when the target was already walked for the same value through
/// another branch.
#[test]
fn a_secret_beside_a_ref_is_read_even_after_its_target_was_walked() {
    let api = json!({ "id": "test.beside", "configSchema": { "type": "object",
        "$defs": { "plain": { "type": "string" } },
        "properties": { "key": { "anyOf": [ { "$ref": "#/$defs/plain" }, { "$ref": "#/$defs/plain", "x-secret": true } ] } } } });
    assert_eq!(
        secret_fields(api, json!({ "key": FAKE })),
        [(
            "installed.test.beside.config.key".to_string(),
            "config_secret_inline"
        )]
    );
}

/// A key named in `properties` also takes the schemas of `patternProperties` (JSON Schema: both apply; with no regular
/// expression, every pattern: the prudent side).
#[test]
fn a_pattern_applies_to_a_key_named_in_properties_too() {
    let api = json!({ "id": "test.both", "configSchema": { "type": "object",
        "properties": { "key1": { "type": "string" } },
        "patternProperties": { "^key": { "x-secret": true } } } });
    assert_eq!(
        secret_fields(api, json!({ "key1": FAKE })),
        [(
            "installed.test.both.config.key1".to_string(),
            "config_secret_inline"
        )]
    );
}

/// Deeper than the walk goes, a config of a kit that declares a secret is refused with a named error, never accepted
/// in silence; a kit that declares no secret is not walked at all.
#[test]
fn a_config_too_deep_to_be_checked_is_refused_when_the_kit_declares_a_secret() {
    let schema = |secret: bool| {
        json!({ "id": "test.depth", "configSchema": { "type": "object",
        "$defs": { "node": { "type": "object", "properties": {
            "pw": { "type": "string", "x-secret": secret }, "next": { "$ref": "#/$defs/node" } } } },
        "properties": { "tree": { "$ref": "#/$defs/node" } } } })
    };
    let mut tree = json!({ "leaf": true });
    for _ in 0..300 {
        tree = json!({ "next": tree });
    }
    let got = secret_fields(schema(true), json!({ "tree": tree.clone() }));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].1, "config_secret_unchecked");
    assert!(secret_fields(schema(false), json!({ "tree": tree })).is_empty());
}
