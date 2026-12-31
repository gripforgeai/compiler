# gripforge-build

> [!CAUTION]
> **This repository is PUBLIC.** Everything pushed here, on any branch, even in a draft pull request, is readable by
> anyone at once and may stay reachable after it is deleted. Read [CONTRIBUTING.md](CONTRIBUTING.md) before pushing.
> 🇫🇷 **Ce dépôt est PUBLIC** : tout ce qui y est poussé est visible par tous, même en brouillon.

**`gripforge project build`: generate the Rust of a GripForge game.**

`gripforge-build` reads a GripForge project (`project.gripforge`, JSON with comments: `//` and `/* … */`, no trailing
comma) and the `kit.api.json` of the kits installed in it,
checks it strictly with the common core of the project format, and **generates** the Rust of the game: one
`init_scene.rs` per scene that calls the kits through their typed accessors, and the crate of the game's module around
them, with **the game's code that `project.gripforge` declares in `sources`** added to that module. It compiles nothing:
the game's own build does. What the generated game does is what the development mode (`dev.builder`)
shows.

## Install

`gripforge-build` is one native binary, with no runtime to install. Download the archive of your platform from the
[latest release](https://github.com/gripforgeai/compiler/releases/latest) (the GripForge page
[gripforge.ai/compiler](https://gripforge.ai/compiler) lists them too), check it against `SHA256SUMS`, unpack it and put
`gripforge-build` in your `PATH`:

| Platform | Archive |
|---|---|
| Linux x64 | `gripforge-build-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` |
| Linux arm64 | `gripforge-build-X.Y.Z-aarch64-unknown-linux-gnu.tar.gz` |
| Windows x64 | `gripforge-build-X.Y.Z-x86_64-pc-windows-msvc.zip` |
| macOS x64 (Intel) | `gripforge-build-X.Y.Z-x86_64-apple-darwin.tar.gz` |
| macOS arm64 (Apple silicon) | `gripforge-build-X.Y.Z-aarch64-apple-darwin.tar.gz` |

```sh
v=0.2.0; t=x86_64-unknown-linux-gnu        # your version and platform
curl -LO https://github.com/gripforgeai/compiler/releases/download/v$v/gripforge-build-$v-$t.tar.gz
curl -LO https://github.com/gripforgeai/compiler/releases/download/v$v/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS   # macOS: shasum -a 256 -c SHA256SUMS
tar -xzf gripforge-build-$v-$t.tar.gz && ./gripforge-build-$v-$t/gripforge-build --version
```

On Windows, unpack the `.zip` and run `gripforge-build.exe --version`.

## Use

```sh
gripforge-build path/to/my-game              # check, then generate the Rust of the game into my-game/.build/
gripforge-build path/to/my-game --check      # the strict check only, nothing written
gripforge-build path/to/my-game --check --target server   # the kits checked for a game played as the server of its match
gripforge-build path/to/my-game --dev        # the module of the game's code only, for the development mode (.build/dev/game)
gripforge-build path/to/my-game --resolve    # the project resolved (includes, variables, $var) and the tolerant issues, JSON
gripforge-build path/to/my-game --json       # the report gripforge.build-report/1 on the standard output (for a tool or an AI)
gripforge-build path/to/my-game --compress-textures   # also a KTX2 copy of each GLB, by the public texture route (below)
gripforge-build path/to/demo --kits-path path/to/module-kits/kits   # a demo of the kits repository, kits read from the sources
```

| Option | What it does |
|---|---|
| `<project>` | `project.gripforge`, or its folder (`project.gripforge`, else the only `*.gripforge`); default the current folder |
| `--out <dir>` | where the generated files go (default `.build/` beside the project) |
| `--kits-path <dir>` | take the kits (`<kit>/kit.api.json` and `<kit>/access/rust/`) from this folder instead of the kits downloaded into the project: the `kits/` of the sources of the kits, for their demos (below); default: found in the project |
| `--root <dir>` | repeatable: a folder out of the project that it may read (its included files and scene files), given by who runs the compiler, never by the project; default none: a project reads its own folder ([below](#what-a-project-may-read)) |
| `--sdk <dir>` | a local SDK: the generated crate takes its SDK crates (`gripforge-kit-guest`, `gripforge-kit-access`) by path, from this repository's `sdk/` (crates at its top) or a checkout of the kits repository (under `core/`) |
| `--sdk-rev <tag, commit or branch>` | without `--sdk`: the revision of this repository whose `sdk/` the generated crate takes by git (default the compiler's tag, `v<version>`) |
| `--check` | the strict check only |
| `--target <target>` | repeatable: the targets the installed kits are checked for (`kit_required`: each kit has the kits its `kit.api.json` needs for that target, by `kits::check_required` of `crates/scene-format`, the same function as the gateways, the page's wasm and dev.builder at the start of the game, same message). Without it: the targets a build makes, `bevy-web` and `bevy` (the game's module in the page and in the native player); the line of the result says which. `server` checks a game played as the server of its match (without what draws). At `--check` and at the build |
| `--dev` | the crate of the game's code for the development mode of the kits (`dev.builder` plays `project.gripforge` and poses the scenes): `<out>/dev/game`, the files of `sources` only, no `init_scene`, no `game.json`; refused without `sources` (`dev_without_sources`). [docs/sources.md](docs/sources.md#in-the-development-mode) |
| `--resolve` | the project resolved by the common core (its included `.gripforge` files read beside it, or from the root for a path written `#kits/…`, `#tools/…`, `#core/…`, `#tests/…`, the variables of its nodes, its `$var`) and the tolerant validator's issues, as JSON (`ok`, `project`, `resolveIssues`, `issues`); nothing written, nothing promoted |
| `--lenient` | the warnings of the tolerant validator stay warnings (like the development mode) |
| `--json` | the JSON report instead of lines |
| `--compress-textures` | sends the GLB without a compressed copy to the public texture route (see below); off by default |
| `--no-compress-textures` | no texture compression (the default; cancels an earlier `--compress-textures`) |
| `--compress-textures-url <url>` | the route (default `https://gripforge.ai/api/v1/public/textures/compress`) |
| `--version`, `--help` | the version (`dev` for a build that is not a release, `X.Y.Z` for the release of the tag `vX.Y.Z`), the usage |

Exit code: `0` generated (or checked), `1` the project has errors (nothing is generated), `2` wrong command line.

**It compiles nothing.** It generates Rust; the game's own build compiles it (`cargo build` in `.build/game`, native or
`wasm32-unknown-unknown`, like any kit module).

## The game's code: declared in `project.gripforge`

**`project.gripforge` is the only entry of a game: it declares its own Rust files, in `sources`.** No file is taken by
convention (no `index.rs`, no `src/`). Each declared file is added to the game's module `game.main` (`.build/game`), by
path, never written: the same code native and in the official web player (WebGPU, WebGL2).

```json
"sources": ["rules.rs", "code/weapons.rs"]
```

```
my-game/
  project.gripforge   the scenes, the kits, their settings, and "sources"
  rules.rs            yours, declared: crate::rules (one source declares the module of the game)
  code/weapons.rs     yours, declared: crate::weapons
  .build/             generated by gripforge-build, never versioned
```

- One source declares **the module of the game**: `pub struct MyGame;` with `impl KitModule for MyGame`
  (`gripforge_kit_guest`). The generated `module.rs` hands it every hook of game.main: `setup` (at the mount, **before
  the first scene**), `ready`, `update` at the tick, `on_event`, `scene_enter` once the scene is posed, …
- Paths are relative to the project file, with `/`, each once, inside the project. A missing file, a path outside the
  project, a file listed twice, a bad module name, a `mod x;` toward an undeclared file, no or several modules of the
  game: an error that says which and what to write, at `--check` too. A `.rs` beside the project that `sources` does
  not list: the warning `source_undeclared` (not compiled).
- The rule, every error code and **when each hook runs** (before the first scene, the development mode):
  [docs/sources.md](docs/sources.md).

```sh
gripforge-build my-game --sdk path/to/module-kits
cargo build --manifest-path my-game/.build/game/Cargo.toml                                    # game.main, native
cargo build --release --target wasm32-unknown-unknown --manifest-path my-game/.build/game/Cargo.toml   # and wasm
```

The game plays in the GripForge players, which load `game.main` beside the kits (on the web, the CLI builds the
relocatable wasm and `.build/web/kit-modules.json`). `tests/accept/fps-shooter/run.sh <module-kits checkout>` is the
acceptance on the template `fps-shooter`: its scenes in `project.gripforge`, a declared source, `game.main` built, the
game played headless, the sha256 of the source the same before and after. Heavy (Bevy and the kits): a build machine,
not the CI.

## The kits of a project

The compiler reads the `kit.api.json` of each kit the project uses, **from the project itself**: the kits are
downloaded into the project by the GripForge CLI (`gripforge game-attach <project folder>`), at the version
`project.gripforge` declares. It looks, in this order:

1. `--kits-path <dir>`;
2. `<project folder>/kits/<kit>/kit.api.json`;
3. `<project folder>/.gripforge/kits/<kit>/kit.api.json`;
4. a `kits/` folder above the project (a workspace holding several games).

The folder of a kit can have any name: the compiler reads the id and the version in its `kit.api.json`. It never
downloads anything. A kit the project installs (`installed`: the one list of the kits of a game; an old `requires` is read with the
warning `requires_unused`, remove it) that is not there is an error that says which one and how to
install it:

```text
error kit_unknown — project.gripforge › property installed: the kit world.nowhere version 1.0.0 is not in the project: no kit.api.json for it among the kits of the project, so no accessor to call it. Expected: install the kits of the project (gripforge game-attach <project folder>), or give the folder of the kits with --kits-path <dir> (<kit>/kit.api.json); …
```

A `kit.api.json` of another schema than `gripforge.kit-api/1` is refused with `kits_incompatible`.

[`examples/room`](examples/room) is a project laid out this way: `project.gripforge` and its `kits/` (each with its
`kit.api.json` and its `accessor/`).

### The accessors of the kits

The generated code calls each kit through its **Rust accessor**: a crate the kit ships **in its own folder**, beside its
`kit.api.json` (`<kit>/access/rust/Cargo.toml` and `src/lib.rs`), named `gripforge-kit-access-<kit>` (`core.light` →
`gripforge-kit-access-core-light`) at **the version of the kit**. It is the Rust accessor of the kit, in the kit's
package like its `kit.api.json`: no registry, nothing downloaded by the compiler, and the compiler never writes a accessor.

For each kit of the built game (`dev.builder` is not one), the crate depends on the accessor found in the folder the
kit was read from, by a path relative to `.build/game`, at the exact version of the kit:

```toml
gripforge-kit-access-core-light = { path = "../../kits/core_light/access/rust", version = "=1.0.0" }

[patch.crates-io]
gripforge-kit-access = { git = "https://github.com/gripforgeai/compiler", tag = "v0.2.0" }  # or the --sdk path
```

The accessors ask for the common part (`gripforge-kit-access`: `Host`, `Spec`, `Posed`) by version only; the
`[patch.crates-io]` of the generated crate makes it the SDK's, the same crate the game itself uses (`--sdk`,
`--sdk-rev`). A kit without its accessor (`access_missing`) or with a accessor of another name or version
(`access_mismatch`) stops the build before anything is written (and fails `--check`), and says what to do.

### The SDK of the game's crate (public)

The game's crate compiles against the public part of the kits SDK: `gripforge-kit-guest` (the kit side of the host),
`gripforge-kit-access` (the common part of the accessors) and their contract `gripforge-abi`. They are in this
repository, [`sdk/`](sdk/README.md), copied from the kits repository at the revision of `sdk/sdk.json`
(`tools/sync-sdk` copies them, or checks the copy). By default the crate takes them by git from this repository at the
compiler's tag, so a game builds with nothing but this public repository and the kits downloaded into the project:

```toml
gripforge-kit-guest = { git = "https://github.com/gripforgeai/compiler", tag = "v0.2.0" }
gripforge-kit-access = { git = "https://github.com/gripforgeai/compiler", tag = "v0.2.0", features = ["guest"] }
```

`--sdk <dir>` takes them by path, `--sdk-rev` (or `GRIPFORGE_SDK_REV`) another revision, `GRIPFORGE_SDK_GIT` another
repository. The CI builds the example room this way, native and wasm, without any access to the kits repository.
Its last job, `ci-ok`, waits for all the others and fails if one failed or was cancelled: it is the only status to
require on `main`.

**Demos of the kits repository**: they build from the sources, not from downloaded kits. `--kits-path <module-kits>/kits`
makes the compiler read every kit, and so its accessor, in the sources (`kits/<kit>/kit.api.json`,
`kits/<kit>/access/rust/`); without it nothing changes (the kits downloaded into the project).

```sh
gripforge-build path/to/demo --kits-path path/to/module-kits/kits --sdk path/to/module-kits
```

## The shared files of the SDK

An SDK may carry models, images and sounds in its folder `shared/`. A project uses one by its name there, without a copy
in its folder: `#shared/characters/mannequin/mannequin.glb`. Unlike the other root aliases, it is never a folder of the
project: `--check` and a build look in the SDK of `--kits-path` (`<sdk>/kits`), `export` in the one of `--sdk`, both else in
the SDK this binary was delivered in. They judge these names in one place ([`src/shared.rs`](src/shared.rs)) and answer the same.

An export takes the files the game names, once each, to `game/assets/shared/…`, with the passport of a model, and writes
this path wherever the project had the name (nodes, configs of the kits, keys): the game no longer needs the SDK. The
licence (`LICENSE.txt`) and the credits (`CREDITS.md`) of the folder of each file, or of a folder above it, go in `NOTICES.md`.

Only the data of the project is read. A name written in the Rust of the game alone is neither checked, nor taken, nor changed:
name the file in the data too, and look for it in the code by its name in the exported game, `shared/…`.

| Code | When |
|---|---|
| `path_refused` | the name leaves `shared/`, goes through a link, is too long for the game, or is not a model, an image or a sound (a `.gltf` neither: it reads other files); or it is written another way (`./#shared/…`, `#Shared/…`) |
| `asset_missing` | `shared/` has no such file (a warning with `--lenient`) |
| `lfs_pointer` | the SDK holds a Git LFS pointer instead of the file |
| `shared_unlicensed` | no folder of the file has `LICENSE.txt` and `CREDITS.md`, or the nearest one has only one of them |
| `shared_name_taken` | the project also names a file of its own that would have the same place in the game, capitals and accents aside |
| `sdk_missing` | no SDK was given |

## What a project may read

A project may come from anyone: it reads the files of its own folder, and nothing else. Every path it gives is checked
in one place ([`src/reach.rs`](src/reach.rs)), on its text (relative, with `/`, no drive, no NUL) and on the real place
of the file, links resolved:

| What the project gives | Refused with |
|---|---|
| `includes[].file` (at any depth), `data.scenes[].file`, the `scene` of a node, the target of a root alias (`#tests/…`) in its `package.json`, the id of an asset HUD, `project.gripforge` itself when it is a link | `path_refused` |
| the kits it brings (`kits/`, `.gripforge/kits/`): `kit.api.json` and every file of `access/rust/` | `path_refused` |
| a `.build/` it brings, with links to elsewhere: a build would write there | `path_refused` |
| a GLB behind a link, with `--compress-textures`: never read, never sent | `path_refused` (warning) |
| a file in the folder of the generated crate that neither a build nor cargo writes there (`build.rs`, `.cargo/`) | `crate_file_foreign` |
| `sources`; and, as far as their text shows it, what they make the compiler read (`include!`, `include_str!`, `include_bytes!`, a module in a file of its own, the assembler) | `source_outside`, `source_mod_undeclared` |
| the same for `env!` and `option_env!`, but for `CARGO_PKG_...` | `source_environment` |

The message names the field and the path as written, says the same thing whether the file is there or not, and never
shows what a file holds. A model, a texture or a sound named in the data is not read by a build: its path goes into
`game.json` as written. A name of [the shared files of the SDK](#the-shared-files-of-the-sdk) is looked up there, and stays as written too.

The last two are said early, on the text of the code: a macro can get around them. What proves that a compiled game holds
nothing of the machine is the check of what rustc read, after cargo (below).

A demo that reads a shared part of its repository needs the folder opened by who runs the compiler:

```sh
gripforge-build path/to/repository/demos/one --root path/to/repository
```

`--root` opens the data only: the game's code (`sources`) stays in its project.

### Compiling a project received from someone else

This program does not run cargo: who runs it does these four things, in a folder of its own (`/work`), new for each compilation.

```sh
# 1. An output folder of your own, and your own kits: a .build/ or a kit the project brings is code cargo may run.
gripforge-build /received/game --out /work/out --kits-path /module-kits/kits --sdk /module-kits
# 2. cargo from a folder out of the project (it reads .cargo/config.toml in the folder it is run from and those above),
#    3. with only the variables it needs, in a sandbox. Run from there, cargo does not see the rust-toolchain.toml of the
#    crate (the SDK's, copied by the build): its version is given by hand, read from that file and nowhere else.
rust="$(sed -n 's/^channel = "\(.*\)"$/\1/p' /work/out/game/rust-toolchain.toml)"
cd /work && env -i PATH="$PATH" HOME="$HOME" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTUP_TOOLCHAIN="${rust:?}" \
  cargo build --manifest-path /work/out/game/Cargo.toml --target-dir /work/target
# 4. If cargo succeeded: what did rustc read?
gripforge-build check-compiled /received/game --out /work/out --kits-path /module-kits/kits --sdk /module-kits --target-dir /work/target
```

When a module of the web was made of it, `--module <dir>` (the folder of its `kit-modules.json`) writes `compiled-check.json`
there once the game is accepted. `gripforge-build export` takes no module without that receipt (`game_main_unchecked`). It is a
step nobody can forget, not a signature: whoever publishes compiles the game itself.

`check-compiled` reads the lists of files and variables rustc writes beside each crate (`.d`), whatever macro or link led
there. Exit code 0 accepted, 1 refused, 2 a wrong command line; `--json` for a machine, where
`modules` names the compiled files that were judged: publish these, or what is made from them, and no other. `--target-dir` has no default and is
refused in the folder of the project: a project can bring a `target/` and lists that say all is well.

Take a new `--target-dir` for each compilation. The check compares dates (a source changed after its list, a module older
than it), and dates can lie: a file put back with its former date, or a clock set back, is not seen in a folder used twice.

| Code | When |
|---|---|
| `compiled_reads_outside` | rustc read a file out of the project (for its code), or out of the project, the kits, the SDK and the packages of cargo (for the rest; `--allow-dir <dir>` adds a folder) |
| `compiled_reads_environment` | a variable of the machine is in the compiled code; those cargo makes from the package are let through, `--allow-env <NAME>` adds one for a dependency. The value is never shown |
| `compiled_assembler` | the project's code calls the assembler, which can read any file: rustc does not list those |
| `compiled_project_crate` | a crate of the project's folder (a kit it brings) was compiled: a warning, an error with `--kits-path` |
| `compiled_unproven` | no list for the game, one that is not what rustc writes, a file that is gone or changed since, a module that is not beside its list; a `--target-dir` in the project |
| `crate_file_foreign` | a `target/` in the generated crate, inside the project: brought, or left by a cargo run without `--target-dir` |

It does not see what a build script or a procedural macro reads by itself, nor what a hard link leads to.

## Texture compression (`--compress-textures`)

The compiler only CALLS the public route of GripForge (no key); the compression itself (KTX2 / Basis) is done by the
service, nothing of it is in this repository. A local integration may come later.

During the build, each `*.glb` of the project (hidden folders, `target`, `node_modules` and the output folder left out)
that does not declare `KHR_texture_basisu` is sent as `{ glbBase64 }`; the answer's `glbBase64` is written as
`<out>/textures/<path>.ktx2.glb`. The original is never touched. The copy is also kept by the sha256 of the original in
`<out>/textures/.cache/`: a GLB already compressed is not sent again.

The report (`build.json`, `--json`) gets a `textures` object (`gripforge.texture-compress/1`): per file the status, the
file gain (`bytesBefore/After`) and the GPU memory gain (`gpuBytesBefore/After`), and the totals. A network or server
failure, a file over 32 MB or `applied:false` is a warning (`textures_service_failed`, `textures_too_big`,
`textures_not_applied`, `textures_write_failed`): the build goes on with the original GLB.

It is off by default: the build is otherwise offline and deterministic, and sending the files of a project to a service
is a choice to make, not a surprise. HTTP client: `ureq` (rustls).

## What it writes

| File | Content |
|---|---|
| `.build/game.json` | what the player loads: the project packed, its scenes lowered for `game.engine` (no scene file read at run time; an instance carries the whole transform of its node, its `yaw`, its tilt `rotation [x, 0, z]` and its `scale`, which `game.engine` applies as the pose of its reflection, its solid staying upright and at its size (`solid_not_posed`, a warning never promoted); an entry keeps its yaw alone, `rotation_dropped` when it is tilted), `dev.builder` left out, `access.env = "prod"` written in the config of `debug.inspector` when the project installs it (a built game is a published game: the debugger reads its environment there, absent means `dev`; the build always writes `prod`, even over a `dev` the project wrote, and keeps the rest of the config; `project.gripforge` itself is never written, and `--dev`, `--check` and `--resolve` write no `game.json`), the game's module `game.main` last in the lock |
| `.build/game/` | the crate of the game's module: `Cargo.toml`, `kit.api.json`, `module.json`, `src/lib.rs`, `src/module.rs` (hands the hooks to the module of the game when `sources` declares one), the files of `sources` by path from `src/lib.rs`, `src/init_scene.rs` and `src/init_scene/<scene>.rs` |
| `.build/build.json` | the report: issues, steps and their times, files written (and `textures` with `--compress-textures`) |
| `.build/hud/<id>/`, `hud/<id>/` | **read, never written here**: the asset HUD the project brings itself — first its build of its npm interface (`.build/hud/<id>/`, from `webui/`, built by Vite before: the CLI, or module-kits `build.mjs --project`), then the copy it carries beside the file that declares the slot (`hud/<id>/`, referenced, never copied); a slot of core.webui's `hud` config that names it (`"asset": "<id>@<range>"`) without `file` gets that folder in `game.json` (`file`, relative to `game.json`; the report lists them in `artifacts.ownHud`), the same rule as module-kits' build of a project and dev.builder; an asset theme of core.webui (`themePreset: "<id>@<range>"`, an entry of `themes`) gets its folder the same way, in `themes` as `{ asset, file }` |
| `.build/textures/` | only with `--compress-textures`: `<path>.ktx2.glb`, the compressed copy of each GLB (the originals are never touched) |

Never edit `.build/` by hand: change `project.gripforge` and generate again.

## Export: a playable archive

```sh
gripforge-build export my-game --sdk <folder of an SDK>     # my-game/.build/export/<id>-<version>-web.zip
gripforge-build export --check my-game.zip                  # is this archive whole? (--sdk <dir>: and its page, player and kits, that SDK's?)
```

Nothing is compiled: the archive takes the kits, the page and the web player (WebGPU and WebGL2) already built in the
SDK, and adds `game/game.json` with the files the game's data name. Unpacked, the folder plays at any address of a plain
file server, from `web/index.html`. Options: `--out`, `--folder` (the unpacked folder too), `--version`, `--commit`,
`--lenient` (a missing file is a warning), `--shared-memory`, `--json`.

The builds for a memory shared between threads stay out (about 21 MB unpacked): the game runs on one thread. With
`--shared-memory` they come too, and serve only a page served isolated (`Cross-Origin-Opener-Policy: same-origin`,
`Cross-Origin-Embedder-Policy: require-corp`): the physics then runs in its own thread. **Serve the files compressed**
(gzip or brotli for `.wasm`, `.mjs`, `.json`): the download is about four times smaller.

The options of `dev.builder` (`lights`, `cameras`, `lookAhead`) go with the game: its scenes are posed as while it was made.

| In the archive | What it is |
|---|---|
| `export.json` | `gripforge.export/1`: game, SDK, kits, target, entry, and the size and SHA-256 of every other file |
| `NOTICES.md` | the kits, the licences of the interfaces, the project's `CREDITS.md` and `LICENSE` |
| `game/` | `game.json` and `assets/`; never a file nothing names, a hidden file, a source, nor the work of its author (below) |
| `kits/`, `web/` | the modules of the kits the game installs; the page and the player |

**The work of the author stays with the author.** A published game (an export, and the `game.json` of a build) never holds the
notes of the project (`meta`), the work of an editor (`data.studio`: idea, goal, plan, chat, drafts), the notes and the
editor's mark of a script (`meta`, `rune`), the notes of a scene or of a node, nor `game-plan.json`. The project file is not changed. The one list is
`crates/scene-format/src/private.rs`; `--json` answers the places left out (`leftOut`), and `--check` refuses an archive that
holds one (`private_in_export`). A tool that keeps notes in a project writes them there: any other key is data of the
game, and goes to its players.

A game with its own Rust (`sources`) needs its compiled module: `--game-module <dir>` (default `.build/dev/web` of the
project), refused when it was compiled from other sources.

### For the server of a match

```sh
gripforge-build export my-game --sdk <folder of an SDK> --target web,server-linux-x86_64
```

`server-linux-x86_64` writes `<id>-<version>-server-linux-x86_64.zip`: the same game, for a machine that plays it without a
window. It holds `export.json`, `game/game.json`, `game/present.json` (the
file of each model) and the models and images of the project, at the paths the project gives them. The player and the kits are
not in it: they are the ones of that machine, at the version of the SDK `export.json` names. No sound, no interface.
Several targets are written together: when one cannot be made or written, none is there. A game with its own Rust has no server yet (`target_not_ready`).

**Keep that archive private, and count on nothing hidden: the rules and the data of the server are in the players' archive too.**
Nothing sorts them yet. Each export for a server says it (`server_rules_in_client`, a warning).

`--check` is a check of **integrity**: an archive cut or damaged, a file missing, added or changed against the manifest, a
path out of the folder, two names that are one on another system, a compression bomb, an unexpected kind of file, a
development kit, the work of the author, a file the page loads and the archive does not hold (`needed_file_missing`: read in the page's scripts
and in the documents they open; an address computed at run time is not seen). The export itself refuses to write such an archive (`sdk_incomplete`). The archive must be laid out exactly as an export writes it: packed again by another program, it is
refused. With `--sdk <dir>`, every file of the page, of the player and of the kits is compared with that SDK's, and the ones
that differ are named (`sdk_differs`; `sdk_other`: made with another SDK). Its files are read one at a time (256 MiB at most each).

**It does not say who made the archive, and is not enough to publish it.** The answer says so too (`"proves": "integrity"`).
To publish a game, export it yourself from its project; never publish an archive someone sent. Exit code: 0 done or accepted, 1
refused, 2 a wrong command line.

## Errors

A build accepts no guess: every warning of the tolerant validator becomes an error (`promoted: true`). Four kinds stay
warnings: an old `requires` (`requires_unused`), a node no kit places yet (`sound_not_placed`, `hud_not_placed`), a
secret written in the project (`config_secret_inline`, `config_secret_unchecked`: recommended, never forbidden) and the
upright solid of a tilted or scaled instance (`solid_not_posed`).

The check also says what dev.builder (the development mode) says when it reads the project. Same code, level and
message, from the same functions of `crates/scene-format` (`place`):
- a node only read and shown, because no installed kit places it (`light_not_placed`, `camera_not_placed`), promoted;
- a section no installed kit reads (`section_not_read`), promoted.

module-kits runs dev.builder on each of its projects and fails when one of its diagnostics is missing here
(`kits/dev_builder/tests/diagnostics.rs`). Each problem names
**the file, the scene, the element, the property, what is wrong and what is expected**:

```text
error section_field_unknown — project.gripforge › scene level › property kits.core.light.brightness: core.light.ambience has no property brightness: … Expected: use one of exposure, preset, seconds, tonemapping
error prop_out_of_range — project.gripforge › scene level › property kits.core.light.exposure: … Expected: …
```

**No secret in the project (recommended).** A key of a kit's config that the kit declares secret (`"x-secret": true` in the
`configSchema` of its `kit.api.json`, at any depth: under `properties`, `additionalProperties`, `items`, in a branch of
`oneOf` / `anyOf` / `allOf`, beside or behind a `$ref` and along a chain of them, under `patternProperties`) holds only a
reference, the name of an environment variable the
server reads at launch: `"ticketKey": { "env": "GF_TICKET_KEY" }`. Recommended, never forbidden (decision of Damien, 09/12): any other value
(the key itself, an object, a malformed name) is the **warning** `config_secret_inline`, never promoted, in
`--check`, `--resolve` and the build, which goes on and writes the game (the value then goes into the package: the
project goes whole into every package). The message of the issue names the kit, the key and the advised variable, never the value. `--resolve` still answers the project it read (`project`, the user's own file, as written),
value included: it is a reading of the file, never a package. Two prudent choices: one secret branch of a
`oneOf` / `anyOf` / `allOf` makes the whole key secret, and every key is read under every pattern of
`patternProperties`, named in `properties` or not (no regular expression in the format). A loop of `$ref` is walked
once per value. A kit that declares no secret is not walked; in the config of one that does, a value deeper than 64
levels is the warning `config_secret_unchecked` (never accepted without a word).

```text
warning config_secret_inline — project.gripforge › property installed.core.net.config.ticketKey: core.net: config ticketKey is a secret (x-secret) and holds a value written in the project: … Expected: write "ticketKey": { "env": "GF_CORE_NET_TICKET_KEY" } and give the value to the server at launch …
```

`$schema` at the head of a project or of a scene file (the path of the published schema, for the editors) is accepted:
kept as written, never read, never an error.

| Code | When |
|---|---|
| `kit_unknown` | an installed or required kit has no `kit.api.json` in the project |
| `kits_missing` | the project has no kits folder, or `--kits-path` names none |
| `access_missing` | a kit of the built game has no `accessor/Cargo.toml` in its folder |
| `access_mismatch` | the accessor in a kit's folder is not `gripforge-kit-access-<kit>` at the kit's version |
| `kits_incompatible` | a `kit.api.json` of another schema |
| `path_refused` | a path of the project leads out of its folder ([what a project may read](#what-a-project-may-read)) |
| `root_missing` | a folder given by `--root` is not there |
| `key_duplicate` | a key written twice in one object of the project, of a file it includes or of a scene file: the readers keep the last one without a word (a warning with `--lenient`) |
| `file_not_json`, `project_missing` | the project or a file cannot be read, with the line and column |
| `generator_missing`, `generator_failed` | the generator refuses the project |
| `asset_missing`, `lfs_pointer`, `path_refused`, `hud_missing`, `hud_not_built`, `kit_version`, `game_main_missing`, `game_main_stale`, `game_main_unchecked`, `sdk_missing`, `sdk_incomplete`, `target_not_ready`, `server_rules_in_client` (a warning) | `export` only: what the archive cannot take, or the SDK does not have |
| `write_failed` | the output folder cannot be written |
| `source_missing`, `source_outside`, `source_duplicate`, `source_not_rust`, `sources_invalid`, `source_name_invalid`, `source_unreadable`, `source_mod_undeclared` | a file of `sources` that cannot be a module of game.main ([the table](docs/sources.md#errors)) |
| `sources_module_missing`, `sources_module_ambiguous` | no source declares the module of the game (`pub struct X;` + `impl KitModule for X`), or several |
| `source_undeclared` (warning) | a `.rs` beside the project that `sources` does not list: not compiled |
| `config_secret_inline` (warning, never promoted) | a secret key of a kit's config (`x-secret`) holds anything but `{ "env": "<VARIABLE>" }` |
| `config_secret_unchecked` (warning, never promoted) | the config of a kit that declares a secret is deeper than 64 levels: its secrets cannot be checked |
| the codes of the project format | `section_field_unknown`, `prop_invalid`, `prop_out_of_range`, `scene_unknown`, `scene_file_missing`, `scene_cycle`, `scene_empty`, `section_not_read`, `requires_unused`, `kit_required`, `kit_compiler`, `name_duplicate`, `node_type_unknown`… |

## Develop

```sh
cargo test --workspace                 # unit, golden and example-room tests; no network
UPDATE_GOLDEN=1 cargo test --test build   # rewrites tests/golden/ when the generated code changes on purpose
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check
```

| Part | Role |
|---|---|
| `crates/scene-format` | the common core of the project format: tolerant reading, validator, sub-scenes, lowering for game.engine, packing, the generator of `init_scene.rs` (`code.rs`): its one copy (the common code lives here, decision of 21/11), which the kits repository imports by git at a pinned commit (dev.builder, game.engine, the wasm of the development mode); a change is made here first, then the kits repository raises its pin. The JSON schema of the format stays in the kits repository (assembled with the kits' sections), which checks it against the registry of this crate |
| `crates/sources-digest` | the digest of the game's code (`gripforge-sources-digest`: `const fn` FNV-1a 64 over the files of `sources`), its one copy: the generated crate of `game.main` gets its file as it is (`SOURCE`), the kits repository imports the crate by git at a pinned commit (the common code lives here, decision of 21/11) |
| `src/core.rs`, `src/strict.rs` | the core of a build: the strict rules, the packing of the built game, the call of the generator |
| `src/project.rs` | reads the project, the scene files it still names, the kits of the project |
| `src/reach.rs`, `src/rust_reads.rs` | what a project may read: the one check of every path it gives, and of what its Rust makes the compiler read |
| `src/crate_gen.rs` | the crate of the game's module |
| `src/sources.rs` | the game's code of `sources`: the files on the disk, the module of the game |
| `src/build.rs`, `src/cli.rs`, `src/report.rs`, `src/json.rs` | the command, its lines and its JSON report |
| `tests/` | `check.rs` (each way to break the room, one located error), `build.rs` (golden files, messages of a broken project, reading, command line), `core.rs` (the ops and the strict rules), `sources.rs` (the game's code of `sources`), `paths.rs` (a trapped project per kind of path), `game-code/rules.rs` (an example built by the CI), `accept/fps-shooter` (the acceptance, by hand) |
| `examples/room` | the example project and the `kit.api.json` of its kits, frozen |

## Releases

A tag `vX.Y.Z` (the version of `Cargo.toml`, on `main`) releases that version: the binary says it (`--version`), given at
build time by `GRIPFORGE_RELEASE_VERSION`; any other build says `dev`. A published kit may ask for a minimum compiler
(`compiler` of its `kit.api.json`, `">=0.2.0"`): a kit in development (no `compiler`, or `"*"`) takes any compiler,
`dev` included; a published kit refuses `dev` and an older release (`kit_compiler`). The workflow builds `gripforge-build` on
a runner of each OS (Linux x64 and arm64, Windows x64, macOS x64 and arm64), runs each binary on its own runner
(`--version`, then `--check` on the example room), and creates the GitHub release with the `GITHUB_TOKEN` alone: no
secret, no registry. An existing release stops the job: a version is never rewritten.

| File | Content |
|---|---|
| `gripforge-build-X.Y.Z-<target>.tar.gz` / `.zip` | the binary, `LICENSE`, `README.md`, one archive per platform |
| `SHA256SUMS` | the sha256 of the archives and of `release.json` |
| `release.json` | what the release holds (below) |

The notes are the message of the annotated tag (else the version's section of `CHANGELOG.md`), then the sums. Tools and
download pages list the versions with the public releases API (`GET https://api.github.com/repos/gripforgeai/compiler/releases`,
newest first; `…/releases/latest` for the newest) and read the `release.json` asset of a release for the details.

### `release.json`

```json
{
 "schema": "gripforge.compiler-release/2",
 "version": "0.1.0",
 "tag": "v0.1.0",
 "date": "2026-11-20T09:58:12Z",
 "commit": "<commit of the tag>",
 "source": "https://github.com/gripforgeai/compiler/tree/v0.1.0",
 "binary": "gripforge-build",
 "platforms": [
  {
   "platform": "linux-x64", "os": "linux", "arch": "x64", "target": "x86_64-unknown-linux-gnu",
   "name": "gripforge-build-0.1.0-x86_64-unknown-linux-gnu.tar.gz",
   "url": "https://github.com/gripforgeai/compiler/releases/download/v0.1.0/gripforge-build-0.1.0-x86_64-unknown-linux-gnu.tar.gz",
   "size": 2951234,
   "sha256": "<hex>"
  }
 ]
}
```

| Field | Meaning |
|---|---|
| `schema` | `gripforge.compiler-release/2`; a breaking change of this format changes the number |
| `version`, `tag`, `commit`, `source` | the version, its git tag, its commit and its source tree |
| `date` | the date of the tag's commit (ISO 8601, UTC) |
| `binary` | the name of the command in each archive (`gripforge-build`, `gripforge-build.exe` on Windows) |
| `platforms[]` | one entry per platform, five in all: `linux-x64`, `linux-arm64`, `windows-x64`, `macos-x64`, `macos-arm64` |
| `platforms[].name`, `url`, `size`, `sha256` | the archive: file name, download URL, size in bytes, sha256 |
| `platforms[].os`, `arch`, `target` | the platform (`linux`, `windows`, `macos`; `x64`, `arm64`) and its Rust target triple |

## License

MIT
