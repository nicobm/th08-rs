# th08-rs _(th08)_

Clean-room reimplementation of 東方永夜抄　～ Imperishable Night.

Direct Wayland, Linux-only, pure safe Rust implementation of **東方永夜抄　～ Imperishable Night.** (v1.00d), based on the [GensokyoClub/th08](https://github.com/GensokyoClub/th08) decompilation and using the complete authored C++ reconstruction of [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) as the translation reference; forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs). No `unsafe` in the crate, no C/C++ game code, no launcher UI, no game data. The repository is `th08-rs`; the Cargo package and binary are `th08`.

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

[N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) is the complete C++ source reconstruction of **東方永夜抄　～ Imperishable Night.** v1.00d and is the behavioral reference used by this port and its translation ledger. [GensokyoClub/th08](https://github.com/GensokyoClub/th08) is the upstream v1.00d decompilation project. `th08-rs` is a native 64-bit Linux (Wayland-only) Rust implementation built on [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) and its behavioral specifications in [`docs/specs/`](docs/specs/), not a static recompilation of `th08.exe`.

It preserves deterministic core logic with pinned floating-point math, the original on-disk formats, a pure-Rust format layer, and a decoupled core with no window, GPU, audio-device, or filesystem dependency. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/STATUS.md`](docs/STATUS.md), and [`docs/AUDIT.md`](docs/AUDIT.md) for the current architecture, status, and verification audit.

## Install

### Dependencies

Rust + `gcc`/`cc`, a Wayland session, Vulkan, PipeWire/PulseAudio, and for keyboard input `libxkbcommon`; no C audio/input development libraries are required.

```bash
cargo build --release
cargo run --release -- install "/path/to/TH08_folder_or_archive.zip"
th08
```

`--release` is recommended for playable performance.

Check the build identity:

```bash
th08 --version    # th08 0.2.1 (commit <short-hash>)
```

The release version is tracked in [`VERSION`](VERSION) and must match the `Cargo.toml` package version.

## Usage

### CLI

```bash
th08
th08 --assets "/path/to/TH08_folder"
```

Useful flags: `TH08_NO_AUDIO=1`, `TH08_NO_GAMEPAD=1`, `TH08_FONT=/path/to/font.ttf`, `TH08_SOUNDFONT=/path/to/font.sf2`. Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip dialogue, `F11`/`Alt+Enter` fullscreen, `Esc` pause; classic arrows/`Z`/`X`/`Shift` also work. Gamepads use the Xbox layout.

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
- `winit` (Wayland-only, CJK CSD titles) and `wgpu` (Vulkan only).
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
| C++ reference authored functions exact | 1106 / 1106 (100.00%) | 459,396 / 459,396 (100.00%) |
| Rust implementation present (verified + ported + partial) | 1106 / 1106 (100.00%) | 459,396 / 459,396 (100.00%) |
| Rust verified by module tests | 1106 / 1106 (100.00%) | 459,396 / 459,396 (100.00%) |
| Rust ported (not unit-verified per module) | 0 / 1106 (0.00%) | 0 / 459,396 (0.00%) |
| Rust partial / approximate | 0 / 1106 (0.00%) | 0 / 459,396 (0.00%) |
| Excluded (debug-only C++ code) | 0 / 1106 (0.00%) | 0 / 459,396 (0.00%) |
<!-- PORT-LEDGER:END -->

## Verification Ledger

The generated verification coverage ledger is documented in
[docs/VERIFICATION_LEDGER.md](docs/VERIFICATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin verify-ledger` from Rust test evidence,
required runtime scenario rows and repository guardrails.

<!-- VERIFY-LEDGER:START -->
| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 30 | 30 | 100.00% |
| Headless scenarios | 27 | 27 | 100.00% |
| Live-asset scenarios | 28 | 28 | 100.00% |
| All required scenarios | 55 | 55 | 100.00% |
| Engineering guardrails | 3 | 3 | 100.00% |
<!-- VERIFY-LEDGER:END -->

## Thanks

- [N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) for the complete authored C++ reconstruction used as the translation and ledger reference.
- [GensokyoClub/th08](https://github.com/GensokyoClub/th08) for the upstream v1.00d decompilation.
- [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) for the upstream Rust implementation and behavioral specs.
- Team Shanghai Alice (ZUN) for *東方永夜抄　～ Imperishable Night.*

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th08-rs/issues). Keep the crate and all tooling 100% Rust (no Python/shell/C/C++ scripts) and do not add copyrighted game data.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). © 2026 nicobm and contributors. Touhou Project assets remain © Team Shanghai Alice.
