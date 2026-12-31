# Changes

## [Unreleased]

- **The rule of what a project may read is the format's** (`gripforge-scene-format`, `reach`): any reader of a disk can call it
  instead of writing its own (the native player of the kits repository). `gripforge-build` answers the same, but for one case: the
  `package.json` of a folder given by `--root` (next line).
- **The `package.json` of a project is read only when it is a file of the project.** One that is a link out of the folder
  was followed to place a root alias (`#tests/…`): it is refused like the other paths (`path_refused`, with the path as written). A
  link that stays in the project is read. The same holds for a folder given by `--root`, however that folder is
  reached. A `package.json` above the project and out of these folders is read as before.
- **`--check` says what an export would refuse**: a model, an image, a sound or the folder of an interface named out of the project,
  behind a link or with a name some system does not take is a warning of the check and of the build (`path_refused`, the field and the
  path as written), by the judgement of the export itself. `--root` changes nothing to it: an export has no such option.
- **`gripforge-build export --target server-linux-x86_64`**: the game alone, checked and packed for the target `server`, for a machine that
  has the player and the kits of the SDK and plays it without a window. `--target web,server-linux-x86_64` writes both archives or
  none, a full disk included; `--check` reads both. The archive for `web` does not change. A game with its own Rust answers `target_not_ready`.
  Each export for a server warns that its rules and data are in the players' archive too (`server_rules_in_client`).
- **A published game never holds the work of its author.** The idea, plan and chat an editor keeps in `data.studio`, the
  mark and notes of its rules (`data.scripts[].rune`, `.meta`) went into the `game.json` of an export, and `meta` too into the one of a
  build. One list says what is private (`crates/scene-format/src/private.rs`), read by the packing, the export and `--check`, which refuses an
  archive that holds some (`private_in_export`; an archive exported before may be refused: export it again). The project is
  not changed. `export --json` answers the places left out (`leftOut`), never a value.
- **An archive without a file its page loads is refused.** What the scripts of the page name (`./chunk.mjs`, given to `import` or to
  a function), the modules of the kits, of the player and the models must be there: `--check` answers `needed_file_missing`,
  and the export writes nothing (`sdk_incomplete`), since only another SDK can bring the file. An archive made with an SDK whose page
  names a file that is not beside it, accepted before, is refused: export it again.

## [0.2.0]

- **`gripforge-build export`: a project becomes a playable archive, nothing compiled** (`src/export/`). Target `web`: the
  kits, the page and the player already built in an SDK (`--sdk`), the game's data and the files they name, in one zip
  `gripforge.export/1` whose `export.json` gives the size and SHA-256 of every file. Same project, same SDK: same bytes.
  Every address in it is relative. Refused, nothing written: a missing file, a Git LFS pointer, a link, a path out of the
  project, a kit at another version than the SDK's, a game with its own Rust whose compiled module is not given
  (`--game-module`) or is not of its sources. The desktop and server targets answer `target_not_ready`.
- **`gripforge-build export --check <file.zip>`**: is an archive whole? A check of integrity, not of origin: it is not enough to
  publish an archive, and its answer says so. Only the exact form an export writes is read (no extra field, comment, nor byte
  outside the directory: what makes two programs see two contents in one zip), the files one at a time. `--sdk <dir>` compares the
  page, the player and the kits with an SDK and names the files that differ.
- **`check-compiled --module <dir>`** writes the receipt of an accepted game beside its module (`compiled-check.json`), and `export` takes
  no module without it (`game_main_unchecked`). Each `--target-dir` has to prove the game. A relative `--sdk` is written whole in the crate.
- The builds for a shared memory are out of an export, `--shared-memory` takes them. The posing options of `dev.builder` go to the
  poser of the exported game.

