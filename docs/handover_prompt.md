# Handover: th08-rs launcher removal and direct start-up

## Repository state

- Repository: `/home/vm/Proyectos/th08-rs`, branch `master`.
- Current HEAD is the launcher-removal commit on top of `179b0bb` (`docs: update handover and clarify tool binary
  locations`). It is committed locally and **not pushed**. The user will push it.
- The working tree was clean after that commit. `src/startup.rs` is part of the commit; it is not an untracked
  leftover.
- No background jobs, subagents or goals are left running.
- Read this document together with `git show --stat HEAD`; the commit message repeats the principal pending items.

## What the launcher-removal commit does

- Removes the bundled egui launcher/settings UI: `src/launcher.rs`, `src/launcher/{gamepad,replay_tab,screen,stats_tab}.rs`,
  `src/theme.rs`, `src/uicheck.rs`, `tools/bin/launchershot.rs` and `tools/bin/uishots.rs`, plus the `egui`,
  `egui-wgpu`, `egui-winit` and `open` dependencies.
- Removes `Shell::Setup` / `Shell::Error` and the `Ui` wrapper from `src/app.rs`; the application now goes from
  `Shell::Loading` to `Shell::Running`. Fullscreen ownership remains in `App::set_fullscreen` (F11 / Alt+Enter).
- Replaces `src/launcher` helpers with the neutral `src/startup.rs`: version helpers, desktop directories, bundled
  game-folder candidates, game-folder resolution, cheat notes and the port-menu `Action` enum. `src/lib.rs` exports
  `startup`.
- Renames `Origin::Launcher` to `Origin::Edited` and updates settings, settings-store, crash-log, port-menu and tool
  callers. Removes the `launcher` setting/entry and its `--launcher` / `TH08_LAUNCHER` plumbing.
- Switches i18n/font code away from egui: `src/i18n.rs` drops `install_fonts` and its egui font helper;
  `src/render/text.rs` adds the system Noto CJK variable-font paths; `ui::text` and its consumers now use an
  optional system font. `src/i18n.rs::table` no longer unwraps a missing ja/ru source.
- Moves the test-only `Kind` / `Issue` definitions from the removed `uicheck` module into
  `src/platform/portmenu/scene_card/check.rs`.
- Adds the local presentation icon at `assets/th08-rs.svg` (already tracked). No installer uses it yet.

## Important: direct start-up is still NOT finished

The user's requirement is explicit: running `th08` without arguments and launching the `.desktop` entry must start
the game directly, like `th06-rs` / `th07-rs`, with no launcher or folder-selection screen. `verify` and `install`
must be explicit subcommands. **The current commit does not meet that requirement.**

Today `src/bin/th08.rs` does the following:

1. Calls `th08::platform::csd_font::configure` and, when it returns a path, re-executes itself with
   `FONTCONFIG_FILE`.
2. Installs the logger and crash log.
3. Passes every argument to `Settings::game_from_args` (clap over `settings::ENTRIES`).
4. Calls `startup::resolve_game_dir`, which only accepts a valid `game_dir` from CLI/env/`port.cfg`, a bundled
   `<exe dir>/game` folder, or fails. There is no XDG installed-assets lookup and no `TH08_ASSETS_DIR`.
5. Runs `app::run(sources::native(dir), s)`.

`th08 verify ...` and `th08 install ...` are currently interpreted by clap as a positional game folder (the first
unknown positional is `POS_DIR`), then fail with “no th08.dat or th08.pak in this folder”. `--assets` does not exist.
`src/startup.rs` still contains the old `Choice` / `choose_game_dir` design (`Configured` / `Bundled` / `Invalid` /
`Ask`); it never shows a chooser, but the resolution is incomplete. Revisit and probably remove `Choice` /
`choose_game_dir` while implementing the direct-start contract.

## Verification at the commit

- `cargo check --offline --all-targets`: **exit 0**. Dead-code warnings remain for unused `settings_store.rs` methods.
- `cargo test --offline --lib`: **614 passed, 19 failed, 1 ignored**, exit 101
  (`/tmp/th08-test-final.log`; `/tmp/th08-check-final.log` has the check output).
