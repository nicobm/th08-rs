# Verification ledger

This ledger complements the C++ -> Rust translation ledger in
[TRANSLATION_LEDGER.md](TRANSLATION_LEDGER.md). The translation ledger measures
how much authored C++ source is covered by tested Rust modules; this ledger
measures how much format/pipeline and runtime verification evidence exists and
which required scenarios are still uncovered.

All numbers are computed by the Rust binary `tools/bin/verify-ledger.rs`. It
reads only repository files and never runs Python, shell scripts, or manual
counts.

## Metrics and denominators

### Golden format / pipeline checks

Rows in `tools/verify-ledger/formats.tsv` list required byte-exact formats,
parsers, codecs, VMs and pipelines. Each row points to a real Rust test
(`test:<path>::<test-name>`). A row is `covered` only when the referenced file
contains that `#[test]` function; `-` marks an uncovered requirement. The
metric is `covered rows / total rows`.

Some format tests exercise shipped files and run when `TH08_DIR` points at the
user's game data; rows document that in their notes. `--check` validates that
the referenced test exists, not that every data-dependent test currently runs.

### Required scenarios

Rows in `tools/verify-ledger/scenarios.tsv` list game and subsystem flows that
must be verified:

- `headless` rows point to Rust tests (`test:<path>::<test-name>`) that run
  under `cargo test` without game assets.
- `live-assets` rows point to cases in `tools/verify_gameplay.rs`
  (`example:<path>::<case-name>`) that are executed with real user-supplied
  TH08 assets. `-` marks an uncovered scenario and documents the remaining gap.

The summary reports headless coverage, live-asset coverage, and combined
scenario coverage separately so missing live-asset verification does not hide
behind headless unit tests. A `covered` row means backing evidence exists
(a test or scripted live case); it does not mean every gameplay permutation or
hardware/driver combination is verified.

### Bundled replay parity (1:1 behavioral oracle)

Rows in `tools/verify-ledger/replays.tsv` track full-run and per-stage
behavioral parity against the 65 retail 1.00d `.rpy` recordings bundled in
`tools/replays/` (provenance in `tools/replays/manifest.json`): 3 upstream
`kauri-off/th08-rs` Stage 1 game-over / hi-score entry session fixtures, 3
user-provided community replays, and 59 world-record replays from
`Cirno-Labs/th08` (315 stages total across Normal/Lunatic and all difficulties,
including full 6-stage clears and Extra). Only replays from the retail 1.00d
executable (tag `0100d`, size 840,704, checksum `0xA26861B9`) are bundled;
debug-build and 1.00a recordings are excluded. `verify-ledger` validates that
every listed `.rpy` file is present in `tools/replays/` with a valid `T8RP`
header, and `tools/bin/replay-parity.rs` executes them headlessly through the
real `th08-rs` engine, verifying natural completion, exact stage order, and
exact end-of-stage and final scores down to the last point. The current sweep
is 64/65 full replays and 314/315 exact stages; the one recorded desync is
`th8_udHaSk.rpy` (Stage 4A score 144,140,932 vs recorded 144,140,935).

### Engineering guardrails

The tool checks repository-level constraints directly from the checkout:

- `unsafe_code = "forbid"` is present in `Cargo.toml`.
- `unwrap_used = "deny"` and `panic = "deny"` clippy lints are present in
  `Cargo.toml`; `clippy.toml` exempts test code while production code keeps
  the denies.
- No Python, shell, JavaScript, Perl, Ruby, Lua, PHP or TypeScript script files
  exist outside `.git/` and `target/`.

Missing declarations or non-Rust scripts are reported as failed guardrails, not
silently ignored. The tool also reports the number of Rust `#[test]` functions
found in the repository as an informational count; test count itself is not a
coverage percentage.

## How to use it

Run from the repository root:

```bash
# Print the verification summary
cargo run --release --bin verify-ledger

# Regenerate README.md and this document
cargo run --release --bin verify-ledger -- --write

# CI-style check that generated sections and evidence references are current
cargo run --release --bin verify-ledger -- --check

# Run against another checkout
cargo run --release --bin verify-ledger -- --root /path/to/th08-rs
```

