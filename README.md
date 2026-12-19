# th08-rs

**Game is 100% playable (bit-exact core) — Linux-only, Wayland-only, pure safe Rust migration in progress!**

A **pure-Rust** implementation of **Touhou 08 (`東方永夜抄 ～ Imperishable Night`, version 1.00d)** — translated from the original decompiled code of [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) — being streamlined onto the same **64-bit Linux, Wayland-only, pure safe Rust** philosophy as [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs).

The repository already delivers a **bit-exact** Rust implementation of the full game (all stages including Extra, all 12 shot types, bombs, Last Spells, spell cards, dialogue, night clock, endings, Music Room, and BGM, verified against 1,010 community replays). This fork's goal is to strip out all non-Rust code and non-Linux targets (Windows, Android, WebAssembly, X11, C/C++ probes and build scripts) so that `th08-rs` runs exclusively as a **native 64-bit Linux Wayland application** with Vulkan/OpenGL (`wgpu`), pure-Rust audio, zero C/C++ game code, and `#![forbid(unsafe_code)]`.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own a copy of *Touhou Eiyashou ~ Imperishable Night* (v1.00d, original Japanese edition) by Team Shanghai Alice and supply your own game files (`th08.dat` and `thbgm.dat`).

## How to build

Currently (while the fork migration is in progress), build and run with the pinned Rust toolchain from `rust-toolchain.toml`:

```bash
cargo build --release --bin th08
cargo run --release -- "/path/to/TH08 - Imperishable Night"
```

If `libudev-dev` is not installed on your system, build without the optional `gilrs` Linux gamepad feature:

```bash
cargo build --release --bin th08 --no-default-features
```

## Index

