> **Historical record.** This handover describes an earlier single-package migration checkpoint. Commit names,
> binary counts and verification results below are superseded; the current tree has 18 binaries (`th08` plus
> 17 tools). Do not use this document as a current build guide.

# Handover: single-package migration verification

## State

- Branch: `master`, parent `e718c98`.
- Commit: `Merge workspace crates into src as modules` (not pushed).
- The 11 workspace crates were merged into one root package, `th08` 0.2.1, under `src/`. Former crate roots are
  `src/{audio,core,formats,out,render,repack,replay,thcrap,tools,ui}/mod.rs`; `th08-testkit` is `src/testkit.rs`.
  Root modules include `src/{app,launcher,platform,packs,replays,saves,settings,stats,sources}.rs`. There are 19
  binaries under `src/bin/` and 21 package targets in total (`cargo metadata --no-deps`).
- The migration includes manifest/feature merging, import and macro path rewrites, doc and source-comment
  updates, warning cleanup, and two structural repairs required for compilation:
  - missing `}` after the `match` blocks in `src/replays.rs` and `src/stats.rs`;
  - restored `game_text` and `Installed` definitions in `src/packs.rs`.
- Removed intentionally: all of `crates/`, the unused Android importer `src/repack/import.rs`, the stale
  separate workspace `tools/fmath_xplat/`, and `crates/th08-tools/src/bin/settings_schema.rs`.
- No push, no background jobs, and no pending user questions.

## Disk constraint that stopped verification

The checkout's filesystem (`/dev/vda3`, mounted at the repository) reached 98% usage: 33G used, 726M free.
`target/` held 5.8G of partial debug artifacts. The `cargo test i18n` attempt compiled most dependencies and
then failed at the final link with:

```
/usr/bin/ld.bfd: final link failed: No space left on device
error: could not compile `th08` (bin "th08") due to 1 previous error
error: could not compile `th08` (bin "launchershot") due to 1 previous error
error: could not compile `th08` (lib test) due to 1 previous error
```

No test binary ran, so there are **no test results yet** for the migrated tree. The user is resuming after
increasing the disk size. Remove or clean the partial `target/` after expansion if needed.

The temporary Cargo home used because `~/.cargo` is read-only (`CARGO_HOME="$PWD/.cargo-home"`, 324M) and its
`.git/info/exclude` entry were removed before committing. Recreate them for verification; keep `.cargo-home`
ignored locally, and remove it and the exclude entry again before any final commit or handover.

## Verification already performed

- `CARGO_HOME="$PWD/.cargo-home" cargo metadata --no-deps --format-version 1`: one package, `th08` 0.2.1,
  21 targets, 19 binaries.
- An earlier full `cargo check --all-targets` was warning-free before the final comment/doc edits. Re-run the
  full verification on the committed tree; the later edits were comments and docs only, plus indentation in
  `src/bin/th08.rs`.
- `git diff --check HEAD`: clean.
- `cargo fmt --check` could not run: the `fmt` Cargo component is not installed and no `rustfmt` executable is
  on `PATH`. The indentation of the top-level `if let` in `src/bin/th08.rs` was fixed manually. Install the
  component or check formatting another way before finalizing.

## Known pre-existing defects from the base tree

These were present before the migration and were **not** hidden or worked around by restoring deleted assets:

1. **No ja/ru i18n tables.** Commit `0fd3ff8` intentionally deleted `i18n/` and its bundled fonts and changed
   `src/i18n.rs::source` to return `None`. `src/i18n.rs::table` still calls `parse(source(lang).unwrap())` for
   `Lang::Ja` and `Lang::Ru`. Lookups (`tr`, `ui`, `label`, `summary`, `help`, `group_title`, `word`, `ui_fmt`)
   therefore panic for those languages. Likely affected tests include exact-string assertions in
   `src/platform/overlay.rs` (e.g. `label(Lang::Ru, Ctl::Shot, Screen::Dialogue) == "ДАЛЕЕ"` and
   `label(Lang::Ja, ...) == "戻る"`) and language-nonempty loops in `src/platform/portmenu.rs`. Settings and
   launcher paths also use `Lang::Ja`/`Lang::Ru`.
2. **Empty bundled UI font data.** `src/ui/text.rs` declares `SERIF_FONT` and `SANS_FONT` as empty slices
   (removed with `i18n/` in `0fd3ff8`). `ui::text::font(face)` calls
   `FontRef::from_index(data, 0).expect("the shipped UI font parses")`, so any UI shaping/measurement that
   reaches `font()` panics. `src/theme.rs` also re-exports the empty `SERIF_FONT` and still has `add_serif`
   building an egui face from it. `src/i18n.rs::install_fonts` and `src/render/text.rs::system_font` can
   provide system-font fallbacks, but they do not populate the static constants.

Do not fabricate translations, reintroduce removed assets, or claim the UI works just because a test passes
without exercising font shaping. Check any failure against `e718c98` / `0fd3ff8`, distinguish pre-existing
base behavior from migration regressions, and report accurately. A minimal logical fallback fix is a product
decision for the user; if one is made, keep it isolated, explain it, and do not hide the underlying deletion.

## Next steps after the disk is enlarged

1. Recreate the Cargo home and ignore it locally:

   ```bash
   cd /home/vm/Proyectos/th08-rs
   export CARGO_HOME="$PWD/.cargo-home"
   printf '\n.cargo-home/\n' >> .git/info/exclude
   ```

2. Optionally remove the partial build output created while the disk was full:

   ```bash
   cargo clean
   ```

3. Run verification in this order:

   ```bash
   cargo check --all-features --all-targets
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test
   ```

   Optionally build release binaries if useful: `cargo build --release --bins`.

4. Test caveats:
   - `src/testkit.rs` skips tests requiring `TH08_DIR` (game directory), a GPU, or the maintainer-only
     `tools/private_sessions`; `TH08_REQUIRE_DATA=1` turns those skips into failures. Do not silently treat
     skipped data/GPU tests as passing coverage.
   - `TH08_PUBLIC_SESSIONS_ONLY=1` skips the private-session tests explicitly.
   - `specs/data/sessions` contains the public fixtures; `tools/private_sessions` is absent.
   - In particular, inspect i18n, overlay, portmenu, and UI shaping failures against the two base defects
     above before changing code.

5. Review the final tree, `Cargo.lock`, and `git status`. The committed tree should still contain exactly one
   package, 19 binaries, no `crates/`, no `.cargo-home/`, and no untracked artifacts. Then remove
   `.cargo-home` and its `.git/info/exclude` entry.

6. If verification requires fixes, keep the one-commit/no-push constraint in mind. Do not push. If the
   user wants a single migration commit preserved, amend it after verification; otherwise record any
   follow-up commit clearly. Report pre-existing base failures honestly in the final handover.
