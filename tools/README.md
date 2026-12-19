# Tools

Headless replay, format, screenshot and comparison tools are binaries in [`src/bin`](../src/bin), run from the
single root package with `cargo run --release --bin NAME -- …`. Every bin has a one-line `//!` header and prints
usage on `--help` or bad arguments.

**Who:** *all* = any contributor; *data* = needs your own game files (`TH08_DIR` or a game folder); *GPU* = needs
a working wgpu adapter; *maintainer* = requires the reference CPU or maintainer replay/session data.

The only files in this directory are [`port_cfg.rs`](port_cfg.rs), an integration test for the port's configuration
format, and this README. Test support that needs game data or a GPU lives in [`src/testkit.rs`](../src/testkit.rs).

## Bins (`src/bin/`)

| Bin | Who | What |
|---|---|---|
| `th08` | all | Game and launcher entry point; also exposes the tool and headless switches from `Settings` |
| `th08-replay` | all | Plays a recorded session or demo headless on the core alone and prints per-row trace hashes |
| `session` | data | Replays a recorded original session headless and compares its trace (and draw log, when present) |
| `demosync` | data | Attract demo 0–3 against `specs/data/demo<N>_trace.txt`; `rng-frame` lists that frame's RNG call sites |
| `drawrun` | data | Headless run that writes a draw log, or draw hashes, for a menu script or attract demo |
| `drawdiff` | all | Per-frame diff of two draw logs; writes HTML with renders of both |
| `hirescmp` | data + GPU | Renders a session or demo at scale 1 and k, or `--save` / `--ref` frames of two builds, and compares pixels |
| `replayvideo` | data + GPU | Renders a replay or demo to video (ffmpeg), or to PNG and WAV |
| `launchershot` | all | Renders the launcher screen offscreen to a PNG (`--safe` simulates Android cutout insets) |
| `portmenushot` | data + GPU | Renders the in-game port menu over a game frame to a PNG |
| `uishots` | all (+ GPU for PNGs) | Screenshot matrix and `uicheck` layout check over a fixture save or game folder; `OUT_DIR` also writes PNGs, `index.html` and contact sheets |
| `anmview` | data | Dumps ANM textures to PNG with sprite rects; `--dis` prints the scripts |
| `eclview` | data | Disassembles an `.ecl` file; `-o` adds the decoded `ecl::Op` |
| `stdview` | data | Prints an `.std` file: header, objects, quads, instances and script |
| `datdump` | data | Extracts every `th08.dat` entry |
| `repack` | data | Builds `th08.pak` / `thbgm.pak`; `--table` writes the core's vanilla sha256 table |
| `thcrap-import` | data | Converts a Touhou Patch Center language into a local presentation pack |
| `pack-check` | all | Checks missing glyphs, per-site overflow and unknown keys of a presentation pack |
| `rsqrt_table` | maintainer | Regenerates or verifies `rsqrt_amd.bin` on the reference CPU (AMD Zen 4) |

The `th08` binary's settings/CLI is generated from the typed table in [`src/settings.rs`](../src/settings.rs); no
separate schema-generating binary is shipped.
