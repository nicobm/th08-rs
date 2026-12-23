# Cirno-Labs module layout

The game implementation follows the compilation units of the external
[Cirno-Labs/th08](https://github.com/Cirno-Labs/th08) matching decompilation. The crate-root `src/` mirrors Cirno-Labs
`src/*.cpp` (excluding the hook-only `src/dll/dllmain.cpp`): `src/app.rs`, `src/archive.rs`, `src/ascii.rs`, … in the
same order as declared in `src/lib.rs`.

Migration rules:

- Reuse the existing Rust implementation; do not rewrite behavior from scratch.
- Keep each unit at `src/<unit>.rs`; do not keep legacy module-path aliases after migrating its callers.
- Function names in migrated units follow the Cirno-Labs C++ names in Rust snake_case (`GetRandomU16` →
  `get_random_u16`); type/struct names keep the reference spelling (`Rng`, `MainMenu`, `SpriteEngine`, `Sprite`,
  `AnmLoaded`, `SpriteData`, `AnmSprite`, `AsciiText`, `MusicScreen`, `EnemyScripts`, `EffectManager`, `SpellCard`,
  `App`, `ReplayManager`, `DatArchive`, `MidiPlayer`).
- Keep `cargo test`, `cargo clippy --all-targets -- -D warnings`, the release build and both ledgers passing after
  every migrated unit.
- The translation ledger snapshot (`tools/port-ledger/cxx-authored.csv`) is derived from
  `Cirno-Labs/th08`: `config/symbols.csv` plus the 51 `src/*.cpp` unit boundaries.

| # | Cirno-Labs unit | Current Rust implementation | Status |
| ---: | :--- | :--- | :--- |
| 1 | `app.cpp` | `src/app.rs` (`Ctx` frame driver), `src/crashlog.rs`, `src/core/world.rs` | **migrated** |
| 2 | `archive.cpp` | `src/archive.rs`, `src/file.rs` | **migrated** |
| 3 | `ascii.cpp` | `src/ascii.rs`, `src/core/emit/ascii.rs` | **migrated** |
| 4 | `bomb.cpp` | `src/bomb.rs` | **migrated** |
| 5 | `bomb_alice.cpp` | `src/bomb_alice.rs` | **migrated** |
| 6 | `bomb_marisa.cpp` | `src/bomb_marisa.rs` | **migrated** |
| 7 | `bomb_remilia.cpp` | `src/bomb_remilia.rs` | **migrated** |
| 8 | `bomb_sakuya.cpp` | `src/bomb_sakuya.rs` | **migrated** |
| 9 | `bomb_youmu.cpp` | `src/bomb_youmu.rs` | **migrated** |
| 10 | `bomb_yukari.cpp` | `src/bomb_yukari.rs` | **migrated** |
| 11 | `bomb_yuyuko.cpp` | `src/bomb_yuyuko.rs` | **migrated** |
| 12 | `bullet.cpp` | `src/bullet.rs`, `src/core/emit/bullet.rs` | **migrated** |
| 13 | `chain.cpp` | `src/chain.rs`, `src/chain/task.rs` | **migrated** |
| 14 | `dsutil.cpp` | `src/dsutil.rs` (mixer + BGM streamer) | **migrated** |
| 15 | `effect.cpp` | `src/effect.rs`, `src/core/emit/effect.rs` | **migrated** |
| 16 | `ending.cpp` | `src/ending.rs`, `src/core/emit/ending.rs` | **migrated** |
| 17 | `enemy.cpp` | `src/enemy.rs`, `src/core/emit/enemy.rs` | **migrated** |
| 18 | `enemyscript.cpp` | `src/enemyscript.rs` + `src/enemyscript/`, `src/enemyscriptpattern.rs`, `src/enemy.rs`, `src/bullet.rs` | **migrated** |
| 19 | `enemyscriptpattern.cpp` | `src/enemyscriptpattern.rs` + `src/enemyscriptpattern/`, `src/enemyscript.rs`, `src/bullet.rs` | **migrated** |
| 20 | `file.cpp` | `src/file.rs` (parser cursor + Host replacement), `src/core/host.rs`, `src/platform.rs`, `src/archive.rs` | **migrated** |
| 21 | `filemodes.cpp` | data-only original unit | no runtime code |
| 22 | `gamemanager.cpp` | `src/gamemanager.rs`, `src/app.rs`, `src/scoredat.rs` | **migrated** |
| 23 | `gui.cpp` | `src/gui.rs`, `src/gui/msg.rs`, `src/core/emit/hud.rs` | **migrated** |
| 24 | `item.cpp` | `src/item.rs`, `src/core/emit/stage.rs` | **migrated** |
| 25 | `log.cpp` | `src/log.rs` facade → `src/crashlog.rs` | facade |
| 26 | `lzss.cpp` | `src/lzss.rs` | **migrated** |
| 27 | `mainmenu.cpp` | `src/mainmenu.rs`, `src/mainmenu/menulist.rs`, `src/core/emit/menu.rs`, `src/core/emit/menulist.rs` | **migrated** |
| 28 | `midi.cpp` | `src/midi.rs`, `src/dsutil.rs` | **migrated** |
| 29 | `mididevice.cpp` | `src/mididevice.rs` facade → `src/midi.rs` | replacement facade |
| 30 | `mmtimer.cpp` | `src/mmtimer.rs` facade → `src/midi.rs` | replacement facade |
| 31 | `musicscreen.cpp` | `src/musicscreen.rs`, `src/core/emit/musicroom.rs` | **migrated** |
| 32 | `player.cpp` | `src/player.rs`, `src/core/emit/player.rs` | **migrated** |
| 33 | `playershot.cpp` | `src/playershot.rs` | **migrated** |
| 34 | `practicebgm.cpp` | `src/practicebgm.rs`, `src/gamemanager.rs` | **migrated** |
| 35 | `replay.cpp` | `src/replay.rs`, `src/lzss.rs` | **migrated** |
| 36 | `resultscreen.cpp` | `src/resultscreen.rs`, `src/scoredat.rs`, `src/core/emit/result.rs`, `src/mainmenu/menulist.rs` | **migrated** |
| 37 | `rng.cpp` | `src/rng.rs` | **migrated** |
| 38 | `scoredat.cpp` | `src/scoredat.rs`, `src/file.rs`, `src/lzss.rs`, `src/archive.rs`, `src/resultscreen.rs` | **migrated** |
| 39 | `screeneffect.cpp` | `src/screeneffect.rs`, `src/effect.rs`, `src/core/emit/effect.rs` | **migrated** |
| 40 | `sound.cpp` | `src/sound.rs`, `src/dsutil.rs`, `src/midi.rs` | **migrated** |
| 41 | `spellcard.cpp` | `src/spellcard.rs`, `src/core/emit/gui.rs`, `src/enemyscriptpattern/ops_spell.rs`, `src/enemy.rs`, `src/enemyscript.rs` | **migrated** |
| 42 | `spritedraw.cpp` | `src/spritedraw.rs`, `src/render/gfx.rs`, `src/core/emit/anm.rs`, `src/out/drawlist.rs` | **migrated** |
| 43 | `spriteengine.cpp` | `src/spriteengine.rs`, `src/spritedraw.rs` | **migrated** |
| 44 | `stage.cpp` | `src/stage.rs` (stage + camera), `src/core/emit/stage.rs` | **migrated** |
| 45 | `textsurface.cpp` | `src/textsurface.rs`, `src/out/builtin.rs` | **migrated** |
| 46 | `unsorted.cpp` | `src/unsorted.rs`, `src/joystick.rs`, `src/platform.rs`, `src/platform/padmap.rs`, `src/platform/keymap.rs`, `src/archive.rs`, `src/sources.rs`, `src/core/host.rs` | **migrated** |
| 47 | `unsorted18d7f68.cpp` | data-only original unit | no runtime code |
| 48 | `unsorted43efef.cpp` | `src/unsorted43efef.rs` facade → `src/render/gfx.rs`, `src/textsurface.rs`, `src/out/builtin.rs` | replacement facade |
| 49 | `unsorted4418c0.cpp` | `src/unsorted4418c0.rs`, `src/platform.rs`, `src/render/gfx.rs`, `src/pacer.rs`, `src/single_instance.rs` | **migrated** |
| 50 | `unsorted445453.cpp` | `src/unsorted445453.rs`, `src/app.rs`, `src/core/config.rs`, `src/unsorted.rs`, `src/platform.rs` | **migrated** |
| 51 | `utils.cpp` | `src/utils.rs` facade → `src/core/types.rs`, `src/core/fmath.rs` | facade |
