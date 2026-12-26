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
behavioral parity against the 40 `.rpy` recordings bundled in `tools/replays/`
(provenance in `tools/replays/manifest.json`): 3 upstream `kauri-off/th08-rs`
Stage 1 game-over / hi-score entry session fixtures plus 37 user-provided
community replays (210 stages total across Normal/Lunatic, all present
characters, and practice-6A). `verify-ledger` validates that every listed
`.rpy` file is present in `tools/replays/` with a valid `T8RP` header, and
`tools/bin/replay-parity.rs` executes them headlessly through the real
`th08-rs` engine, verifying natural completion, exact stage order, and exact
end-of-stage and final scores down to the last point. The current sweep is
37/40 full replays and 197/210 exact stages; the three desyncs are recorded
honestly in the table (a practice-6A clear bonus difference and the
byte-identical `th8_udKt15.rpy`/`th8_udLz04.rpy` pair, which desyncs in
Stage 1).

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
- The bundled replay corpus has 40 files: 3 upstream `kauri-off/th08-rs`
  session fixtures plus 37 user-provided community replays. It covers full
  Normal/Lunatic clears and the current parity sweep is 37/40 replays and
  197/210 stages exact; the remaining three desyncs are recorded in
  `tools/verify-ledger/replays.tsv`. This is still not the full community or
  world-record corpus.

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
| Bundled replay parity (1:1) | 37 | 40 | 92.50% |
| Bundled replay stages exact | 197 | 210 | 93.81% |
| Engineering guardrails | 3 | 3 | 100.00% |

Detected Rust `#[test]` functions: 508.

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
| `th8_udAh07.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 2006315590 | verified | All 6 stages exact score (2006315590) via replay-parity |
| `th8_udAx12.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 951126910 | verified | All 6 stages exact score (951126910) via replay-parity |
| `th8_udAx18.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 1136346560 | verified | All 6 stages exact score (1136346560) via replay-parity |
| `th8_udAx22.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 1214163720 | verified | All 6 stages exact score (1214163720) via replay-parity |
| `th8_udBe20.rpy` | Reimu&Yukari | Lunatic | 4 | 4 | 383532540 | verified | All 4 stages exact score (383532540) via replay-parity |
| `th8_udBi01.rpy` | Reimu&Yukari | Lunatic | 1 | 0 | 424687510 | desync | Practice stage 6A desync: expected 424,687,510, got 769,687,510 (+345,000,000) via replay-parity |
| `th8_udDn01.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1957470440 | verified | All 6 stages exact score (1957470440) via replay-parity |
| `th8_udEL04.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1099156710 | verified | All 6 stages exact score (1099156710) via replay-parity |
| `th8_udfl09.rpy` | Youmu&Yuyuko | Lunatic | 5 | 5 | 654435090 | verified | All 5 stages exact score (654435090) via replay-parity |
| `th8_udfl24.rpy` | Youmu&Yuyuko | Lunatic | 6 | 6 | 1527589800 | verified | All 6 stages exact score (1527589800) via replay-parity |
| `th8_udfl25.rpy` | Youmu&Yuyuko | Lunatic | 6 | 6 | 1714174960 | verified | All 6 stages exact score (1714174960) via replay-parity |
| `th8_udfl26.rpy` | Youmu&Yuyuko | Lunatic | 6 | 6 | 1833386300 | verified | All 6 stages exact score (1833386300) via replay-parity |
| `th8_udg306.rpy` | Reimu&Yukari | Lunatic | 4 | 4 | 640272740 | verified | All 4 stages exact score (640272740) via replay-parity |
| `th8_udHo01.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1582970590 | verified | All 6 stages exact score (1582970590) via replay-parity |
| `th8_udJu03.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 859136900 | verified | All 6 stages exact score (859136900) via replay-parity |
| `th8_udKt15.rpy` | Sakuya&Remilia | Lunatic | 6 | 0 | 4842211580 | desync | Stage 1 desync: expected 178,746,460, got 69,070,710 and game over at 12869 frames; 1.00a replay |
| `th8_udLe01.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1897240240 | verified | All 6 stages exact score (1897240240) via replay-parity |
| `th8_udLn01.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1141500300 | verified | All 6 stages exact score (1141500300) via replay-parity |
| `th8_udLy01.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1568597870 | verified | All 6 stages exact score (1568597870) via replay-parity |
| `th8_udLy13.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1230111610 | verified | All 6 stages exact score (1230111610) via replay-parity |
| `th8_udLy15.rpy` | Reimu | Lunatic | 6 | 6 | 1290253260 | verified | All 6 stages exact score (1290253260) via replay-parity |
| `th8_udLz04.rpy` | Sakuya&Remilia | Lunatic | 6 | 0 | 4842211580 | desync | Stage 1 desync: expected 178,746,460, got 69,070,710 and game over at 12869 frames; byte-identical to th8_udKt15.rpy |
| `th8_udn806.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1053693190 | verified | All 6 stages exact score (1053693190) via replay-parity |
| `th8_udn815.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 950267940 | verified | All 6 stages exact score (950267940) via replay-parity |
| `th8_udn816.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1373307840 | verified | All 6 stages exact score (1373307840) via replay-parity |
| `th8_udn817.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1813067370 | verified | All 6 stages exact score (1813067370) via replay-parity |
| `th8_udn821.rpy` | Remilia | Lunatic | 3 | 3 | 227766930 | verified | All 3 stages exact score (227766930) via replay-parity |
| `th8_udNy05.rpy` | Sakuya&Remilia | Lunatic | 6 | 6 | 5051474460 | verified | All 6 stages exact score (5051474460) via replay-parity |
| `th8_udPh20.rpy` | Youmu&Yuyuko | Lunatic | 6 | 6 | 1608794720 | verified | All 6 stages exact score (1608794720) via replay-parity |
| `th8_udSn12.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1053476680 | verified | All 6 stages exact score (1053476680) via replay-parity |
| `th8_udSn13.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 1173979120 | verified | All 6 stages exact score (1173979120) via replay-parity |
| `th8_udTn11.rpy` | Reimu&Yukari | Lunatic | 5 | 5 | 488241140 | verified | All 5 stages exact score (488241140) via replay-parity |
| `th8_udTn22.rpy` | Reimu&Yukari | Lunatic | 5 | 5 | 460425010 | verified | All 5 stages exact score (460425010) via replay-parity |
| `th8_udVT06.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 2030200350 | verified | All 6 stages exact score (2030200350) via replay-parity |
| `th8_udWg03.rpy` | Reimu&Yukari | Lunatic | 6 | 6 | 3354236990 | verified | All 6 stages exact score (3354236990) via replay-parity |
| `th8_udWg04.rpy` | Marisa&Alice | Lunatic | 6 | 6 | 2014733740 | verified | All 6 stages exact score (2014733740) via replay-parity |
<!-- VERIFICATION-LEDGER:END -->
