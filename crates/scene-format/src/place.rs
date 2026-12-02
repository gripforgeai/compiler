//! What a scene asks of the kits when it is entered, decided once for both ways of posing it
//! (docs/design/build-gripforge.md): the dev.builder kit at run time (the « not built » mode of development) and the
//! Rust code the build (gripforge-build, crate::code) writes ahead of time (the built game). One source, so both give the same scene.
//!
//! - the light and camera nodes: what core.light and core.camera receive ([`light_params`], [`camera_look`],
//!   [`camera_params`]);
//! - the kits' sections: which are written ([`wanted`]), the element and its complete properties ([`resolve_section`]),
//!   the order of the kits ([`ordered`]) and the `spec` of `create` ([`element_spec`]);
//! - what a scene asks and no kit will do: a node whose type no installed kit places ([`placer_of`], [`not_placed`]:
//!   `light_not_placed`, `camera_not_placed`, `sound_not_placed`, `hud_not_placed`), a section no kit reads
//!   ([`unread`]: `section_not_read`). dev.builder says them when it reads the project, the build says them in its
//!   check (gripforge-build `--check`): the same codes, levels and messages, from these functions only.
//!
//! Moved here from kits/dev_builder/logic (place.rs, sections.rs) unchanged in behaviour.

use crate::code::Options;
use crate::issue::Issue;
use crate::math::rotate;
use crate::registry::{At, Element, Registry};
use crate::tree::{check_section, Node, Tree};
use serde_json::{json, Map, Value as Json};

/// The node's -Z axis in the scene (where a light shines and a camera looks).
pub fn forward(n: &Node) -> [f64; 3] {
    rotate(n.world.rotation, [0.0, 0.0, -1.0])
}

/// The params core.light reads for a light node, in its units (only what the node writes, plus the defaults of the
/// node type for range and angle): what a kind does not carry is not given (core.light refuses it). `(kind, params)`.
pub fn light_params(n: &Node) -> (String, Json) {
    let empty = Map::new();
    let p = n
        .raw
        .get("light")
        .and_then(Json::as_object)
        .unwrap_or(&empty);
    let kind = p
        .get("kind")
        .and_then(Json::as_str)
        .unwrap_or("point")
        .to_string();
    let mut out = Map::new();
    for k in ["color", "intensity", "shadows"] {
        if let Some(v) = p.get(k).filter(|v| !v.is_null()) {
            out.insert(k.into(), v.clone());
        }
    }
    let at = json!(n.world.position);
    let toward = json!(forward(n));
    let range = p.get("range").cloned().unwrap_or(json!(20));
    match kind.as_str() {
        "directional" => {
            out.insert("direction".into(), toward);
        }
        "spot" => {
            out.insert("position".into(), at);
            out.insert("direction".into(), toward);
            out.insert("range".into(), range);
            out.insert("outer".into(), p.get("angle").cloned().unwrap_or(json!(45)));
        }
        _ => {
            out.insert("position".into(), at);
            out.insert("range".into(), range);
        }
    }
    (kind, Json::Object(out))
}

/// Where a camera node is and the point it looks at, `ahead` metres along its -Z axis (dev.builder's `lookAhead`).
pub fn camera_look(n: &Node, ahead: f64) -> ([f64; 3], [f64; 3]) {
    let (at, f) = (n.world.position, forward(n));
    (
        at,
        [
            at[0] + f[0] * ahead,
            at[1] + f[1] * ahead,
            at[2] + f[2] * ahead,
        ],
    )
}

/// The field of view of a camera node (60 when not written) and whether it is the one that draws (`current`).
pub fn camera_params(n: &Node) -> (Json, bool) {
    let p = n.raw.get("camera");
    let fov = p.and_then(|p| p.get("fov")).cloned().unwrap_or(json!(60));
    let current = p.and_then(|p| p.get("current")) == Some(&Json::Bool(true));
    (fov, current)
}

