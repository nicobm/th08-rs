# Playing th08

The port contains no game data. You need your own copy of 東方永夜抄 ~ Imperishable Night; the port reads its data
files and nothing else.

## Downloads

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
| downloaded translations (`packs/`) | `~/.config/th08/packs/` |

- The `save_dir` setting (`th08 --help`) moves `score.dat`, `th08.cfg` and the replays elsewhere.
- With any cheat setting on, `score.dat` and replays are not written (the launcher says so).

## Translations

The game text is the original Japanese by default. To get another language, open the **Translations** panel in the
launcher's Language section and download one: the port fetches the translation from Touhou Patch Center
(thpatch.net) and builds the pack on your device from your own game data, so the game folder must be set first.
Then pick it in **Game text language** (or leave it at "Same as the screens"). Installed packs can be updated and
removed in the same panel.

The launcher and the in-game port menu themselves come in Japanese, English and Russian (**Language** setting).

## Updates

The port does not check for updates or install updates in current builds. The launcher still saves the
**Check for updates** setting (`update_check` in `port.cfg`) for a future release channel, but no release feed is
enabled, so no update request is made. Only translation downloads (and the launcher's translation panel) contact the
network.

## Controls

- Keyboard: as in the original. Arrow keys move, `Z` shoots, `X` bombs, `Shift` focuses, `Esc` pauses. `F1` opens
  the port menu.
- Gamepads work on Linux; the pad's Select button opens the port menu.

## Legal

This is an unofficial fan project, not affiliated with Team Shanghai Alice. It contains no game data; play it only
with a copy of Touhou 8 you own. Translations are by Touhou Patch Center and its contributors (CC BY-SA 4.0).
