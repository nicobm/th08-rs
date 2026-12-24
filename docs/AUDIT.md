# Verification Audit (`th08-rs`)

This document records the verifiable state of `th08-rs` after port cleanup: minimal direct-start CLI, saves in the
game data directory, fixed input mappings, removal of the custom port menu, overlays, settings/remap systems,
translation packs, repacked data formats, mobile/web lifecycle leftovers and port-only display/pacing extras, plus
an oxisound-pulse audio audit.

All automated checks listed here were executed **offline** (`--offline`) on 2026-12-20 in
`/home/vm/Proyectos/th08-rs` on Linux `x86_64` with Rust 1.100.1. Live checks used the official Japanese v1.00d
assets extracted from the local archive (`th08.dat` SHA-256
`9d7edf43b8ddd347cbb641836f6b5050745dd936f688daebbf9382ca557043bb`, `thbgm.dat` SHA-256
`2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89`) under the active Wayland session
(`WAYLAND_DISPLAY=wayland-0`) with Vulkan on Mesa llvmpipe.

---

## 1. Safety & Target Scope

### Claim 1.1: Pure safe Rust (`#![forbid(unsafe_code)]`)
- **Verification:** `Cargo.toml` sets `[lints.rust] unsafe_code = "forbid"`, and `src/lib.rs`, `src/bin/th08.rs`,
  `src/core/mod.rs`, the moved logic units (`src/ascii.rs`, `src/spritedraw.rs`, etc.) and `src/out/mod.rs` enforce `#![forbid(unsafe_code)]` and the logic lint wall.
  `cargo check --offline --all-targets` exits `0` with zero compiler warnings; Clippy with `-D warnings` exits `0`.
- **Verdict:** **Verified.**

### Claim 1.2: Linux-only, Wayland-only, Vulkan with OpenGL fallback
- **Verification:** `Cargo.toml` configures `winit = { version = "0.30", default-features = false, features =
  ["wayland", "wayland-dlopen", "wayland-csd-adwaita", "rwh_06"] }`; no `x11` feature or X11 dependency is declared.
  `wgpu` enables `vulkan`, `gles` and `wgsl`; the windowed and headless `wgpu::InstanceDescriptor`s try
  `Backends::VULKAN` first and fall back to `Backends::GL` (override with `TH08_BACKEND=gl|zink`). There are no non-Linux targets, `cfg` branches or
  platform lifecycle modules in the tree.
- **Verdict:** **Verified in manifest.** A real Wayland window was opened during the live checks; rendering used the
  Mesa llvmpipe software Vulkan adapter, not a physical GPU (Section 5).

### Claim 1.3: No networking or update path
- **Verification:** The source tree and `Cargo.toml` contain no HTTP client, network socket API, network dependency,
  downloader, updater or remote asset fetch. Runtime I/O is limited to local files, the Linux joystick device,
  PulseAudio/PipeWire Unix sockets.
- **Verdict:** **Verified.**

