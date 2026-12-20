# Verification Audit (`th08-rs`)

This document records the verifiable state of `th08-rs` following launcher removal, direct startup implementation, rootless CLI installation, feature gating, audio crate splitting, and library test stabilization.

All checks listed here were executed **offline** (`--offline`) on 2026-12-20 in `/home/vm/Proyectos/th08-rs` on Linux `x86_64` with Rust 1.98.

---

## 1. Safety & Target Scope

### Claim 1.1: Pure safe Rust (`#![forbid(unsafe_code)]`)
- **Verification:** `Cargo.toml` sets `[lints.rust] unsafe_code = "forbid"`, and `src/lib.rs`, `src/core/mod.rs`, `src/formats/mod.rs`, and `src/out/mod.rs` enforce `#![forbid(unsafe_code)]`. Verified by `cargo check --offline --all-targets` and `cargo check --offline --all-features --all-targets` exiting `0` with zero compiler warnings.
- **Verdict:** **Verified.**

### Claim 1.2: Wayland-only windowing configuration (no X11 fallback)
- **Verification:** `Cargo.toml` configures `winit = { version = "0.30", default-features = false, features = ["wayland", "wayland-dlopen", "wayland-csd-adwaita", "rwh_06"] }`. No `x11` feature or X11 dependency is declared.
- **Verdict:** **Verified in manifest; runtime Wayland window opening not tested** (see Section 5).

---

## 2. Launcher Removal, Direct Startup & Rootless Installer

### Claim 2.1: Bundled egui launcher and folder picker are removed
- **Verification:** Codebase search across `src/`, `tools/`, and `Cargo.toml` confirms `egui`, `egui-wgpu`, `egui-winit`, `open`, `src/launcher.rs`, `Choice` / `choose_game_dir`, `launchershot`, and `uishots` are absent. `tests/cli.rs::missing_assets_print_help_and_exit_two` confirms zero-argument startup without assets exits `2` with CLI guidance and no chooser.
- **Verdict:** **Verified.**

### Claim 2.2: CLI subcommands and direct asset resolution order
- **Verification:** `src/bin/th08.rs` parses `--help`/`-h`/`help`, `verify`, `install`, `--assets`, and positional `.zip` before `csd_font::configure` re-exec and before `Settings::game_from_args`. `src/startup.rs::resolve_game_dir` resolves in exact precedence:
  1. explicit `--assets <DIR>`
  2. `TH08_ASSETS_DIR`
  3. `TH08_DIR`, `--game-dir`, or positional game folder (`Origin > Origin::PortCfg`)
  4. installed `$XDG_DATA_HOME/th08-rs` (default `~/.local/share/th08-rs`)
  5. bundled `<exe dir>/game`
  6. `port.cfg` `game_dir`
  7. current working directory
- Verified by:
  - `cargo test --offline --bin th08`: **5 passed, 0 failed**
  - `cargo test --offline --test cli -- --test-threads=1`: **12 passed, 0 failed**
- **Verdict:** **Verified.**

