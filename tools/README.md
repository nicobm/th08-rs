# Tools

Headless replay, format, screenshot and comparison tools are binaries in [`tools/bin`](bin), run from the
single root package with `cargo run --release --bin NAME -- …`. Each bin starts with a one-line `//!` header
describing its arguments; invalid invocations print usage where implemented. The live Wayland/Vulkan verifier is the
example in
[`verify_gameplay.rs`](verify_gameplay.rs).

**Who:** *all* = any contributor; *data* = needs your own game files (`TH08_DIR` or a game folder); *GPU* = needs
a working wgpu adapter. The player `th08` CLI only has `--assets`, `install`, `verify` and `--help`; tool and test
switches are environment-only (`TH08_SHOT`, `TH08_INPUT`, `TH08_DRAWLOG`, `TH08_STAGE`, `TH08_REPLAY`,
`TH08_SHOT_SIZE`, `TH08_TURBO`, ...) and are not player-facing options.

This directory holds `bin/`, `lib/`, [`verify_gameplay.rs`](verify_gameplay.rs), [`testkit.rs`](testkit.rs), the
end-to-end CLI test [`cli.rs`](cli.rs), and this README. Test support that needs game data or a GPU lives in
[`testkit.rs`](testkit.rs).

## Bins (`src/bin/` and `tools/bin/`)

| Bin | Who | What |
|---|---|---|
| `th08` | all | Direct game entry point and rootless `install`/`verify` CLI (developer switches are env-only) |
| `th08-replay` | all | Plays a recorded session or demo headless on the core alone and prints per-row trace hashes |
| `session` | data | Replays a recorded original session headless and compares its plain-text trace and draw log |
| `demosync` | data | Attract demo 0–3 against `docs/specs/data/demo<N>_trace.txt`; `rng-frame` lists that frame's RNG call sites |
| `drawrun` | data | Headless run that writes a plain-text draw log, or draw hashes, for a menu script or attract demo |
| `drawdiff` | all | Per-frame diff of two plain-text draw logs; writes HTML with renders of both |
| `anmview` | data | Dumps ANM textures to PNG with sprite rects; `--dis` prints the scripts |
| `eclview` | data | Disassembles an `.ecl` file; `-o` adds the decoded `ecl::Op` |
| `stdview` | data | Prints an `.std` file: header, objects, quads, instances and script |
| `datdump` | data | Extracts every `th08.dat` entry |

`th08 --help` prints the small CLI usage (launch with `--assets`, `install`, `verify`); there is no generated
settings table or `port.cfg`.

## Live verifier (`verify_gameplay`)

Build the debug game binary, then run the verifier against a folder containing your own `th08.dat` / `thbgm.dat`:

```bash
cargo build --offline --bin th08
cargo run --offline --example verify_gameplay -- "/path/to/TH08_folder"
```

It launches `target/debug/th08` on Wayland/Vulkan with scripted input and screenshots, checks screenshot statistics
and frame differences for the title, difficulty select, stage 1 from the menu, direct stage 1 gameplay, the pause
menu, music room, option menu, key config, stage practice, spell-practice menu, result viewer, replay playback,
stages 2–6A/B, Extra, the ending and staff-roll scripts and live BGM/SE logs, and exits non-zero on a missing
screenshot, panic or blank/wrong frame. It sets `TH08_NO_GAMEPAD` and the developer screenshot/input environment switches; the audio
case keeps the audio device enabled and `TH08_SE_LOG=1` to assert BGM/SE logs. The assets folder is used in place
and saves stay untouched (tool runs suppress save writes).
