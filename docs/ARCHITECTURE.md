# Architecture

How the port is built today. The design reasoning behind it is in [DECISIONS.md](DECISIONS.md) and the historical
plans in [arch/](arch/ARCH_SUMMARY.md); behaviour itself is described only by the specs in [`specs/`](../specs/).

## Package and modules

The repository is one Cargo package (`th08`): a library crate in `src/lib.rs`, the game entry point and tools in
`src/bin/`, and integration tests in `tools/`. Modules in the library mirror the former workspace crates:

```
formats ─► out ─┬──────────────► render ─┬──────────────┐
(parsers) (output)             (wgpu)    │              ▼
                 └─► core ─┬───────────────► thcrap ──► th08 (app)
                    (logic) ├─► audio ─┬─────────────►  (root modules and bins)
                            │          └─► repack
                            └─► replay (headless runner, core only)
```

`ui` is the GPU-free port-menu model used by `render` and the app; `tools` holds trace and draw-log helpers;
`testkit` is the shared test support module. There are no separate test-support or packaging crates.

| Module | Owns | Does not touch |
|---|---|---|
| `src/formats` | parsers and writers of the original files (archive, ANM, ECL, STD, MSG, replay, score.dat…); bytes in, structs out | IO, `unsafe` |
| `src/out` | output types both sides write: `Recorder`, `DrawCmd` / `ResCmd` / `TextCmd`, `TexId`s, the draw log format (`drawfmt`), text keys (`textref`, `builtin`); `src/core` re-exports them under `core::*` | game state |
| `src/core` | all game logic: `World`, the frame driver `Ctx`, every ported subsystem, the emits that turn state into draw commands, `fmath` | window, GPU, sound device, file system, clocks, threads |
| `src/render` | `Gfx`: executes the `DrawCmd` / `ResCmd` lists on wgpu; text rasterising and translated text (`textdb`); port-menu renderer | game state |
| `src/audio` | `Audio`: executes the core's `SoundCmd`s on pure-Rust `oxisound-pulse`; WAV BGM from `thbgm.dat`, MIDI sequencer and synth | game state |
| `src/thcrap` | thpatch translations → presentation packs (download, key mapping, fonts, build, install) | logic |
| `src/repack` | `th08.pak` / `thbgm.pak` from the `.dat` files | logic |
| `src/replay` | sessions and demos played on `core` alone (`MemHost`, no render / audio), per-row trace hashes | — |
| `src/tools` | trace, draw-log and comparison helpers behind the tool binaries | — |
| `src/ui` | port-menu scenes, text shaping, atlas and batching, with no GPU types | GPU |
| app modules in `src/` | winit window and event loop, launcher, settings, `Host` implementation, data sources, pacer, input, port menu and overlays | logic |
| `src/bin/` | `th08` plus replay, viewer, repack, screenshot and comparison tools (see [`tools/README.md`](../tools/README.md)) | — |
| `src/testkit.rs` | test support: tests that need game data or a GPU print `skipped: <test>: <why>`, or fail under `TH08_REQUIRE_DATA=1` | everything else |

## One frame

1. The app's pacer (`src/pacer.rs`) decides when a logic frame is due (60 Hz, or turbo / replay transport).
2. `Ctx::calc` runs the calc chain over `World`: input comes only through `Host::poll_input`, then Sound_Update
   queues `SoundCmd`s, which `AudioOut` (`src/audio`) executes in order. Nothing is read back from audio.
3. `Ctx::draw` runs the draw chain: each draw node's draw-phase step updates logic state that the original changes
   while drawing, then its emit (`src/core/emit/`) reads a read-only `View` of the `World` and records
   `DrawCmd`s / `ResCmd`s into the `Recorder`.
4. At Present the `Renderer` (`Gfx`) executes the recorded list. Port-only layers (touch overlay, hitboxes, port
   menu, replay transport HUD; `src/platform/`) use Scene and draw after the game frame, outside the core.

`World` holds all deterministic state and is `Clone`; `worldclone.rs` tests that a clone continues like the
original.

## Where things plug in

- **Host** (`src/core/host.rs`): input polls, the boot clock, play-time ticks, local time and save storage
  (`read` / `write` / `list` / `mkdir`). The app implements it in `src/platform.rs`, storing files on disk; tests
  and `th08-replay` use `MemHost`.
- **Game data** (`src/core/assets.rs` traits, `src/sources.rs`): a game folder supplying `.dat` or the repacked
  `.pak` ([arch/ASSETS_FORMAT.md](arch/ASSETS_FORMAT.md)).
- **Settings** (`src/settings.rs`): one typed table, command line > env > `port.cfg` > defaults; the launcher and
  port menu display its rows. The core gets only `CoreConfig`. A `live` row reaches the held game only through
  `app::apply_live` (or where the app reads `Running.settings`).
- **Renderer and port overlays**: the core owns the renderer as `Ctx.renderer: Box<dyn Renderer>` (handed in
  through `Io`); the app gets its `Gfx` back by a downcast (`gfx(&mut ctx)` in `src/app.rs`) to set blit options
  and render scale and to install the port's Scene layers in `Gfx.hud` / `Gfx.overlay`, which draw on the window
  after the blit, never into the frame.
- **Saves**: `score.dat`, `th08.cfg` and replays go through `Host`; `src/saves.rs` zips and restores them.
- **Translations** (`src/packs.rs`, `src/render/textdb.rs`, `src/thcrap`): a pack replaces presentation text,
  fonts and images only; logic keys are refused ([arch/I18N.md](arch/I18N.md)).

## How determinism is kept and checked

- Logic floats use only `src/core/fmath.rs` (pinned transcendentals, the AMD `rsqrtss` model).
  `clippy.toml` at the repository root bans the std `sin` / `cos` / `atan2` / … and interior-mutability types, and
  `src/core/mod.rs` denies the matching clippy lints, so an emit holding `&World` cannot change logic state.
- `cargo test` runs the unit tests, including the formatting and core determinism tests; data-dependent tests
  report their skips unless `TH08_REQUIRE_DATA=1`.
- Pixels: `hirescmp --scale 1 --save` / `--ref` compares the 640×480 frames of two builds; the renderer tests check
  that blit options stay out of the frame and that render scale k averages down to 1×.
- `session` on `specs/data/sessions/*` and `demosync 0..3`: port against the original's own traces (recipe in
  [CONTRIBUTING](../CONTRIBUTING.md#changing-game-logic)).
- `drawrun` writes draw logs or draw hashes from the recorded draw commands, without needing GPU pixels.
- `th08-replay` plays a recorded session or demo on the core alone and prints per-row trace hashes, for comparing a
  run against a saved trace.
- The available verification commands and what each change needs are in
  [CONTRIBUTING.md](../CONTRIBUTING.md#checks).
