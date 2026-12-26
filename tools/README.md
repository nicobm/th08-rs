# Tools

Headless replay, format, screenshot and comparison tools are binaries in [`tools/bin`](bin), run from the
single root package with `cargo run --release --bin NAME -- …`. Each bin starts with a one-line `//!` header
describing its arguments; invalid invocations print usage where implemented. The live Wayland/Vulkan verifier is the
example in
[`verify_gameplay.rs`](verify_gameplay.rs).

**Who:** *all* = any contributor; *data* = needs your own game files (`TH08_DIR` or a game folder); *GPU* = needs
a working wgpu adapter. The player `th08` CLI only has `--assets`, `install`, `verify` and `--help`; tool and test
switches are environment-only (`TH08_SHOT`, `TH08_INPUT`, `TH08_DRAWLOG`, `TH08_STAGE`, `TH08_REPLAY`,
`TH08_SHOT_SIZE`, `TH08_TURBO`, `TH08_HEADLESS`, `TH08_FAST_FRAMES`, `TH08_PERSIST`, ...) and are not
player-facing options. `TH08_PERSIST=1` is only for automated verification cases inside a temporary save
sandbox.

This directory holds `bin/`, `lib/`, [`verify_gameplay.rs`](verify_gameplay.rs), [`testkit.rs`](testkit.rs), the
end-to-end CLI test [`cli.rs`](cli.rs), [`replays/`](replays/), and this README. Test support that needs game data or a GPU lives in
[`testkit.rs`](testkit.rs).

`replays/` contains 65 retail 1.00d `.rpy` replay fixtures: the three restored from `kauri-off/th08-rs` (the
game-over and hi-score-entry sessions), three user-provided community replays and 59 `Cirno-Labs/th08`
world-record replays; see [`replays/README.md`](replays/README.md) and [`replays/manifest.json`](replays/manifest.json)
for provenance, metadata and hashes. Replays recorded by the `debug` or older 1.00a executables are excluded. They
are validated headlessly by the replay codec tests and played through the real engine by `replay-parity`
(`cargo run --release --bin replay-parity -- --assets /path/to/TH08_folder`).

## Bins (`src/bin/` and `tools/bin/`)

| Bin | Who | What |
|---|---|---|
| `th08` | all | Direct game entry point and rootless `install`/`verify` CLI (developer switches are env-only) |
| `th08-replay` | all | Plays a recorded session or demo headless on the core alone and prints per-row trace hashes |
| `replay-parity` | data | Plays every bundled `.rpy` recording headlessly and checks exact stage/final scores and natural completion |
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

It launches `target/debug/th08` on Wayland/Vulkan with a hidden window, fast logical frames, scripted input and
offscreen screenshots, checks screenshot statistics and frame differences for the title, difficulty select,
stage 1 from the menu, direct stage 1 gameplay, the pause menu, music room, option menu, key config, stage
practice, spell-practice menu, result viewer, replay playback, stages 2–6A/B, Extra, the ending and staff-roll
scripts, live BGM/SE logs, game-over name entry and score.dat persistence, replay record/save plus menu playback,
Last Word card 215, and every shot type across Easy–Lunatic stage 1 and Extra, and exits non-zero on a missing
screenshot, panic or blank/wrong frame. It sets `TH08_NO_GAMEPAD` and the developer screenshot/input environment
switches; the audio case keeps the audio device enabled and `TH08_SE_LOG=1` to assert BGM/SE logs. Cases that
write saves (`name_entry_live_flow`, `replay_record_and_save`, `replay_menu_playback`) run in a temporary sandbox
with hardlinks to the real `th08.dat` / `thbgm.dat` and `TH08_PERSIST=1`, so the user's assets folder stays
untouched.

Each automated case sets `TH08_HEADLESS=1` and `TH08_FAST_FRAMES=1` (the th08 equivalents of th06-rs's
`TH06_HEADLESS` / `TH06_FAST_FRAMES`): the winit/Wayland window is created hidden (`.with_visible(false)`, no
fullscreen), logical frames advance without waiting on the 60 Hz wall clock, and the normal swapchain
acquire/present is skipped until the `TH08_SHOT` capture frame, which renders offscreen through the same wgpu
pipeline and produces the PNG checked by the verifier. Existing harness conventions remain in use: `TH08_SHOT` /
`TH08_SHOT_SIZE` for the dump frame and size, and `TH08_INPUT` for the scripted key/button ranges. th08 has no
separate boot timer, so `TH08_FAST_FRAMES` also accelerates the boot/loading frames; there is no `TH08_FAST_BOOT`
switch.

These hooks are **only for automated Verification Ledger runs**. Normal play, manual debugging, playtests and any
interactive session must run without `TH08_HEADLESS` / `TH08_FAST_FRAMES`, keeping the visible Wayland/fullscreen
window so the person can see the game and play.