/// The last segment of a node's path: its name in the engine's tree.
pub fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// One section written in a scene: where, which kit, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    /// The node's path; empty for a section of the scene itself.
    pub node: String,
    /// The node's type; empty for the scene.
    pub ty: String,
    /// The project path of the file it was written in.
    pub file: String,
    /// On the scene or on a node.
    pub at: At,
    /// The kit's id.
    pub kit: String,
    /// The section as written.
    pub written: Json,
}

/// The sections of a resolved scene (its own `kits`, then every shown node's, parents first), as written; `file` is
/// the scene's file (the project path its own sections carry in their issues).
pub fn wanted(tree: &Tree, file: &str) -> Vec<Wanted> {
    let mut out: Vec<Wanted> = tree
        .kits
        .iter()
        .map(|(kit, w)| Wanted {
            node: String::new(),
            ty: String::new(),
            file: file.to_string(),
            at: At::Scene,
            kit: kit.clone(),
            written: w.clone(),
        })
        .collect();
    for n in tree.nodes.iter().filter(|n| n.visible) {
        for (kit, w) in n
            .raw
            .get("kits")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            out.push(Wanted {
                node: n.path.clone(),
                ty: n.ty.clone(),
                file: n.file.clone(),
                at: At::Node,
                kit: kit.clone(),
                written: w.clone(),
            });
        }
    }
    out
}

/// The element a section stands for and its properties (defaults of the declaration, then what is written and fits),
/// with the issues of the check; `None` when the kit exposes nothing there.
pub fn resolve_section(reg: &Registry, w: &Wanted) -> Option<(Element, Json, Vec<Issue>)> {
    let (issues, dropped, bad) = check_section(reg, &w.kit, &w.written, &w.ty, w.at);
    let issues: Vec<Issue> = issues
        .into_iter()
        .map(|i| {
            let field = i.field.clone();
            i.in_file(&w.file).at(&w.node, &field)
        })
        .collect();
    let written = w.written.as_object().filter(|_| !dropped)?;
    let el = reg.sections.get(&w.kit)?.pick(w.at, written).ok()?.clone();
    let mut props = Map::new();
    for (k, f) in &el.props {
        let v = written
            .get(k)
            .filter(|_| !bad.contains(k))
            .filter(|v| !v.is_null())
            .unwrap_or(&f.default);
        props.insert(k.clone(), v.clone());
    }
    Some((el, Json::Object(props), issues))
}

/// The kits in the order their elements are made: a kit after those its elements name in `after` (a scenery after its
/// terrain), else in the order of the file.
pub fn ordered(reg: &Registry, kits: &[String]) -> Vec<String> {
    let after = |k: &str| -> Vec<String> {
        reg.sections
            .get(k)
            .into_iter()
            .flat_map(|s| s.elements.iter().flat_map(|e| e.after.clone()))
            .filter(|a| kits.contains(a))
            .collect()
    };
    let mut out: Vec<String> = Vec::new();
    let mut left: Vec<String> = kits.to_vec();
    while !left.is_empty() {
        let i = left
            .iter()
            .position(|k| after(k).iter().all(|a| out.contains(a) || a == k))
            .unwrap_or(0); // a loop of `after`: the file's order breaks it
        out.push(left.remove(i));
    }
    out
}

/// The kits of `all` in the order of their first section.
pub fn kits_of(all: &[Wanted]) -> Vec<String> {
    let mut kits: Vec<String> = Vec::new();
    for w in all {
        if !kits.contains(&w.kit) {
            kits.push(w.kit.clone());
        }
    }
    kits
}

/// The file of a `model` node, else none.
fn asset_of(n: &Node) -> Option<String> {
    n.raw
        .get("model")
        .and_then(|m| m.get("asset"))
        .and_then(Json::as_str)
        .map(str::to_string)
}

/// The archetype a node's `game.engine` section names, else none.
fn archetype_of(n: &Node) -> Option<String> {
    n.raw
        .get("kits")
        .and_then(|k| k.get("game.engine"))
        .and_then(|g| g.get("archetype"))
        .and_then(Json::as_str)
        .map(str::to_string)
}