### Claim 1.4: Core float-math and interior-mutability lint wall
- **Verification:** `clippy.toml` lists the banned std float methods (`sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
  `atan2`, `sin_cos`, `exp`, `ln`, `powf`, `hypot`, `mul_add`, `min`, `max`, `clamp`, `powi`, `exp2`, `log2` for
  `f32`/`f64`) and interior-mutability types/macros; `src/core/mod.rs` and the migrated logic units deny
  `clippy::disallowed_methods`, `disallowed_types` and `disallowed_macros`; the package `[lints]` table enables the
  Clippy subset with `-D warnings` clean. Gameplay math goes through `src/core/fmath.rs`.
- **Verdict:** **Verified.**

---

## 2. Direct Startup, Minimal CLI & Rootless Installer

### Claim 2.1: No bundled launcher, custom port UI, settings file or translation packs
- **Verification:** Codebase search across `src/`, `tools/`, and `Cargo.toml` confirms `egui`, `egui-wgpu`,
  `egui-winit`, `open`, `src/launcher.rs`, `Choice` / `choose_game_dir`, `launchershot`, `uishots`, and the custom
  in-game port-menu/settings stack are absent (`src/platform/portmenu*`, `src/menu_model.rs`,
  `src/settings_store.rs`, `src/ui`, `src/platform/overlay.rs`, `src/platform/hitbox.rs`,
  `src/platform/screenshot.rs`, `src/platform/quittitle.rs`, `src/platform/transition.rs`, `src/platform/safearea.rs`,
  `src/nowplaying.rs`, `src/transport.rs`, `src/stats.rs`, `src/i18n.rs`, `src/packs.rs`, `src/render/textdb.rs`,
  `src/render/scene_draw.rs`, `src/render/scene_gpu.rs`, `tools/bin/portmenushot.rs`, `tools/bin/pack-check.rs`,
  `tools/lib/packcheck.rs` are deleted). The translation-key scaffolding is also gone: there is no
  `TextRef`/`TextSite`/`Align` metadata, `thcrap` string-loc IDs, language setting or translation table; display
  text is only the original Shift-JIS payload plus printf formatting in `src/textsurface.rs` and `src/out/builtin.rs`.
  The port-only repacked game-data formats (`th08.pak` / `thbgm.pak`, Ogg Vorbis BGM, `repack` tool, `ruzstd`,
  `lewton`, `zstd`) were removed as well; only the original `th08.dat` / `thbgm.dat` are read.
  Remaining non-Linux/web leftovers were removed too: the mobile `ApplicationHandler::suspended`/surface-generation
  path in `src/unsorted4418c0.rs`, `AudioState`/pause-resume audio lifecycle, `Pacer::suspend`/`resume`, `Gfx::detach`/`attach`,
  `Limits::downlevel_webgl2_defaults()`, `InstanceDescriptor::with_env()`/`WGPU_*` overrides, the
  `.playwright-mcp`/`__pycache__` ignore entries and the historical `docs/research/` note. The renderer uses
  `Limits::downlevel_defaults()` and an explicit Vulkan backend.
  Port-only display and pacing extras were removed as well: the window-blit colour matrices (protan/deutan/tritan,
  high contrast), gamma, sharp-bilinear filter, integer-scaling option and auto render-scale mode in
  `src/render/gfx.rs` (the window blit is the plain linear upscale again); the render-scale override (`render_scale`,
  `SHADER_HI`, resampled targets/text and the `hirescmp` tool) in `src/render/gfx.rs`, `src/textsurface.rs` and
  `tools/bin/hirescmp.rs`; the below-60 Hz logic catch-up, rAF
  tolerances, `TH08_PRESENT_HZ` simulation and display-refresh polling in `src/pacer.rs`/`src/unsorted4418c0.rs` (the pacer is
  the original drop-late 60 Hz `Frame_Run` again); and the `TH08_DEVICE_LOSS` Present hook. `src/core/content.rs`
  keeps only the real `th08.dat` archive path.
  There is no `port.cfg`, no settings/cheat/remap CLI, and no port-specific key-remap configuration file; keyboard
  and gamepad mappings are fixed in `src/platform/keymap.rs` and `src/platform/padmap.rs`. The gamepad layer maps
  Linux buttons to virtual DirectInput indexes stored in the original `th08.cfg` pad fields, so the in-game Key
  Config and ShotSlow operate normally, and `D`/`S` retain their original `KEY_D`/`KEY_S` bits alongside WASD.
- **Verdict:** **Verified.**

### Claim 2.2: Minimal CLI, environment-only switches and direct asset resolution
- **Verification:** `src/bin/th08.rs` accepts only `--help`/`-h`/`help`, `verify <DIR|ZIP>`, `install <DIR|ZIP>`, and
  `--assets <DIR>` / `--assets=<DIR>` (plus `install` and `verify` subcommands). Unknown arguments and settings-style
  flags (`--stage=1`, `--unlock=1`, etc.) print usage and exit `2`; a positional `.zip` is rejected with an install
  hint; a missing `--assets` argument or empty `--assets=` exits `2`. `--help` prints only the short usage summary.
  `src/startup.rs::resolve_game_dir` resolves in exact precedence:
  1. explicit `--assets <DIR>`
  2. `TH08_ASSETS_DIR`
  3. installed `$XDG_DATA_HOME/th08-rs` (default `~/.local/share/th08-rs`)
  4. current working directory
  A normal launch calls `Settings::for_game(dir)`, so saves (`th08.cfg`, `score.dat`, `replay/`) and diagnostic
  logs live in the resolved game data directory, matching th06-rs/th07-rs; the binary creates `replay/` on launch.
  A normal launch also holds `$XDG_RUNTIME_DIR/th08-rs.lock` for its lifetime and rejects a second instance with
  the original `二つは起動できません` fatal message (the Linux equivalent of the named `Touhou 08 App` mutex);
  `--help`, `verify`, `install` and failed asset resolution never take the lock.
  `TH08_DIR` and the other `TH08_*` switches are developer/test-only environment variables, not player CLI flags.
  Runtime device overrides are `TH08_NO_AUDIO=1` and `TH08_NO_GAMEPAD=1` (plus font/soundfont path overrides).
- Verified by:
  - `cargo test --offline --bin th08`: **0 tests** (the entry point has no unit tests)
  - `cargo test --offline --lib single_instance`: **1 passed, 0 failed**
  - `cargo test --offline --lib settings::tests`: **2 passed, 0 failed**
  - `cargo test --offline --test cli -- --test-threads=1`: **13 passed, 0 failed**
- **Verdict:** **Verified.**

### Claim 2.3: Rootless XDG installer & ZIP/directory safety
- **Verification:** `src/installer.rs` scans directories (up to depth 4, without descending into directory symlinks)
  and `.zip` archives for `th08.dat`, optional `thbgm.dat`, and optional saves `th08.cfg`/`score.dat`, ignoring
  unrelated files (`*.exe`, backups, directories) while rejecting:
  - path traversal (`..`), absolute paths (`/`, `\`), drive prefixes (`:`), and empty names;
  - symlinks and non-regular file entries;
  - encrypted candidate entries, duplicate archive names, and duplicate candidate matches;
  - entries exceeding `MAX_FILE_BYTES` (2 GiB) or `MAX_TOTAL_BYTES` (4 GiB).
  The ZIP handle is kept open across validation and staging to avoid TOCTOU; all files are staged to temporary
  directories and atomically renamed into `$XDG_DATA_HOME/th08-rs`, `$XDG_BIN_HOME/th08`,
  `$XDG_DATA_HOME/icons/hicolor/scalable/apps/th08-rs.svg`, and
  `$XDG_DATA_HOME/applications/th08-rs.desktop` without touching real `HOME` in tests or overwriting the running
  executable when source and destination share device/inode. Existing `th08.cfg` / `score.dat` in the source are
  copied only when the installed copy does not exist; `replay/` is created.
  No official Japanese v1.00d hash baseline is enforced; SHA-256 digests reported by `verify` and `install` are
  informational.
- Verified by:
  - `cargo test --offline --lib installer::tests`: **14 passed, 0 failed**
  - `./target/debug/th08 verify "$HOME/Descargas/th08 … [ASSETS].zip"`: reported the official v1.00d hashes above.
- **Verdict:** **Verified.**

---

## 3. Dependencies, Features & Configuration

### Claim 3.1: All dependencies are used and pure Rust; no optional features or compiled C code
- **Verification:** `Cargo.toml` declares no optional dependencies or feature flags, and every dependency is used by
  the game or tool binaries. The optional `liblzma` C dependency and `xz-tools` feature were removed; draw logs and
  session traces are plain text only. Earlier cleanup also removed `zstd`/`ruzstd`/`lewton`, `nan-probe`, `clap`
  and `zstd-encode`.
  A dependency-tree audit (`cargo tree --offline --target x86_64-unknown-linux-gnu`) confirms all compiled crates
  are pure Rust; there are no `ring`, OpenSSL, `libz-sys`, `zstd-sys`, `liblzma-sys` or other native builds. PNG and
  ZIP compression use pure-Rust `zlib-rs`/`miniz_oxide`/`zopfli`; JPEG uses `zune-jpeg`; PulseAudio protocol
  handling uses the pure-Rust `pulseaudio` crate; `ash`, `wayland-sys` and `libloading` load their system libraries
  dynamically. The transitive `cc`/`pkg-config` build-dependency crates are pure-Rust build helpers whose C and
  pkg-config branches are disabled by the selected features (`wayland-dlopen`; no Wayland `log`/`xkbcommon`
  features). CSD font selection uses `ab_glyph` and filesystem scanning only (the external `fc-list` probe was
  removed).
  Verified with:
  - `cargo check --offline --all-targets`: **exit 0, 0 warnings**
  - `cargo clippy --offline --all-targets -- -D warnings`: **exit 0**
- **Verdict:** **Verified.**

### Claim 3.2: Audio backend on `oxisound-core` + `oxisound-pulse`
- **Verification:** `Cargo.toml` uses `oxisound-core = "0.2.1"` and `oxisound-pulse = "0.2.1"`.
  `src/dsutil.rs::open_stream` uses
  `oxisound_pulse::PulseDevice::open_default(PulseDeviceRole::Sink, WINDOW_TITLE)?.open_output_concrete(config)` so
  PipeWire/PulseAudio volume menus show `東方永夜抄　～ Imperishable Night.` instead of the backend's default
  `oxisound` client name, with 44.1 kHz stereo, 512-frame chunks (`11.6 ms`), an 0.08 s client ring and 4 ms retry sleeps on
  `OxiSoundError::Overrun`; a successful `write` paces the producer without dropping frames. The audio thread renders
  under the mixer lock and writes without blocking; BGM and SE both linearly interpolate at the device rate (exact
  passthrough at 44.1 kHz); a lost stream sets the `lost` flag and is reopened at most once per second on the next
  `SoundCmd`.
  `TH08_NO_AUDIO=1` disables the device, avoids decoding `thbgm.dat` tracks, and no longer triggers phantom
  stream-lost warnings (verified live: exit 0 with screenshot and no audio/BGM warnings). Port-only volume/mute/
  buffer layers and the offline audio mix used by the removed video exporter were removed; the game's own
  `SoundCmd` volume path is used. BGM streams original PCM from
  `thbgm.dat`; MIDI uses the pure-Rust `rustysynth` sequencer with a SoundFont when available and otherwise falls
  back to the original WAV tracks as documented by the port.
  Verified compilation, offline mixer/MIDI/WAV tests, live stream opening and BGM streaming against the session's
  PipeWire/PulseAudio server: `audio: oxisound-pulse 44100 Hz × 2`, `bgm th08_01.wav: first 176400 frames after
  8.1 ms, playing`, all 3,178,816 frames decoded after 137.7 ms (timings vary with system load). The audio thread
  drains the PulseAudio playback stream on shutdown, and the logger filters the library's expected
  `pulseaudio::client::reactor Reactor error: Client disconnected` close record, so normal exits print no
  PulseAudio error; no acoustic listening test was performed.
- **Verdict:** **Compiles, offline tests pass, runtime stream initializes and streams BGM; acoustic quality not verified** (Section 5).

### Claim 3.3: `Settings.font` propagation and `TH08_FONT` preservation
- **Verification:** `src/app.rs` calls `Renderer::set_font(ctx.core.font)`; `Gfx::set_font` stores the font
  override and resets the text raster cache; `src/textsurface.rs::Raster::new` resolves it via
  `system_font` before the system path list, and `TH08_FONT` remains supported by `system_font` itself. Verified by
  `textsurface::tests::triangle_impulse` / `gradient_rows` and `textsurface::font_tests::system_font_read_once`
  (the latter confirms the system font lookup; `Renderer::set_font` propagation is covered by code inspection and the
  live dialogue/menu captures).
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
    `app`, `out::drawlist`, and `render::gfx`/`textsurface`; removed the remaining `TextRef`/`TextSite`/
    `Align`/`thcrap` metadata and unused message/ending key helpers, reducing `src/out` to plain Shift-JIS text
    payloads and formatting;
  - deleted the repacked-content subsystem (`src/formats/pack.rs`, `src/repack/`, `src/core/vanilla.rs`,
    `tools/bin/repack.rs`) and its installer/docs/dependency support;
  - deleted non-original runtime extras from the fork: the replay-to-video/PNG exporter and its `replayvideo` tool
    and `clap` dependency (`src/videoexport.rs`), the live ANM script viewer (`src/core/anmdebug.rs`,
    `src/core/emit/anmdebug.rs`, `TH08_ANM*` and `TH08_SLOT_TEST`) and the `nan-probe` NaN instrumentation
    (`src/core/nanprobe.rs` + hooks); also removed the virtual clock and offline audio mix that only the exporter used;
  - rewrote `src/settings.rs` to environment-only developer/test switches; removed the CLI settings table,
    `port.cfg` reader/writer, player-facing overlay/language/volume/replay-transport rows and remap tables; keyboard
    and gamepad mappings are fixed;
  - removed keyboard pulses, joystick port-menu button state, practice slow-motion/transport pacing, `AudioState`,
    `Pacer::suspend`/`resume`, `Pacer` catch-up/RAF tolerances, `Gfx::detach`/`attach`, `BlitOptions`/`ColorFilter`/
    `ScaleFilter`/gamma/integer/auto-scaling, `TH08_PRESENT_HZ` and `TH08_DEVICE_LOSS`, port volume handles, mute,
    and adaptive audio buffer controls;
  - removed dead renderer API (`snapshot`/`Readback`, `set_vsync`, `surface_size`, `surface_format`, unused
    `execute`/`present`) left behind by the removed shell, plus unused draw-command variants/recorder helpers,
    crash-log reader/headline helpers from the removed launcher error dialog, and other unreferenced helpers;
    `testkit` is compiled only for tests (`cfg(test)`);
  - updated docs, deleted obsolete `docs/handover_prompt.md`; the upstream historical `docs/arch/` design/format
    documents and `docs/UI_RULES.md` were later restored as clearly marked historical references (not current
    Linux-port behaviour), while kauri-off's i18n and mobile design notes were intentionally left out because
    translation packs and mobile/web targets are not part of this port; unused dependencies were removed (`toml`, `serde_json`, `swash`,
    `budoux-phf-rs`, `ruzstd`, `lewton`, `zstd`, `liblzma`); `.xz` draw-log/session support and its `xz-tools`
    feature were removed, and the remaining tools use plain-text logs only;
  - removed the obsolete fork packaging `[profile.ship]`, the broken private-session test hooks that referenced the
    deleted `tools/private_sessions` script, and a stale score.txt reference test whose `.score.dat` fixture is absent.
- **Verdict:** **Verified by `cargo check`, `cargo clippy -D warnings` and the test suite.**

---

## 4. Library, Integration & Live Test Summary

| Command | Scope | Result | Notes |
| :--- | :--- | :--- | :--- |
| `cargo check --offline --all-targets` | All targets (no optional features) | **Pass (exit 0)** | 0 warnings |
| `cargo clippy --offline --all-targets -- -D warnings` | All targets | **Pass (exit 0)** | 0 warnings |
| `cargo test --offline --lib` | Full library unit tests (no `TH08_DIR`) | **465 passed, 0 failed, 1 ignored** | data-dependent tests return early and report skips |
| `TH08_DIR=/tmp/opencode/th08data cargo test --offline --lib` | Same suite with official v1.00d assets | **465 passed, 0 failed, 1 ignored** | data-dependent formats/core/audio/GPU tests exercised; 158.4 s |
| `cargo test --offline --bin th08` | CLI entry point unit tests | **0 tests** | CLI behavior covered by `tools/cli.rs` |
| `cargo test --offline --test cli -- --test-threads=1` | End-to-end CLI/installer/help sandbox tests | **13 passed, 0 failed** | Runs with `env_clear()` in temp dirs |
| `cargo run --offline --example verify_gameplay -- /tmp/opencode/th08data` | Live Wayland/Vulkan scripted screenshot checks | **Passed** | title 86.5% non-black / 4096 colors; difficulty non-black 68.1% / 1476 colors, diff 92.7%; menu→stage non-black 89.8% / 2097 colors, diff 97.7%; direct stage non-black 89.8% / 2305 colors; pause non-black 83.3% / 1501 colors; music room diff 88.4% |

Additional live scripted captures inspected against the official assets under `WAYLAND_DISPLAY=wayland-0` with the
llvmpipe Vulkan adapter (prior to the CLI/settings cleanup, using the same game and renderer paths):

- title, difficulty select, character select and normal stage 1 start from the menu;
- main menu Options and Key Config screens;
- direct debug starts of all stages 1, 2, 3, 4A, 4B, 5, 6A, 6B and Extra rendered non-blank gameplay frames at frame
  900;
- pause menu, confirm screen and resume, game-over/continue flow (a run without invulnerability reached the
  continue menu and ending transition), music room track list, result viewer, replay list, spell-practice list,
  Extra difficulty and Practice Stage screens;
- endings 0a, 0b, 0c, 7a, 7b and 7c all rendered their scripted pictures/text.

Notes on the cleanup:
- Deleted launcher/port-menu/overlay/translation/pack modules and their tests together with their code, so no dead
  test helpers remain.
- `settings::tests` cover the environment-only settings defaults and self-contained helpers (`ending`/mask parsing);
  `port_cfg` and the generated settings-table tests were removed with those features.
- `clippy.toml` keeps the intended float-math / interior-mutability lint wall; `#[expect]` attributes in ported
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
