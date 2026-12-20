# Architecture

How the port is built today. The design reasoning behind it is in [DECISIONS.md](DECISIONS.md) and the historical
plans in [arch/](arch/ARCH_SUMMARY.md); behaviour itself is described only by the specs in [`specs/`](../specs/).

## Package and modules

The repository is one Cargo package (`th08`): a library crate in `src/lib.rs`, the game entry point in `src/bin/`,
and the tool binaries in `tools/bin/` with their support libraries and integration tests in `tools/`. Modules in
the library mirror the former workspace crates:

```
formats ─► out ─┬──────────────► render ─┬──────────────┐
(parsers) (output)             (wgpu)    │              ▼
                 └─► core ─┬──────────────► th08 (app)
                    (logic) ├─► audio ─┬──► (root modules and bins)
                            │          └─► repack
                            └─► replay (headless runner, core only)
```

`tools` holds trace and draw-log helpers; `testkit` is the shared test support module. There are no separate test-support or packaging crates.

| Module | Owns | Does not touch |
|---|---|---|
| `src/formats` | parsers and writers of the original files (archive, ANM, ECL, STD, MSG, replay, score.dat…); bytes in, structs out | IO, `unsafe` |
| `src/out` | output types both sides write: `Recorder`, `DrawCmd` / `ResCmd` / `TextCmd`, `TexId`s, the draw log format (`drawfmt`), built-in text and printf helpers (`builtin`, `text`); `src/core` re-exports them under `core::*` | game state |
| `src/core` | all game logic: `World`, the frame driver `Ctx`, every ported subsystem, the emits that turn state into draw commands, `fmath` | window, GPU, sound device, file system, clocks, threads |
| `src/render` | `Gfx`: executes the `DrawCmd` / `ResCmd` lists on wgpu; text rasterising | game state |
| `src/audio` | `Audio`: executes the core's `SoundCmd`s on pure-Rust `oxisound-core` + `oxisound-pulse`; WAV BGM from `thbgm.dat`, MIDI sequencer and synth | game state |
| `src/repack` | `th08.pak` / `thbgm.pak` from the `.dat` files | logic |
| `src/replay` | sessions and demos played on `core` alone (`MemHost`, no render / audio), per-row trace hashes | — |
| `tools/lib` | trace, draw-log and comparison helpers behind the tool binaries | — |
| app modules in `src/` | winit window and event loop, direct startup & rootless installer, settings, `Host` implementation, data sources, pacer and input | logic |
| `src/bin/`, `tools/bin/` | `th08` plus the 12 replay, viewer, repack and comparison tools (see [`tools/README.md`](../tools/README.md)) | — |
| `tools/testkit.rs` | test support: tests that need game data or a GPU print `skipped: <test>: <why>`, or fail under `TH08_REQUIRE_DATA=1` | everything else |

## One frame

1. The app's pacer (`src/pacer.rs`) decides when a logic frame is due (60 Hz, or turbo).
2. `Ctx::calc` runs the calc chain over `World`: input comes only through `Host::poll_input`, then Sound_Update
   queues `SoundCmd`s, which `AudioOut` (`src/audio`) executes in order. Nothing is read back from audio.
3. `Ctx::draw` runs the draw chain: each draw node's draw-phase step updates logic state that the original changes
   while drawing, then its emit (`src/core/emit/`) reads a read-only `View` of the `World` and records
   `DrawCmd`s / `ResCmd`s into the `Recorder`.
4. At Present the `Renderer` (`Gfx`) executes the recorded list and blits the 640×480 frame to the window.

`World` holds all deterministic state and is `Clone`; `worldclone.rs` tests that a clone continues like the
original.

## Where things plug in

- **Host** (`src/core/host.rs`): input polls, the boot clock, play-time ticks, local time and save storage
  (`read` / `write` / `list` / `mkdir`). The app implements it in `src/platform.rs`, storing files on disk; tests
  and `th08-replay` use `MemHost`.
- **Game data** (`src/core/assets.rs` traits, `src/sources.rs`): a game folder supplying `.dat` or the repacked
  `.pak` ([arch/ASSETS_FORMAT.md](arch/ASSETS_FORMAT.md)).
- **Settings** (`src/settings.rs`): one typed table for command line, environment and optional `port.cfg` values;
  CLI help displays its rows. The core gets only `CoreConfig`.
- **Renderer**: the core owns the renderer as `Ctx.renderer: Box<dyn Renderer>` (handed in through `Io`); the app
  gets its `Gfx` back by a downcast (`gfx(&mut ctx)` in `src/app.rs`) for resize, surface lifecycle, captures and
  blit options.
- **Saves**: `score.dat`, `th08.cfg` and replays go through `Host` and are stored under the XDG config
  directory (`~/.config/th08/`), never in the game folder.

## How determinism is kept and checked

- Logic floats use only `src/core/fmath.rs` (pinned transcendentals, the AMD `rsqrtss` model).
  `clippy.toml` lists the banned std float methods and interior-mutability types/macros; the package `[lints]` table
  and the `#![deny(...)]` attributes in `src/core/mod.rs` / `src/formats/mod.rs` enforce them under Clippy, so an
  emit holding `&World` cannot change logic state. `cargo clippy --all-targets -- -D warnings` is clean.
- Live smoke test: `cargo run --example verify_gameplay -- <game folder>` runs `target/debug/th08` on
  Wayland/Vulkan with scripted input and screenshot checks (title, difficulty, stage 1, pause, music room).
- `cargo test` runs the unit tests, including the formatting and core determinism tests; data-dependent tests
  report their skips unless `TH08_DIR` is set (or fail under `TH08_REQUIRE_DATA=1`).
- Pixels: `hirescmp --scale 1 --save` / `--ref` compares the 640×480 frames of two builds; the renderer tests check
  that blit options stay out of the frame and that render scale k averages down to 1×.
- `session` on `specs/data/sessions/*` and `demosync 0..3`: port against the original's own traces (requires `--features xz-tools` for `.xz` traces and draw logs).
- `drawrun` writes draw logs or draw hashes from the recorded draw commands, without needing GPU pixels.
- `th08-replay` plays a recorded session or demo on the core alone and prints per-row trace hashes, for comparing a
  run against a saved trace.
- The available verification commands and audit status are recorded in [AUDIT.md](AUDIT.md).