- Because the library target fails, `cargo test --offline` did not reach the binary/tool/integration targets. Those
  still need to be run.
- `cargo fmt` is not installed (`rustfmt` component missing). Clippy was not rerun for this commit; the earlier
  baseline had 44 library errors and 51 test errors under `-D warnings`.
- No contemporary visual verification of the GUI, audio, Wayland, hitboxes or installer was performed. Do not claim
  any of these work without running them.
- `/tmp/th08-test-final.log` may contain NUL bytes from crashed output; use `tr -d '\000'` or `grep -a`.

### The 19 failing library tests

Group these before editing; several are stale expectations left by the touch/launcher removals, while at least one
is a possible real layout bug.

1. `platform::tests::scale` — expects `2.625` and `1600.0 / 480.0`, while `ui_scale` returns `2.25` and `2.0` under
   `DESKTOP_FIT = 1.75` / `DESKTOP_MAX_GROW = 1.5`. Do not change `ui_scale`; update the expectations if the new
   geometry is intended.
2. `settings::tests::port_cfg_keys` — test uses `key_shot = "Bogus"` and expects `[KeyZ]`; default keymap is
   `KeyJ,KeyZ`. Expected value should be `[KeyJ, KeyZ]`; do not edit `keymap.rs`.
3. `core::result::tests::score_txt_reference` — reads `menu_mopup1.score.dat`, which is absent from this checkout;
   only the `.txt` reference exists. Add an early return when the `.dat` fixture is absent, keeping the comparison when it
   is present; do not restore game data.
4. `platform::hitbox::tests::scaled_capture_draws_all_layers_and_clips_hitboxes` — asserts that at least one glyph
   has `fallback`; the real system font now shapes all glyphs. Keep the `id != 0` assertion, drop the fallback
   requirement unless the test is specifically about fallback.
5. `render::text::tests::layout_right_aligns_by_measured_width` — `Overflow::Clip` leaves `sx = 1.0` and does not
   shrink text; the test text is too short with the system variable font. Extend the test text until
   `measure(&long, 28.0)` is comfortably wider than the strip instead of modifying `render_layout` without evidence.
6. `menu_model::tests::left_right_change_the_value_and_on_the_tab_bar_the_tab` — `sound_settings()` selects the
   Sound tab, which is tab 0, so the test subtracts from 0 and panics; `Left` / `Right` on the tab bar do not wrap
   (`PrevTab` / `NextTab` do). Rewrite with adjacent tabs or explicit wrap commands; do not change `settings_nav`.
7. `platform::portmenu::scene_card::check::tests::every_card_item_is_reachable_by_keys_pad_and_mouse` — the test is
   already wrong at `HEAD` because it sends `Down` while `MenuModel` is in `Modality::Keys`; `bar()` is already
   active, so the initial `Down` moves the selection from `Resume` to `Hitboxes`. Remove the initial `Down` or update
   the starting expectation. Do not change `Modality` or `Rig` casually.
8. `...::settings_scroll_stops_at_bounds_or_when_interrupted` — failure is on the `back` interruption path (not
   `press`): scroll is `0.0` on the right where `350.0` was expected. Read the settings frame / scroll animation and
   decide whether closing with Back should preserve scroll or whether the test expectation is stale.
9. `...::settings_wheel_tabs_and_keys_reveal_rows_inside_the_viewport` — after `NextTab` the model reports tab `2`
   while the expected tab is `1`; inspect the `NextTab` / `live_tabs()` / available-tab logic.
10. `...::settings_page_reset_and_pointer_tabs_update_without_another_event` — `r.model.keys()` does not contain
    `"color_filter"`; determine whether `keys()` intentionally lists only visible rows and fix the test navigation.
11. `...::settings_extreme_insets_keep_hits_safe` — uses touch-size constants (`tap = 48 dp`, `2 * tap`, heights,
    `BACK iff w/h >= tap`); those expectations invoke the removed touch subsystem. However the overlap reported at
    `(300, 480)` between a hit with tag `65539` and another hit deserves investigation as a possible real layout bug.
