# Verification Audit (`th08-rs`)

This document records the verifiable state of `th08-rs` after launcher removal, direct startup, removal of the
custom in-game port menu/settings/overlays and translation-pack stack, rootless CLI installation, feature gating,
CLI fixes, and audio backend cleanup.

All automated checks listed here were executed **offline** (`--offline`) on 2026-12-20 in
`/home/vm/Proyectos/th08-rs` on Linux `x86_64` with Rust 1.100.1. Live checks used the official Japanese v1.00d
assets extracted from the local archive (`th08.dat` SHA-256
`9d7edf43b8ddd347cbb641836f6b5050745dd936f688daebbf9382ca557043bb`, `thbgm.dat` SHA-256
`2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89`) under the active Wayland session
(`WAYLAND_DISPLAY=wayland-0`) with Vulkan on Mesa llvmpipe.

---

## 1. Safety & Target Scope

### Claim 1.1: Pure safe Rust (`#![forbid(unsafe_code)]`)
- **Verification:** `Cargo.toml` sets `[lints.rust] unsafe_code = "forbid"`, and `src/lib.rs`, `src/core/mod.rs`,
  `src/formats/mod.rs`, and `src/out/mod.rs` enforce `#![forbid(unsafe_code)]`. `cargo check --offline --all-targets`
  and `cargo check --offline --all-features --all-targets` exit `0` with zero compiler warnings; Clippy with
  `-D warnings` exits `0` for default and all features.
- **Verdict:** **Verified.**

### Claim 1.2: Linux-only, Wayland-only, Vulkan-only
- **Verification:** `Cargo.toml` configures `winit = { version = "0.30", default-features = false, features =
  ["wayland", "wayland-dlopen", "wayland-csd-adwaita", "rwh_06"] }`; no `x11` feature or X11 dependency is declared.
  `wgpu` enables only `vulkan` and `wgsl`. There are no Android, Windows, macOS, Wasm or web targets or modules in
  the tree.
- **Verdict:** **Verified in manifest.** A real Wayland window was opened during the live checks; rendering used the
  Mesa llvmpipe software Vulkan adapter, not a physical GPU (Section 5).

### Claim 1.3: No networking or update path
- **Verification:** The source tree and `Cargo.toml` contain no HTTP client, network socket API, network dependency,
  downloader, updater or remote asset fetch. Runtime I/O is limited to local files, the Linux joystick device,
  PulseAudio/PipeWire Unix sockets, and (in the separate `replayvideo` tool) local `ffmpeg` pipes.
- **Verdict:** **Verified.**

