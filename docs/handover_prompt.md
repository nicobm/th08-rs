# Handover: th08-rs Linux cleanup

## Current state

- Repository: `/home/vm/Proyectos/th08-rs`, branch `master`.
- Cleanup commit: `43de2f3` (`docs: clean up manifest and references after tool and thcrap removal`), not pushed.
- The package contains exactly 17 binaries: the game/launcher entry point in `src/bin/th08.rs` and 16 tools in
  `tools/bin/`. Tool support lives in `tools/lib/`, with `tools/testkit.rs`, the `tools/port_cfg.rs` integration
  test, and `tools/README.md`.
- Removed subsystems are intentionally gone: Android/Web/Windows packaging targets, touch overlay, the thcrap
  importer/builder (`src/thcrap/`, `thcrap-import`), translation downloads, updater, and `clippy.toml`. Do not
  restore them as part of follow-up work.
- Local presentation packs remain supported through `src/packs.rs` (`<config>/packs` and `<game>/packs`, folder or
  `.zip`). Selection is by the `pack` setting or `game_text`; there is no download, install, update or removal
  workflow.
- Replays/sessions and `game_text` behavior are preserved. The joystick backend is pure Rust on nonblocking
  `/dev/input/js0..js7` with hot-plug support; it does not use `gilrs`, libudev or unsafe.
- Fullscreen is reached with F11, Alt+Enter and keypad Enter, and the `fullscreen` setting persists.
- No background jobs are running. The working tree is clean after the handover commit.

## What was done

- Rewrote stale manifest and documentation references after the tool move and the thcrap/update/touch removals.
- Updated binary counts (17 total, 16 tools), `tools/bin/`, `tools/lib/`, `tools/testkit.rs`, and removed references
  to `src/tools/`, `src/thcrap/`, `src/testkit.rs`, `clippy.toml` and the old translations workflow.
- Clarified current i18n and presentation-pack behavior in `docs/arch/I18N.md` while marking its download/build
  design as historical.
- Fixed tool paths only in `docs/arch/ASSETS_FORMAT.md` (`src/bin/repack.rs` -> `tools/bin/repack.rs`).
- Left the other historical design documents untouched unless explicitly requested:
  `docs/arch/ARCH_D_MOBILE.md`, `docs/arch/ARCH_SUMMARY.md`, `docs/arch/I18N_STRINGS.md`,
  `docs/arch/I18N_QUESTIONS.md` and `specs/changelog/questions/IMPL150_QUESTIONS.md`.

## Verification

- `cargo check --all-targets --all-features`: passed on the tree committed as `43de2f3`.
- `cargo test --test port_cfg`: passed (1 test).
- `cargo test`: the library run reported **612 passed, 38 failed, 1 ignored** and therefore exited with
  `error: test failed, to rerun pass '--lib'`. Because Cargo stops after the library test failure, the remaining
  integration tests were not run by that invocation.
- `git diff --check`: passed.
- `cargo fmt` is not available in this environment: the Cargo `fmt` component/rustfmt is not installed.
- `cargo clippy --all-targets --all-features -- -D warnings` was not run during the final cleanup verification.

The test failures are pre-existing environment/product gaps, not changes introduced by the cleanup commit, which
contains only documentation, comments, manifest comments and `.gitignore` edits. Failure groups include missing
game data (`TH08_DIR` unset), the removed ja/ru UI tables, and the empty bundled UI font data. Do not claim the UI
works or the suite is fully green until those are addressed.

## Remaining work

No cleanup work remains. The remaining items are pre-existing product/verification decisions:

1. **ja/ru UI panic.** `i18n/` and its tables were removed in `0fd3ff8`; `src/i18n.rs::source` now returns `None`
   while `src/i18n.rs::table` still unwraps it. English is the only bundled UI table, so selecting Japanese or
   Russian can panic instead of falling back. Fixing this needs an explicit product decision (restore tables or
   implement graceful fallback); it is out of scope for the cleanup.
2. **UI font tests.** The bundled UI font data is empty, so tests that shape text panic with
   `the shipped UI font parses`. Restoring/populating the font assets or changing the tests/fallback behavior needs
   a separate decision.
3. **Environment-dependent successes.** Tests requiring the game directory, GPU adapter, or maintainer-only
   fixtures skip or fail depending on the environment. Set `TH08_DIR` as appropriate and do not treat skipped tests
   as passing coverage.
4. **Optional checks.** Run `cargo clippy --all-targets --all-features -- -D warnings` if desired. `cargo fmt`
   requires installing the missing component first.

## Constraints for the next agent

- Do not push and do not amend existing commits unless the user explicitly asks.
- Keep new commit messages in English.
- Do not restore the removed subsystems (Android/Web/Windows packaging, touch overlay, thcrap/import/download,
  updater, `clippy.toml`) as drive-by changes.
- Do not modify replay modules, i18n table assets/fonts, or local pack behavior as part of documentation work.
- Do not hide or "fix" the pre-existing i18n/font defects without an explicit user decision; report them honestly.