Passing `--check` validates that the registries are well-formed, evidence
references exist, and the generated tables are current. Actual execution still
requires:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo run --release --bin port-ledger -- --check
cargo run --example verify_gameplay -- /path/to/TH08_assets_folder
cargo run --release --bin replay-parity -- --assets /path/to/TH08_assets_folder
```

`--check` does not run tests or assert that live-asset captures match a visual
target. When a test is added, renamed or removed, or a `verify_gameplay` case is
added, update the corresponding TSV row, then run `--write` and `--check`.
Leave `-` for real gaps instead of inventing evidence.

Line/branch coverage via `cargo llvm-cov` is intentionally not computed by this
tool because it requires external LLVM profiling tools (`llvm-profdata` and
`llvm-cov`) that are not part of the repository. When those tools are
available, run `cargo llvm-cov --all-targets --summary-only` as a separate
diagnostic; do not copy its output by hand into these tables.

## Current scope and limitations

- Coverage percentages measure **backing evidence**, not semantic equivalence:
  a covered format test proves the checked bytes/fields, not every possible
  input, and a covered scenario proves its scripted assertions, not full game
  parity on every hardware/driver combination.
- Live-asset scenarios require the copyrighted TH08 assets and are therefore
  not run by `--check` in a plain source checkout.
- Guardrails check the declared lint configuration and script inventory; they
  do not replace running clippy, cargo test and the release build.
- The bundled replay corpus has 65 files: 3 upstream `kauri-off/th08-rs`
  session fixtures, 3 user-provided community replays, and 59 `Cirno-Labs/th08`
  world-record replays, all recorded by the retail 1.00d executable (tag
  `0100d`). It covers all 12 shot types across Easy through Lunatic plus Extra;
  the current parity sweep is 64/65 replays and 314/315 stages exact, with the
  `th8_udHaSk.rpy` Stage 4A −3 score desync recorded in
  `tools/verify-ledger/replays.tsv`.

## Generated verification ledger

<!-- VERIFICATION-LEDGER:START -->
> Generated by `cargo run --release --bin verify-ledger -- --write`. Do not edit the tables manually.

### Summary

| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 30 | 30 | 100.00% |
| Headless scenarios | 27 | 27 | 100.00% |
| Live-asset scenarios | 28 | 28 | 100.00% |
| All required scenarios | 55 | 55 | 100.00% |
| Bundled replay parity (1:1) | 64 | 65 | 98.46% |
| Bundled replay stages exact | 314 | 315 | 99.68% |
| Engineering guardrails | 3 | 3 | 100.00% |

Detected Rust `#[test]` functions: 509.

### Engineering guardrails

| Check | Status | Detail |
| :--- | :--- | :--- |
| unsafe code forbidden | pass | Cargo.toml [lints.rust] unsafe_code = forbid |
| unwrap/panic clippy denies | pass | Cargo.toml [lints.clippy] unwrap_used/panic = deny |
| Rust-only tooling/scripts | pass | 0 non-Rust scripts found |

Guardrails passing: 3 / 3 (100.00%).

### Golden format / pipeline coverage

