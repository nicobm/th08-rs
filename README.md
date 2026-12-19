# th08-rs

**Game is 100% playable (bit-exact core) — Linux-only, Wayland-only, pure safe Rust migration in progress!**

A **pure-Rust** implementation of **Touhou 08 (`東方永夜抄 ～ Imperishable Night`, version 1.00d)** — translated from the original decompiled code of [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) — being streamlined onto the same **64-bit Linux, Wayland-only, pure safe Rust** philosophy as [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs).

The repository already delivers a **bit-exact** Rust implementation of the full game (all stages including Extra, all 12 shot types, bombs, Last Spells, spell cards, dialogue, night clock, endings, Music Room, and BGM, verified against 1,010 community replays). This fork's goal is to strip out all non-Rust code and non-Linux targets (Windows, Android, WebAssembly, X11, C/C++ probes and build scripts) so that `th08-rs` runs exclusively as a **native 64-bit Linux Wayland application** with Vulkan/OpenGL (`wgpu`), pure-Rust audio and gamepad backends, and zero C/C++ game code.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own a copy of *Touhou Eiyashou ~ Imperishable Night* (v1.00d, original Japanese edition) by Team Shanghai Alice and supply your own game files (`th08.dat` and `thbgm.dat`).

## How to build

Currently (while the fork migration is in progress), build and run with Cargo:

```bash
cargo build --release --bin th08
cargo run --release -- "/path/to/TH08 - Imperishable Night"
```

The default build needs no C audio, gamepad, or windowing libraries: audio uses pure-Rust `oxisound-pulse` and gamepads use the Linux `/dev/input/js*` ABI directly.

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

- **Bit-exact 2004 gameplay logic**: deterministic `World` state, pinned floating-point math (`src/core/fmath.rs`), frame-by-frame and RNG-call-by-RNG-call parity with the original v1.00d executable (verified upstream across demos, recorded sessions, and 1,010 community `.rpy` replays).
- **2004 on-disk binary formats**: `th08.dat` / `thbgm.dat` archives, `.ANM` / `.STD` / `.ECL` / `.MSG` parsers, `.rpy` replays, `score.dat`, and `th08.cfg` — isolated in the pure-Rust `src/formats` module with no IO or `unsafe`.
- **Decoupled core architecture**: `src/core` has zero dependency on windowing, GPU, audio devices, or the filesystem; rendering is recorded as command lists (`src/out`) and executed by `src/render` (`wgpu`).

### Fork Alignment Roadmap (matching `th06-rs` & `th07-rs`)

This fork is being reorganized to match the same principles as `th06-rs` and `th07-rs`:

| Goal | Current State in Fork | Target |
| :--- | :--- | :--- |
| Display server | **Wayland-only** (`winit` & `egui-winit` with X11 disabled) | **Done** |
| Non-Rust directories | `android/`, `web/`, `re/`, `packaging/`, `vendor/` removed; icons moved to `assets/` | **Done** |
| Non-Linux targets | `Cargo.toml` stripped of Windows/Android/Wasm deps; `build.rs` & `rust-toolchain.toml` removed | **Done** |
| Platform source cleanup | All `android`, `wasm32`, `windows`, and `macos` `#[cfg]` blocks removed across `src/` and `tools/` | **Done** |
| Safety | The library, core, out and formats modules enforce `#![forbid(unsafe_code)]`; two documented `unsafe` blocks remain in bins (`rsqrt_table` SSE, `th08` `FONTCONFIG_FILE`) | Keep unsafe limited to those documented platform/tool boundaries |
| Audio backend | **100% pure-Rust `oxisound-pulse`** (no `alsa-lib`, no `libpulse`, no `cpal`) | **Done** |
| Gamepad backend | **100% pure-Rust Linux `/dev/input/js*`** plug-and-play reader (no `gilrs`, no `libudev`) | **Done** |
| CLI & install | Runs directly with game folder argument; launcher UI (`egui`) | Rootless `~/.local` `verify` / `install` workflow + desktop entry & SVG icon |
| Controls | **WASD + JKLI** active by default alongside classic Touhou bindings | **Done** |

---

## 2. Technologies Used

