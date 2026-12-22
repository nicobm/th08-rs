# Playing th08

The port contains no game data. You need your own copy of 東方永夜抄　～ Imperishable Night. The port reads its data
files and nothing else.

## Install

Build the Linux x86-64 binary from source with Cargo (see [How to build](../README.md#how-to-build)), then run the
rootless user installer:

```bash
./target/release/th08 verify "/path/to/TH08_folder_or_archive.zip"
./target/release/th08 install "/path/to/TH08_folder_or_archive.zip"
```

Check the installed build with `th08 --version`; it prints `th08 v<version> (commit <short-hash>)`, the Cargo
package version and embedded short git commit (with `-dirty` for locally modified tracked sources).

This installs the binary to `~/.local/bin/th08` (or `$XDG_BIN_HOME/th08`), the game archives and saves to
`~/.local/share/th08-rs/` (or `$XDG_DATA_HOME/th08-rs/`), and the icon and `.desktop` entry under
`~/.local/share/`. Existing `th08.cfg` / `score.dat` files in the source folder are copied only when the installed
copy does not exist yet.

## Game files

From your *東方永夜抄　～ Imperishable Night.* folder take:

- `th08.dat`: the game itself (required);
- `thbgm.dat`: the music.

File names are matched in any letter case. Place `th08.cfg` and `score.dat` next to the archives if you want to
keep existing settings/scores.

## Where to put them

There is no GUI launcher or folder picker. `th08` launches directly and resolves assets in this order:

1. `--assets <DIR>`
2. `TH08_ASSETS_DIR`
3. Installed `$XDG_DATA_HOME/th08-rs` (default `~/.local/share/th08-rs`)
4. Current working directory

## Saves, replays and settings

Like `th06-rs` and `th07-rs`, saves live in the game data directory (the resolved assets folder; for an installed
game that is `~/.local/share/th08-rs/` or `$XDG_DATA_HOME/th08-rs/`):

- `th08.cfg` — game configuration, edited in the original in-game Options menu;
- `score.dat` — scores, spell-card history and unlocks;
- `backup/` — rotated `score.dat` backups (`score_1.YYMMDD.bak` … `score_5.YYMMDD.bak`);
- `replay/` — recorded replays (`th08_XX.rpy`);
- `th08.log` / `last_error.txt` — diagnostic log and crash report.

There is no `port.cfg`, no custom port settings menu and no port-specific key-remap configuration file. Developer
switches are environment-only (`TH08_NO_AUDIO`, `TH08_NO_GAMEPAD`, `TH08_FONT`, `TH08_SOUNDFONT` for runtime;
`TH08_SHOT`, `TH08_INPUT`, `TH08_STAGE`, etc. for automated headless testing) and do not add player-facing menus.
`TH08_HEADLESS=1` (hidden Wayland window, no fullscreen) and `TH08_FAST_FRAMES=1` (no 60 Hz pacing, no swapchain
present except the offscreen `TH08_SHOT` capture) are **only** for the automatic `verify_gameplay` tests that back
the Verification Ledger. For normal play, manual debugging, playtests or any interactive session, do not set
them: launch with the normal visible Wayland/fullscreen window. `TH08_PERSIST=1` is likewise test-only and only
used inside temporary save sandboxes created by `verify_gameplay`. Cheat
switches (`TH08_INVULN`, `TH08_UNLOCK`, `TH08_ENEMY_DMG`, `TH08_BOMB`, `TH08_CLRD`, `TH08_SCREEN_FX`) and tool
runs (`TH08_SHOT`, `TH08_INPUT`, `TH08_DRAWLOG`, `TH08_HEADLESS`, `TH08_FAST_FRAMES`) suppress writing `score.dat`
and replays unless the sandbox-only `TH08_PERSIST=1` override is set.

## Updates

The port has no update check, update feed, or update setting, and it does not access the network.

## Controls

Both WASD + JKLI and the classic Touhou bindings are active simultaneously:

| Action | Primary (WASD + JKLI) | Classic Alternatives |
| :--- | :--- | :--- |
| Move | `W` / `A` / `S` / `D` | Arrow keys, Numpad `8`/`2`/`4`/`6` |
| Shoot / Confirm | `J` | `Z` |
| Bomb / Cancel | `K` | `X` |
| Focus (slow movement) | `L` | `Left Shift` / `Right Shift` |
| Fast-forward dialogue (Skip) | `I` | `Left Ctrl` / `Right Ctrl` |
| Pause (in-game) | `Esc` | — |
| Fullscreen toggle | `F11` | `Alt+Enter` |
| Screenshot (`snapshot/thNNN.bmp`) | `Home` / `P` | — |

- Gamepads work on Linux (Xbox layout): Left Stick / D-Pad moves, `A` shoots, `B` bombs, `RB` focuses, `X` skips
  dialogue, and `Start` pauses.
- In Options, selecting `Window` under `Mode` switches the live window to windowed 1024×768 immediately (and
  `FullScreen` back to borderless fullscreen); leaving Options after changing the mode still performs the original
  restart.

## Legal

This is an unofficial fan project, not affiliated with Team Shanghai Alice. It contains no game data; play it only
with a copy of *東方永夜抄　～ Imperishable Night.* you own.
