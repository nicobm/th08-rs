# Status

## What works

- The whole game: all stages including Extra, all 12 shot types, bombs and Last Spells, spell cards and spell
  practice, dialogue, the night clock, menus and options, key config, replays (record and play), `score.dat`,
  result screen, endings and staff roll, the music room, BGM (WAV from `thbgm.dat` or MIDI) and sound effects.
- Game logic is bit-exact with the original 1.00d: every recorded session (golden, fullrun_noclip, demos) and the
  third-party replay sets (ref500 490/490, ref_b2 498/498) produce identical per-frame traces, RNG calls included.
- Drawing is visually identical; every remaining draw-log difference is in an accepted class
  ([parity/README.md](parity/README.md)).
- Platform: native 64-bit Linux (Wayland only, with Vulkan through `wgpu` and OpenGL/Zink fallback), built locally from source with
  `cargo build --release`, with a headless `verify` / rootless `~/.local` `install` CLI and direct game launch;
  player guide in [PLAYING.md](PLAYING.md).
- Input: fixed WASD+JKLI/classic keyboard mapping and pure-Rust Linux gamepads (`/dev/input/js*`, Xbox layout);
  pointer/tablet devices that expose a legacy `js` node are ignored.
- The idiomatic rewrite is done up to and including the module pass: one cloneable `World`, drawing as a command
  list, a core module with no window, audio or file system access ([ARCHITECTURE.md](ARCHITECTURE.md)).

## Known differences from the original

- Dialogue and spell-card text uses free/open-source Linux CJK fonts (Noto Sans CJK, Droid Sans Fallback/Japanese,
  WenQuanYi Micro Hei, IPA Gothic, VL Gothic, Takao, or M PLUS via `ab_glyph`): the original's GDI MS Gothic pixels
  cannot be reproduced (a `SPEC-GAP` in `src/textsurface.rs`; the other two, `src/enemyscript.rs` native 27 and
  `src/enemy.rs`, are spec wording questions; every session and replay matches). No proprietary Microsoft font is
  required; `TH08_FONT` can point at another free CJK font if none of the packaged search paths exists.
- Draw-log-only differences that are invisible on screen and accepted ([PARITY_POLICY.md](PARITY_POLICY.md)):
  sub-pixel float rounding of orbit stars, particles and glyph snapping; the frame on which a loader finishes; the
  host FPS digits; the HUD repaints the whole side panel instead of only the changed rows.
- Port-only additions are limited to the minimal `--assets` / `install` / `verify` CLI, rootless XDG install and
  environment-only developer/test switches. The custom port menu, overlays, settings UI, key-remap CLI, settings
  file, repacked game-data formats and translation/presentation-pack system have been removed; saves live in the
  game data directory like th06-rs/th07-rs.