| Check | Family | Evidence | Status | Notes |
| :--- | :--- | :--- | :--- | :--- |
| PBGZ archive + LZSS + cipher | archive | `test:src/archive.rs::lzss_and_cipher_round_trip` | covered | Archive decompression, LZSS round-trip and table cipher behavior |
| PBGZ header and length validation | archive | `test:src/archive.rs::header_checks` | covered | Archive magic/header checks and malformed length rejection |
| score.dat chunks and checksum | score | `test:src/scoredat.rs::round_trip` | covered | Score record fields, chunk codec and checksum round-trip |
| score.dat ranking insertion | score | `test:src/scoredat.rs::rebuild_flips_ties` | covered | High-score ordering, tie behavior and record insertion |
| replay .rpy codec | replay | `test:src/replay.rs::encode_round_trip` | covered | Replay header, info block, stage records and encode/decode round-trip |
| replay runtime persistence | replay | `test:src/replay.rs::save_parses_back` | covered | Replay runtime save/parse state and playback data restoration |
| thbgm.fmt track table | audio | `test:src/sound.rs::fmt_records` | covered | BGM track metadata and loop offsets |
| WAV PCM ring buffering | audio | `test:src/dsutil.rs::pcm_writer_blocks_cut_and_pad` | covered | PCM writer block, cut and padding semantics |
| SE mixer pan/volume | audio | `test:src/dsutil.rs::se_mix_pan_and_volume` | covered | Sound-effect mixing pan, volume and buffer behavior |
| MIDI SMF parser/sequencer | audio | `test:src/midi.rs::timing_tempo_and_loop` | covered | SMF parse, tempo timing, looping and channel messages |
| TextHelper rasterizer pipeline | ui | `test:src/textsurface.rs::gradient_rows` | covered | Glyph/text raster triangle and gradient pipeline |
| ANM script signature table | anm | `test:src/spritedraw.rs::decode_covers_signature_table` | covered | ANM instruction signature and decode coverage |
| ANM vanilla script decode | anm | `test:src/spritedraw.rs::decode_vanilla_scripts` | covered | Decodes shipped ANM scripts when TH08_DIR is set |
| ANM VM script execution | anm | `test:src/spriteengine.rs::timing_interp_and_interrupts` | covered | ANM interpolation, timers, interrupts and opcode execution |
| ECL opcode table decode | ecl | `test:src/enemyscript.rs::decode_every_table_op` | covered | ECL opcode/chunk table decoding |
| ECL files parse and ops known | ecl | `test:src/enemyscript.rs::all_ecl_parse_and_ops_known` | covered | Parses shipped ECL files and validates every opcode when TH08_DIR is set |
| ECL VM operations | ecl | `test:src/enemyscript.rs::hermite_eval_order` | covered | ECL interpolation and VM arithmetic behavior |
| STD stage script layout | stage | `test:src/stage.rs::stage_args` | covered | STD instruction args and stage script state |
| STD files parse | stage | `test:src/stage.rs::all_std_parse` | covered | Parses shipped STD scripts when TH08_DIR is set |
| MSG header/string parser | msg | `test:src/gui/msg.rs::header_and_string` | covered | Message file header and SJIS string parsing |
| MSG opcode decode | msg | `test:src/gui/msg.rs::all_msg_ops_decode` | covered | Decodes shipped message scripts when TH08_DIR is set |
| SJIS text decoding | text | `test:src/textsurface.rs::decode_round` | covered | Shift-JIS decode/encode round-trip |
| musiccmt.txt parser | ui | `test:src/musicscreen.rs::musiccmt_parse` | covered | Music room comment list parsing |
| th08.cfg round-trip | config | `test:src/core/config.rs::round_trip` | covered | Configuration layout defaults and parse/serialize round-trip |
| end script parser | ending | `test:src/ending.rs::args_and_lines` | covered | Ending script args and text line parsing |
| PNG image header | image | `test:src/spritedraw.rs::png_header` | covered | PNG container header recognition |
| JPEG image header | image | `test:src/spritedraw.rs::jpeg_header` | covered | JPEG container header recognition |
| Image asset decoding | image | `test:src/spritedraw.rs::vanilla_images_match_decoder` | covered | Decodes shipped image assets and compares against expected pixels when TH08_DIR is set |
| SHT sprite file parse | anm | `test:src/playershot.rs::all_sht_files` | covered | Parses shipped SHT sprite files when TH08_DIR is set |
| CLI version identity | cli | `test:tools/cli.rs::version_reports_package_and_commit_without_assets` | covered | --version/-V report package version and embedded git commit without assets |

### Required scenario coverage

