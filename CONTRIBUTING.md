# Contributing to th08-rs

`th08-rs` is a **64-bit Linux, Wayland-only, pure-Rust** port of *Touhou 08 (`東方永夜抄 ～ Imperishable Night`, v1.00d)*, aligned with [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs).

It follows the same organizational philosophy as [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs):

- **Linux (`x86_64`) only** — no Windows, Android, macOS, or WebAssembly targets.
- **Wayland only** — no X11 fallback or SDL.
- **Pure Rust** — no C/C++ game code, shell/Python build scripts, or non-Rust front ends.
- **Safe Rust** — the library root, `core`, `out` and `formats` enforce `#![forbid(unsafe_code)]`; only two documented `unsafe` blocks remain in `src/bin/rsqrt_table.rs` (SSE baseline) and `src/bin/th08.rs` (`FONTCONFIG_FILE` setup).

---

## Prerequisites (Linux)

- Rust toolchain (`cargo` / `rustc`) and standard system linker (`gcc`).
- Runtime libraries: `wayland-libs`, `libxkbcommon`, `mesa-vulkan-drivers` (or distro equivalents).
- Audio and gamepad input use pure-Rust backends (`oxisound-pulse` over PipeWire/PulseAudio and Linux `/dev/input/js*`), so no C audio, libudev or pkg-config packages are required.

---

## Rules for Game Logic

The behavioral specifications under [`specs/`](specs/) describe the exact behavior of `th08.exe` (v1.00d).

- Keep `src/core` deterministic: use `src/core/fmath.rs` instead of platform-dependent floating-point transcendentals.
- Keep `src/core` and `src/out` free of windowing, GPU, audio, or filesystem dependencies.
- Keep `src/formats` pure (bytes in, structs out; no IO, no `unsafe`).
- Do not commit game data (`th08.dat`, `thbgm.dat`, `.rpy`, `score.dat`, `.xz` dumps) or copyrighted assets.

---

## Checks

Run these before submitting changes:

```bash
cargo fmt --check
cargo check --all-features --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

For headless replay/logic verification tools, see the binaries in [`src/bin`](src/bin) and [`tools/README.md`](tools/README.md).

---

## Running Locally

```bash
cargo run --release -- "/path/to/TH08 - Imperishable Night"
```

Default controls support both **WASD + JKLI** and classic Touhou bindings (Arrow keys, `Z`, `X`, `Shift`, `Ctrl`, `Esc`).

---

## Commit Style

- Write concise, clear commit messages in English.
- Keep commits focused on a single logical change.