- **No secret in project.gripforge, recommended** (module-kits docs/design/sides.md § 3.3, step 9; decision of
  Damien of 09/12: recommended, never forbidden). A kit marks a key of its `configSchema` secret with `"x-secret": true` (name to be validated);
  such a key should hold only a reference, `{ "env": "<VARIABLE>" }` (one key, a name in `[A-Z_][A-Z0-9_]*`), that the
  server reads at launch. Anything else is the new warning `config_secret_inline` of the common validator
  (`crates/scene-format/src/secret.rs`, called by `registry::check_config`), never promoted (`core::LENIENT`):
  `--check`, `--resolve` and the build say it and go on (the game is written, the value in it); the message names the
  kit, the key and the advised variable (`GF_<KIT>_<KEY>`), never the
  value (`--resolve` still answers the project as read, the user's own file). A key is secret at any depth the schema
  can say it: `properties`, `additionalProperties`, `items`, a branch of `oneOf` / `anyOf` / `allOf`, a `$ref` to
  `$defs` (beside the `$ref` and along a chain of them), `patternProperties` (every key under every pattern, prudent);
  one secret branch makes the whole key secret; each pair (schema node, value) is walked once, `x-secret` read first,
  so a branching `$ref` loop ends at once. A kit with no secret is not walked; a value deeper than 64 levels in the
  config of a kit with one is the warning `config_secret_unchecked` (never promoted either). A secret key is no longer said `config_invalid` (its type is not the question). The reference reader of the
  kits repository runs the same function (pin to raise there, its twin).

- **A tilted or scaled instance keeps its whole transform** (change of the project FORMAT, decided by Damien 09/12; the
  post `engine-decor` of game.engine's demo in the kits repository, red since 22/11). The lowering
  (`crates/scene-format/src/lower.rs`) gave a model or shape node whose rotation is not around Y alone no yaw, no
  tilt and no scale (`rotation_dropped`, `scale_dropped`), when game.engine reads them on an instance
  (`instance_transform`: `yaw`, `rotation [x, y, z]` in degrees, `scale`). Now:
  - `yaw` and `rotation` come from one function, `math::Transform::yaw_and_tilt`: the yaw is the heading of the node
    (the angle around Y as before when the rotation is around Y only, else the Y of the Euler angles, applied Y, X, Z
    like game.engine), the tilt `[x, 0, z]` is what is left, given only when there is one, rounded (`math::snap_deg`: no
    float noise such as `-7.95e-16`); an element gets the yaw too;
  - `scale` is `[x, y, z]` of the node (and its parents), only when it is not 1; a scale zero or negative, which
    game.engine refuses, is left out and said (`scale_dropped`);
  - a `rotation` or a `scale` written in the node's `kits.game.engine` section is kept over them;
  - **new warning `solid_not_posed`**: the pose is the look only, the solid game.engine makes stays upright and at its
    size; said for a tilted or scaled instance only when a solid is made for sure (its section gives one, `set.solid`
    not `false`) and no collision nodes make its body. A shape without it has no body; the body of a named archetype
    or of a model's passport is not seen by the lowering (game.engine knows it): nothing said there.
    **Never promoted**, even by the strict build (`core::LENIENT`, decision of Damien 10/12, option B): a warning only.
  - `rotation_dropped` is no longer said for an instance; a tilted entry, which keeps a yaw only, still says it.
  - `math::to_euler_deg` handles the gimbal lock (pitch of ±90°: roll 0, the yaw takes the rest) and reads the pitch
    by `atan2` of the column (`asin` lost ~1e-6° near ±90°); it gave a wrong yaw and roll there (the editor's
    write-back, `ops.rs`, and a quaternion read in a file, `tree.rs`, use it too).
  - **Known defect, fixed in the player**: a child instance hung under a parent instance (`parent`) that is tilted or
    scaled gets that pose twice at the render: its world transform already holds it, and the player's `hang.rs`
    removed only the parent's place and yaw (a parent scaled 2, a child at 1 m: drawn at 4 m, scaled 4). No project
    of the kits repository has such a parent today. Fixed in the player by gripforgeai/module-kits#2837
    (`ReflectParent.pose`: the parent's base pose taken out of the rest).
  - **What changes for a project already built**: a node turned around Y only, unscaled, lowers byte for byte the
    same; a tilted or scaled instance is drawn tilted and scaled. The strict build no longer refuses it: its upright solid is
    said by a warning (`solid_not_posed`, never promoted), where `rotation_dropped` was promoted. The kits repository
    raises its pin (twin PR).

- **The files a project names stay in its folder** (`src/reach.rs`, the one check of a path a project gives). An include,
  a scene file, a root alias, a kit the project brings or the id of an asset HUD that leads out of it, by `..`, an absolute
  path or a link, is refused (`path_refused`) before it is read, without a word of the file. A link is followed before the
  `..` after it, as the system does. A `.build/` with links to elsewhere is not written through, a GLB behind such a link
  is not sent by `--compress-textures`.
  - **What changes for a caller**: a project that includes a file above its folder (`../`, `#tests/…`: the demos of a
    repository) needs the new option `--root <dir>` (repeatable), given by who runs the compiler.

- **What rustc read is checked after the compilation**: `gripforge-build check-compiled` (`src/compiled.rs`) reads the
  lists rustc writes beside each crate (`.d`) and refuses the compiled game when a file out of the project, the kits and
  the dependencies is in one, or a variable of the machine (`env!`). This is the barrier for the Rust of a project. It does
  not see what a build script or a procedural macro reads by itself: a kit the project brings is code, said by a warning,
  an error with `--kits-path`. It is run by who runs cargo: a build alone does not prove what will be compiled. `--target-dir` is
  asked, out of the project; it is accepted only with the compiled module its list names.
  - Before the compilation, the build still says what it can read in `sources` (`include!`, `include_str!`, `env!`, the
    assembler: `source_outside`, `source_environment`): a help to who writes the game, that a macro can get around. It
    splits the Rust with the lexer of rustc itself (`ra-ap-rustc_lexer`, the version of rustc 1.99.0). `env` and `include`
    stay free as names; a path of `include_str!` does not climb with `..`.
  - The generated crate has no build script (`build = false`) nor any target found by its place; a file in its folder that
    neither a build nor cargo writes there is refused (`crate_file_foreign`), never removed.

- **A key written twice in one object is refused** (`key_duplicate`; a warning with `--lenient`), in the project, a file it
  includes or a scene file: the last value won without a word. The validator of the format in the kits repository
  (`project-schema --validate`) already says it.

- **What a project names is written as a text, never as code** (`crates/scene-format/src/emit.rs`, the one place where an
  id, a name, a version or a path of a project becomes Rust or TOML). With `--lenient`, an id of project that is not
  valid went as it was into the `Cargo.toml` of the game: a line end in it could add a dependency. The names of scenes,
  nodes and kits had the same door in the comments of the generated Rust. A valid project gives the same files, byte for byte.

- **The asset themes of core.webui are found like a slot's asset** (module-kits#2728, decision of Damien 02/12: two
  embedded themes, the others as asset HUD): `themePreset: "<id>@<range>"` and each entry of `themes` of core.webui's
  config that names an asset without `file` get the project's folder of that asset (`.build/hud/<id>/`, then `hud/<id>/`
  beside the declaring file), written in `themes` as `{ asset, file }` (`file` relative to `game.json`; listed in
  `artifacts.ownHud` with the key `theme:<id>`). The same reading as dev.builder (`themeSlotsOf`, `projectHudFiles` of
  `kits/dev_builder/present/web/dev-hud.mjs`): `src/hud.rs` `theme_slots_of`, `own_hud_files`. Nothing changes for a
  project without asset themes.

- **A built game says `prod` to its debugger** (decision of Damien 06/12; twin of module-kits#2687, where
  `debug.inspector` reads `access.env` of its own config, `dev` | `prod`, absent: `dev`): the `game.json` of a build
  (`core::pack`, beside the development kits left out) has `access.env = "prod"` in the config of `debug.inspector`
  when the project installs it (`core::DEBUG_KIT`), always rewritten, even over a `dev` the project wrote, the rest of
  the config kept; nothing is added to a project without the kit. `project.gripforge` is never written; `--dev`,
  `--check` and `--resolve` write no `game.json`, and `crates/scene-format` (`pack_with`, what the development mode of
  the kits repository calls) is untouched: no pin to raise there. **What changes for a project already built**: its
  next build closes the debugger of the built game once the kits read the setting; the development mode opens it as
  before.

- **One code for a section no kit reads: `section_not_read`** (decision of Damien 02/12, option A). The validator
  (`project::validate_project`) says it through `place::unread`, the rule dev.builder calls. The kits that expose are
  the installed ones.
  - **Retired: `section_not_installed`.** A section of a kit the project does not install is `section_not_read`, at
    the same place (file, node, `kits.<kit>`). Its fix says to install the kit or remove the section.
  - A section of an installed kit that exposes no element to scenes is said too (before: only by dev.builder).
  - A section on a hidden node is no longer said: dev.builder does not read it either.
  - `gripforge-build --check` says it once (from the validator), promoted like the other warnings.

- **`gripforge-build --check` says what dev.builder says when it reads a project** (decision of Damien 02/12: no gap
  between the compiler and dev.builder).
  - The rules dev.builder kept in its own code move into `crates/scene-format/src/place.rs`. Both readers call them.
    module-kits drops its copy (the twin PR).
  - `place::not_placed` says `light_not_placed`, `camera_not_placed`, `sound_not_placed` and `hud_not_placed`: a node
    that is only read and shown. The kit that places its type is not installed, dev.builder's config turns its placing
    off, or no kit places that type yet. With it: `placer_of`, `LIGHT_KIT`, `CAMERA_KIT`.
  - `place::unread` says `section_not_read`: a section whose kit exposes no element to scenes. In a build, these are
    the installed kits' kit.api.json.
  - Same code, level, message and place as dev.builder.
  - The check reads the scenes with the node types and sections of the kits the project **installs**, as dev.builder
    does. A node of a type only an absent kit declares (a `collision` without `core.physics`) is `node_type_unknown`.
    `--resolve` keeps the whole catalog, for the parity of the resolution.
  - The generated code poses nothing through a kit installed with `enabled: false`, as dev.builder
    (`expand::installed_of`). It posed them before.
  - module-kits runs dev.builder on each of its projects and fails when one of its diagnostics is missing from
    `--check` (`kits/dev_builder/tests/diagnostics.rs`).

  **What changes for a project already written**:
  - `light_not_placed`, `camera_not_placed` and `section_not_read` are promoted like the other warnings. The first two
    leave `core::LENIENT`.
  - A light node without `core.light`, a camera node without `core.camera`, or a section of a kit that is not installed
    now fails `--check` and the build. Install the kit or remove the node. `--lenient` keeps them warnings.
  - `sound_not_placed` and `hud_not_placed` stay warnings (`LENIENT`): no kit places these types yet.

- **`gripforge-build` checks the kits the project installs against what they need, with the function of the start**
  (decision of Damien 29/11, module-kits lot 11): `--check` and the build call `kits::check_required`
  (`crates/scene-format/src/kits.rs`), the one copy the gateways, the page's wasm and dev.builder call when a game
  starts, on the `installed` of the project resolved and the `kit.api.json` the build already reads. A lack is the
  error `kit_required`, the message of the gateways word for word (the kit, what it lacks, the target), field
  `installed`; nothing is written. New option **`--target <target>`** (repeatable; `targets` of the op `check` of the
  core): without it, the targets a build makes, `bevy-web` and `bevy` (`core::DEFAULT_TARGETS`), said on the line of
  the result and in the `check` step of the report; `server` for a game played as the server of its match. No new
  rule: a call. **What changes for a project already written**: a project that misses a kit its kits need for Bevy
  (game.engine without `core.scene` or `core.render`) now fails `--check` and the build, as it already failed at the
  start; add the kit to `installed`. The example room installs `core.scene` and `core.render` (their `kit.api.json`
  and accessors copied from module-kits `merge/lot11`, game.engine's card names `core.render` as module-kits does).

- **`kit_required` judges for the target of the moment, `server` included** (decision of Damien 29/11, option B,
  module-kits lot 11): `kits::SERVER_TARGET` (`"server"`) names a game played as the server of its match, the same
  `project.gripforge` as the client run without a window (the native player's `--serve`). A dependency limited to
  other targets does not hold there: game.engine without `core.scene` and `core.render` (targets `bevy`, `bevy-web`)
  starts as a server and is refused on Bevy. A kit may name `server` in the `targets` of a dependency only a server
  needs. Nothing else changes in `check_required`; the readers that play a server pass the target (module-kits).
- **The author of a project writes `installed` only** (decision of Damien 29/11, D1, module-kits lot 11): a project, its
  scenes, the projects it includes and the templates no longer write `requires`. What a kit needs stays in ITS
  `kit.api.json` (`requires`, `dependencies`), checked by `kit_required` (`crates/scene-format/src/kits.rs`), the one
  check. An old `requires` is read without error, with the warning `requires_unused` (one per file, never promoted by
  the strict build) and dropped by the resolution; it refuses no scene and installs nothing. Gone with it:
  `kit_required_missing`, `kit_version_mismatch`, `requires_invalid` and `section_not_required`; a section of a kit the
  project does not install warns `section_not_installed` (promoted by the strict build). **Breaking** for the readers of
  the crate: `Tree::requires`, `requires::{Require, read, check}` are removed.
- **`gripforge-build --version` says `dev`** unless built from a tag `vX.Y.Z` (D2): `release.yml` gives the version in
  `GRIPFORGE_RELEASE_VERSION` (also the op `version` and `build.compiler` of a built game). A kit may declare the minimum
  compiler it was published for (`compiler` of its `kit.api.json`, `">=0.2.0"`): absent or `"*"` (a kit in
  development) takes any compiler, `dev` included; written, it refuses `dev` and an older release (`kit_compiler`,
  `kits::check_compiler`, run by `--check` and the build).
- **A node may declare a derived state computed by a formula, on its own entity** (decision of Damien, 29/11, lot 10,
  found writing the template third-person-lockon): `entity.states.<name>: { "derived": { "calc": "<formula>" } }` on a
  scene node goes to game.engine as written, on the archetype of the node's own instance (`gfscene_<id>`), where game.engine
  compiles it like any derived state of an archetype (docs/regles-calculees.md of module-kits): `self.<state>` (or a bare
  name) reads the node's states, `self.entity` its entity, `<id>.<state>` another instance, `var.<path>` a variable. The
  format already read it (`states::DERIVED_SOURCES`); what changes:
  - never a silence: a formula left out is an **error**, `derived_calc_invalid` (the validator: an empty formula, a
    `default` or `values` beside it), and a node whose formula cannot reach game.engine because it gets no instance of
    its own is an **error**, `derived_calc_dropped` (the lowering: a hidden node, a node a kit places, a node that names
    its archetype, an entry, a zone), with its fix; the warnings of the other states stay (`state_invalid`,
    `states_ignored`, `states_not_kept`);
  - `states::is_calc`, `states::calc_states` (the formulas a node declares); `Engine.vars` stays the variables of
    `derived.var` / `derived.expr`: what a formula reads is game.engine's to list, and dev.builder re-poses the reflection
    on `game.engine.state.derived` (module-kits, the twin PR).

- **A node that game.engine must know becomes its entity, with its look and its own script; what cannot be given to
  game.engine is said** (decision of Damien, 29/11, after module-kits lot 9: three rules of game.engine were left out in
  silence that night; `crates/scene-format/src/lower.rs`, which dev.builder and game.engine call too):
  - a node with no instance of its own (a group, a light...) that carries a `kits."game.engine"` section (an archetype,
    tags, an id, a place) is an entity, as one that declares `entity.states` already was: an instance of the archetype
    it names, else of `gfscene_<id>` (its states, no model); the rest of its section is read as an instance's (`place`,
    `tags`, `set`...), where only `place` was;
  - a shape node that names its archetype gives the instance the look it writes (its `shape` properties: kind, a box
    when it names none, sizes, colour, material; a model node its `material`): game.engine's `model` component in
    `set.model`, over the archetype's; a key the author wrote in `set.model` wins; a node that writes no look keeps its
    archetype's. A model node's file stays its archetype's (game.engine reads an instance's file from its archetype);
  - the bindings (`on`) of an entity make its own script, `gfnode_<id>` with `on: <id>`, where `self` is its entity (they
    were in the scene's script, `on: scene:<id>`, where game.engine refuses `self`); the bindings of a zone, of an
    entry, of a node without an entity and the scene's own stay in `gfscene_<scene>`, which comes after the entities'
    scripts;
  - new warnings, never a silence: `binding_dropped` (a hidden node's bindings, before left out with the node),
    `binding_needs_entity` (a binding of a node without an entity that aims at it: `self`, `interact`, `set_state` or
    `state` without `on`; it is still given, game.engine says why it refuses it), `section_ignored` (the
    `kits."game.engine"` section of an entry, or of a node a kit places), `states_not_kept` also for a node a kit places
    (it has no entity of game.engine: its states are not read), `binding_dropped` also for the bindings of a model node
    left out for want of an asset. The bindings of a node without an entity (a group, a light, a node a kit places) are
    given to the scene's script, where they were left out;
  - the look of a node has one list of keys (`look_of`): the asset of the archetype made from a node is its file (`slot`)
    and that look, the same keys `set.model` receives when the node names its archetype.

  **What changes for a game already written** (to read before updating):
  - **the order of the rules**: every entity's script (`gfnode_<id>`) comes before the scene's (`gfscene_<scene>`), so
    the rules of the zones, of the entries, of the nodes without an entity and of the scene itself now run **after**
    those of the entities on the same event (they ran in the order of the nodes, all in one script). A game whose zone
    rule and entity rule answer the same event in a given order must not rely on the old order;
  - **the ids of the rules and the keys of `once` change**: a binding of an entity moves from `gfscene_<scene>` to
    `gfnode_<id>`, so its rule id and the key game.engine keeps for a `once` rule change with it. A save made before
    remembers the old key: a `once` rule already played in that save **can play again** (its "already played" is
    lost). Nothing migrates it (no backward compatibility in the refonte);
  - **a choice, silent on purpose**: a model node that names its archetype keeps the archetype's file; the file the node
    writes (`model.asset`) is not read and no warning says it (game.engine reads the file of an instance from its
    archetype). On the bench of
    module-kits, 154 nodes write such a file, 82 of them `Joueur`.
  A scene without such nodes lowers as before, but for the order of its scripts.

- **A game declares its own variables in `vars`** (decision of Damien, 29/11, option A, module-kits lot 11): a list at
  the top of the project, in the form of `vars[]` of a `kit.api.json` (`path`, `type`, `derived`, `label`...). A derived
  variable (`derived: true`, computed again at each tick) is left out of a save, a sync and a replay by the host, as a
  kit's is. `schema` stays the version of the format (`"gripforge.gameproject/1"`): the host read `schema.vars`, which a
  project could not write (`crates/scene-format/src/include.rs`, `project.rs`):
  - `vars` is kept by the resolution and the pack (no more `field_unknown`); the `vars` of the included files are united
    with the master's by `path` (the same entry twice is one, two entries for one path an `include_conflict`), and the
    declaration of a variable of an included file is renamed with it (`<as>.<name>`);
  - new warnings: `vars_invalid` (not a list of entries with a `path`: the entries without one are not read),
    `schema_vars_moved` (the old place, `schema` an object with `vars`: said, never lost in silence; nothing reads it).

  **What changes for a game already written**: a game that wrote `"schema": { "vars": [...] }` moves the list to
  `"vars": [...]` and leaves `schema` out. module-kits raises its pin (the host reads `project.vars`).

- **A game gives the host its engine settings in `host`** (decision of Damien, 29/11, option B, module-kits lot 12), on
  the model of `vars` and `columns`: the host read nine settings under `schema` (`phases`, `entity.capacity`, `indexes`,
  `wake`, `placement`, `input.actions`, `atoms`, `zone`, `memory`), which a project could not write (`schema` is the
  version of the format) (`crates/scene-format/src/include.rs`, `project.rs`):
  - `host`: one object at the top of the project, the settings in the very form the host reads them
    (`{ "entity": { "capacity": 4096 }, "phases": {...}, "placement": {...}, "memory": {...}, "zone": {...},
    "atoms": [...], "indexes": [...], "wake": {...}, "input": { "actions": 512 } }`, docs/game-schema.md of
    module-kits); kept as written by the resolution and the pack (no more `field_unknown`), **not checked here**: the
    host checks it (one place for its rules);
  - the `host` of the included files is united with the master's key by key, down its objects, as `vars` and
    `columns` are united by entry: the same value twice is one, two different values at the same place an
    `include_conflict` (`the setting host.entity.capacity`), whatever the file, never a silent override;
  - new warning `schema_host_moved` (the old place, `schema` an object with one of these settings, one per setting:
    said, never lost in silence; nothing reads it), one code for the block as `schema_vars_moved` and
    `schema_columns_moved`. `include::HOST_SETTINGS` lists the nine settings.

  **What changes for a game already written**: a game that wrote `"schema": { "placement": {...}, "memory": {...} }`
  moves them to `"host": { "placement": {...}, "memory": {...} }` and leaves `schema` out. module-kits raises its pin
  (the host, native and web, reads `project.host` and nothing more under `schema`).

- **A game declares its own columns in `columns` and narrows their rights in `rights`** (decision of Damien, 29/11,
  option A, module-kits lot 11), on the model of `vars`: the host read `schema.columns` and `schema.rights`, which a
  project could not write (`schema` is the version of the format) (`crates/scene-format/src/include.rs`, `project.rs`):
  - `columns`: a list at the top of the project, in the form of `gameSchema.columns` of a `kit.api.json` (`name`,
    `type`, `default`, `read`, `write`, `derived`, `of`...); `rights`: `{ "<column>": { "read": [...], "write": [...] } }`,
    lists of module ids. The host only **narrows** what the column's owner allows (an intersection): `rights` never
    grants a kit the write of another kit's column (a kit writes into another's data by commits, `write: "commit"`);
  - both kept by the resolution and the pack (no more `field_unknown`); the `columns` of the included files are united
    with the master's by `name`, their `rights` by column (the same entry twice is one, two different ones an
    `include_conflict`); no renaming (a column name is not a variable of the file);
  - new warnings: `columns_invalid` (not a list of entries with a `name`), `rights_invalid` (not an object of columns
    to `{ read, write }` lists), `schema_columns_moved` (the old place, `schema` an object with `columns` or `rights`:
    said, never lost in silence; nothing reads it). `schema_vars_moved` stays as it was (one code per moved block).

  **What changes for a game already written**: a game that wrote `"schema": { "columns": [...], "rights": {...} }`
  moves them to `"columns"` and `"rights"` and leaves `schema` out. module-kits raises its pin (the host reads
  `project.columns` and `project.rights`).

- **A project file accepts comments** (decision of Damien, 28/11, lot 9: a template, a game written by an AI or a person
  explains its data in place): `//` to the end of the line and `/* … */`, never a trailing comma (JSONC without its
  tolerances). One reader, `gripforge_scene_format::parse_project` (`jsontext.rs`: the comments blanked in place, so an
  error keeps its line and column; a string keeps its `//`), called by every reader of a `.gripforge`, an included file
  or a scene file (`gripforge-build`: `project::read_project`; ops, writeback; module-kits: game.engine, dev.builder,
  `tools/parity`). An edit of the site (`ops`, `writeback`, dev.builder « apply to the project ») keeps the comments:
  they sit between the values; an item added after a member goes after the comment that ends its line, a removed node
  takes the comment lines just above it and the one that ends its line; an edit that would erase a comment (a value
  replaced with comments inside) is refused, `comment_lost`. A kit.api.json stays plain JSON (`project::read_json`).

- **A data hook's operands may read a variable** (decision of Damien, 29/11, module-kits lot 9): `{ "$var": "<path>" }`,
  alone or inside an expression (`$mul`, `$if`…), is accepted in `data.hooks[].set` / `add` / `mul` / `min` / `max` /
  `patch` (`include::check_var_places`, `in_hook_operand`), where it was `var_ref_not_allowed`. The format leaves the
  operand as written: game.engine already evaluates it when the hook runs (`data_tap_answer`, the variable read at that
  moment), so a change of the variable is followed by the next call. The variable must be declared (`var_unknown`); an
  included file's hook reads its own root variable, renamed `<as>.<name>` like its other reads. Elsewhere in a hook
  (`match`, `if`, `id`) a `$var` stays `var_ref_not_allowed`. A project that resolved before resolves byte for byte as
  before.

- **A path of a project may start from the root** (`#kits/…`, `#tools/…`, `#core/…`, `#tests/…`; decision of Damien,
  28/11, module-kits: no `../../../`): `crates/scene-format/src/path.rs` `ROOT_ALIASES` (the table of the kits
  repository's package.json `imports`), `root_alias`, `root_alias_error` and `on_disk` (the one rule of a reader of a
  disk: the nearest folder at or above the project whose package.json maps `#<name>/*` in `imports`, to its target, else
  the project's folder). An include (`includes[].file`) or a scene file written with an alias starts from the root
  whatever the file that names it; the resolution keeps the alias in the paths it asks for (`missing`), a relative path
  inside a file reached by an alias stays under it, and an unknown alias or a climb above it is `include_missing` (the
  hint names the aliases); a project path (`project_path_error`: a sub-scene, an asset) accepts a known alias.
  `gripforge-build` reads them from the root (`project::included_files`, `scene_files`). A project without an alias
  resolves byte for byte as before.

- **The asset HUD a project brings itself** (`src/hud.rs`, module-kits `docs/design/dependances-npm-projet.md`, decision
  of Damien 28/11): a slot of core.webui's `hud` config in `game.json` that names an asset (`"asset": "<id>@<range>"`)
  without `file` gets `file` (relative to `game.json`) = the folder `<project>/.build/hud/<id>/` when the project built
  it there from its npm interface (`webui/`), else the copy it carries beside the file that declares the slot
  (`<its folder>/hud/<id>/`, included files too); the report lists them (`artifacts.ownHud`). The same rule, at parity, as
  module-kits' build of a project (`tools/kit-modules/game-hud.mjs`) and dev.builder (`dev-hud.mjs`). npm never runs
  here.

- **The kits a game starts with, checked once for everyone** (`crates/scene-format/src/kits.rs`, decision of Damien
  « chargement des kits au démarrage », module-kits `docs/dependances.md`): `kits::check_required(installed, apis,
  target)` gives one `kit_required` error per kit a listed kit needs and the project does not list (its `requires`,
  its dependencies for the target; never a recommendation nor an optional one; `anyOf` met by one of its kits; a
  capability met by a kit that `provides` it or by the host, `runtime.core`); `kits::required_message` makes the one
  message that names every lack. The web gateway (through module-kits `core/scene-format-wasm`), the native gateway,
  dev.builder and gripforge-build call it; nothing changes yet for a user of `gripforge-build`.

- **The format of a project has one copy, here** (`crates/scene-format`, crate `gripforge-scene-format`; same decision):
  it is no longer a copy of module-kits `core/scene-format`, which imports it by git at a pinned commit (dev.builder,
  game.engine and the wasm of the development mode call it). `tools/sync-scene-format` and
  `crates/scene-format/scene-format.json` are gone; a change to the format is made here first (its pull request), then
  module-kits raises its pin. The JSON schemas (`schema/`) leave the crate: the kits repository keeps and assembles them
  and checks the syntax schema against the registry (the test moved there). The fixtures the crate's tests read
  (`tests/base-room/configs/includes*.gripforge`, `kits/core_physics/kit.api.json`, `tests/parity`) are now this
  repository's own. Nothing changes for a user of `gripforge-build`.

- **The digest of the game's code has one copy** (`crates/sources-digest`, crate `gripforge-sources-digest`; decision of
  Damien, 21/11: the code common to the compiler and dev.builder lives in this public repository, module-kits imports
  it by git at a pinned commit): `src/sources_digest.rs` and `tests/sources-digest.json` are gone, the generated crate
  gets the crate's file (`SOURCE`), the common core of the format re-exports the crate (`sources_digest`). The digest
  values do not change; the comment at the top of the generated `src/sources_digest.rs` does.

- **The embedded SDK follows the ABI by contract** (module-kits#1865): `sdk/` is taken again from module-kits `67a42985` and gains `gripforge-contracts` (`tools/sync-sdk` copies `core/contracts`). A `game.main` built by the previous SDK had no section `gripforge.contracts` and the host refused it (`contract_missing`); the CI now builds the `--dev` module to wasm and checks the section.

- **The game's code in the development mode** (decision of Damien, voie B of module-kits
  `docs/design/sources-du-jeu.md`): `gripforge-build --dev` writes `.build/dev/game`, the module of the game's code
  only (every hook, `scene_enter` and `scene_exit` included, to the module of the game; no `init_scene`: dev.builder
  poses the scenes), which the CLI compiles and the development mode loads like any kit module, on the web too. Both
  module forms keep the digest of the files they compile (`src/sources_digest.rs`, the common core's function (copied from module-kits),
  computed at compile time; the custom section `gripforge.sources` of the wasm, the symbol `GRIPFORGE_SOURCES` of the
  native library): the development mode refuses a module of other files (`game_main_stale`) or none
  (`game_main_missing`). New code: `dev_without_sources`.

- `crates/scene-format` is now an unchanged copy of `core/scene-format` of the kits repository (`tools/sync-scene-format`,
  revision in `crates/scene-format/scene-format.json`, see `PROVENANCE.md`): dev.builder, devGame, the validator of
  the kits and gripforge-build read a `project.gripforge` with the same code. It brings `includes`, the variables of
  nodes, `$var`, `data.scenes[].enabled`, `$schema`, the scenes' write-back, and drops what the kits repository
  retired: the `gfscene` tool and its `.gfscene` schema (a game is one `project.gripforge`).
- A project's included `.gripforge` files are read beside it, as the development mode reads them (the resolution called
  again with the files it asks for); the strict rules, the pack and the generated code read the project resolved.
