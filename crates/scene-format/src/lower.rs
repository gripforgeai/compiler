//! Lower a resolved scene into what game.engine already reads in an inline `data.scenes` document: its instances
//! (model and shape nodes, with an archetype made from the node when none is named; any other node that declares
//! states or carries a `kits."game.engine"` section, as a light entity), entries, the zones of world.zones
//! (`data.zones`), its scene-level keys (`world`, `data`, `layers`, `audio`, `ui`, `native`), one script per entity that
//! has bindings (`gfnode_<id>`, `on: <id>`: `self` is that entity) and one script for the scene's own bindings and those
//! of its nodes without an entity (`gfscene_<scene>`, `on: scene:<scene>`). game.engine then compiles it exactly as an
//! inline scene: the same rules, hooks, saves and mods (docs/dev-builder.md). What cannot be given to game.engine is
//! said (an issue), never left out in silence.

use crate::issue::Issue;
use crate::path::{engine_id, is_engine_id, resolve};
use crate::registry::Registry;
use crate::tree::{Node, Tree};
use serde_json::{json, Map, Value as Json};

/// The game.engine section of a node or a scene.
pub const ENGINE: &str = "game.engine";
/// The scene-level keys of game.engine's scene document that a scene file holds (in `kits."game.engine"`).
pub const SCENE_KEYS: &[&str] = &["world", "data", "layers", "audio", "ui", "native"];

/// What game.engine receives from one scene file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lowered {
    /// The content keys of the scene document (`entries`, `instances`, `data` and the scene-level keys).
    pub content: Map<String, Json>,
    /// Archetypes made from the nodes that name none (`gfscene_<id>`).
    pub archetypes: Vec<Json>,
    /// The script of each entity's own bindings (`gfnode_<id>`, `on: <id>`), in the order of the nodes, then the
    /// script of the scene's bindings and of its nodes without an entity (`gfscene_<scene>`), when there are any.
    pub scripts: Vec<Json>,
    /// What was found while lowering.
    pub issues: Vec<Issue>,
}