### Claim 2.3: Rootless XDG installer & ZIP/directory safety
- **Verification:** `src/installer.rs` scans directories (up to depth 4, without descending into directory symlinks) and `.zip` archives for `th08.dat`, `th08.pak`, `thbgm.dat`, and `thbgm.pak`, ignoring unrelated files (`*.exe`, backups, directories) while rejecting:
  - path traversal (`..`), absolute paths (`/`, `\`), drive prefixes (`:`), and empty names;
  - symlinks and non-regular file entries;
  - encrypted candidate entries, duplicate archive names, and duplicate candidate matches;
  - entries exceeding `MAX_FILE_BYTES` (2 GiB) or `MAX_TOTAL_BYTES` (4 GiB).
  The ZIP handle is kept open across validation and staging to avoid TOCTOU; all files are staged to temporary directories and atomically renamed into `$XDG_DATA_HOME/th08-rs`, `$XDG_BIN_HOME/th08`, `$XDG_DATA_HOME/icons/hicolor/scalable/apps/th08-rs.svg`, and `$XDG_DATA_HOME/applications/th08-rs.desktop` without touching real `HOME` in tests or overwriting the running executable when source and destination share device/inode.
  No official Japanese v1.00d hash baseline is enforced; SHA-256 digests reported by `verify` and `install` are informational.
- Verified by:
  - `cargo test --offline --lib installer::tests`: **14 passed, 0 failed, 1 ignored**
  - `cargo test --offline --lib installer::tests::local_fixture_zip_verifies_and_installs_only_game_assets -- --ignored`: **1 passed** (against local 545,848,062-byte `/home/vm/Descargas/th08.zip`)
  - Manual sandboxed CLI runs of `target/debug/th08 verify /home/vm/Descargas/th08.zip`, `th08 verify /home/vm/Descargas/th08`, and `th08 install /home/vm/Descargas/th08.zip` using `env -i` into an isolated temporary directory: exited `0`, installed only `th08.dat`, `thbgm.dat`, `th08`, `th08-rs.svg`, and `th08-rs.desktop` (verified exact paths and permissions).
- **Verdict:** **Verified.**

---

## 3. Dependencies, Features & Configuration

### Claim 3.1: `zstd` and `liblzma` are gated out of the default runtime build
- **Verification:** `Cargo.toml` marks `zstd` and `liblzma` as optional dependencies behind `zstd-encode` and `xz-tools`, with `default = []`, and assigns `required-features` to `repack` (`zstd-encode`) and `drawdiff`/`drawrun`/`session` (`xz-tools`).
  Verified with:
  - `cargo check --offline --all-targets`: **exit 0, 0 warnings**
  - `cargo check --offline --all-features --all-targets`: **exit 0, 0 warnings**
  - `cargo test --offline --all-features --lib -- tools::xz::tests repack::`: **4 passed, 0 failed**
- **Verdict:** **Verified.**

### Claim 3.2: Audio split to `oxisound-core` + `oxisound-pulse`
- **Verification:** `Cargo.toml` replaces `oxisound` with `oxisound-core = "0.2.1"` and `oxisound-pulse = "0.2.1"`. `src/audio/audio.rs::open_stream` uses `oxisound_pulse::PulseDevice::default_output()?.open_output_concrete(config)`.
  Verified compilation (`cargo check --offline --all-targets`) and offline mixer/MIDI/WAV decoding unit tests (`audio::` tests).
- **Verdict:** **Compiles and offline mixer tests pass; live PulseAudio/PipeWire playback not tested** (see Section 5).

### Claim 3.3: `Settings.font` propagation and `TH08_FONT` preservation
- **Verification:** `src/app.rs` and `src/render/gfx.rs::set_font` propagate `Settings.font` into `crate::ui::text::set_font`, `Prepare`, `Shaper`, and `SceneRenderer`, while `ui::text` continues to fall back to `TH08_FONT` when `Settings.font` is unset. Verified by `ui::text::tests` (including `set_font_propagates_to_ui_font_and_clears_when_unset`), `ui::prepare::tests`, and `render::text::tests`.
- **Verdict:** **Verified.**

### Claim 3.4: Dead code and stale i18n/launcher cleanup
- **Verification:** Unused `settings_store.rs` methods (`Row::error`, `write_all`, `game_dir`, `active_cheats`, `reset`) and unreachable launcher/touch/tab keys in `src/i18n.rs::UI` were removed; stale `CONTRIBUTING.md` and `docs/arch/ARCH_D_MOBILE.md` were deleted; `README.md`, `docs/*.md`, and `tools/README.md` were updated.
- **Verdict:** **Verified.**

---

## 4. Library & Integration Test Summary

| Command | Scope | Result | Notes |
| :--- | :--- | :--- | :--- |
| `cargo check --offline --all-targets` | Default features, all targets | **Pass (exit 0)** | 0 warnings |
| `cargo check --offline --all-features --all-targets` | `zstd-encode`, `xz-tools`, `nan-probe` | **Pass (exit 0)** | 0 warnings |
| `cargo test --offline --lib` | Full library unit tests (no `TH08_DIR`) | **638 passed, 0 failed, 2 ignored** | ~44 data-dependent tests skipped because `TH08_DIR` was unset; headless `wgpu` tests ran and passed |
| `cargo test --offline --all-features --lib -- tools::xz::tests repack::` | Feature-gated `xz` and `repack` tests | **4 passed, 0 failed** | — |
| `cargo test --offline --bin th08` | CLI parser unit tests | **5 passed, 0 failed** | — |
| `cargo test --offline --test cli -- --test-threads=1` | End-to-end CLI/installer sandbox tests | **12 passed, 0 failed** | Runs with `env_clear()` in temp dirs |
| `cargo test --offline --test port_cfg` | Config isolation integration test | **1 passed, 0 failed** | — |
| `cargo test --offline --lib installer::tests::local_fixture_zip_verifies_and_installs_only_game_assets -- --ignored` | Local `/home/vm/Descargas/th08.zip` fixture | **1 passed, 0 failed** | Chinese copy fixture, not official Japanese v1.00d |
| `TH08_DIR=/home/vm/Descargas/th08/bbs1 cargo test --offline --lib -- app::tests audio:: platform::hitbox::tests::overlay_changes_neither_world_nor_frame` | Selected data tests on local Chinese fixture | **38 passed, 1 failed** | `app::tests::quit_to_title` failed because fixture `score.dat` is 281 bytes instead of a full 124,576-byte `score.dat` |

Notes on fixed library tests:
- Fixed a genuine regression in `src/platform/portmenu/scene_card.rs` (`Control::Slider`) where Settings sliders drew the numeric value on top of the right-stepper arrow (`▶`).
- Isolated `crashlog::tests::log_file_and_report` from concurrent `#[should_panic]`/`catch_unwind` threads in parallel `cargo test --lib` runs.
- Updated stale touch-overlay (`tap = 48 dp`, `ScrollCard`, `SteppedTabs`), `ui_scale`, keymap default, and system-font expectations in `platform.rs`, `settings.rs`, `core/result.rs`, `platform/hitbox.rs`, `render/text.rs`, `menu_model.rs`, and `platform/portmenu/scene_card/check/tests.rs`.

---

## 5. Unperformed Verification

The following have **not** been executed or verified in this session and must not be claimed as tested:

1. **Live Wayland GUI session:** Opening a real Wayland window, GNOME/Adwaita CSD title rendering, interactive `F1` port menu navigation, `F11` / `Alt+Enter` fullscreen toggling, `F5`–`F8` replay transport, and desktop launcher `.desktop` activation from a graphical environment.
2. **Live audio output:** Runtime connection and audio playback through `oxisound-pulse` (`PulseDevice::default_output()`) against a running PipeWire or PulseAudio daemon.
3. **Physical gamepad input:** Reading real controller events from `/dev/input/js*`.
4. **Official Japanese v1.00d full asset & parity suite:** No official Japanese v1.00d copy of `th08.dat` / `thbgm.dat` was used here; the ~44 `TH08_DIR`-dependent logic, format, and session parity tests were either skipped (`TH08_DIR` unset) or only partially exercised on the local Chinese copy.
5. **Formatting and Clippy gates:** `cargo fmt --check` was not run (`rustfmt` is not installed in this offline environment), and `cargo clippy -- -D warnings` was not run as a clean gate.
