# Decisions

Technical choices and why they were made.

- Rust 2024, winit 0.30 (Wayland only) + wgpu 30 (Vulkan with OpenGL/Zink fallback) + pure-Rust `oxisound-pulse` audio, anyhow for errors.
  Native 64-bit Linux is the only target. The game has no networking, updater or download path.
- Cargo dependencies stay pure Rust: no C/C++ sources are compiled, and system Wayland/Vulkan/PulseAudio interfaces
  are reached through Rust crates that load their runtime libraries dynamically (or speak the protocol directly).
- Logical screen 640x480, letterboxed via the viewport; sprite batcher with Alpha/Add pipelines
  (`src/render/gfx.rs`). The surface format is forced to 8-bit (Bgra8Unorm/Rgba8Unorm): the default pick
  was Rgb10a2 and broke screen capture.
- Game assets are ZUN's and are never hosted or copied into the repository. They are read at runtime from the user's
  own `th08.dat` / `thbgm.dat`, found through a game folder. Without `thbgm.dat` the game runs
  silent.
- All asset IO goes through one source interface (`DataSource` in `src/core/assets.rs`), implemented over the local
  filesystem in `src/sources.rs`.
- Fixed-timestep 60 Hz logic; rendering once per display frame; late frames are dropped, as in the original `Frame_Run`.
- Reverse-engineering tool: Ghidra headless (Hopper proved unreliable on this binary). The reverse-engineering
  findings are recorded in `docs/specs/`; the Ghidra workspace is not shipped.
- Joystick: pure-Rust Linux `/dev/input/js*` reader in `src/joystick.rs`, with no external gamepad library, libudev,
  C dependency or Cargo feature.
- Behaviour parity rules: [PARITY_POLICY.md](PARITY_POLICY.md). Architecture of the idiomatic rewrite:
  [ARCHITECTURE.md](ARCHITECTURE.md).