fn round(x: f64) -> Json {
    // Keep integers integers (the documents game.engine compiles are compared by value in its traces).
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

fn at(n: &Node) -> Json {
    Json::Array(n.world.position.iter().map(|v| round(*v)).collect())
}

/// The game.engine identifier of a node: its section's `id`, else its own `id`, else its path.
pub fn id_of(n: &Node) -> String {
    n.raw
        .get("kits")
        .and_then(|k| k.get(ENGINE))
        .and_then(|g| g.get("id"))
        .and_then(Json::as_str)
        .map(str::to_string)
        .or_else(|| n.id.clone())
        .unwrap_or_else(|| engine_id(&n.path))
}

/// The kit whose section on the node places it (so game.engine must not), if any.
fn placed_by_kit(n: &Node, reg: &Registry) -> Option<String> {
    n.raw
        .get("kits")
        .and_then(Json::as_object)?
        .keys()
        .find(|kit| *kit != ENGINE && reg.sections.get(*kit).is_some_and(|s| s.places()))
        .cloned()
}

/// The keys of the node's game.engine section, for a message.
fn section_keys(n: &Node) -> String {
    n.raw
        .get("kits")
        .and_then(|k| k.get(ENGINE))
        .and_then(Json::as_object)
        .map(|s| s.keys().cloned().collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

/// Lower the scene `scene` (its id in the project) resolved in `tree`.
pub fn lower(scene: &str, tree: &Tree, reg: &Registry) -> Lowered {
    let mut out = Lowered::default();
    let (mut instances, mut entries, mut zones, mut scene_rules) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut ids: Vec<(String, String, String)> = Vec::new();
    // The game.engine id of each node lowered as an instance or an element, by path: what a child follows.
    let mut holders: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    if let Some(ge) = tree.kits.get(ENGINE).and_then(Json::as_object) {
        for k in SCENE_KEYS {
            if let Some(v) = ge.get(*k) {
                out.content.insert((*k).to_string(), v.clone());
            }
        }
    }
    for n in &tree.nodes {
        let mut lowers = reg
            .node_types
            .get(&n.ty)
            .map_or("none", |t| t.lowers.as_str());
        let states = crate::states::declared(n).map(|d| crate::states::to_engine(d).decls);
        let has_section = n
            .raw
            .get("kits")
            .and_then(|k| k.get(ENGINE))
            .and_then(Json::as_object)
            .is_some_and(|s| !s.is_empty());
        if lowers == "none" && (states.is_some() || has_section) {
            // A node with no instance of its own (a group, a light...) that declares states or carries a game.engine
            // section (an archetype, tags, an id...): a light entity that holds them (docs/entites-et-rendu.md, rule
            // 2); its render stays the node's.
            lowers = "element";
        }
        let iss = |i: Issue| i.in_file(&n.file).at(&n.path, "");
        let placer = if n.visible {
            placed_by_kit(n, reg)
        } else {
            None
        };
        if lowers == "none" || !n.visible || placer.is_some() {
            // No entity of game.engine: its bindings go in the scene's script (a hidden node's are not read).
            if let Some(kit) = &placer {
                // A kit places it, so game.engine has no entity for it: what it wrote for game.engine is said.
                if has_section {
                    let keys = section_keys(n);
                    out.issues.push(iss(Issue::warning(
                        "section_ignored",
                        format!("the kit {kit} places this node, game.engine does not: its kits.\"game.engine\" section ({keys}) is not read"),
                        format!("remove the section, or remove kits.\"{kit}\" so game.engine places the node (it then has its entity)"),
                    )));
                }
                if states.is_some() {
                    out.issues.push(iss(Issue::warning(
                        "states_not_kept",
                        format!("the kit {kit} places this node, game.engine does not: it has no entity of game.engine, the states of this node are not read"),
                        format!("put the states on a group above it, or remove kits.\"{kit}\" so game.engine places the node"),
                    )));
                }
            }
            let id = id_of(n);
            let dropped = if !n.visible {
                calc_dropped(n, "this node is hidden (visible: false, or a parent of it), nothing of it is placed",
                    "show the node, or declare the state on a node that is shown")
            } else {
                calc_dropped(
                    n,
                    "a kit places this node (its section), game.engine gives it no instance",
                    "declare the state on a group above it, which is its entity",
                )
            };
            out.issues.extend(dropped);
            for (i, b) in bindings_of(n) {
                if !n.visible {
                    out.issues.push(iss(Issue::warning(
                        "binding_dropped",
                        format!("on[{i}] is not given to game.engine: this node is hidden (visible: false, or a parent of it), nothing of it is placed"),
                        "show the node, or move its bindings to a node that is shown",
                    )));
                    continue;
                }
                if aims_at_itself(b) {
                    out.issues.push(iss(Issue::warning(
                        "binding_needs_entity",
                        format!("on[{i}] aims at the node itself (self, interact, set_state or state without on), but this node has no entity of game.engine: game.engine refuses the rule"),
                        "declare entity.states on the node or give it a kits.\"game.engine\" section (it then has its entity), or name the instance with on",
                    )));
                }
                match rule_of(b, n, &id, tree) {
                    Some(r) => scene_rules.push(r),
                    None => out.issues.push(iss(binding_invalid(i))),
                }
            }
            continue;
        }
        let mut id = id_of(n);
        if lowers != "zone" && !is_engine_id(&id) {
            let by_path = engine_id(&n.path);
            out.issues.push(iss(Issue::warning(
                "id_invalid",
                format!(
                    "the game.engine id {id} is not valid: {by_path}, made from the path, is used"
                ),
                "give kits.game.engine.id a lowercase id (letters, digits, _), or rename the node",
            )));
            id = by_path;
        }
        let kind = if lowers == "instance" || lowers == "element" {
            "instance"
        } else {
            lowers
        };
        if let Some((_, _, other)) = ids.iter().find(|(k, i, _)| *i == id && k == kind) {
            // Tolerant: the second node is still placed, under a suffixed id.
            let first = id.clone();
            let mut k = 2;
            while ids.iter().any(|(kk, i, _)| *i == id && kk == kind) {
                id = format!("{first}_{k}");
                k += 1;
            }
            out.issues.push(iss(Issue::warning(
                "id_collision",
                format!("this node and {other} both give the game.engine id {first}: this one gets {id}"),
                "rename one of the nodes, or give one an explicit id",
            )));
        }
        ids.push((kind.to_string(), id.clone(), n.path.clone()));
        // An entry keeps a heading only (a place to arrive at): its pitch and roll are dropped, said. An instance or
        // an element is an entity of game.engine: its yaw is the heading of the node (`yaw_and_tilt`), and an instance
        // carries the rest of its transform too (`rotation [x, 0, z]`, `scale`, read by game.engine's
        // `instance_transform` as the pose of its reflection), so nothing of it is dropped.
        let yaw = n.world.yaw_only();
        if lowers == "entry" && yaw.is_none() {
            out.issues.push(iss(Issue::warning("rotation_dropped", "an entry of game.engine keeps the yaw only: the pitch and roll of this node (or of its parents) are not applied", "rotate the node around Y only")));
        }
        let (heading, tilt) = n.world.yaw_and_tilt();
        let mut ge = n
            .raw
            .get("kits")
            .and_then(|k| k.get(ENGINE))
            .and_then(Json::as_object)
            .cloned()
            .unwrap_or_default();
        ge.remove("id");
        match lowers {
            "instance" => {
                let mut inst = Map::new();
                inst.insert("id".into(), json!(id));
                if !ge.contains_key("archetype") {
                    match archetype_of(n, &id) {
                        Ok(mut a) => {
                            if let Some(s) = &states {
                                a["states"] = Json::Object(s.clone());
                            }
                            inst.insert("archetype".into(), a["id"].clone());
                            out.archetypes.push(a);
                        }
                        Err(i) => {
                            out.issues.push(iss(*i));
                            // The node is left out: its bindings with it, said one by one.
                            for (b, _) in bindings_of(n) {
                                out.issues.push(iss(Issue::warning(
                                    "binding_dropped",
                                    format!("on[{b}] is not given to game.engine: this node is left out (a model node with no asset)"),
                                    "give the model node its asset, or move its bindings to a node that is placed",
                                )));
                            }
                            continue;
                        }
                    }
                }
                if states.is_some() && ge.contains_key("archetype") {
                    out.issues.push(iss(Issue::warning("states_ignored", "this node names its archetype: the states it declares are not read, the archetype's are", "declare the states on the archetype, or remove kits.game.engine.archetype so the node's own archetype carries them")));
                    out.issues
                        .extend(calc_dropped(n, NAMED_ARCHETYPE, NAMED_ARCHETYPE_FIX));
                }
                if ge.contains_key("archetype") && n.raw.get(&n.ty).is_some_and(Json::is_object) {
                    // The look the node writes (its shape, its material) is the instance's, over its archetype's: the
                    // `model` component of game.engine, merged over the archetype's (`set`); what the author wrote in
                    // `set.model` wins. The same keys as the asset of the archetype made from a node (`look_of`).
                    let look = look_of(n);
                    if !look.is_empty() {
                        give_look(&mut ge, look);
                    }
                }
                for (k, v) in ge {
                    if k != "at" && k != "yaw" {
                        inst.insert(k, v);
                    }
                }
                inst.insert("at".into(), at(n));
                if heading != 0.0 {
                    inst.insert("yaw".into(), json!(heading));
                }
                // The tilt and the scale of the node (or of its parents): the pose game.engine applies after the yaw.
                // What the author wrote in kits.game.engine (`rotation`, `scale`) is kept over them. A scale zero or
                // negative (a mirror) is refused by game.engine (transform_invalid): left out and said.
                let posed_scale = !n.world.unscaled();
                if let Some(t) = tilt {
                    inst.entry("rotation").or_insert_with(|| json!(t));
                }
                if posed_scale && n.world.scale.iter().any(|s| !s.is_finite() || *s <= 0.0) {
                    out.issues.push(iss(Issue::warning("scale_dropped", "game.engine takes a positive scale only: the scale of this node (or of its parents) is zero or negative, it is not applied", "give the node (and its parents) a positive scale")));
                } else if posed_scale {
                    inst.entry("scale").or_insert_with(|| json!(n.world.scale));
                }
                let collided = collided_by_children(n, tree, reg);
                // The pose is the look only: the solid game.engine makes keeps the entity's place and yaw, upright and
                // at its size (`Fit::model` reads model.scale only). Said only when a solid is made for sure: the
                // node's section gives one (`set.solid`, not `false`), and no collision nodes make the body (they keep
                // the whole rotation). A shape has no body without it; the body of a named archetype or of a model's
                // passport is not in the tree the lowering reads (game.engine knows it): nothing said there.
                let solid_made = inst
                    .get("set")
                    .and_then(|s| s.get("solid"))
                    .is_some_and(|s| !s.is_null() && *s != json!(false));
                if (tilt.is_some() || posed_scale) && !collided && solid_made {
                    out.issues.push(iss(Issue::warning("solid_not_posed", "the body game.engine gives this instance stays upright and at its size: only its look is tilted or scaled", "put collision nodes under the node for its body, or set kits.game.engine.set.solid to false")));
                }
                // Collision children (a node type declared `parentCollision`: core.physics's `collision`) make the
                // node's body, a free shape or a composition: game.engine's automatic solid gives way to them.
                if collided {
                    let set = inst.entry("set").or_insert_with(|| json!({}));
                    if let Some(set) = set.as_object_mut() {
                        if set.get("solid").is_some_and(|s| !s.is_null()) {
                            out.issues.push(iss(Issue::warning("solid_replaced", "this node has collision nodes under it: they are its collision, its solid is not read", "remove kits.game.engine.set.solid, or remove the collision nodes to keep the box of the solid")));
                        }
                        set.insert("solid".into(), json!({ "shape": "nodes" }));
                    }
                }
                // The points others hang on (docs/attache-sur-un-os.md), as game.engine reads them on an instance.
                if let Some(s) = n.raw.get("entity").and_then(|e| e.get("sockets")) {
                    inst.insert("sockets".into(), s.clone());
                }
                // A child of a node that has its own entity hangs under it (docs/entites-et-rendu.md, parent /
                // child: at the render by default): drawn where its parent's view is, so a crate pushed by its
                // body takes its planks along. Its own entity keeps the place the file gives it.
                if let Some(p) = holder_of(n, &holders) {
                    inst.insert("parent".into(), json!(p));
                }
                holders.insert(n.path.as_str(), id.clone());
                instances.push(Json::Object(inst));
            }
            "element" => {
                let mut inst = Map::new();
                inst.insert("id".into(), json!(id));
                // The archetype it names (its look, states and rules are the archetype's), else one made from the node
                // that holds its states, without a model.
                if ge.contains_key("archetype") {
                    if states.is_some() {
                        out.issues.push(iss(Issue::warning("states_ignored", "this node names its archetype: the states it declares are not read, the archetype's are", "declare the states on the archetype, or remove kits.game.engine.archetype so the node's own archetype carries them")));
                        out.issues
                            .extend(calc_dropped(n, NAMED_ARCHETYPE, NAMED_ARCHETYPE_FIX));
                    }
                } else {
                    let arch = format!("gfscene_{id}");
                    let states = states.clone().unwrap_or_default();
                    out.archetypes
                        .push(json!({ "id": arch, "kind": "prop", "states": states }));
                    inst.insert("archetype".into(), json!(arch));
                }
                // The rest of its section as an instance reads it (`place`: `none` keeps the place the file gives a
                // raised group, a vase on its pedestal; `tags`, `set`...); game.engine's defaults otherwise.
                for (k, v) in ge {
                    if k != "at" && k != "yaw" {
                        inst.insert(k, v);
                    }
                }
                inst.insert("at".into(), at(n));
                if heading != 0.0 {
                    inst.insert("yaw".into(), json!(heading));
                }
                // The points others hang on (docs/attache-sur-un-os.md), as game.engine reads them on an instance.
                if let Some(s) = n.raw.get("entity").and_then(|e| e.get("sockets")) {
                    inst.insert("sockets".into(), s.clone());
                }
                holders.insert(n.path.as_str(), id.clone());
                instances.push(Json::Object(inst));
            }
            "entry" if !ge.is_empty() => {
                out.issues.push(iss(Issue::warning("section_ignored", format!("an entry of game.engine is a place and a heading: its kits.\"game.engine\" section ({}) is not read", ge.keys().cloned().collect::<Vec<_>>().join(", ")), "remove the section, or make the node a model, a shape or a group (an entity)")));
                if states.is_some() {
                    out.issues.push(iss(Issue::warning("states_not_kept", "an entry or a zone of game.engine holds no states: the states of this node are not read", "put the states on a group above it, or on a model or shape node")));
                    out.issues.extend(calc_dropped(n, NOT_KEPT, NOT_KEPT_FIX));
                }
                entries.push(entry_of(n, &id, yaw));
            }
            "entry" | "zone" if states.is_some() => {
                out.issues.push(iss(Issue::warning("states_not_kept", "an entry or a zone of game.engine holds no states: the states of this node are not read", "put the states on a group above it, or on a model or shape node")));
                out.issues.extend(calc_dropped(n, NOT_KEPT, NOT_KEPT_FIX));
                if lowers == "zone" {
                    zones.push(zone_of(n, &id, ge));
                } else {
                    entries.push(entry_of(n, &id, yaw));
                }
            }
            "entry" => entries.push(entry_of(n, &id, yaw)),
            "zone" => zones.push(zone_of(n, &id, ge)),
            _ => {}
        }
        // An entity's bindings make its own script (`on: <id>`): `self` is its entity there. A zone's and an entry's
        // stay in the scene's script (they are no instance).
        let mut own = Vec::new();
        for (i, b) in bindings_of(n) {
            match rule_of(b, n, &id, tree) {
                Some(r) if kind == "instance" => own.push(r),
                Some(r) => scene_rules.push(r),
                None => out.issues.push(iss(binding_invalid(i))),
            }
        }
        if !own.is_empty() {
            out.scripts
                .push(json!({ "id": format!("gfnode_{id}"), "on": id, "rules": own }));
        }
    }
    for (i, b) in tree.on.iter().enumerate() {
        let when = b.get("when").and_then(Json::as_str).unwrap_or("");
        let cond = match when {
            "entered" => json!({ "scene": "entered" }),
            "left" => json!({ "scene": "left" }),
            "event" => json!({ "event": b.get("event").cloned().unwrap_or(Json::Null) }),
            _ => {
                out.issues.push(
                    Issue::warning(
                        "binding_invalid",
                        format!(
                            "the scene's on[{i}].when is \"{when}\", which a scene does not have"
                        ),
                        "use entered, left or event",
                    )
                    .at("", "on"),
                );
                continue;
            }
        };
        scene_rules.push(rule(cond, b, None, tree));
    }
    for (k, v) in [("entries", entries), ("instances", instances)] {
        if !v.is_empty() {
            out.content.insert(k.into(), Json::Array(v));
        }
    }
    // The trigger zones are the collection `zones` of the kit world.zones, per scene (`data.zones`).
    if !zones.is_empty() {
        let data = out.content.entry("data").or_insert_with(|| json!({}));
        if let Some(d) = data.as_object_mut() {
            let list = d.entry("zones").or_insert_with(|| json!([]));
            if let Some(l) = list.as_array_mut() {
                l.extend(zones);
            }
        }
    }
    if !scene_rules.is_empty() {
        out.scripts.push(json!({ "id": format!("gfscene_{scene}"), "on": format!("scene:{scene}"), "rules": scene_rules }));
    }
    out
}

/// Why a node that names its archetype does not carry its own derived states.
const NAMED_ARCHETYPE: &str = "this node names its archetype, whose states its instance has";
/// What to write instead (a node that names its archetype).
const NAMED_ARCHETYPE_FIX: &str = "declare the derived state on the archetype, or remove kits.game.engine.archetype so the node's own archetype carries it";
/// Why an entry or a zone does not carry derived states.
const NOT_KEPT: &str = "an entry or a zone of game.engine is no instance";
/// What to write instead (an entry or a zone).
const NOT_KEPT_FIX: &str =
    "declare the derived state on a group above it, or on a model or shape node";

/// The error for a node whose derived states computed by a formula (`derived.calc`) cannot be given to game.engine:
/// a formula is computed on the node's own instance (`self`), which `why` says the node does not get. Never a
/// silence (the state would not exist, and what reads it would read nothing); none when it declares no formula.
fn calc_dropped(n: &Node, why: &str, fix: &str) -> Option<Issue> {
    let names = crate::states::calc_states(n);
    let first = names.first()?;
    Some(
        Issue::error(
            "derived_calc_dropped",
            format!(
                "the derived state {} (derived.calc) cannot be given to game.engine: {why}",
                names.join(", ")
            ),
            fix,
        )
        .in_file(&n.file)
        .at(&n.path, &format!("entity.states.{first}")),
    )
}

/// The bindings of a node (`on`), with their index.
fn bindings_of(n: &Node) -> impl Iterator<Item = (usize, &Json)> {
    n.raw
        .get("on")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .enumerate()
}

fn binding_invalid(i: usize) -> Issue {
    Issue::warning(
        "binding_invalid",
        format!("on[{i}] cannot be given to game.engine"),
        "check its when and do (docs/ecrire-un-projet.md, the bindings)",
    )
}

/// Whether a binding aims at its node's own entity: `when: interact`, a verb or a condition `set_state` / `state`
/// that names no instance (`on`), or `self` written anywhere in it (`self.entity` in a formula, `"on": "self"`).
fn aims_at_itself(b: &Json) -> bool {
    fn names_self(v: &Json) -> bool {
        match v {
            Json::String(s) => {
                s == "self"
                    || s.match_indices("self").any(|(at, _)| {
                        let before = s[..at].chars().next_back();
                        let after = s[at + 4..].chars().next();
                        !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
                            && after == Some('.')
                    })
            }
            Json::Array(a) => a.iter().any(names_self),
            Json::Object(o) => o.values().any(names_self),
            _ => false,
        }
    }
    if b.get("when").and_then(Json::as_str) == Some("interact") {
        return true;
    }
    ["do", "if", "else"].iter().any(|k| {
        b.get(*k)
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .any(|v| {
                v.as_object().is_some_and(|o| {
                    (o.contains_key("set_state") || o.contains_key("state"))
                        && !o.contains_key("on")
                }) || names_self(v)
            })
    })
}

/// The look a node lowered as an instance writes itself (its `shape` / `model` properties), as game.engine reads it in
/// the asset of an archetype and in its `model` component: a shape node's (or another instance node type's) kind (a
/// box when its properties name none), sizes, colour and material; a model node's material (its file is not a look:
/// `archetype_of` gives it as the asset's `slot`, and game.engine reads the file of an instance from its archetype).
/// The one list of these keys.
fn look_of(n: &Node) -> Map<String, Json> {
    let props = n.raw.get(&n.ty).and_then(Json::as_object);
    let given = |k: &str| {
        props
            .and_then(|p| p.get(k))
            .filter(|v| !v.is_null())
            .cloned()
    };
    let mut look = Map::new();
    let keys: &[&str] = if n.ty == "model" {
        &["material"]
    } else {
        look.insert("shape".into(), given("shape").unwrap_or(json!("box")));
        &["size", "radius", "height", "tube", "color", "material"]
    };
    for k in keys {
        if let Some(v) = given(k) {
            look.insert((*k).to_string(), v);
        }
    }
    look
}

/// `look` laid under the `set.model` of a game.engine section: a key the author wrote there wins.
fn give_look(ge: &mut Map<String, Json>, look: Map<String, Json>) {
    let set = ge.entry("set").or_insert_with(|| json!({}));
    let Some(set) = set.as_object_mut() else {
        return;
    };
    let model = set.entry("model").or_insert_with(|| json!({}));
    if let Some(model) = model.as_object_mut() {
        for (k, v) in look {
            model.entry(k).or_insert(v);
        }
    }
}

/// Whether a visible child of `n` gives it its collision: its node type declares `parentCollision` and none of the
/// values it lists as exceptions (`{ "type": "sensor" }`) is the child's.
fn collided_by_children(n: &Node, tree: &Tree, reg: &Registry) -> bool {
    tree.nodes
        .iter()
        .filter(|c| c.parent == n.path && c.visible)
        .any(|c| {
            let Some(except) = reg
                .node_types
                .get(&c.ty)
                .and_then(|t| t.parent_collision.as_ref())
            else {
                return false;
            };
            let props = c.raw.get(&c.ty);
            !except
                .iter()
                .any(|(k, v)| props.and_then(|p| p.get(k)) == Some(v))
        })
}

/// The game.engine id of the nearest ancestor of `n` that was lowered as an instance or an element.
fn holder_of(n: &Node, holders: &std::collections::HashMap<&str, String>) -> Option<String> {
    let mut path = n.parent.as_str();
    while !path.is_empty() {
        if let Some(id) = holders.get(path) {
            return Some(id.clone());
        }
        path = path.rsplit_once('/').map_or("", |(up, _)| up);
    }
    None
}

/// An entry of game.engine: where it is and its yaw.
fn entry_of(n: &Node, id: &str, yaw: Option<f64>) -> Json {
    let mut e = Map::new();
    e.insert("id".into(), json!(id));
    e.insert("at".into(), at(n));
    if let Some(y) = yaw.filter(|y| *y != 0.0) {
        e.insert("yaw".into(), json!(y));
    }
    Json::Object(e)
}

/// An archetype made from a model or shape node that names none: its asset is the node's file (`slot`, a model node)
/// and its look (`look_of`).
fn archetype_of(n: &Node, id: &str) -> Result<Json, Box<Issue>> {
    let mut asset = Map::new();
    if n.ty == "model" {
        let Some(file) = n
            .raw
            .get("model")
            .and_then(|m| m.get("asset"))
            .and_then(Json::as_str)
            .filter(|s| !s.is_empty())
        else {
            return Err(Box::new(Issue::warning("prop_invalid", "a model node has no asset: it is left out, the rest of the scene loads", "write \"model\": { \"asset\": \"models/<file>.glb\" }, the path of the file in the project").at(&n.path, "model.asset")));
        };
        asset.insert("slot".into(), json!(file));
    }
    asset.extend(look_of(n));
    let mut a = json!({ "id": format!("gfscene_{id}"), "kind": "prop", "asset": asset });
    if n.ty == "model" {
        // A model of a scene file is drawn as authored: the origin and the units of its file (a tree, a house),
        // never centred on its box like a loose prop (player/engine/src/views/fit.rs, `native`).
        a["components"] = json!({ "model.placement": { "mode": "native" } });
    }
    Ok(a)
}

fn zone_of(n: &Node, id: &str, ge: Map<String, Json>) -> Json {
    let props = n
        .raw
        .get("trigger")
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default();
    let boxed = props.get("shape").and_then(Json::as_str) == Some("box");
    let mut z = Map::new();
    z.insert("id".into(), json!(id));
    z.insert("shape".into(), json!(if boxed { "box" } else { "sphere" }));
    z.insert("center".into(), at(n));
    if boxed {
        z.insert(
            "size".into(),
            props.get("size").cloned().unwrap_or(json!([10, 4, 10])),
        );
    } else {
        z.insert(
            "radius".into(),
            props.get("radius").cloned().unwrap_or(json!(5)),
        );
    }
    for k in ["tags", "watch"] {
        if let Some(v) = props
            .get(k)
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
        {
            z.insert(k.into(), v.clone());
        }
    }
    for (k, v) in ge {
        z.entry(k).or_insert(v);
    }
    Json::Object(z)
}

fn rule_of(b: &Json, n: &Node, id: &str, tree: &Tree) -> Option<Json> {
    let cond = match b.get("when").and_then(Json::as_str)? {
        "enter" => json!({ "event": "world.zones.entered", "match": { "zone": id } }),
        "leave" => json!({ "event": "world.zones.left", "match": { "zone": id } }),
        "interact" => json!({ "interact": id }),
        "event" => json!({ "event": b.get("event")?.as_str()? }),
        _ => return None,
    };
    Some(rule(cond, b, Some((n, id)), tree))
}

/// One game.engine rule: the condition, the verbs (their `on` paths turned into game.engine ids), `if`, `else`, `once`,
/// `contexts`: every key game.engine reads in a rule (tree.rs `BINDING_KEYS` says the others). An `if` or an `else` that
/// is not a list is given as written: game.engine refuses the rule, which would run with no guard without it.
fn rule(cond: Json, b: &Json, from: Option<(&Node, &str)>, tree: &Tree) -> Json {
    let verbs = |k: &str| -> Option<Json> {
        let v = b.get(k)?;
        Some(match v.as_array() {
            Some(list) => Json::Array(list.iter().map(|v| retarget(v, from, tree)).collect()),
            None => v.clone(),
        })
    };
    let then = verbs("do").filter(Json::is_array).unwrap_or(json!([]));
    let mut r = json!({ "when": cond, "then": then });
    for k in ["if", "else"] {
        if let Some(v) = verbs(k) {
            r[k] = v;
        }
    }
    if b.get("once") == Some(&Json::Bool(true)) {
        r["once"] = json!(true);
    }
    if let Some(c) = b.get("contexts") {
        r["contexts"] = c.clone();
    }
    r
}

/// A verb whose `on` names a node by path (`../Crate`, `Hall/Crate`) gets that node's game.engine id. On a node's own
/// binding, `set_state` and the condition `state` aim at the node's entity when they name none, and the short
/// condition `{ "state": "door", "eq": "closed" }` (docs/entites-et-rendu.md) is written as game.engine reads it.
fn retarget(verb: &Json, from: Option<(&Node, &str)>, tree: &Tree) -> Json {
    let mut v = verb.clone();
    if let (Some((_, own)), Some(o)) = (from, v.as_object_mut()) {
        if let Some(name) = o.get("state").and_then(Json::as_str).map(str::to_string) {
            let value = o.remove("eq").unwrap_or(Json::Bool(true));
            o.insert("state".into(), json!({ name: value }));
        }
        if (o.contains_key("set_state") || o.get("state").is_some_and(Json::is_object))
            && !o.contains_key("on")
        {
            o.insert("on".into(), json!(own));
        }
    }
    let from = from.map(|(n, _)| n);
    if let Some(target) = v.get("on").and_then(Json::as_str) {
        let base = from.map_or("", |n| n.path.as_str());
        // By path first, else by the node's id (its own, or the one game.engine gets).
        let by_path = resolve(base, target).and_then(|p| tree.nodes.iter().find(|n| n.path == p));
        if let Some(n) = by_path.or_else(|| {
            tree.nodes
                .iter()
                .find(|n| n.id.as_deref() == Some(target) || id_of(n) == target)
        }) {
            v["on"] = json!(id_of(n));
        }
    }
    v
}