12. `...::compact_confirmation_keeps_the_replay_warning_with_full_size_buttons`,
    `...::compact_pause_card_reveals_key_and_pad_focus_with_safe_confirm_default`,
    `...::compact_pause_card_returns_from_settings_inside_the_safe_area`,
    `...::compact_pause_card_scrolls_to_every_action_and_control`,
    `...::settings_public_margin_reserves_space_for_rows`, `...::settings_resize_reveals_key_focus` and
    `...::settings_stepped_tabs_use_available_width_with_asymmetric_insets` —
    compact tests expect `scene.cmds.first() == PushClip(bounds)` and `last() == PopClip`, no hits outside the safe
    area, and a touch-derived minimum hit height of 143.98 px. Some failures print a `BACK` hit with height 64.0;
    read `check_compact_hits`, `check_settings_hits`, `scene_card/check/tests.rs` and
    `platform/portmenu/scene_card/settings.rs::scene()` before classifying. Determine whether `PushClip` / hit
    filtering is a real rendering bug or the tests still encode touch sizing.
13. `crashlog::tests::log_file_and_report` — fails only in the full parallel suite because parallel panic/log tests
    share `last_error.txt`; it passes when run alone. Add isolation rather than ignoring a real crash-log bug.

Critical touch policy: `tap` comes from the touch overlay work and was removed in `91508ef`. In the old code it was
`48.0 * density / ppp` only when `Layout::touch` was true. Do **not** reintroduce `tap = 48`, do not restore
`l.font(0.0, 48.0)`, and do not bend the layout to satisfy touch-sized tests. Adapt stale expectations while keeping
real layout invariants (no clipped focus, no unsafe hit overlays, correct scrolling, correct tabs).

## P0 for the next session: implement direct start-up, CLI and installer

Read `th06-rs` and `th07-rs` completely before copying behavior:

- `~/Proyectos/th06-rs/src/bin/th06.rs`
- `~/Proyectos/th06-rs/src/installer/mod.rs`
- `~/Proyectos/th06-rs/src/assets/mod.rs`
- `~/Proyectos/th07-rs/src/bin/th07.rs`
- `~/Proyectos/th07-rs/src/installer/mod.rs`
- `~/Proyectos/th07-rs/src/assets/mod.rs`

### CLI contract for `th08`

Parse the CLI in `src/bin/th08.rs` **before** fontconfig re-exec and before `Settings::game_from_args`, so clap does
not mistake subcommands for the game folder:

- `th08` (no args): discover assets and launch the game directly. No chooser/launcher.
- `th08 --help`, `th08 -h`, `th08 help`: print usage and a concise missing-assets example.
- `th08 verify <DIR|ZIP>`: headless verification; print `[OK]` / `[WARN]` / `[INFO]`, exit 0/1.
- `th08 install <DIR|ZIP>`: validate first, then install; invalid source must not be installed.
- `th08 --assets <DIR>` and `th08 --assets=<DIR>`: launch against that directory.
- `th08 <ZIP>`: the user previously wanted ZIP auto-install then direct launch; preserve this unless the user
  changes the requirement. Reject an unknown `.zip` in `--assets` with a message pointing to `install`, as th06 does.
- Unknown arguments: print `Unknown argument: ...` plus usage, exit 2/FAILURE consistently with the sibling projects.
- `--help`, `verify` and `install` must not require a display, fontconfig re-exec, logger or game initialization.

Asset resolution order (adapt to existing settings precedence rather than silently changing established behavior):

1. explicit assets path / positional ZIP;
2. `TH08_ASSETS_DIR`;
3. installed XDG data directory (`$XDG_DATA_HOME/th08-rs` or `~/.local/share/th08-rs`);
4. `TH08_DIR` / `port.cfg` game_dir / executable-adjacent or current-directory game folder;
5. missing-assets help with exit failure — never a GUI folder picker.

`th08.pak` is preferred over `th08.dat`; `thbgm.pak` is preferred over `thbgm.dat`. The main content file is required;
BGM is optional and should produce a warning/silent mode rather than failing when absent. Preserve both variants
when both exist. Set `TH08_ASSETS_DIR` (or the existing source configuration) before initializing the source and
canonicalize the directory.