1. [Overview](#1-overview)
2. [Technologies Used](#2-technologies-used)
3. [Project Layout](#3-project-layout)
4. [Required Game Assets (v1.00d Japanese)](#4-required-game-assets-v100d-japanese)
5. [Requirements & Dependencies](#5-requirements--dependencies)
6. [Usage & Controls](#6-usage--controls)
7. [Testing & Verification](#7-testing--verification)
8. [Troubleshooting](#8-troubleshooting)
9. [License](#9-license)
10. [Credits and Acknowledgments](#10-credits-and-acknowledgments)

---

## 1. Overview

**[GensokyoClub/th08](https://github.com/GensokyoClub/th08)** is the C++ decompilation targeting the original 32-bit Windows executable (`th08.exe` v1.00d). **`th08-rs`** is a **native 64-bit Linux (`x86_64`) Rust implementation** aligned with that decompilation (built on the fork of [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) and its 17 behavioral specifications in [`specs/`](specs/)) — **not** a static recompilation of the `.exe`.

It preserves:

- **Bit-exact 2004 gameplay logic**: deterministic `World` state, pinned floating-point math (`th08-core/src/fmath.rs`), frame-by-frame and RNG-call-by-RNG-call parity with the original v1.00d executable (verified upstream across demos, recorded sessions, and 1,010 community `.rpy` replays).
- **2004 on-disk binary formats**: `th08.dat` / `thbgm.dat` archives, `.ANM` / `.STD` / `.ECL` / `.MSG` parsers, `.rpy` replays, `score.dat`, and `th08.cfg` — all isolated inside the pure-Rust `th08-formats` crate with no IO or `unsafe`.
- **Decoupled core architecture**: `th08-core` has zero dependency on windowing, GPU, audio devices, or the filesystem; rendering is recorded as command lists (`th08-out`) executed by `th08-render` (`wgpu`).

### Fork Alignment Roadmap (matching `th06-rs` & `th07-rs`)

This fork is being reorganized to match the same principles as `th06-rs` and `th07-rs`:

| Goal | Current State in Fork | Target |
| :--- | :--- | :--- |
| Display server | **Wayland-only** (`winit` & `egui-winit` with X11 disabled) | **Done** |
| Non-Rust directories | `android/`, `web/`, `re/`, `packaging/`, `vendor/` removed; icons moved to `assets/` | **Done** |
| Non-Linux targets | `rust-toolchain.toml`, `build.rs` & `Cargo.toml` stripped of Windows/Android/Wasm deps | **Done** |
| Platform source cleanup | All `android`, `wasm32`, `windows`, and `macos` `#[cfg]` blocks removed across `src/`, `crates/`, and `tools/` | **Done** |
| Safety | **0 `unsafe` in `src/`** (1 SSE tool line left in `th08-tools`) | **`#![forbid(unsafe_code)]`** + `#![deny(clippy::unwrap_used, clippy::panic)]` |
| Audio backend | `cpal` (requires ALSA headers on Linux) | **100% pure-Rust `oxisound-pulse`** (no `alsa-lib`, no `libpulse`, no `cpal`) |
| Gamepad backend | `gilrs` (links `libudev` on Linux) | **Pure-Rust Linux gamepad** (no `-devel` C deps) |
| CLI & install | Runs directly with game folder argument; launcher UI (`egui`) | Rootless `~/.local` `verify` / `install` workflow + desktop entry & SVG icon |
| Controls | **WASD + JKLI** active by default alongside classic Touhou bindings | **Done** |

---

## 2. Technologies Used

- **Language:** Rust (Edition 2024, toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml)).
- **Windowing & Input:** `winit` 0.30 (Wayland-only via `wayland`, `wayland-dlopen`, `wayland-csd-adwaita`, `rwh_06`; no X11, with automatic CJK+Latin font selection for GNOME/Adwaita CSD window titles rendering `東方永夜抄　～ Imperishable Night. ver 1.00d`).
- **Graphics:** `wgpu` 30 executing `th08-out` draw command lists on Vulkan / OpenGL (with `egui-wgpu` for the launcher UI).
- **Audio:** Currently `cpal` (`th08-audio`) decoding WAV BGM from `thbgm.dat`, Ogg Vorbis (`lewton`), and MIDI (`rustysynth`). *Target: replace with pure-Rust `oxisound-pulse` over the PipeWire/PulseAudio Unix socket.*
- **Formats & Utilities:** `image` (PNG/JPEG), `zip`, `toml`, `serde_json`, `clap`, `rfd`, `hound`.

---

## 3. Project Layout

Current workspace layout (as forked from `kauri-off/th08-rs`):

```text
th08-rs/
├── Cargo.toml             # Workspace manifest (package `th08`, v0.2.1)
├── Cargo.lock             # Pinned dependency lockfile
├── rust-toolchain.toml    # Pinned Rust 1.98.0 toolchain
├── clippy.toml            # Workspace Clippy configuration
├── LICENSE                # GPL-3.0-or-later License
├── assets/
│   └── th08-rs.svg        # Scalable launcher icon
├── specs/                 # 17 behavioral specifications (source of truth for game logic)
├── docs/                  # Architecture notes, status, decisions & playing guide
├── crates/
│   ├── th08-formats/      # Parsers & writers for original formats (archive, ANM, ECL, STD, MSG, replay, score.dat)
│   ├── th08-out/          # Shared draw/resource/text command lists & draw log format
│   ├── th08-core/         # Pure deterministic game logic (`World`, `Ctx`, `fmath`, emits)
│   ├── th08-render/       # `wgpu` renderer executing `th08-out` command lists + text rasterizing
│   ├── th08-audio/        # Audio output executing `SoundCmd`s (`cpal`, WAV BGM, MIDI synth)
│   ├── th08-thcrap/       # Translation pack builder (thpatch support)
│   ├── th08-repack/       # `.dat` → `.pak` repacker
│   ├── th08-replay/       # Headless replay/session runner (`th08-core` only)
│   ├── th08-tools/        # Trace, draw-log & comparison utilities
│   └── th08-testkit/      # Test helpers for data/GPU-dependent tests
├── src/                   # `th08` binary: winit event loop, launcher, settings, Host & platform layer
├── tools/                 # Pure-Rust tests & helpers (`port_cfg.rs`, `fmath_xplat/`)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the crate dependency graph and frame pipeline.

---

## 4. Required Game Assets (v1.00d Japanese)

The authentic v1.00d release of Touhou 08 is in **Japanese** (Shift-JIS). Provide these files from your own legal copy of *Touhou Eiyashou ~ Imperishable Night*:

| File | Alternative | Role |
| :--- | :--- | :--- |
| `th08.dat` | `th08.pak` | Main archive (ANM, STD, ECL, MSG, sprites, SFX, scripts) |
| `thbgm.dat` | `thbgm.pak` | Stereo PCM soundtrack |
| `th08.exe` | — | *(not required and never executed)* |

---

## 5. Requirements & Dependencies

### Minimum System Requirements

- **OS:** Any 64-bit (`x86_64`) Linux distribution (Fedora, Debian, Ubuntu, Arch, Void, Alpine, openSUSE, NixOS, SteamOS, etc.).
- **Display & Graphics:** A Wayland desktop session with a Vulkan-capable GPU driver (or OpenGL fallback via `wgpu`).
- **Audio:** PipeWire or PulseAudio (via ALSA compatibility while `cpal` is still in use).
- **Game Data:** Your own legal copy of *Touhou 08 v1.00d* (see [Section 4](#4-required-game-assets-v100d-japanese)).

### What Each Package Does (in plain language)

> **Note:** Until `cpal` and `gilrs` are replaced with pure-Rust backends (matching `th06-rs` / `th07-rs`), building on Linux still requires ALSA development headers (`alsa-lib-devel` / `libasound2-dev`), `pkg-config`, and optionally `udev` headers (`systemd-devel` / `libudev-dev`) for gamepad support (`--no-default-features` skips `libudev`).

| Package | Needed For | What It Does |
| :--- | :--- | :--- |
| **`rustup` / `cargo`** | Build | Installs the pinned Rust toolchain (`rust-toolchain.toml`) and builds `th08`. |
| **`gcc`** *(+ `musl-dev` on Alpine)* | Build | Standard system linker (`cc`/`ld`) used by Cargo. |
| **`pkg-config` + ALSA dev headers** | Build *(temporary)* | Required by `cpal` on Linux until replaced with pure-Rust `oxisound-pulse`. |
| **`udev` dev headers** | Build *(optional)* | Required by `gilrs` unless building with `--no-default-features`. |
| **`wayland-libs`** (`libwayland-client0` / `wayland`) | Running the game | Opens and displays a native Wayland window (loaded dynamically via `dlopen`). |
| **`libxkbcommon`** (`libxkbcommon0`) | Running the game | Translates keyboard layouts and key presses on Wayland. |
| **`mesa-vulkan-drivers`** (`vulkan-icd-loader` / `vulkan-loader`) | Running the game | GPU driver library for Vulkan rendering. |

### Packages by Distribution

| Distribution | Current Build Packages | Runtime Libraries |
| :--- | :--- | :--- |
| **Fedora / Workstation / Silverblue** | `gcc` `pkgconf-pkg-config` `alsa-lib-devel` *(opt: `systemd-devel`)* | `wayland-libs` `libxkbcommon` `mesa-vulkan-drivers` |
| **Debian / Ubuntu** | `gcc` `pkg-config` `libasound2-dev` *(opt: `libudev-dev`)* | `libwayland-client0` `libxkbcommon0` `mesa-vulkan-drivers` |
| **Arch Linux** | `gcc` `pkgconf` `alsa-lib` *(opt: `systemd-libs`)* | `wayland` `libxkbcommon` `vulkan-icd-loader` |
| **Void Linux** | `gcc` `pkg-config` `alsa-lib-devel` *(opt: `eudev-libudev-devel`)* | `wayland` `libxkbcommon` |
| **Alpine Linux (`musl`)** | `gcc` `musl-dev` `pkgconf` `alsa-lib-dev` *(opt: `eudev-dev`)* | `libxkbcommon` `wayland-libs-client` `vulkan-loader` `mesa-vulkan-dri3` |

### Building Cleanly with Distrobox or Fedora `toolbox` (Optional)

On immutable/atomic distributions (Fedora Silverblue, Bazzite, SteamOS) you can compile inside a container without installing build tools on the host:

- **Using [Distrobox](https://distrobox.it/):**
  ```bash
  distrobox create -n th08-build --image fedora:latest
  distrobox enter th08-build
  sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel
  cargo build --release --bin th08 --no-default-features
  exit
  ```
- **Using Fedora `toolbox`:**
  ```bash
  toolbox create
  toolbox enter
  sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel
  cargo build --release --bin th08 --no-default-features
  exit
  ```

---

## 6. Usage & Controls

### Running the game

Pass your Touhou 08 folder on the command line, or pick it in the launcher on first start:

```bash
cargo run --release -- "/path/to/TH08 - Imperishable Night"
```

Run `th08 --help` to see all available flags and settings.

On Linux, saves, replays, and `port.cfg` are currently stored in:

- `~/.config/th08/` *(target: align with `~/.local/share/th08-rs/` and rootless `~/.local` install workflow)*

### Controls

Both ergonomic **WASD + JKLI** and classic Touhou bindings are active simultaneously by default (full details in [docs/PLAYING.md](docs/PLAYING.md)):

| Action | Primary (WASD + JKLI) | Classic Alternatives |
| :--- | :--- | :--- |
| Move | `W` / `A` / `S` / `D` | Arrow keys, Numpad `8`/`2`/`4`/`6` |
| Shoot / Confirm | `J` | `Z` |
| Bomb / Cancel | `K` | `X` |
| Focus (slow movement) | `L` | `Left Shift` / `Right Shift` |
| Fast-forward dialogue (Skip) | `I` | `Left Ctrl` / `Right Ctrl` |
| Pause (in-game) | `Esc` | — |

**Gamepad support:** USB/Bluetooth gamepads are supported on Linux when built with the default `gamepad-linux` feature (`gilrs`).

---

## 7. Testing & Verification

Workspace checks currently used in this repository:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For full check levels, determinism verification (`tools/arch_check`, `tools/core_deps`, `tools/emit_rule`), and replay checks, see [CONTRIBUTING.md](CONTRIBUTING.md#checks) and [tools/README.md](tools/README.md).

*Planned alignment:* enforce `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::panic)]`, and `cargo audit` across the entire Linux-only workspace.

---

## 8. Troubleshooting

- **Missing `libudev` when building on Linux:** Run with `--no-default-features` (or `--no-default-features --features discord`) to skip `gilrs`.
- **Missing ALSA headers when building on Linux:** Install `alsa-lib-devel` (Fedora/Void), `libasound2-dev` (Debian/Ubuntu), or `alsa-lib-dev` (Alpine) until `cpal` is replaced with pure-Rust `oxisound-pulse`.
- **Wayland / XKB errors in minimal containers:** Launch the compiled binary directly on the host session instead of inside the build container.
- **Additional docs:** See [docs/PLAYING.md](docs/PLAYING.md) and [docs/STATUS.md](docs/STATUS.md).

---

## 9. License

Released under the **GPL-3.0-or-later** license ([`LICENSE`](LICENSE)). Original Touhou Project assets and music remain the property of Team Shanghai Alice and are not included in this repository.

---

## 10. Credits and Acknowledgments

- **[GensokyoClub/th08](https://github.com/GensokyoClub/th08)** for the decompilation of Touhou 08 (*Imperishable Night* v1.00d).
- **[kauri-off/th08-rs](https://github.com/kauri-off/th08-rs)** for the upstream Rust implementation and 17 behavioral specifications that this repository is forked from.
- **[nicobm/th06-rs](https://github.com/nicobm/th06-rs)** and **[nicobm/th07-rs](https://github.com/nicobm/th07-rs)** for the Linux-only, Wayland-only, pure safe Rust architecture and repository organization.
- **Team Shanghai Alice (ZUN)** for *Touhou Eiyashou ~ Imperishable Night*.
