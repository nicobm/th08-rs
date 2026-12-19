# Contributing to th08-rs

`th08-rs` is a **64-bit Linux, Wayland-only, pure-Rust** port of *Touhou 08 (`東方永夜抄 ～ Imperishable Night`, v1.00d)*, aligned with [GensokyoClub/th08](https://github.com/GensokyoClub/th08) and forked from [kauri-off/th08-rs](https://github.com/kauri-off/th08-rs).

It follows the same organizational philosophy as [nicobm/th06-rs](https://github.com/nicobm/th06-rs) and [nicobm/th07-rs](https://github.com/nicobm/th07-rs):

- **Linux (`x86_64`) only** — no Windows, Android, macOS, or WebAssembly targets.
- **Wayland only** — no X11 fallback or SDL.
- **Pure Rust** — no C/C++ game code, shell/Python build scripts, or non-Rust front ends.
- **Safe Rust** — keep `unsafe` strictly out of game logic and app code.

---

## Prerequisites (Linux)

- Rust toolchain (`cargo` / `rustc`) and standard system linker (`gcc`).
- Temporary build deps (until `cpal` and `gilrs` are replaced with pure-Rust backends):
  - **Fedora:** `gcc pkgconf-pkg-config alsa-lib-devel` (optional: `systemd-devel` for `gilrs`)
  - **Debian / Ubuntu:** `gcc pkg-config libasound2-dev` (optional: `libudev-dev` for `gilrs`)
  - **Arch:** `gcc pkgconf alsa-lib` (optional: `systemd-libs` for `gilrs`)
  - **Void:** `gcc pkg-config alsa-lib-devel` (optional: `eudev-libudev-devel` for `gilrs`)
  - **Alpine (`musl`):** `gcc musl-dev pkgconf alsa-lib-dev` (optional: `eudev-dev` for `gilrs`)
- Runtime libraries: `wayland-libs`, `libxkbcommon`, `mesa-vulkan-drivers` (or distro equivalents).

Use `--no-default-features` to build without `gilrs` / `libudev`.

---

## Rules for Game Logic

The behavioral specifications under [`specs/`](specs/) describe the exact behavior of `th08.exe` (v1.00d).

- Keep `th08-core` deterministic: use `th08-core/src/fmath.rs` instead of platform-dependent floating-point transcendentals.
- Keep `th08-core` and `th08-out` free of windowing, GPU, audio, or filesystem dependencies.
- Keep `th08-formats` pure (bytes in, structs out; no IO, no `unsafe`).
- Do not commit game data (`th08.dat`, `thbgm.dat`, `.rpy`, `score.dat`, `.xz` dumps) or copyrighted assets.

---

## Checks

Run these before submitting changes:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For headless replay/logic verification tools, see [`crates/th08-tools`](crates/th08-tools) and [`tools/README.md`](tools/README.md).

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