### Claim 1.4: Core float-math and interior-mutability lint wall
- **Verification:** `clippy.toml` lists the banned std float methods (`sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
  `atan2`, `sin_cos`, `exp`, `ln`, `powf`, `hypot`, `mul_add`, `min`, `max`, `clamp`, `powi`, `exp2`, `log2` for
  `f32`/`f64`) and interior-mutability types/macros; `src/core/mod.rs` and `src/formats/mod.rs` deny
  `clippy::disallowed_methods`, `disallowed_types` and `disallowed_macros`; the package `[lints]` table enables the
  Clippy subset with `-D warnings` clean. Gameplay math goes through `src/core/fmath.rs`.
- **Verdict:** **Verified.**

---

## 2. Launcher Removal, Direct Startup & Rootless Installer

### Claim 2.1: No bundled launcher, custom port menu, overlays or translation packs
- **Verification:** Codebase search across `src/`, `tools/`, and `Cargo.toml` confirms `egui`, `egui-wgpu`,
  `egui-winit`, `open`, `src/launcher.rs`, `Choice` / `choose_game_dir`, `launchershot`, `uishots`, and the custom
  in-game port-menu/settings stack are absent (`src/platform/portmenu*`, `src/menu_model.rs`,
  `src/settings_store.rs`, `src/ui`, `src/platform/overlay.rs`, `src/platform/hitbox.rs`,
  `src/platform/screenshot.rs`, `src/platform/quittitle.rs`, `src/platform/transition.rs`, `src/platform/safearea.rs`,
  `src/nowplaying.rs`, `src/transport.rs`, `src/stats.rs`, `src/i18n.rs`, `src/packs.rs`, `src/render/textdb.rs`,
  `src/render/scene_draw.rs`, `src/render/scene_gpu.rs`, `tools/bin/portmenushot.rs`, `tools/bin/pack-check.rs`,
  `tools/lib/packcheck.rs` are deleted). The remaining translation-key scaffolding was also removed: there is no
  `TextRef`/`TextSite`/`Align` metadata, `thcrap` string-loc IDs, language setting or translation table; display
  text is only the original Shift-JIS payload plus printf formatting in `src/out/text.rs` and `src/out/builtin.rs`.
  `tools/cli.rs::missing_assets_print_help_and_exit_two` confirms zero-argument startup without assets exits `2`
  with CLI guidance and no chooser.
- **Verdict:** **Verified.**

### Claim 2.2: CLI subcommands, settings forms and direct asset resolution order
- **Verification:** `src/bin/th08.rs` parses `--help`/`-h`/`help`, `verify`, `install`, `--assets`, positional `.zip`
  / folder, and settings in both `--key value` and `--key=value` forms (including `--bool=on|off`, `--no-bool`,
  and the normalized `--bool=value` survives the fontconfig re-exec). `--help` prints both the short CLI summary and
  the generated settings table. Invalid values are rejected by the settings table before startup. `src/startup.rs::resolve_game_dir`
  resolves in exact precedence:
  1. explicit `--assets <DIR>`
  2. `TH08_ASSETS_DIR`
  3. `TH08_DIR`, `--game-dir`, or positional game folder (`Origin > Origin::PortCfg`)
  4. installed `$XDG_DATA_HOME/th08-rs` (default `~/.local/share/th08-rs`)
  5. bundled `<exe dir>/game`
  6. `port.cfg` `game_dir`
  7. current working directory
- Verified by:
  - `cargo test --offline --bin th08`: **5 passed, 0 failed**
  - `cargo test --offline --test cli -- --test-threads=1`: **14 passed, 0 failed**
  - Manual run with `--stage=1 --unlock=1 --shot=1 --input=0:0` against the official assets: started the game,
    honored the equals-form flags and exited `0` after capturing the frame.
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
  - `./target/debug/th08 verify "$HOME/Descargas/th08 … [ASSETS].zip"`: reported the official v1.00d hashes above.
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
  - `cargo clippy --offline --all-targets -- -D warnings`: **exit 0**
  - `cargo clippy --offline --all-features --all-targets -- -D warnings`: **exit 0**
  - `cargo test --offline --all-features --lib -- tools::xz::tests repack::`: **4 passed, 0 failed**
- **Verdict:** **Verified.**

### Claim 3.2: Audio backend on `oxisound-core` + `oxisound-pulse`
- **Verification:** `Cargo.toml` uses `oxisound-core = "0.2.1"` and `oxisound-pulse = "0.2.1"`.
  `src/audio/audio.rs::open_stream` uses `oxisound_pulse::PulseDevice::default_output()?.open_output_concrete(config)`.
  Port-only volume/mute/buffer layers were removed; the game's own `SoundCmd` volume path is used.
  Verified compilation, offline mixer/MIDI/WAV tests, and live stream opening against the session's PipeWire/PulseAudio
  server (`audio: oxisound-pulse 44100 Hz × 2`, title/BGM tracks loaded and reported playing). The library logs
  `pulseaudio::client::reactor Reactor error: Client disconnected` on process exit; no acoustic listening test was
  performed.
- **Verdict:** **Compiles, offline tests pass, runtime stream initializes; acoustic quality not verified** (Section 5).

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
    `core::game`, `out::drawlist`, and `render::gfx`/`render::text`; removed the remaining `TextRef`/`TextSite`/
    `Align`/`thcrap` metadata and unused message/ending key helpers, reducing `src/out` to plain Shift-JIS text
    payloads and formatting;
  - pruned the settings table to the CLI/environment/port.cfg schema actually used by the app and tools, removed
    the launcher-only metadata fields, dead `port.cfg` writer, dead `Origin::Edited`, dead `Hitbox` enum and all
    player-facing overlay/language/volume/replay-transport rows;
  - removed keyboard pulses, joystick port-menu button state, practice slow-motion/transport pacing, `AudioState::Held`,
    port volume handles, mute, and adaptive audio buffer controls;
  - removed dead renderer API (`snapshot`/`Readback`, `set_vsync`, `surface_size`, `surface_format`, unused
    `execute`/`present`) left behind by the removed shell;
  - updated docs, deleted obsolete `docs/handover_prompt.md`, `docs/UI_RULES.md`, and the historical i18n design
    documents, and removed unused dependencies (`toml`, `serde_json`, `swash`, `budoux-phf-rs`).
- **Verdict:** **Verified by `cargo check`, `cargo clippy -D warnings` and the test suite.**

---

## 4. Library, Integration & Live Test Summary

| Command | Scope | Result | Notes |
| :--- | :--- | :--- | :--- |
| `cargo check --offline --all-targets` | Default features, all targets | **Pass (exit 0)** | 0 warnings |
| `cargo check --offline --all-features --all-targets` | `zstd-encode`, `xz-tools`, `nan-probe` | **Pass (exit 0)** | 0 warnings |
| `cargo clippy --offline --all-targets -- -D warnings` | Default features, all targets | **Pass (exit 0)** | 0 warnings |
| `cargo clippy --offline --all-features --all-targets -- -D warnings` | All features, all targets | **Pass (exit 0)** | 0 warnings |
| `cargo test --offline --lib` | Full library unit tests (no `TH08_DIR`) | **508 passed, 0 failed, 2 ignored** | data-dependent tests return early and report skips |
| `TH08_DIR=/tmp/opencode/th08data cargo test --offline --lib` | Same suite with official v1.00d assets | **508 passed, 0 failed, 2 ignored** | data-dependent formats/core/audio/GPU tests exercised; ~3.9 min |
| `cargo test --offline --all-features --lib -- tools::xz::tests repack::` | Feature-gated `xz` and `repack` tests | **4 passed, 0 failed** | — |
| `cargo test --offline --bin th08` | CLI parser unit tests | **5 passed, 0 failed** | — |
| `cargo test --offline --test cli -- --test-threads=1` | End-to-end CLI/installer/help sandbox tests | **14 passed, 0 failed** | Runs with `env_clear()` in temp dirs |
| `cargo test --offline --test port_cfg` | Config isolation integration test | **1 passed, 0 failed** | — |
| `cargo run --offline --example verify_gameplay -- /tmp/opencode/th08data` | Live Wayland/Vulkan scripted screenshot checks | **Passed** | title 86.5% non-black / 4096 colors; difficulty diff 92.7%; menu→stage diff 97.7% (2081 colors); direct stage 89.8% non-black (2319 colors); pause diff 46.0%; music room diff 88.4% (see below) |

Additional live scripted captures inspected against the official assets under `WAYLAND_DISPLAY=wayland-0` with the
llvmpipe Vulkan adapter:

- title, difficulty select, character select and normal stage 1 start from the menu;
- main menu Options and Key Config screens;
- direct debug starts of all stages 1, 2, 3, 4A, 4B, 5, 6A, 6B and Extra rendered non-blank gameplay frames at frame
  900 (`--turbo 20`);
- pause menu, confirm screen and resume, game-over/continue flow (a run without invulnerability reached the
  continue menu and ending transition), music room track list, result viewer, replay list, spell-practice list,
  Extra difficulty and Practice Stage screens;
- endings 0a, 0b, 0c, 7a, 7b and 7c all rendered their scripted pictures/text.

Notes on the cleanup:
- Deleted launcher/port-menu/overlay/translation modules and their tests together with their code, so no dead
  test helpers remain.
- `settings::tests` cover the pruned CLI/env/`port.cfg` table, including read-only Shift-JIS `port.cfg` parsing,
  key/gamepad remapping validation, bool/equals CLI forms, and help generation.
- `clippy.toml` restores the intended float-math / interior-mutability lint wall; `#[expect]` attributes in ported
  functions are fulfilled again.

---

## 5. Unperformed Verification

The following have **not** been executed or verified in this session and must not be claimed as tested:

1. **Physical GPU and interactive Wayland desktop session:** Rendering ran on Mesa llvmpipe (software Vulkan) in
   the available Wayland session; hardware Vulkan drivers, GNOME/Adwaita CSD title rendering, human interactive
   gameplay, `F11` / `Alt+Enter` fullscreen toggling, and `.desktop` launcher activation were not exercised by hand.
2. **Acoustic audio verification:** The PulseAudio/PipeWire output stream initialized and reported playback, but
   sound was not listened to; the dependency logs a reactor disconnect error on process exit.
3. **Physical gamepad input:** Reading real controller events from `/dev/input/js*` was not tested (the sandbox
   exposes only a virtio tablet joystick node).
4. **Private upstream parity sessions:** The repository's data-dependent tests (formats, demo sync, core stage
   runs, audio/GPU) passed with official Japanese v1.00d assets; the maintainer-only `golden`, `fullrun_noclip`,
   `ref500` and `ref_b2` session sets are not present in this checkout and were not re-run.
5. **Formatting gate:** `cargo fmt --check` was not run because `rustfmt` is not installed in this offline
   environment.
