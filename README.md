# th08-rs _(th08)_

Clean-room reimplementation of 東方永夜抄　～ Imperishable Night.

Direct Wayland, Linux-only, pure safe Rust implementation of **東方永夜抄　～ Imperishable Night.** (v1.00d), using the [Cirno-Labs/th08](https://github.com/Cirno-Labs/th08), [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) and [GensokyoClub/th08](https://github.com/GensokyoClub/th08) decompilations as behavioral references and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs). No `unsafe` in the crate, no C/C++ game code, no launcher UI, no game data. The repository is `th08-rs`; the Cargo package and binary are `th08`.

## Table of Contents

- [Background](#background)
- [Install](#install)
  - [Dependencies](#dependencies)
- [Usage](#usage)
  - [CLI](#cli)
- [Required Game Files](#required-game-files)
- [Technologies](#technologies)
- [Translation Ledger](#translation-ledger)
- [Verification Ledger](#verification-ledger)
- [Thanks](#thanks)
- [Contributing](#contributing)
- [License](#license)

## Background

[Cirno-Labs/th08](https://github.com/Cirno-Labs/th08), [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) and [GensokyoClub/th08](https://github.com/GensokyoClub/th08) are the external C++ behavioral references (see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for licenses and attribution). `th08-rs` is a native 64-bit Linux (Wayland-only) Rust implementation built on [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) and its behavioral specifications in [`docs/specs/`](docs/specs/), not a static recompilation of `th08.exe`.

It preserves deterministic core logic with pinned floating-point math, the original on-disk formats, a pure-Rust format layer, and a decoupled core with no window, GPU, audio-device, or filesystem dependency. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/STATUS.md`](docs/STATUS.md), and [`docs/AUDIT.md`](docs/AUDIT.md) for the current architecture, status, and verification audit.

## Install

### Dependencies

Rust + `gcc`/`cc`, a Wayland session, Vulkan (or OpenGL/Mesa Zink fallback), PipeWire/PulseAudio, `libxkbcommon` for keyboard input, and a free/open-source Linux Japanese font (`Noto Sans CJK`, `Droid Sans Fallback`/`Japanese`, `WenQuanYi Micro Hei`, `IPA Gothic`, `VL Gothic`, `Takao`, or `M PLUS`; installed automatically when present, otherwise point `TH08_FONT` at a free font). No C audio/input development libraries are required.

```bash
cargo build --release
cargo run --release -- install "/path/to/TH08_folder_or_archive.zip"
th08
```

`--release` is recommended for playable performance.

Check the build identity:

```bash
th08 --version    # th08 v1.0.0 (commit <short-hash>)
```

## Usage

### CLI

```bash
th08
th08 --assets "/path/to/TH08_folder"
```

Useful flags: `TH08_BACKEND=gl` (force OpenGL/Zink), `TH08_NO_AUDIO=1`, `TH08_NO_GAMEPAD=1`, `TH08_FONT=/path/to/free-font.ttf`, `TH08_SOUNDFONT=/path/to/font.sf2`. Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip dialogue, `Enter` accept, `Esc` pause/back, `F11`/`Alt+Enter` fullscreen; classic arrows/`Z`/`X`/`Shift` also work. Plug-and-play gamepads use the Xbox layout.

Automated Verification Ledger tests use `TH08_HEADLESS=1` and `TH08_FAST_FRAMES=1` through `verify_gameplay` (hidden Wayland window, fast logical frames, offscreen `TH08_SHOT` PNG captures). Do not set those variables for normal play, manual debugging or interactive playtests: the game then keeps its visible Wayland/fullscreen window and normal input.

## Required Game Files

No game data is included. Supply your own Japanese v1.00d copy:

| File | Required | SHA-256 |
| :--- | :--- | :--- |
| `th08.dat` | Yes | `9d7edf43b8ddd347cbb641836f6b5050745dd936f688daebbf9382ca557043bb` |
| `thbgm.dat` | Optional | `2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89` |

`th08.exe` is never needed. Community-patched copies differ from these hashes.

## Technologies

- Rust 2024, `#![forbid(unsafe_code)]`; deterministic core with pinned floating-point math.
- 100% Rust code and tooling: the game, format parsers, tools and the translation-ledger generator/validator are all Rust; no Python, shell, C/C++ or other-language scripts are added to the repository.
- `winit` (Wayland-only, CJK CSD titles) and `wgpu` (Vulkan with OpenGL/Zink fallback).
- Pure-Rust `oxisound-pulse` audio and `/dev/input/js*` gamepad reader (no `libudev`; only devices with gamepad
  buttons are opened, so pointer/tablet `js` devices cannot steer the menu cursor).
- Pure-Rust format parsers, `image`, `zip`, `hound`; no SDL, X11, or C/C++ build deps.

## Translation Ledger

The generated coverage and verification ledger is documented in
[docs/TRANSLATION_LEDGER.md](docs/TRANSLATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin port-ledger` from the C++ authored
function snapshot and the Rust module ledger.

<!-- PORT-LEDGER:START -->
| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 1116 / 1116 (100.00%) | 459,958 / 459,958 (100.00%) |
| Rust implementation present (verified + ported + partial) | 1116 / 1116 (100.00%) | 459,958 / 459,958 (100.00%) |
| Rust verified by module tests | 1116 / 1116 (100.00%) | 459,958 / 459,958 (100.00%) |
| Rust ported (not unit-verified per module) | 0 / 1116 (0.00%) | 0 / 459,958 (0.00%) |
| Rust partial / approximate | 0 / 1116 (0.00%) | 0 / 459,958 (0.00%) |
| Excluded (debug-only C++ code) | 0 / 1116 (0.00%) | 0 / 459,958 (0.00%) |
<!-- PORT-LEDGER:END -->

## Verification Ledger

The generated verification coverage ledger is documented in
[docs/VERIFICATION_LEDGER.md](docs/VERIFICATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin verify-ledger` from Rust test evidence,
required runtime scenario rows, the 40 bundled `.rpy` replay recordings in
`tools/replays/` (3 kauri-off Stage 1 session fixtures plus 37 user-provided
community replays across Normal/Lunatic, including full 6-stage clears; 210
recorded stages total), and repository guardrails.
Reproduce the 1:1 replay parity oracle against your local assets with:

```bash
cargo run --release --bin replay-parity -- --assets "/path/to/TH08_folder"
```

<!-- VERIFY-LEDGER:START -->
| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 30 | 30 | 100.00% |
| Headless scenarios | 27 | 27 | 100.00% |
| Live-asset scenarios | 28 | 28 | 100.00% |
| All required scenarios | 55 | 55 | 100.00% |
| Bundled replay parity (1:1) | 37 | 40 | 92.50% |
| Bundled replay stages exact | 197 | 210 | 93.81% |
| Engineering guardrails | 3 | 3 | 100.00% |
<!-- VERIFY-LEDGER:END -->

## Thanks

### Decompilations and behavioral references

- [Cirno-Labs/th08](https://github.com/Cirno-Labs/th08) (GPL-3.0-only) — primary matching v1.00d C++ decompilation and behavioral reference.
- [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) (MIT) — exact-source cross-check and Linux source-port reference (`src/modern`, `port/portable-64bit`).
- [GensokyoClub/th08](https://github.com/GensokyoClub/th08) (MIT) — predecessor decompilation and behavioral reference.

### th08 source ports

- [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) (GPL-3.0-only) — upstream Rust implementation and behavioral specifications; this repository is forked from it.
- [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) (MIT) — reference Linux source port used for platform/behavior cross-checking.

### Game

- Team Shanghai Alice (ZUN) for *東方永夜抄　～ Imperishable Night.*

Third-party license texts and attribution are collected in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th08-rs/issues). Keep the crate and all tooling 100% Rust (no Python/shell/C/C++ scripts) and do not add copyrighted game data.

## License

GPL-3.0-only. See [LICENSE](LICENSE). © 2026 nicobm and contributors. Touhou Project assets remain © Team Shanghai Alice. External decompilation references and their MIT/GPL notices are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