### Installer layout

Follow the sibling rootless installer:

- binary: `~/.local/bin/th08` (or `$XDG_BIN_HOME` if the project’s convention supports it);
- data: `$XDG_DATA_HOME/th08-rs` or `~/.local/share/th08-rs`;
- icon: `$XDG_DATA_HOME/icons/hicolor/scalable/apps/th08-rs.svg`, built with
  `include_str!("../../assets/th08-rs.svg")`;
- desktop entry: `$XDG_DATA_HOME/applications/th08-rs.desktop` with `Type=Application`, `Name`, `Exec` pointing at
  the installed binary, `Icon=th08-rs`, `StartupWMClass=th08`, `Terminal=false`, categories and the game data as
  needed. The `.desktop` entry must start the game directly (no selector). Set `Path=` to the installed data dir if
  the game resolves assets from CWD, or rely on the installed XDG lookup; test the exact combination.
- Print installed paths (`Binary`, `Assets`, `Icon`, `Desktop`, and checksums) and return failure on any write error.
- Installer must be **headless** (no Wayland/X11/GPU dependency), safe to run from any CWD, and never overwrite the
  running binary with itself when source and destination are the same file.

### ZIP handling and checksums

- Reuse cached `zip 9.3.0` and `sha2`. Accept only expected regular files (`th08.dat`, `th08.pak`, `thbgm.dat`,
  `thbgm.pak`, and `th08.exe` only if the design needs it). Reject absolute paths, `..`, duplicates, symlinks,
  directories and unexpected names. Cap extracted size and validate SHA-256 before committing the installed files;
  extract to a temporary location and rename atomically.
- Do not invent “official” hashes. Sources of known data are `src/core/vanilla.rs` and `src/core/content.rs`; if
  they contain hashes, label them accurately and do not reject otherwise valid user data solely because a hash does
  not match an unofficial/local value.
- Local test fixture: `/home/vm/Descargas/th08.zip` (16 entries, 545,848,062 bytes), extracted at
  `/home/vm/Descargas/th08/`. This is a **Chinese copy** (`bbs1`, `th08_custom_cn.exe`), not the official Japanese
  v1.00d. Its observed `th08.dat` SHA-256 is
  `93d35664d7aa7e4315fa3b4df29c378a594a2c4a74eea5a7bb3db72c0df54773` (46,986,337 bytes); `thbgm.dat` is
  `2c2ef05f9ff6f43f752dae5da519a2477372c3f8875b7b44996a8f69fdad4d89` (449,961,024 bytes). Do not cite a hash for
  `th08.exe`; the earlier observation was uncertain. Treat these as local fixture values, not official baselines.
- Installer tests must always use a temporary `HOME` / XDG env, never the real home directory. Check that `verify`
  never writes to it and that `install` validates all inputs before writing.

### Implementation placement

- Prefer a dedicated `src/installer.rs` (or `src/installer/mod.rs`) plus an asset-resolution helper in
  `src/startup.rs` or a new `src/assets.rs`. Keep startup helpers neutral; do not resurrect `src/launcher.rs` or
  egui. Reuse `src/core/content.rs::{CONTENT_FILES, CONTENT_PACK, BGM_PACK}` and `src/sources.rs`.
- Update `src/settings.rs` usage so `game_dir` defaults and `port.cfg` still work with the new resolver. Preserve
  command-line > env > port.cfg > default precedence. `Settings::game_from_args` currently parses a positional
  folder; adjust it carefully or pass only the remaining game args after CLI interception.
- `src/startup.rs` `Choice` / `choose_game_dir` is legacy from the launcher; remove it if the direct resolver
  supersedes it, and update tests/tool callers.
- Add integration tests for help, missing assets, `verify`, `install`, ZIP safety and XDG paths, plus a test that
  no-argument startup does not try to open a chooser. Use fake minimal data if real fixtures depend on the host,
  and clearly mark tests that need the local ZIP.

## P1: finish cleanup and validation after P0

- Run `cargo check --offline --all-targets` and `cargo test --offline` (all targets), then the 19 failing tests by
  filter. Recheck `crashlog` in isolation and in the full parallel run.
