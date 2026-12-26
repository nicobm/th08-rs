# Agent instructions

## Source of truth

- Behavioral C++ references: `Cirno-Labs/th08` (primary, GPL-3.0-only), `N0zoM1z0/th08` and `GensokyoClub/th08` (MIT). The AI agent may read, inspect and compare all three external C++ repositories while translating/adapting logic into this safe-Rust port, with `Cirno-Labs/th08` as the primary reference and the other two for cross-checking. All three are external only: do not copy C++, Python, shell or other-language files from them into this repository.
- Upstream Rust reference: `kauri-off/th08-rs` (GPL-3.0-only), the earlier Rust port this repository was forked from. The AI agent may read and inspect it for inherited Rust implementation and behavioral specifications; do not copy modules from another port without verifying against the C++ references.
- The repository is licensed GPL-3.0-only. Keep `Cargo.toml`, README, LICENSE and `THIRD_PARTY_NOTICES.md` consistent, including the MIT notices for `N0zoM1z0/th08` and `GensokyoClub/th08`.
- This repository is a pure-safe-Rust port (`#![forbid(unsafe_code)]`); preserve its lint, architecture and platform rules. Keep the Cargo clippy denies `unwrap_used = "deny"` and `panic = "deny"` passing: production code must not use `unwrap()`/`panic!()` (tests are exempt via `clippy.toml` allow-in-tests settings).
- `th08-rs` is a fork of an earlier Rust port (`kauri-off/th08-rs`) which originated from C++. Verify inherited behavior against the C++ references (primarily `Cirno-Labs/th08`, cross-checked against `N0zoM1z0/th08` and `GensokyoClub/th08`); do not assume existing Rust code is correct or copy modules from another port.
- Compare behavior directly against the C++ reference. Do not invent, “fix” or “improve” game behavior. Keep names, structure and style consistent with the surrounding Rust code.
- `docs/specs/` documents the ported behavior, but the C++ reconstruction remains the behavioral reference when they differ.
- The bundled translation-ledger snapshot (`tools/port-ledger/cxx-authored.csv`) is the Cirno-Labs unit inventory derived from `config/symbols.csv` and the 51 `src/*.cpp` boundaries. `port-ledger --reference <cirno-th08-dir>` validates it; `--reference <cirno-th08-dir> --write-snapshot` regenerates it.
- Game implementation lives in the crate-root `src/` tree with one module per `Cirno-Labs/th08/src/*.cpp` unit, in that same order (`src/lib.rs`, tracked in `docs/CIRNO_MODULES.md`). Reuse and move the existing Rust implementation module by module; do not recreate the old module-path aliases.
- In migrated units, function names follow the `Cirno-Labs/th08` C++ names in Rust snake_case (for example `Rng::GetRandomU16` becomes `Rng::get_random_u16`), while type names keep the reference spelling (`Rng`, `MainMenu`, `SpriteEngine`). Keep the original C++ symbol/address in a comment when it helps traceability.

## Language policy

- **100% Rust, always:** every program, script, tool, test, example, build helper and automation in this repository must be written in Rust. Do not add Python, shell scripts, Perl, Node/JavaScript, C/C++, or any other programming language to the repository.
- Put new tooling in Cargo binaries, tests or examples (for example `tools/bin/*.rs`). CSV/TSV files in `tools/port-ledger/` are data inputs, not code, and must be produced/validated by the Rust `port-ledger` binary.
- Never use Python or shell one-liners to compute, publish or update repository metrics or generated documentation. `cargo run --release --bin port-ledger` is the only generator/validator.
- The references (`Cirno-Labs/th08`, `N0zoM1z0/th08`, `GensokyoClub/th08` and the upstream Rust port `kauri-off/th08-rs`) are external only: the agent may read them for behavioral comparison, but do not copy C++, Python or other-language files from them into this repository, and verify any inherited Rust behavior before reusing it.

## Workflow

- Read this file, `docs/ARCHITECTURE.md`, `docs/STATUS.md` and the neighboring code before editing.
- Compare the relevant C++ function/opcode/state with its Rust equivalent.
- Keep changes focused and consistent with local style and naming.
- Add or update tests for translated logic, formats, replay, ECL, RNG, collisions and edge cases when applicable.
- Avoid long visual-debugging loops: use C++ comparison, logs and tests to locate concrete differences; inspect captures only for rendering/UI verification.
- Run before committing:
  `cargo test`
  `cargo clippy --all-targets -- -D warnings`
  `cargo build --release`
  `cargo run --release --bin port-ledger -- --check`
  `cargo run --release --bin verify-ledger -- --check`
- If the C++ checkout is available:
  `cargo run --release --bin port-ledger -- --reference <cirno-th08-dir> --check`
- Commit in English with a summary and technical description directly on `main`; do not create or use other branches. Push `main` after the checks pass.

## Headless verification mode policy

