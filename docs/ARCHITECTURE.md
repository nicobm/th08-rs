# Architecture

How the port is built today. The design reasoning behind it is in [DECISIONS.md](DECISIONS.md); behaviour itself is
described only by the specs in [`specs/`](specs/).

## Package and modules

The repository is one Cargo package (`th08`): a library crate in `src/lib.rs`, the game entry point in `src/bin/`,
and the tool binaries in `tools/bin/` with their support libraries and integration tests in `tools/`. The game
implementation is being migrated to the crate-root `src/*.rs` units in the exact order of the
[Cirno-Labs/th08](https://github.com/Cirno-Labs/th08) `src/*.cpp` reference ([CIRNO_MODULES.md](CIRNO_MODULES.md));
legacy module paths remain re-exports while each unit is migrated. The port layers keep the former workspace split:

```
formats ─► out ─┬──────────────► render ─┬──────────────┐
(parsers) (output)             (wgpu)    │              ▼
                 └─► core ─┬──────────────► platform::app
                    (logic) ├─► audio ────► (root modules and bins)
                            └─► replay_runner (headless runner, core only)
```

`tools` holds trace and draw-log helpers; `testkit` is the shared test support module. There are no separate test-support or packaging crates.

| Module | Owns | Does not touch |
|---|---|---|
| `src/formats` | parsers and writers of the original files (archive, ANM, ECL, STD, MSG, replay, score.dat…); bytes in, structs out | IO, `unsafe` |
| `src/out` | output types both sides write: `Recorder`, `DrawCmd` / `ResCmd` / `TextCmd`, `TexId`s, the draw log format (`drawfmt`), built-in text and printf helpers (`builtin`, `text`); `src/core` re-exports them under `core::*` | game state |
| `src/core` | all game logic: `World`, the frame driver `Ctx`, every ported subsystem, the emits that turn state into draw commands, `fmath` | window, GPU, sound device, file system, clocks, threads |
| `src/render` | `Gfx`: executes the `DrawCmd` / `ResCmd` lists on wgpu; text rasterising | game state |
| `src/audio` | `Audio`: executes the core's `SoundCmd`s on pure-Rust `oxisound-core` + `oxisound-pulse`; WAV BGM from `thbgm.dat`, MIDI sequencer and synth | game state |
| `src/replay_runner` | sessions and demos played on `core` alone (`ReplayHost`, no render / audio), per-row trace hashes | — |
| `tools/lib` | trace, draw-log and comparison helpers behind the tool binaries | — |
| app modules in `src/` | winit window and event loop (`src/unsorted4418c0.rs`), direct startup & rootless installer, settings, `Host` implementation, data sources, pacer and input | logic |
| `src/bin/`, `tools/bin/` | `th08` plus the 9 replay, viewer and comparison tools (see [`tools/README.md`](../tools/README.md)) | — |
| `tools/testkit.rs` | test support: tests that need game data or a GPU print `skipped: <test>: <why>`, or fail under `TH08_REQUIRE_DATA=1` | everything else |

## One frame

1. The app's pacer (`src/pacer.rs`) decides when a logic frame is due (60 Hz, or turbo). For automated Verification
   Ledger runs only, `TH08_FAST_FRAMES=1` drops the wall-clock wait (and the hidden `TH08_HEADLESS` window stays
   invisible without fullscreen); normal launches keep the visible Wayland/fullscreen window and 60 Hz pacing.
2. `Ctx::calc` runs the calc chain over `World`: input comes only through `Host::poll_input`, then Sound_Update
   queues `SoundCmd`s, which `AudioOut` (`src/audio`) executes in order. Nothing is read back from audio.
3. `Ctx::draw` runs the draw chain: each draw node's draw-phase step updates logic state that the original changes
   while drawing, then its emit (`src/core/emit/`) reads a read-only `View` of the `World` and records
   `DrawCmd`s / `ResCmd`s into the `Recorder`.
4. At Present the `Renderer` (`Gfx`) executes the recorded list and blits the 640×480 frame to the window. In
   `TH08_FAST_FRAMES` mode non-capture frames skip swapchain acquire/present (and GPU rendering); the `TH08_SHOT`
   frame instead renders offscreen and writes the PNG checked by `verify_gameplay`.

`World` holds all deterministic state and is `Clone`; `worldclone.rs` tests that a clone continues like the
original.

## Where things plug in

- **Host** (`src/core/host.rs`): input polls, the boot clock, play-time ticks, local time and save storage
  (`read` / `write` / `list` / `mkdir`). The app implements it in `src/platform.rs`, storing files on disk; tests
  use `MemHost`; `th08-replay` uses its own in-memory `ReplayHost`.
- **Game data** (`src/core/assets.rs` traits, `src/sources.rs`): a game folder supplying the original `.dat` files
  ([FORMATS.md](FORMATS.md)).
- **Settings** (`src/settings.rs`): environment-only developer/test switches (`TH08_*`) and the resolved data/save
  directory. Player configuration is the original `th08.cfg` from the in-game Options; the CLI exposes only
  `--assets`, `install`, `verify` and `--help`. The core gets only `CoreConfig`.
- **Renderer**: the core owns the renderer as `Ctx.renderer: Box<dyn Renderer>` (handed in through `Io`); the app
  gets its `Gfx` back by a downcast (`gfx(&mut ctx)` in `src/unsorted4418c0.rs`) for resize, surface-loss recovery and captures.
- **Saves**: `score.dat`, `th08.cfg` and `replay/` go through `Host` and live in the resolved game data directory
  (`~/.local/share/th08-rs/` for an installed game), matching th06-rs/th07-rs; saves are never written into an
  unrelated folder.

## How determinism is kept and checked

- Logic floats use only `src/core/fmath.rs` (pinned transcendentals, the AMD `rsqrtss` model).
  `clippy.toml` lists the banned std float methods and interior-mutability types/macros; the package `[lints]` table
  and the `#![deny(...)]` attributes in `src/core/mod.rs` / `src/formats/mod.rs` enforce them under Clippy, so an
  emit holding `&World` cannot change logic state. `cargo clippy --all-targets -- -D warnings` is clean.
- Live smoke test: `cargo run --example verify_gameplay -- <game folder>` runs `target/debug/th08` with a hidden
  Wayland window and fast logical frames (`TH08_HEADLESS=1`, `TH08_FAST_FRAMES=1`), scripted input and offscreen
  PNG captures (title, menus, options/key config, stage practice, spell-practice menu, result viewer, replay
  playback, stages 1–6A/B and Extra, ending/staff-roll scripts, music room, pause and live audio logs), plus
  sandboxed live name-entry/score.dat persistence, replay record/save and replay-menu playback, Last Word card
  215 and a 12-shot × 5-difficulty live matrix. Human playtests/debugging must not set those variables and use the
  normal visible window.
- `cargo test` runs the unit tests, including the formatting and core determinism tests; data-dependent tests
  report their skips unless `TH08_DIR` is set (or fail under `TH08_REQUIRE_DATA=1`).
- Pixels: renderer tests cover texture rebuilds, self-copies and the 640×480 frame path; live captures are checked by
  `verify_gameplay`.
- `session` on `docs/specs/data/sessions/*` and `demosync 0..3`: port against the original's own plain-text traces and draw logs.
- `drawrun` writes draw logs or draw hashes from the recorded draw commands, without needing GPU pixels.
- `th08-replay` plays a recorded session or demo on the core alone and prints per-row trace hashes, for comparing a
  run against a saved trace.
- The available verification commands and audit status are recorded in [AUDIT.md](AUDIT.md).
