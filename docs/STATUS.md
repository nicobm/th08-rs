# Status

## What works

- The whole game: all stages including Extra, all 12 shot types, bombs and Last Spells, spell cards and spell
  practice, dialogue, the night clock, menus and options, key config, replays (record and play), `score.dat`,
  result screen, endings and staff roll, the music room, BGM (WAV from `thbgm.dat` or MIDI) and sound effects.
- Game logic is bit-exact with the original 1.00d: every recorded session (golden, fullrun_noclip, demos) and the
  third-party replay sets (ref500 490/490, ref_b2 498/498) produce identical per-frame traces, RNG calls included.
- Drawing is visually identical; every remaining draw-log difference is in an accepted class
  ([parity/README.md](parity/README.md)).
- Platform: native 64-bit Linux (Wayland, with Vulkan/OpenGL through `wgpu`), built locally from source with
  `cargo build --release`, with a headless `verify` / rootless `~/.local` `install` CLI and direct game launch;
  player guide in [PLAYING.md](PLAYING.md).
- Input: keyboard and pure-Rust Linux gamepads (`/dev/input/js*`).
- In-game `F1` port menu (`SceneRenderer`); English is the only bundled UI text table.
- Translated game text: original Japanese plus local presentation packs selected with `game_text`
  ([arch/I18N.md](arch/I18N.md)).
- Optional repacked game data (`.pak`, Vorbis BGM) for smaller local packages
  ([arch/ASSETS_FORMAT.md](arch/ASSETS_FORMAT.md)).
- The idiomatic rewrite is done up to and including the module pass: one cloneable `World`, drawing as a command
  list, a core module with no window, audio or file system access ([ARCHITECTURE.md](ARCHITECTURE.md)).

## Known differences from the original

- Dialogue and spell-card text uses a system Japanese font: the original's GDI MS Gothic pixels cannot be
  reproduced (a `SPEC-GAP` in `src/render/text.rs`; the only other one, `src/core/enemy.rs`, is a spec wording
  question; every session and replay matches).
- Draw-log-only differences that are invisible on screen and accepted ([PARITY_POLICY.md](PARITY_POLICY.md)):
  sub-pixel float rounding of orbit stars, particles and glyph snapping; the frame on which a loader finishes; the
  host FPS digits; the HUD repaints the whole side panel instead of only the changed rows.
- Port-only additions (CLI/installer, port settings, port menu, presentation packs) are not part of the original.

## Next

- Optional renderer rewrite (the last step of the rewrite plan), checked by image comparison.