- **Visible window for human work:** when working on translation, gameplay, visual bugs,
  playtests or interactive debugging, the human must be able to see and control the game.
  Always run the normal visible Wayland/fullscreen game without `TH08_HEADLESS` or
  `TH08_FAST_FRAMES`.
- **Headless + fast frames only for automated Verification Ledger tests:** `TH08_HEADLESS=1`
  creates the winit/Wayland window hidden (`.with_visible(false)`, no fullscreen) and
  `TH08_FAST_FRAMES=1` advances logical frames without waiting on the 60 Hz wall clock and
  skips swapchain acquire/present except for the offscreen `TH08_SHOT` capture frame. These
  are set only by the automatic `tools/verify_gameplay.rs` cases, which still use real assets,
  the real wgpu renderer and produce/check real PNG screenshots.
- The normal launch path without those variables must remain unchanged: visible Wayland
  window/fullscreen and normal input.
- Existing `TH08_*` harness conventions (`TH08_SHOT`, `TH08_SHOT_SIZE`, `TH08_INPUT`,
  `TH08_NO_AUDIO`, `TH08_NO_GAMEPAD`) stay in use; `TH08_HEADLESS`/`TH08_FAST_FRAMES` are the
  th08 equivalents of th06-rs's headless/fast-frame hooks. Never add human-facing menus or
  CLI flags for these developer/test switches.
- Verification cases that write `score.dat`, `th08.cfg` or `replay/` must use a temporary
  sandbox directory with hardlinks to the real game archives and set `TH08_PERSIST=1` only
  there; never write into the user's assets directory.

## Translation ledger

Ledger files:

- `tools/port-ledger/ledger.tsv`: C++ module -> Rust target(s), status, notes.
- `tools/port-ledger/cxx-authored.csv`: aggregated authored byte-exact C++ function/byte counts per module.
- `tools/bin/port-ledger.rs`: Rust generator and validator.
- `docs/TRANSLATION_LEDGER.md`: methodology, reference-format differences and generated module table.
- `README.md`: generated Translation Ledger summary section.

Status values:

- `verified`: implementation exists and at least one mapped Rust target has tests (`#[test]` or `#[cfg(test)]`).
- `ported`: implementation exists and is wired, without meeting the `verified` test rule.
- `partial`: implementation exists with a known approximation/gap; explain the limitation in `notes`.
- `excluded`: debug/non-runtime C++ code intentionally omitted; target is `-` and explained in `notes`.

Whenever a translation, refactor, test or parity change happens:

1. Update the matching row(s) in `tools/port-ledger/ledger.tsv`.
2. If C++ coverage changed, refresh `tools/port-ledger/cxx-authored.csv` with `cargo run --release --bin port-ledger -- --reference <cirno-th08-dir> --write-snapshot` (Cirno-Labs `config/symbols.csv` + `src/*.cpp` boundaries using the rules documented in `docs/TRANSLATION_LEDGER.md`).
3. Regenerate docs with `cargo run --release --bin port-ledger -- --write`.
4. Verify with `cargo run --release --bin port-ledger -- --check` (and `cargo run --release --bin port-ledger -- --reference <cirno-th08-dir> --check` when available).
5. Never hand-edit the generated blocks between `<!-- PORT-LEDGER:START -->` / `<!-- PORT-LEDGER:END -->` or `<!-- TRANSLATION-LEDGER:START -->` / `<!-- TRANSLATION-LEDGER:END -->`.
6. Do not inflate statuses. Coverage percentages measure translated C++ code, not proof of full semantic equivalence.

## Verification ledger

The complementary verification ledger tracks golden format/pipeline coverage, required headless/live-asset scenarios and engineering guardrails:

- `tools/verify-ledger/formats.tsv`: required format/pipeline checks mapped to real Rust tests.
- `tools/verify-ledger/scenarios.tsv`: required headless and live-asset scenarios mapped to tests or `verify_gameplay` cases (`-` marks uncovered gaps).
- `tools/verify-ledger/replays.tsv`: bundled `.rpy` recordings (kauri-off fixtures plus user-provided community replays) tracked by `replay-parity` for 1:1 behavioral parity.
- `tools/bin/verify-ledger.rs`: Rust generator/validator.
- `docs/VERIFICATION_LEDGER.md`: methodology and generated verification tables.
- `README.md`: generated **Verification Ledger** summary section.

All verification-ledger tooling must remain Rust (no Python, shell or other-language scripts). Do not inflate metrics: a `covered` row is valid only when it points to a real Rust test or `verify_gameplay` case that exists; leave `-` for real gaps and document them.

When adding or renaming tests, gameplay cases, formats or scenarios, update the matching TSV row with the real evidence, then run:

```bash
cargo run --release --bin verify-ledger -- --write
cargo run --release --bin verify-ledger -- --check
```

Run `cargo test`, `clippy`, the release build and `verify_gameplay` with real assets to prove the listed evidence passes. A change is not finished until the touched translation row, verification rows and generated docs are current, and the commit is in English directly on `main` and pushed.