/// What a kit needs to give one rule to a whole kind of element, for a node and its parent node: the keys
/// [`element_spec`] adds (`type`, `asset`, `archetype`, `entity`, `parentNode`, `parentType`, `parentEntity`,
/// `parentAsset`, `parentArchetype`). One place for both the builder (`element_spec`) and the code a scene is
/// written as (`code.rs`, through the accessors' `Spec`), so the two give a kit the same thing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeKind {
    /// The node's type.
    pub ty: String,
    /// The file of a `model`, else none.
    pub asset: Option<String>,
    /// The archetype its `game.engine` section names, else none.
    pub archetype: Option<String>,
    /// The identifier game.engine receives for it (`lower::id_of`), whether game.engine is there or not.
    pub entity: String,
    /// Its parent node's path, empty at the root.
    pub parent_node: String,
    /// The parent node's type, none at the root.
    pub parent_type: Option<String>,
    /// The parent node's game.engine instance identifier, none at the root.
    pub parent_entity: Option<String>,
    /// The parent node's model file, else none.
    pub parent_asset: Option<String>,
    /// The parent node's archetype, else none.
    pub parent_archetype: Option<String>,
}

/// The [`NodeKind`] of `n`, whose parent node is `parent_node` (none at the root).
pub fn node_kind(n: &Node, parent_node: Option<&Node>) -> NodeKind {
    NodeKind {
        ty: n.ty.clone(),
        asset: asset_of(n),
        archetype: archetype_of(n),
        entity: crate::lower::id_of(n),
        parent_node: n.parent.clone(),
        parent_type: parent_node.map(|p| p.ty.clone()),
        parent_entity: parent_node.map(crate::lower::id_of),
        parent_asset: parent_node.and_then(asset_of),
        parent_archetype: parent_node.and_then(archetype_of),
    }
}

/// What a kit receives to make an element (`create(spec)`): the element, where it is, its properties, the node's
/// resolved transform and the engine node to make it under (`parent`: `null` for the scene's root or an element of
/// the scene). For a node, also what a kit needs to give one rule to a whole kind of element (a physics or an
/// animation declared once for every door): `type` (the node's type), `asset` (the file of a `model`, else null),
/// `archetype` (the archetype its `game.engine` section names, else null) and `entity` (the identifier game.engine
/// receives for it, `lower::id_of`, whether game.engine is there or not), and of its parent node (`parentNode`, its
/// path, empty at the root; `parentType`; `parentEntity`, its game.engine instance identifier; `parentAsset`,
/// `parentArchetype`): a collision or an animation
/// node acts on its parent (a model, a shape, a group). Additive: a kit that reads none of them is not changed.
pub fn element_spec(
    scene: &str,
    w: &Wanted,
    el: &Element,
    props: &Json,
    node: Option<&Node>,
    parent_node: Option<&Node>,
    parent: Json,
) -> Json {
    let transform = node.map_or(Json::Null, |n| {
        json!({ "position": n.world.position, "rotation": n.world.rotation, "scale": n.world.scale })
    });
    let id = node.and_then(|n| n.id.clone());
    let mut spec = json!({ "element": el.name, "scene": scene, "node": w.node, "id": id, "props": props,
        "transform": transform, "parent": parent });
    if let Some(n) = node {
        let k = node_kind(n, parent_node);
        spec["type"] = json!(k.ty);
        spec["asset"] = json!(k.asset);
        spec["archetype"] = json!(k.archetype);
        spec["entity"] = json!(k.entity);
        spec["parentNode"] = json!(k.parent_node);
        spec["parentType"] = json!(k.parent_type);
        spec["parentEntity"] = json!(k.parent_entity);
        spec["parentAsset"] = json!(k.parent_asset);
        spec["parentArchetype"] = json!(k.parent_archetype);
    }
    spec
}

/// The kit that places the light nodes of a scene (dev.builder at run time, the built code ahead of time).
pub const LIGHT_KIT: &str = "core.light";
/// The kit that places the camera nodes of a scene.
pub const CAMERA_KIT: &str = "core.camera";

