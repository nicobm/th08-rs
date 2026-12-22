# th08-rs _(th08)_

Clean-room reimplementation of 東方永夜抄　～ Imperishable Night.

Direct Wayland, Linux-only, pure safe Rust implementation of **東方永夜抄　～ Imperishable Night.** (v1.00d), based on [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs). No `unsafe` in the crate, no C/C++ game code, no launcher UI, no game data. The repository is `th08-rs`; the Cargo package and binary are `th08`.

## Install

Dependencies: Rust + `gcc`/`cc`, a Wayland session, Vulkan, PipeWire/PulseAudio, and for keyboard input `libxkbcommon`; no C audio/input development libraries are required.

```bash
cargo build --release
cargo run --release -- install "/path/to/TH08_folder_or_archive.zip"
th08
```

`--release` is recommended for playable performance.

## Usage

```bash
th08
th08 --assets "/path/to/TH08_folder"
```

Useful flags: `TH08_NO_AUDIO=1`, `TH08_NO_GAMEPAD=1`, `TH08_FONT=/path/to/font.ttf`, `TH08_SOUNDFONT=/path/to/font.sf2`. Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip dialogue, `F11`/`Alt+Enter` fullscreen, `Esc` pause; classic arrows/`Z`/`X`/`Shift` also work. Gamepads use the Xbox layout.

## Required Game Files

No game data is included. Supply your own Japanese v1.00d copy:

| File | Required | SHA-256 |
| :--- | :--- | :--- |
| `th08.dat` | Yes | `9d7edf43b8ddd347cbb641836f6b5050745dd936f688daebbf9382ca557043bb` |
| `thbgm.dat` | Optional | `2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89` |

`th08.exe` is never needed. Community-patched copies differ from these hashes.

## Technologies

- Rust 2024, `#![forbid(unsafe_code)]`; deterministic core with pinned floating-point math.
- `winit` (Wayland-only, CJK CSD titles) and `wgpu` (Vulkan only).
- Pure-Rust `oxisound-pulse` audio and `/dev/input/js*` gamepad reader (no `libudev`).
- Pure-Rust format parsers, `image`, `zip`, `hound`; no SDL, X11, or C/C++ build deps.

## Translation Ledger

The generated coverage and verification ledger is documented in
[docs/TRANSLATION_LEDGER.md](docs/TRANSLATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin port-ledger` from the C++ authored
function snapshot and the Rust module ledger.

<!-- PORT-LEDGER:START -->
| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 1106 / 1106 (100.00%) | 459,396 / 459,396 (100.00%) |
| Rust implementation present (verified + ported + partial) | 1104 / 1106 (99.82%) | 459,386 / 459,396 (100.00%) |
| Rust verified by module tests | 991 / 1106 (89.60%) | 438,155 / 459,396 (95.38%) |
| Rust ported (not unit-verified per module) | 36 / 1106 (3.25%) | 9,185 / 459,396 (2.00%) |
| Rust partial / approximate | 77 / 1106 (6.96%) | 12,046 / 459,396 (2.62%) |
| Excluded (debug-only C++ code) | 2 / 1106 (0.18%) | 10 / 459,396 (0.00%) |
<!-- PORT-LEDGER:END -->

## Thanks

- [GensokyoClub/th08](https://github.com/GensokyoClub/th08) for the v1.00d decompilation.
- [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) for the upstream Rust implementation and behavioral specs.
- [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs) for the architecture and organization.
- Team Shanghai Alice (ZUN) for *東方永夜抄　～ Imperishable Night.*

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th08-rs/issues). Keep the code pure safe Rust and do not add copyrighted game data.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). © 2026 nicobm and contributors. Touhou Project assets remain © Team Shanghai Alice.
