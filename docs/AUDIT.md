# Verification Audit (`th08-rs`)

This document records the verifiable state of `th08-rs` after launcher removal, direct startup, the removal of
the custom in-game port menu/settings/overlays and translation-pack system, rootless CLI installation, feature
gating, and audio backend cleanup.

All checks listed here were executed **offline** (`--offline`) on 2026-12-20 in `/home/vm/Proyectos/th08-rs` on
Linux `x86_64` with Rust 1.98.

---

## 1. Safety & Target Scope

### Claim 1.1: Pure safe Rust (`#![forbid(unsafe_code)]`)
- **Verification:** `Cargo.toml` sets `[lints.rust] unsafe_code = "forbid"`, and `src/lib.rs`, `src/core/mod.rs`,
  `src/formats/mod.rs`, and `src/out/mod.rs` enforce `#![forbid(unsafe_code)]`. Verified by
  `cargo check --offline --all-targets` and `cargo check --offline --all-features --all-targets` exiting `0` with zero
  compiler warnings.
- **Verdict:** **Verified.**

### Claim 1.2: Linux-only, Wayland-only, Vulkan-only
- **Verification:** `Cargo.toml` configures `winit = { version = "0.30", default-features = false, features =
  ["wayland", "wayland-dlopen", "wayland-csd-adwaita", "rwh_06"] }`; no `x11` feature or X11 dependency is declared.
  `wgpu` enables only `vulkan` and `wgsl`. There are no Android, Windows, macOS, Wasm or web targets or modules in
  the tree.
- **Verdict:** **Verified in manifest; runtime Wayland window opening not tested** (see Section 5).

### Claim 1.3: No networking or update path
- **Verification:** The source tree and `Cargo.toml` contain no HTTP client, network socket API, network dependency,
  downloader, updater or remote asset fetch. Runtime I/O is limited to local files, the Linux joystick device,
  PulseAudio/PipeWire Unix sockets, and (in the separate `replayvideo` tool) local `ffmpeg` pipes.
- **Verdict:** **Verified.**

---

## 2. Launcher Removal, Direct Startup & Rootless Installer

### Claim 2.1: No bundled launcher, custom port menu, overlays or translation packs
- **Verification:** Codebase search across `src/`, `tools/`, and `Cargo.toml` confirms `egui`, `egui-wgpu`,
  `egui-winit`, `open`, `src/launcher.rs`, `Choice` / `choose_game_dir`, `launchershot`, `uishots`, and the custom
  in-game port-menu/settings stack are absent (`src/platform/portmenu*`, `src/menu_model.rs`,
  `src/settings_store.rs`, `src/ui`, `src/platform/overlay.rs`, `src/platform/hitbox.rs`,
  `src/platform/screenshot.rs`, `src/platform/quittitle.rs`, `src/platform/transition.rs`, `src/nowplaying.rs`,
  `src/transport.rs`, `src/stats.rs`, `src/i18n.rs`, `src/packs.rs`, `src/render/textdb.rs`,
  `src/render/scene_draw.rs`, `src/render/scene_gpu.rs`, `tools/bin/portmenushot.rs`, `tools/bin/pack-check.rs`,
  `tools/lib/packcheck.rs` are deleted). `tools/cli.rs::missing_assets_print_help_and_exit_two` confirms
  zero-argument startup without assets exits `2` with CLI guidance and no chooser.
- **Verdict:** **Verified.**