- `--resolve`: the project resolved and the tolerant validator's issues as JSON (`ok`, `project`, `resolveIssues`,
  `issues`), nothing written, nothing promoted. The parity test (`tests/parity.rs`, cases copied from the kits
  repository) compares it with the kits repository's reference reader.
- `$schema` (the path of the published schema, for the editors) is accepted at the head of a project and of a scene
  file: `check` and the build pass, the key is kept as written and never read (decision D03 of
  gripforgeai/gripforge#420). Taken from module-kits (`core/scene-format`, see `PROVENANCE.md`).
- **The game's code is declared by the project** (decision of gripforgeai/gripforge#420, announced on
  gripforgeai/compiler#10): `"sources": ["rules.rs", …]` in `project.gripforge`, paths relative to the project file.
  The build adds each file to the game's module `game.main` (`.build/game`, taken by path, never copied nor written:
  `crate::<name of the file>`), so the same code runs native and in the official web player (WebGPU, WebGL2). One
  source declares the module of the game (`pub struct X;` with `impl KitModule for X`); the generated `module.rs` hands
  it every hook of game.main (`setup`, `ready`, `update`, `on_event`, `scene_enter` once the scene is posed, …). No file
  is taken by convention any more: the `index.rs` beside the project (a Bevy plugin, compiler#10) and `src/` are not
  read, and `.build/app/` (the Bevy game around it) is gone: the game plays in the GripForge players, which load
  game.main beside the kits. New codes: `source_missing`, `source_outside`, `source_duplicate`, `source_not_rust`,
  `sources_invalid` (the format, by the common core), `source_name_invalid`, `source_unreadable`,
  `source_mod_undeclared`, `sources_module_missing`, `sources_module_ambiguous`, and the warning `source_undeclared`
  (a `.rs` beside the project that `sources` does not list). Gone: `index_plugin_missing`, `index_plugin_ambiguous`,
  `src_module_invalid`, `gateway_by_git`. The rule and when each hook runs: [docs/sources.md](docs/sources.md).
- The generated module of `game.main` is `src/module.rs` (was `src/index.rs`).
- `tests/accept/fps-shooter/run.sh`: the template fps-shooter (its scenes in `project.gripforge`) built with a declared
  source, `game.main` compiled with it and played headless (by hand, on a build machine).

## [0.1.1]

- The generated crate takes the public part of the kits SDK (`gripforge-abi`, `gripforge-kit-guest`,
  `gripforge-kit-access`) from this repository, `sdk/` (copied from module-kits by `tools/sync-sdk`, revision in
  `sdk/sdk.json`, see `PROVENANCE.md`), by git at the compiler's tag (`tag = "v0.1.1"`): a game builds without any
  access to the kits repository. `--sdk <dir>` takes it by path (this repository's `sdk/` or a kits checkout);
  `--sdk-rev` or `GRIPFORGE_SDK_REV` another tag, commit or branch. The CI generates the example room and builds it,
  native and wasm, on `sdk/` alone.
- The spec of an element of a node passes what dev.builder passes: `type`, `asset`, `archetype`, `entity` and, of its
  parent node, `parentNode`, `parentType`, `parentEntity`, `parentAsset`, `parentArchetype`: a collision or an
  animation under its parent works built. Typed nodes (collision, animation) reach the generated code.
- A model named by its Library id reaches the generated code by that id.
- The header of the generated scenes says to run `gripforge-build <project>`.

## [0.1.0]

- `gripforge-build`: one native binary. Reads `project.gripforge` and the `kit.api.json` of the kits of the project,
  checks it strictly, generates `game.json`, `init_scene.rs` per scene, `index.rs` and the crate of the game's module.
  Compiles nothing.
- The spec of an element of a node passes what dev.builder passes: `type`, `asset`, `archetype`, `entity` and, of its
  parent node, `parentNode`, `parentType`, `parentEntity`, `parentAsset`, `parentArchetype` (fields of the accessors'
  `Spec`, the literal ends with `..Default::default()`): a collision or an animation under its parent works built.
- Errors for an AI: stable codes, file › scene › element › property, what is expected; `--check`, `--json`.
- A kit missing from the project says which one (and its version) and how to install the kits.
- The generated crate calls each kit through the accessor the kit ships in its folder (`<kit>/access/rust`,
  `gripforge-kit-access-<kit>` at the kit's version), by a local path; `access_missing`, `access_mismatch`.
- `--kits-path <dir>` (was `--kits`): the kits, and their accessors, from another folder (the sources of the kits, for
  their demos).
- `--compress-textures` / `--no-compress-textures` / `--compress-textures-url`: the GLB without `KHR_texture_basisu`
  are sent to the public texture route, the compressed copy is written in `<out>/textures/` (cache by sha256), the
  gains are in the report (`textures`). A failure is a warning, the build goes on. Off by default. New dependencies:
  `ureq` (rustls), `sha2`, `base64`.

- The generated crate takes the kits SDK of module-kits at `108031bf9f6ca9a5ea811a55058c3600b2c5227d` (accessors in the
  kits' folders, `Spec` with the node's kind and its parent); `--sdk-rev` or `GRIPFORGE_SDK_REV` change it. The header of the generated scenes says to run
  `gripforge-build <project>`.