- Wire the `Settings.font` choice into the port-menu/UI text path if the product expects it. `src/ui/text.rs` currently
  receives a system font from `render::text::system_font` and its fallback is only `OverlaySans`; `ui::text` does not
  read `Settings.font`. Decide between a setter/global propagated from `app`/`Gfx` or documenting that `font` is only
  used at startup. Do not silently ignore a user setting.
- Remove dead `settings_store.rs` methods (`Row::error`, `write_all`, `game_dir`, `active_cheats`, `reset` as
  appropriate) once confirmed unused, and clean remaining launcher references/comments. Likely places:
  `src/settings.rs`, `src/ui/text.rs`, `src/menu_model.rs`, `src/core/content.rs`, `src/core/assets.rs`,
  `src/render/text.rs`, `src/render/gfx.rs`, `src/saves.rs`, `src/replays.rs`, `src/stats.rs`, and the unused
  launcher/chooser/touch strings still in `src/i18n.rs` (`choose_folder`, `help_choose_folder`,
  `launcher_title`, `launcher_caption`, `touch_edit`, `touch_hint`, …). Check reachability before deleting keys.
- Revisit dependencies/features: `Cargo.toml` still lists `rfd` and `sys-locale`; confirm whether they are still
  needed. Gate `zstd` behind `zstd-encode` (`repack` tools only) and xz/liblzma behind `xz-tools`; runtime should not
  carry xz. Keep `rfd` if still used for user-selected paths (but never reintroduce an egui folder dialog).
- Audio split is agreed but not implemented: replace `oxisound` with `oxisound-core = "0.2.1"` plus
  `oxisound-pulse = "0.2.1"` and update `src/audio/audio.rs` to use `PulseDevice` directly. Do not claim audio works
  until tested.
- Documentation follow-ups from the broader cleanup: update root `README.md` (remove stale fork-roadmap and wrong
  dependency/contributor claims), `docs/UI_RULES.md`, `tools/README.md` (launcher/uishots/launchershot references),
  create `docs/AUDIT.md` in Spanish with auditable claim/verification/verdict sections, delete `CONTRIBUTING.md` and
  `docs/arch/ARCH_D_MOBILE.md`, and remove obsolete launcher references across docs. Do not promise X11 support,
  visual installer behavior or verified audio without testing.

## Constraints and working agreements

- **Do not push.** The user pushes the local commit. Keep commit messages in English.
- Respond to the user in Spanish; source/UI text and documentation language should follow the repository conventions
  already established (the existing handover is in English; the audit is planned in Spanish).
- Work offline (`cargo --offline`); only cached crates are available.
- Wayland only: never add an X11 fallback. Preserve F1 port menu, F11/Alt+Enter fullscreen, F5–F8 replay transport
  and the existing port-menu actions.
- Never request sandbox escalation. Read files before editing; use the read/grep/glob tools and check exit codes.
- Do not restore removed subsystems (Android/Web/Windows packaging, touch overlay, thcrap/import/download, updater,
  `clippy.toml`, egui launcher, chooser, theme/uicheck). Do not reintroduce a folder-picker dialog.
- Do not touch the unrelated homonymous `Kind` definitions in `settings.rs`, `formats` or `tools`.
- Installer tests must never operate on the real home directory. Do not invent official hashes or audit bit-exact
  behavior. Do not claim GUI/audio/Wayland/kernel/installer verification that was not actually performed.
- Tests must distinguish stale touch expectations (`tap = 48 dp`) from genuine layout/render regressions. The real
  `tap` value after touch removal is `0.0`; do not manufacture padding to make tests pass.

## Suggested first actions

1. `git status --short && git show --stat HEAD`; read this document and the commit body.
2. Implement the `src/bin/th08.rs` CLI interception and a small `verify`/`install` path first, then direct asset
   resolution; read the sibling projects before copying.
3. Add headless tests with a temporary `HOME`, run `cargo test --offline --lib <filter>` for the simple failures,
   then address the scene-card tests.
4. Only after direct startup/install works, run the full offline target suite and update README/audit docs.
