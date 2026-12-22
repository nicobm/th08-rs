# Cirno-Labs module layout

The game implementation is being reorganized to follow the compilation units of the external
[Cirno-Labs/th08](https://github.com/Cirno-Labs/th08) matching decompilation. The crate-root `src/` mirrors Cirno-Labs
`src/*.cpp` (excluding the hook-only `src/dll/dllmain.cpp`): `src/app.rs`, `src/archive.rs`, `src/ascii.rs`, … in the
same order as declared in `src/lib.rs`.

Migration rules:

- Reuse the existing Rust implementation; do not rewrite behavior from scratch.
- Move one unit at a time into `src/<unit>.rs`; keep the legacy module path working as a re-export until all
  callers are updated and parity tests pass.
- Function names in migrated units follow the Cirno-Labs C++ names in Rust snake_case (`GetRandomU16` →
  `get_random_u16`); type/struct names keep the reference spelling (`Rng`, `MainMenu`, `SpriteEngine`).
- Keep `cargo test`, `cargo clippy --all-targets -- -D warnings`, the release build and both ledgers passing after
  every migrated unit.
- The translation ledger snapshot (`tools/port-ledger/cxx-authored.csv`) still uses the earlier N0zoM1z0 inventory;
  its rows will be re-derived from Cirno-Labs once the unit migration is ready.

| # | Cirno-Labs unit | Current Rust implementation | Status |
| ---: | :--- | :--- | :--- |
| 1 | `app.cpp` | `core::game` (`Ctx` frame driver); `crashlog` | facade |
| 2 | `archive.cpp` | `src/archive.rs`; LZSS split pending | **migrated** |
| 3 | `ascii.cpp` | `src/ascii.rs`, `core::emit::ascii` | **migrated** |
| 4 | `bomb.cpp` | `src/bomb.rs`; per-character split pending | **migrated** |
| 5 | `bomb_alice.cpp` | inside `src/bomb.rs` | pending split |
| 6 | `bomb_marisa.cpp` | inside `src/bomb.rs` | pending split |
| 7 | `bomb_remilia.cpp` | inside `src/bomb.rs` | pending split |
| 8 | `bomb_sakuya.cpp` | inside `src/bomb.rs` | pending split |
| 9 | `bomb_youmu.cpp` | inside `src/bomb.rs` | pending split |
| 10 | `bomb_yukari.cpp` | inside `src/bomb.rs` | pending split |
| 11 | `bomb_yuyuko.cpp` | inside `src/bomb.rs` | pending split |
| 12 | `bullet.cpp` | `src/bullet.rs`, `core::emit::bullet` | **migrated** |
| 13 | `chain.cpp` | `src/chain.rs`, `core::task` | **migrated** |
| 14 | `dsutil.cpp` | `src/dsutil.rs`, `audio::bgm` | **migrated** |
| 15 | `effect.cpp` | `src/effect.rs`, `core::emit::effect` | **migrated** |
| 16 | `ending.cpp` | `src/ending.rs`, `formats::end`, `core::emit::ending` | **migrated** |
| 17 | `enemy.cpp` | `src/enemy.rs`, `core::emit::enemy` | **migrated** |
| 18 | `enemyscript.cpp` | `src/enemyscript.rs` + `src/enemyscript/`, `formats::ecl` | **migrated** (split pending) |
| 19 | `enemyscriptpattern.cpp` | inside `src/enemyscript/` | pending split |
| 20 | `file.cpp` | `core::host`, `formats::reader` | replacement facade |
| 21 | `filemodes.cpp` | data-only original unit | no runtime code |
| 22 | `gamemanager.cpp` | `src/gamemanager.rs`, `core::game` | **migrated** |
| 23 | `gui.cpp` | `src/gui.rs` (HUD); `core::msg` merge pending, `core::emit::hud` | **migrated** (split pending) |
| 24 | `item.cpp` | `src/item.rs`, `core::emit::stage` | **migrated** |
| 25 | `log.cpp` | `crashlog` | facade |
| 26 | `lzss.cpp` | inside `src/archive.rs` | facade, split pending |
| 27 | `mainmenu.cpp` | `src/mainmenu.rs`, `core::menulist`, `core::emit::menu`/`menulist` | **migrated** |
| 28 | `midi.cpp` | `src/midi.rs`, `formats::midi` | **migrated** (split pending) |
| 29 | `mididevice.cpp` | inside `src/midi.rs` | replacement facade |
| 30 | `mmtimer.cpp` | inside `src/midi.rs` | replacement facade |
| 31 | `musicscreen.cpp` | `src/musicscreen.rs`, `formats::musiccmt`, `core::emit::musicroom` | **migrated** |
| 32 | `player.cpp` | `src/player.rs`, `core::emit::player` | **migrated** |
| 33 | `playershot.cpp` | `src/playershot.rs` | **migrated** |
| 34 | `practicebgm.cpp` | inside `src/gamemanager.rs` | pending split |
| 35 | `replay.cpp` | `src/replay.rs`, `formats::replay` | **migrated** |
| 36 | `resultscreen.cpp` | `src/resultscreen.rs`, `core::emit::result` | **migrated** |
| 37 | `rng.cpp` | `src/rng.rs` | **migrated** |
| 38 | `scoredat.cpp` | `formats::scoredat`, `core::scoredat` | facade, split pending |
| 39 | `screeneffect.cpp` | shared in `src/effect.rs` | split pending |
| 40 | `sound.cpp` | `src/sound.rs`, `audio::audio`, `audio::bgm` | **migrated** |
| 41 | `spellcard.cpp` | `src/spellcard.rs`, `core::emit::gui` | **migrated** |
| 42 | `spritedraw.cpp` | `src/spritedraw.rs`, `render::gfx` | **migrated** |
| 43 | `spriteengine.cpp` | `src/spriteengine.rs`, `src/spritedraw.rs` | **migrated** |
| 44 | `stage.cpp` | `src/stage.rs`, `core::camera`, `formats::stdfile`, `core::emit::stage` | **migrated** |
| 45 | `textsurface.cpp` | `render::text`, `out::text` | replacement facade |
| 46 | `unsorted.cpp` | `src/unsorted.rs`; `core::config`, `core::host`, `settings` split pending | **migrated** (split pending) |
| 47 | `unsorted18d7f68.cpp` | data-only original unit | no runtime code |
| 48 | `unsorted43efef.cpp` | `render::gfx` | replacement facade |
| 49 | `unsorted4418c0.cpp` | `platform::app`, `platform` | replacement facade |
| 50 | `unsorted445453.cpp` | `src/unsorted445453.rs`; `core::game`, `core::config`, `settings` split pending | **migrated** (split pending) |
| 51 | `utils.cpp` | `core::types`, `core::fmath` | facade |