| Scenario | Kind | Evidence | Status | Notes |
| :--- | :--- | :--- | :--- | :--- |
| config_load_and_validation | headless | `test:src/core/config.rs::load_rules` | covered | Config defaults, validation and persisted BGM/volume curves |
| single_instance_guard | headless | `test:src/single_instance.rs::second_instance_is_rejected_and_released_on_drop` | covered | XDG runtime lock rejects a second launch and releases on drop |
| snapshot_bmp_encoding | headless | `test:src/unsorted4418c0.rs::snapshot_bmp_encoding_and_names` | covered | In-game BMP snapshot encoding and file naming |
| headless_fast_frame_pacing | headless | `test:src/pacer.rs::fast_frames_never_wait` | covered | TH08_FAST_FRAMES advances logical frames without wall-clock waits |
| headless_offscreen_capture | headless | `test:src/render/gfx.rs::fast_frames_skip_present_and_keep_capture` | covered | Fast-frame Present skips swapchain rendering while captures still render offscreen |
| pbg_archive_and_lzss | headless | `test:src/archive.rs::lzss_and_cipher_round_trip` | covered | Archive/LZSS/cipher round-trip without game assets |
| score_dat_ranking_and_attempts | headless | `test:src/scoredat.rs::stamp_and_attempt` | covered | Score attempt/capture records and ranking updates |
| replay_runtime_save_load | headless | `test:src/replay.rs::save_parses_back` | covered | Replay serialization/parse and runtime state restoration |
| anm_vm_execution | headless | `test:src/spriteengine.rs::timing_interp_and_interrupts` | covered | ANM timers, interpolation, interrupts and VM execution |
| ecl_vm_execution | headless | `test:src/enemyscript.rs::hermite_eval_order` | covered | ECL interpolation/animation VM arithmetic |
| stage_camera_and_fog | headless | `test:src/stage.rs::camera_interpolation_and_jump` | covered | Stage camera interpolation, jumps and fog state |
| player_collision_and_damage | headless | `test:src/player.rs::collisions` | covered | Player hitbox, graze, bullet and item collision rules |
| player_deathbomb_and_respawn | headless | `test:src/player.rs::deathbomb_window_and_death` | covered | Deathbomb window, death and respawn transitions |
| item_spawn_and_collection | headless | `test:src/item.rs::collected_item_occupied_during_cancel` | covered | Item collection and pickup occupancy rules |
| rng_determinism | headless | `test:src/rng.rs::sequence` | covered | Deterministic TH08 RNG sequence and ranges |
| dialogue_vm_lifecycle | headless | `test:src/gui/msg.rs::op10_halt_stalls_forever` | covered | Dialogue interpreter opcode lifecycle and halt behavior |
| music_room_parser_and_cursor | headless | `test:src/musicscreen.rs::cursor_window` | covered | Music-room parser/cursor window and selection behavior |
| result_ranking_and_name_entry | headless | `test:src/resultscreen.rs::ranking_stage_map` | covered | Result ranking screen mapping and state transitions |
| ending_fades | headless | `test:src/ending.rs::fades` | covered | Ending fade timing and ramp behavior |
| menu_key_config_and_navigation | headless | `test:src/mainmenu.rs::key_config_assign` | covered | Menu key-config assignment and navigation state |
| spellcard_practice_guard | headless | `test:src/enemyscript.rs::spell_practice_guard` | covered | Spell-practice mode gating and spell-card state rules |
| game_flow_routing | headless | `test:src/gamemanager.rs::routing` | covered | Game-manager scene routing and stage flow setup |
| audio_wav_mixing | headless | `test:src/dsutil.rs::wav_pause_and_fade` | covered | WAV/BGM pause, fade and pure-Rust mixer behavior |
| midi_sequencer_timing | headless | `test:src/midi.rs::timing_tempo_and_loop` | covered | SMF timing, looping and sequencer fade behavior |
| text_rasterization | headless | `test:src/textsurface.rs::gradient_rows` | covered | Glyph/text rasterization triangle and gradient path |
| title_screen | live-assets | `example:tools/verify_gameplay.rs::title` | covered | Title frame renders on Wayland/Vulkan with real assets |
| difficulty_select | live-assets | `example:tools/verify_gameplay.rs::difficulty` | covered | Enter from title to difficulty select with scripted input |
| stage1_from_menu | live-assets | `example:tools/verify_gameplay.rs::stage1_menu` | covered | Full menu path into stage 1 gameplay |
| stage1_direct_gameplay | live-assets | `example:tools/verify_gameplay.rs::stage1_direct` | covered | Direct stage 1 start with scripted shooting/focus/bomb |
| pause_menu | live-assets | `example:tools/verify_gameplay.rs::paused` | covered | Pause menu opens over live stage gameplay |
| music_room | live-assets | `example:tools/verify_gameplay.rs::music_room` | covered | Music room opens from the title menu |
| options_menu | live-assets | `example:tools/verify_gameplay.rs::options_menu` | covered | Option menu opens from the title menu and renders |
| key_config | live-assets | `example:tools/verify_gameplay.rs::key_config` | covered | Key-config screen opens from the option menu |
| stage_practice | live-assets | `example:tools/verify_gameplay.rs::stage_practice` | covered | Practice menu path enters a practice stage |
| spell_practice_menu | live-assets | `example:tools/verify_gameplay.rs::spell_practice_menu` | covered | Spell-practice stage/card list screens open with menu unlock |
| result_viewer | live-assets | `example:tools/verify_gameplay.rs::result_viewer` | covered | Result viewer opens from the title menu |
| replay_playback | live-assets | `example:tools/verify_gameplay.rs::replay_playback` | covered | Attract replay playback starts from the archive replay |
| stage_2 | live-assets | `example:tools/verify_gameplay.rs::stage_2` | covered | Direct stage 2 start renders gameplay |
| stage_3 | live-assets | `example:tools/verify_gameplay.rs::stage_3` | covered | Direct stage 3 start renders gameplay |
| stage_4a | live-assets | `example:tools/verify_gameplay.rs::stage_4a` | covered | Direct stage 4A start renders gameplay |
| stage_4b | live-assets | `example:tools/verify_gameplay.rs::stage_4b` | covered | Direct stage 4B start renders gameplay |
| stage_5 | live-assets | `example:tools/verify_gameplay.rs::stage_5` | covered | Direct stage 5 start renders gameplay |
| stage_6a | live-assets | `example:tools/verify_gameplay.rs::stage_6a` | covered | Direct stage 6A start renders gameplay |
| stage_6b | live-assets | `example:tools/verify_gameplay.rs::stage_6b` | covered | Direct stage 6B start renders gameplay |
| extra_stage | live-assets | `example:tools/verify_gameplay.rs::extra_stage` | covered | Direct Extra stage start renders gameplay |
| ending_playback | live-assets | `example:tools/verify_gameplay.rs::ending_playback` | covered | Good ending script (0b) renders via live ending path |
| live_audio_bgm_and_sfx | live-assets | `example:tools/verify_gameplay.rs::live_audio_bgm_and_sfx` | covered | Live PulseAudio/PipeWire output logs BGM playback and SE activity |
| stage1_boss_and_spellcard | live-assets | `example:tools/verify_gameplay.rs::stage1_boss_spellcard` | covered | Fast-forwarded stage 1 boss fight with active Wriggle Nightbug spell card and bonus UI |
| staff_roll | live-assets | `example:tools/verify_gameplay.rs::staff_roll` | covered | Staff roll renders from its .end script |
| name_entry_editing | headless | `test:src/resultscreen.rs::name_entry_edits_and_finishes` | covered | Name-grid typing, space, backspace, 8-character END jump, confirm and ESC |
| name_entry_live_flow | live-assets | `example:tools/verify_gameplay.rs::name_entry_live_flow` | covered | Live game-over result name entry types ABCDEFGH and persists score.dat/LSNM in a temp sandbox |
| replay_record_and_save | live-assets | `example:tools/verify_gameplay.rs::replay_record_and_save` | covered | Live replay recording saved to a temp sandbox, parsed back and selected from the replay menu |
| last_word_unlock_rules | headless | `test:src/mainmenu/menulist.rs::last_word_unlock_conditions` | covered | Last Word FLSP unlock conditions, selectability and never-clear behavior |
| last_word_live_flow | live-assets | `example:tools/verify_gameplay.rs::last_word_live_flow` | covered | Live Spell Practice Last Word card 215 starts after FLSP unlock via clear masks |
| all_shot_types_and_difficulties | live-assets | `example:tools/verify_gameplay.rs::all_shot_types_and_difficulties` | covered | All 12 shot types across Easy–Lunatic stage 1 and Extra stage render live |

