# th08-rs _(th08)_

Clean-room reimplementation of 東方永夜抄　～ Imperishable Night.

**Direct Wayland port — Linux-only, Wayland-only, pure safe Rust.**

A **pure-Rust** implementation of **東方永夜抄　～ Imperishable Night.** — translated from the original decompiled code of [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) — built to follow the same **64-bit Linux, Wayland-only, pure safe Rust** philosophy as [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs). Targets the original Japanese v1.00d release.

The repository provides a **native 64-bit Linux Wayland application** with Vulkan (`wgpu`), pure-Rust audio and gamepad backends, direct launch and rootless `~/.local` installation (no bundled launcher UI), and zero C/C++ game code. See [`docs/AUDIT.md`](docs/AUDIT.md) for the current verification audit.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own the original Japanese v1.00d edition of *東方永夜抄　～ Imperishable Night.* by Team Shanghai Alice and supply your own game files (`th08.dat` and optional `thbgm.dat`).

The repository is named `th08-rs` while the Cargo package and binary are named `th08`.

## Table of Contents

- [Background](#background)
- [Install](#install)
- [Usage](#usage)
- [Game Assets (v1.00d Japanese)](#game-assets-v100d-japanese)
- [Project Layout](#project-layout)
- [Testing & Verification](#testing--verification)
- [Troubleshooting](#troubleshooting)
- [Maintainers](#maintainers)
- [Thanks](#thanks)
- [Contributing](#contributing)
- [License](#license)

## Background

**[GensokyoClub/th08](https://github.com/GensokyoClub/th08)** is the C++ decompilation targeting the original 32-bit Windows executable (`th08.exe` v1.00d). **`th08-rs`** is a **native 64-bit Linux (`x86_64`) Rust implementation** aligned with that decompilation (built on the fork of [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs) and its 17 behavioral specifications in [`specs/`](docs/specs/)) — **not** a static recompilation of the `.exe`.

It preserves:

- **Bit-exact 2004 gameplay logic**: deterministic `World` state, pinned floating-point math (`src/core/fmath.rs`), and frame-by-frame/RNG parity with the original v1.00d executable (verified upstream; local verification scope is recorded in [`docs/AUDIT.md`](docs/AUDIT.md)).
- **2004 on-disk binary formats**: `th08.dat` / `thbgm.dat` archives, `.ANM` / `.STD` / `.ECL` / `.MSG` parsers, `.rpy` replays, `score.dat`, and `th08.cfg` — isolated in the pure-Rust `src/formats` module with no IO or `unsafe`.
- **Decoupled core architecture**: `src/core` has zero dependency on windowing, GPU, audio devices, or the filesystem; rendering is recorded as command lists (`src/out`) and executed by `src/render` (`wgpu`).

---

### Technologies Used

- **Language:** Rust (Edition 2024).
- **Windowing & Input:** `winit` 0.30 (Wayland-only via `wayland`, `wayland-dlopen`, `wayland-csd-adwaita`, `rwh_06`; no X11, with automatic CJK+Latin font selection for GNOME/Adwaita CSD window titles rendering `東方永夜抄　～ Imperishable Night.`).
- **Graphics:** `wgpu` 30 (Vulkan only) executing `src/out` draw command lists.
- **Audio:** Non-blocking **100% pure-Rust** stereo mixer backed by `oxisound-core` + `oxisound-pulse`, speaking the native PulseAudio/PipeWire IPC protocol directly over Unix sockets with zero C audio libraries (`no alsa-lib`, `no libpulse`, `no cpal`).
- **Gamepad:** **100% pure-Rust** plug-and-play Linux `/dev/input/js*` reader using non-blocking `std::fs` (zero `libudev`, zero `unsafe`).
- **Formats & Utilities:** `image` (PNG/JPEG), `zip`, `hound`.

---

## Install

### Dependencies

### Minimum System Requirements

- **OS:** Any 64-bit (`x86_64`) Linux distribution (Fedora, Debian, Ubuntu, Arch, Void, Alpine, openSUSE, NixOS, SteamOS, etc.).
- **Display & Graphics:** A Wayland desktop session with a Vulkan-capable GPU driver.
- **Audio:** PipeWire or PulseAudio (standard on modern Linux desktops; pure-Rust `oxisound-pulse` needs zero C audio libraries).
- **Game Data:** Your own legal copy of the original Japanese v1.00d edition of *東方永夜抄　～ Imperishable Night.* (see [Game Assets](#game-assets-v100d-japanese)).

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

### Build

```bash
cargo build --release --bin th08
```

## Usage

### Running the game

Verify your game assets and install the binary, desktop entry, and icon into `~/.local` (no `sudo` required):

```bash
cargo run --release -- verify "/path/to/TH08_folder_or_archive.zip"
cargo run --release -- install "/path/to/TH08_folder_or_archive.zip"
th08
```

`install` accepts a game folder (any directory tree) or a `.zip` archive, validates `th08.dat` and installs without
root privileges:

- Binary: `~/.local/bin/th08` (or `$XDG_BIN_HOME/th08`)
- Game data, saves (`th08.cfg`, `score.dat`), and `replay/`: `~/.local/share/th08-rs/` (or `$XDG_DATA_HOME/th08-rs/`)
- Application icon and desktop entry: under `~/.local/share/`

```bash
th08 verify "/path/to/TH08_folder_or_archive.zip"
th08 install "/path/to/TH08_folder_or_archive.zip"
th08
```

To run without installing:

```bash
cargo run --release -- --assets "/path/to/TH08_folder"
# or:
TH08_ASSETS_DIR="/path/to/TH08_folder" cargo run --release
```

Asset lookup priority on startup:
1. `--assets <DIR>`
2. `TH08_ASSETS_DIR` environment variable
3. `~/.local/share/th08-rs` (or `$XDG_DATA_HOME/th08-rs`)
4. Current working directory (`.`)

Runtime environment flags:
- `TH08_NO_AUDIO=1` — disable `oxisound-pulse` audio output and BGM decoding.
- `TH08_NO_GAMEPAD=1` — disable Linux gamepad polling.
- `TH08_FONT=/path/to/font.ttf` — override the system Japanese font used for dialogue text.
- `TH08_SOUNDFONT=/path/to/font.sf2` — override the SoundFont used for MIDI music mode.
- Developer/test switches (`TH08_SHOT`, `TH08_INPUT`, `TH08_DRAWLOG`, `TH08_STAGE`, `TH08_REPLAY`, etc.) are
  environment-only and documented in [tools/README.md](tools/README.md) / [docs/AUDIT.md](docs/AUDIT.md); the player
  CLI stays minimal (`--assets`, `install`, `verify`, `--help`). Settings are configured in the original in-game
  Options menu and saved to `th08.cfg`.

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
| Fullscreen toggle | `F11` | `Alt+Enter` |
| Screenshot (`snapshot/thNNN.bmp`) | `Home` / `P` | — |

**Gamepad support (Xbox layout):** USB/Bluetooth gamepads are supported on Linux through the pure-Rust `/dev/input/js*` reader, with no optional feature or `libudev` dependency. Default bindings match `th06-rs`: Left Stick / D-Pad moves, `A` shoots & confirms, `B` bombs & cancels, `RB` focuses (slow movement), `X` fast-forwards dialogue (Skip), `Start` pauses, and `Select` is not bound.

---

## Game Assets (v1.00d Japanese)

The authentic v1.00d release of 東方永夜抄　～ Imperishable Night. is **100% in Japanese** (encoded in Shift-JIS). No official English translation ever existed; English versions circulate only as community fan patches.

These are the only files required from your copy of the game. Compare them against the official **SHA-256** checksums of the original Japanese archives:

| Original File | Role | Official v1.00d SHA-256 |
| :--- | :--- | :--- |
| `th08.dat` | Main archive (**required**) — ANM, STD, ECL, MSG, sprites, scripts, sound effects (`se_*.wav`), and MIDI tracks | `9d7edf43b8ddd347cbb641836f6b5050745dd936f688daebbf9382ca557043bb` |
| `thbgm.dat` | Stereo PCM soundtrack (*optional*) | `2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89` |

No separate `.wav`, `.mid`, or other audio files are needed: sound effects and MIDI tracks are already inside `th08.dat`, and the music is streamed from `thbgm.dat`. `thbgm.dat` is optional — the game runs without BGM if it is absent. File names are matched case-insensitively.

The original `th08.exe` is not required: the port never executes it.

Community-translated or patched copies differ from these checksums. In particular, the Chinese-patched `th08.dat` (`bbs1`, 46,986,337 bytes) has SHA-256 `93d35664d7aa7e4315fa3b4df29c378a594a2c4a74eea5a7bb3db72c0df54773` and is **not** the original Japanese v1.00d archive.

---

## Project Layout

Single-package layout (aligned with `th06-rs` and `th07-rs`):

```text
th08-rs/
├── Cargo.toml             # Package manifest (`th08`, v0.2.1; library, 10 binaries (`th08` + 9 tools), example and tests)
├── Cargo.lock             # Pinned dependency lockfile
├── clippy.toml            # Clippy wall: banned float math / interior mutability and lint thresholds
├── LICENSE                # GPL-3.0-or-later License
├── assets/
│   └── th08-rs.svg        # Scalable application icon
├── docs/                  # Architecture notes, audit, status, decisions & playing guide
│   └── specs/             # 17 behavioral specifications (source of truth for game logic)
├── src/
│   ├── lib.rs             # Crate root; exports all library modules
│   ├── bin/               # `th08` game entry point
│   ├── installer.rs       # Headless `verify` and rootless XDG `install` support
│   ├── startup.rs         # Direct asset-resolution helpers
│   ├── formats/           # Parsers & writers for original formats (archive, ANM, ECL, STD, MSG, replay, score.dat)
│   ├── out/               # Shared draw/resource/text command lists & draw log format
│   ├── core/              # Pure deterministic game logic (`World`, `Ctx`, `fmath`, emits)
│   ├── render/            # `wgpu` renderer executing `out` command lists + text rasterizing
│   ├── audio/             # Audio output executing `SoundCmd`s (pure-Rust `oxisound-pulse`, WAV BGM, MIDI synth)
│   ├── replay/            # Headless replay/session runner (core only)
│   └── …                  # App, settings, platform, input, pacer and helpers
├── tools/                 # Tool binaries, support libraries, integration tests and live verifier
│   ├── bin/               # 9 replay, format, viewer and comparison tools
│   ├── lib/               # Trace, draw-log and session helpers
│   ├── verify_gameplay.rs # Live Wayland/Vulkan smoke test (example)
│   ├── testkit.rs         # Test helpers for data/GPU-dependent tests
│   ├── cli.rs             # End-to-end CLI/installer integration test
│   └── README.md
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the module dependency graph and frame pipeline.

---

## Testing & Verification

Package checks used in this repository:

```bash
cargo check --offline --all-targets
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline --lib
TH08_DIR="/path/to/TH08_folder" cargo test --offline --lib   # also runs the data-dependent tests
cargo test --offline --bin th08
cargo test --offline --test cli -- --test-threads=1
```

End-to-end live Wayland/Vulkan verification with real assets (title, difficulty select, menu-to-stage flow,
scripted stage gameplay, pause menu and music room, checked from screenshots):

```bash
cargo build --offline --bin th08
cargo run --offline --example verify_gameplay -- "/path/to/TH08_folder"
```

For headless replay/session checks and tool usage, see [tools/README.md](tools/README.md) and [docs/AUDIT.md](docs/AUDIT.md).

---

## Troubleshooting

- **Audio device unavailable:** The pure-Rust `oxisound-pulse` backend talks to PipeWire or PulseAudio over the user socket; make sure `XDG_RUNTIME_DIR` is set and a PipeWire/PulseAudio server is running.
- **Wayland / XKB errors in minimal containers:** Launch the compiled binary directly on the host session instead of inside the build container.
- **Additional docs:** See [docs/PLAYING.md](docs/PLAYING.md), [docs/STATUS.md](docs/STATUS.md), and [docs/AUDIT.md](docs/AUDIT.md).

---

## Maintainers

- [nicobm](https://github.com/nicobm)

## Thanks

- **[GensokyoClub/th08](https://github.com/GensokyoClub/th08)** for the decompilation of the original Japanese v1.00d release of 東方永夜抄　～ Imperishable Night.
- **[kauri-off/th08-rs](https://github.com/kauri-off/th08-rs)** for the upstream Rust implementation and 17 behavioral specifications that this repository is forked from.
- **[nicobm/th06-rs](https://github.com/nicobm/th06-rs)** and **[nicobm/th07-rs](https://github.com/nicobm/th07-rs)** for the Linux-only, Wayland-only, pure safe Rust architecture and repository organization.
- **Team Shanghai Alice (ZUN)** for *東方永夜抄　～ Imperishable Night.*

## Contributing

Questions and bug reports are welcome in [GitHub Issues](https://github.com/nicobm/th08-rs/issues). Pull requests are accepted; avoid adding copyrighted game data, keep the code pure safe Rust, and make sure formatting, Clippy, and the tests pass before opening one.

## License

Released under the **GPL-3.0-or-later** license ([`LICENSE`](LICENSE), © 2026 nicobm and contributors). Original Touhou Project assets and music remain the property of Team Shanghai Alice and are not included in this repository.