### Claim 2.2: CLI subcommands and direct asset resolution order
- **Verification:** `src/bin/th08.rs` parses `--help`/`-h`/`help`, `verify`, `install`, `--assets`, and positional
  `.zip` before `csd_font::configure` re-exec and before `Settings::game_from_args`.
  `src/startup.rs::resolve_game_dir` resolves in exact precedence:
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
- **Verification:** `src/installer.rs` scans directories (up to depth 4, without descending into directory symlinks)
  and `.zip` archives for `th08.dat`, `th08.pak`, `thbgm.dat`, and `thbgm.pak`, ignoring unrelated files (`*.exe`,
  backups, directories) while rejecting:
  - path traversal (`..`), absolute paths (`/`, `\`), drive prefixes (`:`), and empty names;
  - symlinks and non-regular file entries;
  - encrypted candidate entries, duplicate archive names, and duplicate candidate matches;
  - entries exceeding `MAX_FILE_BYTES` (2 GiB) or `MAX_TOTAL_BYTES` (4 GiB).
  The ZIP handle is kept open across validation and staging to avoid TOCTOU; all files are staged to temporary
  directories and atomically renamed into `$XDG_DATA_HOME/th08-rs`, `$XDG_BIN_HOME/th08`,
  `$XDG_DATA_HOME/icons/hicolor/scalable/apps/th08-rs.svg`, and
  `$XDG_DATA_HOME/applications/th08-rs.desktop` without touching real `HOME` in tests or overwriting the running
  executable when source and destination share device/inode.
  No official Japanese v1.00d hash baseline is enforced; SHA-256 digests reported by `verify` and `install` are
  informational.
- Verified by:
  - `cargo test --offline --lib installer::tests`: **14 passed, 0 failed, 1 ignored**
  - Manual sandboxed CLI runs of `target/debug/th08 verify` and `th08 install` against a local fixture archive.
- **Verdict:** **Verified.**

---

## 3. Dependencies, Features & Configuration

### Claim 3.1: `zstd` and `liblzma` are gated out of the default runtime build
- **Verification:** `Cargo.toml` marks `zstd` and `liblzma` as optional dependencies behind `zstd-encode` and
  `xz-tools`, with `default = []`, and assigns `required-features` to `repack` (`zstd-encode`) and
  `drawdiff`/`drawrun`/`session` (`xz-tools`).
  Verified with:
  - `cargo check --offline --all-targets`: **exit 0, 0 warnings**
  - `cargo check --offline --all-features --all-targets`: **exit 0, 0 warnings**
  - `cargo test --offline --all-features --lib -- tools::xz::tests repack::`: **4 passed, 0 failed**
- **Verdict:** **Verified.**

### Claim 3.2: Audio backend on `oxisound-core` + `oxisound-pulse`
- **Verification:** `Cargo.toml` uses `oxisound-core = "0.2.1"` and `oxisound-pulse = "0.2.1"`.
  `src/audio/audio.rs::open_stream` uses `oxisound_pulse::PulseDevice::default_output()?.open_output_concrete(config)`.
  Port-only volume/mute/buffer layers were removed; the game's own `SoundCmd` volume path is used.
  Verified compilation (`cargo check --offline --all-targets`) and offline mixer/MIDI/WAV decoding unit tests
  (`audio::` tests).
- **Verdict:** **Compiles and offline mixer tests pass; live PulseAudio/PipeWire playback not tested** (see Section 5).

### Claim 3.3: `Settings.font` propagation and `TH08_FONT` preservation
- **Verification:** `src/core/game.rs` calls `Renderer::set_font(ctx.core.font)`; `Gfx::set_font` stores the font
  override and resets the text raster cache; `src/render/text.rs::Raster::new` resolves it via
  `system_font` before the system path list, and `TH08_FONT` remains supported by `system_font` itself. Verified by
  `render::text::tests` and `render::gfx::tests::render_scale_change_remakes_text`.
- **Verdict:** **Verified.**

### Claim 3.4: Post-launcher dead-code and custom-UI cleanup
- **Verification:** The custom port shell coming from the upstream fork was removed:
  - deleted the F1 port menu and its model/store/scene renderer (`src/platform/portmenu*`, `src/menu_model.rs`,
    `src/settings_store.rs`, `src/ui/`, `src/render/scene_draw.rs`, `src/render/scene_gpu.rs`);
  - deleted port-only overlays and extras (`src/platform/overlay.rs`, `src/platform/hitbox.rs`,
    `src/platform/screenshot.rs`, `src/platform/quittitle.rs`, `src/platform/transition.rs`,
    `src/platform/safearea.rs`, `src/nowplaying.rs`, `src/transport.rs`, `src/stats.rs`);
  - deleted the translation/presentation-pack stack (`src/i18n.rs`, `src/packs.rs`, `src/render/textdb.rs`,
    `tools/bin/pack-check.rs`, `tools/lib/packcheck.rs`) and their text/image overrides in `core::content`,
    `core::game`, `out::drawlist`, and `render::gfx`/`render::text`;
  - pruned the settings table to the CLI/environment/port.cfg schema actually used by the app and tools, removed
    the launcher-only metadata fields, dead `port.cfg` writer, dead `Origin::Edited`, dead `Hitbox` enum and all
    player-facing overlay/language/volume/replay-transport rows;
  - removed keyboard pulses, joystick port-menu button state, practice slow-motion/transport pacing, `AudioState::Held`,
    port volume handles, mute, and adaptive audio buffer controls;
  - updated docs, deleted obsolete `docs/handover_prompt.md`, `docs/UI_RULES.md`, and the historical i18n design
    documents, and removed unused dependencies (`toml`, `serde_json`, `swash`, `budoux-phf-rs`).
- **Verdict:** **Verified by `cargo check --offline --all-targets` and `cargo check --offline --all-features --all-targets`.**

---

## 4. Library & Integration Test Summary

| Command | Scope | Result | Notes |
| :--- | :--- | :--- | :--- |
| `cargo check --offline --all-targets` | Default features, all targets | **Pass (exit 0)** | 0 warnings |
| `cargo check --offline --all-features --all-targets` | `zstd-encode`, `xz-tools`, `nan-probe` | **Pass (exit 0)** | 0 warnings |
| `cargo test --offline --lib` | Full library unit tests (no `TH08_DIR`) | **509 passed, 0 failed, 2 ignored** | ~44 data-dependent tests skipped because `TH08_DIR` was unset; headless `wgpu` tests ran and passed |
| `cargo test --offline --all-features --lib -- tools::xz::tests repack::` | Feature-gated `xz` and `repack` tests | **4 passed, 0 failed** | — |
| `cargo test --offline --bin th08` | CLI parser unit tests | **5 passed, 0 failed** | — |
| `cargo test --offline --test cli -- --test-threads=1` | End-to-end CLI/installer sandbox tests | **12 passed, 0 failed** | Runs with `env_clear()` in temp dirs |
| `cargo test --offline --test port_cfg` | Config isolation integration test | **1 passed, 0 failed** | — |

Notes on the cleanup:
- Deleted launcher/port-menu/overlay/translation modules and their tests together with their code, so no dead
  test helpers remain.
- `settings::tests` now cover the pruned CLI/env/`port.cfg` table, including read-only Shift-JIS `port.cfg` parsing
  and key/gamepad remapping validation.

---

## 5. Unperformed Verification

The following have **not** been executed or verified in this session and must not be claimed as tested:

1. **Live Wayland GUI session:** Opening a real Wayland window, GNOME/Adwaita CSD title rendering, interactive
   gameplay, `F11` / `Alt+Enter` fullscreen toggling, and desktop launcher `.desktop` activation from a graphical
   environment.
2. **Live audio output:** Runtime connection and audio playback through `oxisound-pulse`
   (`PulseDevice::default_output()`) against a running PipeWire or PulseAudio daemon.
3. **Physical gamepad input:** Reading real controller events from `/dev/input/js*`.
4. **Official Japanese v1.00d full asset & parity suite:** No official Japanese v1.00d copy of `th08.dat` /
   `thbgm.dat` was used here; the ~44 `TH08_DIR`-dependent logic, format, and session parity tests were skipped.
5. **Formatting and Clippy gates:** `cargo fmt --check` was not run (`rustfmt` is not installed in this offline
   environment), and `cargo clippy -- -D warnings` was not run as a clean gate.
