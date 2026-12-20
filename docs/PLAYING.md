# Playing th08

The port contains no game data. You need your own copy of 東方永夜抄 ～ Imperishable Night; the port reads its data
files and nothing else.

## Install

Build the Linux x86-64 binary from source with Cargo (see [How to build](../README.md#how-to-build)), then run the
rootless user installer:

```bash
./target/release/th08 verify "/path/to/TH08_folder_or_archive.zip"
./target/release/th08 install "/path/to/TH08_folder_or_archive.zip"
```

This installs the binary to `~/.local/bin/th08` (or `$XDG_BIN_HOME/th08`), the game archives to
`~/.local/share/th08-rs/` (or `$XDG_DATA_HOME/th08-rs/`), and the icon and `.desktop` entry under
`~/.local/share/`.

## Game files

From your Imperishable Night folder take:

- `th08.dat`: the game itself (required);
- `thbgm.dat`: the music.

If you have repacked files (`th08.pak`, `thbgm.pak`, see [arch/ASSETS_FORMAT.md](arch/ASSETS_FORMAT.md)), they work
in place of the `.dat` files. File names are matched in any letter case.

## Where to put them

There is no GUI launcher or folder picker. `th08` launches directly and resolves assets in this order:

1. `--assets <DIR>` (or a positional `.zip`, which installs once into XDG user data and launches)
2. `TH08_ASSETS_DIR`
3. `TH08_DIR`, `--game-dir`, or a positional game folder
4. Installed `$XDG_DATA_HOME/th08-rs` (default `~/.local/share/th08-rs`)
5. Bundled `<exe dir>/game`
6. `port.cfg` `game_dir`
7. Current working directory

## Saves, replays and settings

| | Linux |
|---|---|
| `port.cfg` (port settings) | `~/.config/th08/` (`$XDG_CONFIG_HOME/th08/`) |
| `score.dat`, `th08.cfg` | same folder |
| replays (`replay/`) | `~/.config/th08/replay/` |
| presentation packs (`packs/`) | `~/.config/th08/packs/` |

- The `save_dir` setting (`th08 --help`) moves `score.dat`, `th08.cfg` and the replays elsewhere.
- With any cheat setting on, `score.dat` and replays are not written (the port menu displays a note).

## Game text

The game text is the original Japanese by default. To use another language, put a local presentation pack in
`~/.config/th08/packs/` or `<game folder>/packs/` (a folder or a `.zip` file) and select its language in
**Game text language** (or leave it at "Same as the screens"). Packs are discovered from those folders; there is
no download, install or update workflow.

English is the only bundled UI text table; the Japanese and Russian UI tables are not shipped.

## Updates

The port has no update check, update feed, or update setting, and it does not access the network.

## Controls

- Keyboard: as in the original. Arrow keys move, `Z` shoots, `X` bombs, `Shift` focuses, `Esc` pauses. `F1` opens
  the port menu.
- Gamepads work on Linux (Xbox layout): Left Stick / D-Pad moves, `A` shoots, `B` bombs, `RB` focuses, `X` skips
  dialogue, `Start` pauses, and `Select` opens the port menu.

## Legal

This is an unofficial fan project, not affiliated with Team Shanghai Alice. It contains no game data; play it only
with a copy of Touhou 8 you own. Presentation packs may contain translations by Touhou Patch Center and its
contributors (CC BY-SA 4.0).