### Bundled replay parity (`replay-parity`)

| Replay | Shot | Difficulty | Stages | Exact | Expected score | Status | Notes |
| :--- | :--- | :--- | ---: | ---: | ---: | :--- | :--- |
| `gameover_save_th8_02.rpy` | Reimu&Yukari | Normal | 1 | 1 | 31620 | verified | Saved replay "PO", 31,620 points, Normal, Stage 1 to natural game-over end (1445 recorded frames) via replay-parity |
| `hiscore_entry_start_th8_01.rpy` | Reimu&Yukari | Normal | 1 | 1 | 31620 | verified | Initial slot No. 01 replay before overwrite; byte-identical to gameover_save_th8_02.rpy; Stage 1 exact score (31,620) via replay-parity |
| `hiscore_entry_th8_01.rpy` | Reimu&Yukari | Normal | 1 | 1 | 306620 | verified | Overwritten replay "PN", 306,620 points, Normal, Stage 1 to natural game-over end (2326 recorded frames) via replay-parity |
| `th8_udaaab.rpy` | Youmu | Normal | 6 | 6 | 600534130 | verified | All 6 stages exact score (Stage 1 31,788,230 -> Stage 6A 600,534,130) via replay-parity |
| `th8_udWg03.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 3354236990 | verified | All 6 stages exact score (3354236990) via replay-parity |
| `th8_udWg04.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 2014733740 | verified | All 6 stages exact score (2014733740) via replay-parity |
| `th8_udEaBT.rpy` | Reimu&Yukari | Easy | 6 | 6 | 2637629490 | verified | All 6 stages exact score (2637629490) via replay-parity |
| `th8_udNoBT.rpy` | Reimu&Yukari | Normal | 6 | 6 | 3893073500 | verified | All 6 stages exact score (3893073500) via replay-parity |
| `th8_udHaBT.rpy` | Reimu&Yukari | Hard | 6 | 6 | 4513722630 | verified | All 6 stages exact score (4513722630) via replay-parity |
| `th8_udLuBT.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 6137057200 | verified | All 6 stages exact score (6137057200) via replay-parity |
| `th8_udExBT.rpy` | Reimu&Yukari | Extra | 1 | 1 | 2957550150 | verified | Stage 1 exact score (2957550150) via replay-parity |
| `th8_udEaMT.rpy` | Marisa&Alice | Easy | 6 | 6 | 3084533670 | verified | All 6 stages exact score (3084533670) via replay-parity |
| `th8_udNoMT.rpy` | Marisa&Alice | Normal | 6 | 6 | 3902217860 | verified | All 6 stages exact score (3902217860) via replay-parity |
| `th8_udHaMT.rpy` | Marisa&Alice | Hard | 6 | 6 | 4737213890 | verified | All 6 stages exact score (4737213890) via replay-parity |
| `th8_udLuMT.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 6168365790 | verified | All 6 stages exact score (6168365790) via replay-parity |
| `th8_udExMT.rpy` | Marisa&Alice | Extra | 1 | 1 | 3021639920 | verified | Stage 1 exact score (3021639920) via replay-parity |
| `th8_udEaST.rpy` | Sakuya&Remilia | Easy | 6 | 6 | 3012091640 | verified | All 6 stages exact score (3012091640) via replay-parity |
| `th8_udNoST.rpy` | Sakuya&Remilia | Normal | 6 | 6 | 4007899720 | verified | All 6 stages exact score (4007899720) via replay-parity |
| `th8_udHaST.rpy` | Sakuya&Remilia | Hard | 6 | 6 | 4790041420 | verified | All 6 stages exact score (4790041420) via replay-parity |
| `th8_udLuST.rpy` | Sakuya&Remilia | Lunatic | 6 | 6 | 6755587090 | verified | All 6 stages exact score (6755587090) via replay-parity |
| `th8_udExST.rpy` | Sakuya&Remilia | Extra | 1 | 1 | 3000284220 | verified | Stage 1 exact score (3000284220) via replay-parity |
| `th8_udEaGT.rpy` | Youmu&Yuyuko | Easy | 6 | 6 | 2764571140 | verified | All 6 stages exact score (2764571140) via replay-parity |
| `th8_udNoGT.rpy` | Youmu&Yuyuko | Normal | 6 | 6 | 3907285270 | verified | All 6 stages exact score (3907285270) via replay-parity |
| `th8_udHaGT.rpy` | Youmu&Yuyuko | Hard | 6 | 6 | 4740779550 | verified | All 6 stages exact score (4740779550) via replay-parity |
| `th8_udLuGT.rpy` | Youmu&Yuyuko | Lunatic | 6 | 6 | 6711233720 | verified | All 6 stages exact score (6711233720) via replay-parity |
| `th8_udExGT.rpy` | Youmu&Yuyuko | Extra | 1 | 1 | 3024418500 | verified | Stage 1 exact score (3024418500) via replay-parity |
| `th8_udEaRe.rpy` | Reimu | Easy | 6 | 6 | 2728141020 | verified | All 6 stages exact score (2728141020) via replay-parity |
| `th8_udNoRe.rpy` | Reimu | Normal | 6 | 6 | 3670515640 | verified | All 6 stages exact score (3670515640) via replay-parity |
| `th8_udHaRe.rpy` | Reimu | Hard | 6 | 6 | 4167375470 | verified | All 6 stages exact score (4167375470) via replay-parity |
| `th8_udLuRe.rpy` | Reimu | Lunatic | 6 | 6 | 4952610380 | verified | All 6 stages exact score (4952610380) via replay-parity |
| `th8_udExRe.rpy` | Reimu | Extra | 1 | 1 | 2501958550 | verified | Stage 1 exact score (2501958550) via replay-parity |
| `th8_udEaYu.rpy` | Yukari | Easy | 6 | 6 | 1803297350 | verified | All 6 stages exact score (1803297350) via replay-parity |
| `th8_udNoYu.rpy` | Yukari | Normal | 6 | 6 | 2645583680 | verified | All 6 stages exact score (2645583680) via replay-parity |
| `th8_udHaYu.rpy` | Yukari | Hard | 6 | 6 | 3282506140 | verified | All 6 stages exact score (3282506140) via replay-parity |
| `th8_udLuYu.rpy` | Yukari | Lunatic | 6 | 6 | 3973007340 | verified | All 6 stages exact score (3973007340) via replay-parity |
| `th8_udExYu.rpy` | Yukari | Extra | 1 | 1 | 2112244750 | verified | Stage 1 exact score (2112244750) via replay-parity |
| `th8_udEaMa.rpy` | Marisa | Easy | 6 | 6 | 3127823070 | verified | All 6 stages exact score (3127823070) via replay-parity |
| `th8_udNoMa.rpy` | Marisa | Normal | 6 | 6 | 3966520420 | verified | All 6 stages exact score (3966520420) via replay-parity |
| `th8_udHaMa.rpy` | Marisa | Hard | 6 | 6 | 4531729800 | verified | All 6 stages exact score (4531729800) via replay-parity |
| `th8_udLuMa.rpy` | Marisa | Lunatic | 6 | 6 | 5409275820 | verified | All 6 stages exact score (5409275820) via replay-parity |
| `th8_udExMa.rpy` | Marisa | Extra | 1 | 1 | 2639609600 | verified | Stage 1 exact score (2639609600) via replay-parity |
| `th8_udEaAl.rpy` | Alice | Easy | 6 | 6 | 1904845180 | verified | All 6 stages exact score (1904845180) via replay-parity |
| `th8_udNoAl.rpy` | Alice | Normal | 6 | 6 | 2647949080 | verified | All 6 stages exact score (2647949080) via replay-parity |
| `th8_udHaAl.rpy` | Alice | Hard | 6 | 6 | 3174921590 | verified | All 6 stages exact score (3174921590) via replay-parity |
| `th8_udLuAl.rpy` | Alice | Lunatic | 6 | 6 | 4004023650 | verified | All 6 stages exact score (4004023650) via replay-parity |
| `th8_udExAl.rpy` | Alice | Extra | 1 | 1 | 2092010760 | verified | Stage 1 exact score (2092010760) via replay-parity |
| `th8_udEaSk.rpy` | Sakuya | Easy | 6 | 6 | 2679115310 | verified | All 6 stages exact score (2679115310) via replay-parity |
| `th8_udNoSk.rpy` | Sakuya | Normal | 6 | 6 | 3437783740 | verified | All 6 stages exact score (3437783740) via replay-parity |
| `th8_udHaSk.rpy` | Sakuya | Hard | 6 | 5 | 3989262780 | desync | Stages 1-3, 5-6 exact; Stage 4A desync: expected 144,140,935, got 144,140,932 (diff -3) via replay-parity |
| `th8_udLuSk.rpy` | Sakuya | Lunatic | 6 | 6 | 4780013310 | verified | All 6 stages exact score (4780013310) via replay-parity |
| `th8_udExSk.rpy` | Sakuya | Extra | 1 | 1 | 2525295090 | verified | Stage 1 exact score (2525295090) via replay-parity |
| `th8_udEaRr.rpy` | Remilia | Easy | 6 | 6 | 2024924590 | verified | All 6 stages exact score (2024924590) via replay-parity |
| `th8_udNoRr.rpy` | Remilia | Normal | 6 | 6 | 2846791090 | verified | All 6 stages exact score (2846791090) via replay-parity |
| `th8_udLuRr.rpy` | Remilia | Lunatic | 6 | 6 | 4209142350 | verified | All 6 stages exact score (4209142350) via replay-parity |
| `th8_udExRr.rpy` | Remilia | Extra | 1 | 1 | 2221694800 | verified | Stage 1 exact score (2221694800) via replay-parity |
| `th8_udEaYo.rpy` | Youmu | Easy | 6 | 6 | 3379425090 | verified | All 6 stages exact score (3379425090) via replay-parity |
| `th8_udNoYo.rpy` | Youmu | Normal | 6 | 6 | 4496668100 | verified | All 6 stages exact score (4496668100) via replay-parity |
| `th8_udHaYo.rpy` | Youmu | Hard | 6 | 6 | 5242086820 | verified | All 6 stages exact score (5242086820) via replay-parity |
| `th8_udLuYo.rpy` | Youmu | Lunatic | 6 | 6 | 7053332460 | verified | All 6 stages exact score (7053332460) via replay-parity |
| `th8_udExYo.rpy` | Youmu | Extra | 1 | 1 | 3178460830 | verified | Stage 1 exact score (3178460830) via replay-parity |
| `th8_udEaYy.rpy` | Yuyuko | Easy | 6 | 6 | 1782294780 | verified | All 6 stages exact score (1782294780) via replay-parity |
| `th8_udNoYy.rpy` | Yuyuko | Normal | 6 | 6 | 2635382400 | verified | All 6 stages exact score (2635382400) via replay-parity |
| `th8_udHaYy.rpy` | Yuyuko | Hard | 6 | 6 | 3215420830 | verified | All 6 stages exact score (3215420830) via replay-parity |
| `th8_udLuYy.rpy` | Yuyuko | Lunatic | 6 | 6 | 4078342600 | verified | All 6 stages exact score (4078342600) via replay-parity |
| `th8_udExYy.rpy` | Yuyuko | Extra | 1 | 1 | 2101505790 | verified | Stage 1 exact score (2101505790) via replay-parity |
<!-- VERIFICATION-LEDGER:END -->
