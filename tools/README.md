# Tools

Headless replay, format, screenshot and comparison tools are binaries in [`tools/bin`](bin), run from the
single root package with `cargo run --release --bin NAME -- …`. Every bin has a one-line `//!` header and prints
usage on `--help` or bad arguments. The live Wayland/Vulkan verifier is the example in
[`verify_gameplay.rs`](verify_gameplay.rs).

**Who:** *all* = any contributor; *data* = needs your own game files (`TH08_DIR` or a game folder); *GPU* = needs
a working wgpu adapter.

This directory holds `bin/`, `lib/`, [`verify_gameplay.rs`](verify_gameplay.rs), [`testkit.rs`](testkit.rs),
integration tests in [`port_cfg.rs`](port_cfg.rs) and [`cli.rs`](cli.rs), and this README. Test support that needs
game data or a GPU lives in [`testkit.rs`](testkit.rs).

## Bins (`src/bin/` and `tools/bin/`)

| Bin | Who | What |
|---|---|---|
| `th08` | all | Direct game entry point, rootless `install`/`verify` CLI, and `Settings` headless switches |
| `th08-replay` | all | Plays a recorded session or demo headless on the core alone and prints per-row trace hashes |
| `session` | data | Replays a recorded original session headless and compares its trace and draw log (`--features xz-tools`) |
| `demosync` | data | Attract demo 0–3 against `specs/data/demo<N>_trace.txt`; `rng-frame` lists that frame's RNG call sites |
| `drawrun` | data | Headless run that writes a draw log, or draw hashes, for a menu script or attract demo (`--features xz-tools`) |
| `drawdiff` | all | Per-frame diff of two draw logs; writes HTML with renders of both (`--features xz-tools`) |
| `hirescmp` | data + GPU | Renders a session or demo at scale 1 and k, or `--save` / `--ref` frames of two builds, and compares pixels |
| `replayvideo` | data + GPU | Renders a replay or demo to video (ffmpeg), or to PNG and WAV |
| `anmview` | data | Dumps ANM textures to PNG with sprite rects; `--dis` prints the scripts |
| `eclview` | data | Disassembles an `.ecl` file; `-o` adds the decoded `ecl::Op` |
| `stdview` | data | Prints an `.std` file: header, objects, quads, instances and script |
| `datdump` | data | Extracts every `th08.dat` entry |
| `repack` | data | Builds `th08.pak` / `thbgm.pak`; `--table` writes the core's vanilla sha256 table (`--features zstd-encode`) |

The `th08` binary's settings/CLI is generated from the typed table in [`src/settings.rs`](../src/settings.rs);
`th08 --help` prints the CLI summary and that table. No separate schema-generating binary is shipped.

## Live verifier (`verify_gameplay`)

Build the debug game binary, then run the verifier against a folder containing your own `th08.dat` / `thbgm.dat`:

```bash
cargo build --offline --bin th08
cargo run --offline --example verify_gameplay -- "/path/to/TH08_folder"
```

It launches `target/debug/th08` on Wayland/Vulkan with isolated XDG config/data directories and scripted input,
checks screenshot statistics and frame differences for the title, difficulty select, stage 1 from the menu,
direct stage 1 gameplay, the pause menu and the music room, and exits non-zero on a missing screenshot, panic or
blank/wrong frame.