/// The node types dev.builder hands to another kit to be placed, and that kit: `Some(Some(kit))`, `Some(None)` when no
/// kit places that type yet (the node is read and shown), `None` for a type dev.builder does not hand over.
pub fn placer_of(ty: &str) -> Option<Option<&'static str>> {
    match ty {
        "light" => Some(Some(LIGHT_KIT)),
        "camera" => Some(Some(CAMERA_KIT)),
        "sound" | "hud" => Some(None),
        _ => None,
    }
}

/// The nodes of a resolved scene that will only be read and shown, never placed (a warning each, at the node): no kit
/// places their type yet (`sound_not_placed`, `hud_not_placed`), dev.builder's config turns their placing off, or the kit
/// that places them is not installed (`light_not_placed`, `camera_not_placed`). `installed`: the kits the project installs
/// and enables (`expand::installed_of`); `opt`: dev.builder's config ([`Options::of`]). The one rule: dev.builder calls it
/// when it reads the project, gripforge-build in its check.
pub fn not_placed(
    tree: &Tree,
    installed: &[(String, Option<String>)],
    opt: &Options,
) -> Vec<Issue> {
    let has = |kit: &str| installed.iter().any(|(k, _)| k == kit);
    let mut out = Vec::new();
    for n in tree.nodes.iter().filter(|n| n.visible) {
        let Some(kit) = placer_of(&n.ty) else {
            continue;
        };
        let off = match kit {
            Some(LIGHT_KIT) => !opt.lights,
            Some(_) => !opt.cameras,
            None => false,
        };
        if let Some(i) = not_placed_one(&n.ty, kit, off, has) {
            out.push(i.in_file(&n.file).at(&n.path, ""));
        }
    }
    out
}

/// Why a node of a type dev.builder hands over will only be read and shown, if it will.
fn not_placed_one(
    ty: &str,
    kit: Option<&'static str>,
    off: bool,
    has: impl Fn(&str) -> bool,
) -> Option<Issue> {
    match kit {
        None => Some(Issue::warning(
            if ty == "sound" {
                "sound_not_placed"
            } else {
                "hud_not_placed"
            },
            format!("no kit places {ty} nodes yet: the node is read and shown (dev.builder.tree), not played"),
            "keep it: it will be placed when the kit that owns this type is installed",
        )),
        Some(_) if off => Some(Issue::warning(
            if ty == "light" {
                "light_not_placed"
            } else {
                "camera_not_placed"
            },
            format!("the config of dev.builder turns the placing of {ty} nodes off: the node is only read"),
            format!("set dev.builder's config {ty}s to true, or remove the node"),
        )),
        Some(k) if !has(k) => Some(Issue::warning(
            if ty == "light" {
                "light_not_placed"
            } else {
                "camera_not_placed"
            },
            format!("{k} is not installed: this {ty} node is read and shown, not placed"),
            format!("install {k} in the project (installed list)"),
        )),
        Some(_) => None,
    }
}

/// The sections of a resolved scene that no kit reads (a warning each, `section_not_read`): their kit is not among
/// those that expose elements to scenes (`reg.sections`: at run time the kits that exposed to dev.builder, in a build
/// the installed kits' kit.api.json), because it is not installed or exposes none. `reader`: the kit that reads the
/// project (its own sections are not handed over); game.engine reads its own from the lowering. The one rule:
/// dev.builder calls it when its problems are asked, gripforge-build in its check.
pub fn unread(reg: &Registry, tree: &Tree, file: &str, reader: &str) -> Vec<Issue> {
    wanted(tree, file)
        .into_iter()
        .filter(|w| w.kit != "game.engine" && w.kit != reader && !reg.sections.contains_key(&w.kit))
        .map(|w| {
            Issue::warning(
                "section_not_read",
                format!("no element of {} is exposed to scenes (the kit is not installed, or exposes none): the section is kept, the kit keeps its defaults", w.kit),
                format!("install {} (a kit that exposes elements for scene), or remove the section", w.kit),
            )
            .in_file(&w.file)
            .at(&w.node, &format!("kits.{}", w.kit))
        })
        .collect()
}
