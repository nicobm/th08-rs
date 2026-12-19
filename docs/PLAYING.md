# Playing th08

The port contains no game data. You need your own copy of 東方永夜抄 ~ Imperishable Night; the port reads its data
files and nothing else.

## Install

This fork does not publish packaged builds or installers. Build the Linux x86-64 binary from source with Cargo; see
[How to build](../README.md#how-to-build).

## Game files

From your Imperishable Night folder take:

- `th08.dat`: the game itself (required);
- `thbgm.dat`: the music.

If you have repacked files (`th08.pak`, `thbgm.pak`, see [arch/ASSETS_FORMAT.md](arch/ASSETS_FORMAT.md)), they work
in place of the `.dat` files. File names are matched in any letter case.

## Where to put them

Nothing to copy. On the first start the launcher asks for the game folder: pick the folder that contains `th08.dat`
(the **Browse…** button in the launcher's game folder row changes it later). The choice is saved in `port.cfg`.
`th08 "<game folder>"` on the command line or the `TH08_DIR` environment variable work too.

## Saves, replays and settings

| | Linux |
|---|---|
| `port.cfg` (launcher settings) | `~/.config/th08/` (`$XDG_CONFIG_HOME/th08/`) |
| `score.dat`, `th08.cfg` | same folder |
| replays (`replay/`) | `~/.config/th08/replay/` |
| presentation packs (`packs/`) | `~/.config/th08/packs/` |

- The `save_dir` setting (`th08 --help`) moves `score.dat`, `th08.cfg` and the replays elsewhere.
- With any cheat setting on, `score.dat` and replays are not written (the launcher says so).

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
- Gamepads work on Linux; the pad's Select button opens the port menu.

## Legal

This is an unofficial fan project, not affiliated with Team Shanghai Alice. It contains no game data; play it only
with a copy of Touhou 8 you own. Presentation packs may contain translations by Touhou Patch Center and its
contributors (CC BY-SA 4.0).