- **Language:** Rust (Edition 2024).
- **Windowing & Input:** `winit` 0.30 (Wayland-only via `wayland`, `wayland-dlopen`, `wayland-csd-adwaita`, `rwh_06`; no X11, with automatic CJK+Latin font selection for GNOME/Adwaita CSD window titles rendering `東方永夜抄　～ Imperishable Night. ver 1.00d`).
- **Graphics:** `wgpu` 30 executing `src/out` draw command lists on Vulkan / OpenGL (with `egui-wgpu` for the launcher UI).
- **Audio:** Non-blocking **100% pure-Rust** stereo mixer backed by [`oxisound`](https://crates.io/crates/oxisound) (`oxisound-pulse`), speaking the native PulseAudio/PipeWire IPC protocol directly over Unix sockets with zero C audio libraries (`no alsa-lib`, `no libpulse`, `no cpal`).
- **Gamepad:** **100% pure-Rust** plug-and-play Linux `/dev/input/js*` reader using non-blocking `std::fs` (zero `gilrs`, zero `libudev`, zero `unsafe`).
- **Formats & Utilities:** `image` (PNG/JPEG), `zip`, `toml`, `serde_json`, `clap`, `rfd`, `hound`.

---

## 3. Project Layout

Single-package layout (aligned with `th06-rs` and `th07-rs`):

```text
th08-rs/
├── Cargo.toml             # Package manifest (`th08`, v0.2.1; library, 19 binaries and tests)
├── Cargo.lock             # Pinned dependency lockfile
├── clippy.toml            # Core floating-point and interior-mutability lint restrictions
├── LICENSE                # GPL-3.0-or-later License
├── assets/
│   └── th08-rs.svg        # Scalable launcher icon
├── specs/                 # 17 behavioral specifications (source of truth for game logic)
├── docs/                  # Architecture notes, status, decisions & playing guide
├── src/
│   ├── lib.rs             # Crate root; exports all library modules
│   ├── bin/               # `th08` game entry point plus 18 replay/format/viewer tools
│   ├── formats/           # Parsers & writers for original formats (archive, ANM, ECL, STD, MSG, replay, score.dat)
│   ├── out/               # Shared draw/resource/text command lists & draw log format
│   ├── core/              # Pure deterministic game logic (`World`, `Ctx`, `fmath`, emits)
│   ├── render/            # `wgpu` renderer executing `out` command lists + text rasterizing
│   ├── audio/             # Audio output executing `SoundCmd`s (pure-Rust `oxisound-pulse`, WAV BGM, MIDI synth)
│   ├── thcrap/            # Translation pack builder (thpatch support)
│   ├── repack/            # `.dat` → `.pak` repacker
│   ├── replay/            # Headless replay/session runner (core only)
│   ├── tools/             # Trace, draw-log & comparison library support
│   ├── testkit.rs         # Test helpers for data/GPU-dependent tests
│   └── …                  # App, launcher, settings, platform, input, pacer, UI and save helpers
├── tools/                 # Integration test (`port_cfg.rs`); pure-Rust helpers
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the module dependency graph and frame pipeline.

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
- **Audio:** PipeWire or PulseAudio (standard on modern Linux desktops; pure-Rust `oxisound-pulse` needs zero C audio libraries).
- **Game Data:** Your own legal copy of *Touhou 08 v1.00d* (see [Section 4](#4-required-game-assets-v100d-japanese)).

### What Each Component Does (in plain language)

Cargo manages all Rust libraries automatically, and **`th08-rs` requires zero C/C++ `-devel` packages (`alsa-lib-devel`, `libasound2-dev`, `libudev-dev`, `pkg-config`, SDL, X11 headers)** to compile.

| Component | Needed For | What It Does |
| :--- | :--- | :--- |
| **`cargo` / `rust`** | Build | Downloads the pure-Rust crates and compiles `th08`. |
| **`gcc`** *(+ `musl-dev` on Alpine)* | Build | Provides the standard system linker (`cc`/`ld`) that Cargo uses to produce the final Linux binary. No C/C++ game code is compiled. |
| **`wayland-libs`** (`libwayland-client0` / `wayland`) | Running the game | Opens and displays a native Wayland window (loaded dynamically via `dlopen`). |
| **`libxkbcommon`** (`libxkbcommon0`) | Running the game | Translates keyboard layouts and key presses on Wayland. |
| **`mesa-vulkan-drivers`** (`vulkan-icd-loader` / `vulkan-loader`) | Running the game | GPU driver library for Vulkan rendering. |

### Packages by Distribution

| Distribution | Build Packages | Runtime Libraries |
| :--- | :--- | :--- |
| **Fedora / Workstation / Silverblue** | `cargo` `gcc` | `wayland-libs` `libxkbcommon` `mesa-vulkan-drivers` |
| **Debian / Ubuntu** | `cargo` `gcc` | `libwayland-client0` `libxkbcommon0` `mesa-vulkan-drivers` |
| **Arch Linux** | `rust` `gcc` | `wayland` `libxkbcommon` `vulkan-icd-loader` |
| **Void Linux** | `rust` `gcc` | `wayland` `libxkbcommon` |
| **Alpine Linux (`musl`)** | `rust` `cargo` `gcc` `musl-dev` | `libxkbcommon` `wayland-libs-client` `vulkan-loader` `mesa-vulkan-dri3` |

### Building Cleanly with Distrobox or Fedora `toolbox` (Optional)

On immutable/atomic distributions (Fedora Silverblue, Bazzite, SteamOS) you can compile inside a container without installing build tools on the host:

- **Using [Distrobox](https://distrobox.it/):**
  ```bash
  distrobox create -n th08-build --image fedora:latest
  distrobox enter th08-build
  sudo dnf install -y cargo gcc
  cargo build --release --bin th08
  exit
  ```
- **Using Fedora `toolbox`:**
  ```bash
  toolbox create
  toolbox enter
  sudo dnf install -y cargo gcc
  cargo build --release --bin th08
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

**Gamepad support:** USB/Bluetooth gamepads are supported on Linux through the pure-Rust `/dev/input/js*` reader, with no optional feature or `libudev` dependency.

---

## 7. Testing & Verification

Package checks used in this repository:

```bash
cargo fmt --check
cargo check --all-features --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

For headless replay/session checks and tool usage, see [CONTRIBUTING.md](CONTRIBUTING.md#checks) and [tools/README.md](tools/README.md).

---

## 8. Troubleshooting

- **Audio device unavailable:** The pure-Rust `oxisound-pulse` backend talks to PipeWire or PulseAudio over the user socket; make sure `XDG_RUNTIME_DIR` is set and a PipeWire/PulseAudio server is running.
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
