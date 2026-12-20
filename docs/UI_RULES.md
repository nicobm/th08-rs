# In-game Scene UI

Sizes are mock-up points: 1 pt = 1 px at 1920×1080 (`portmenu::layout`).

The port menu builds Scene commands and hit regions in `src/platform/portmenu/scene_card.rs` and its
`settings` module. `MenuModel` handles focus, navigation, settings changes and confirmations. `SceneRenderer`
draws the commands on the game's GPU device.

**Grid.** A page has one label column and one value column. Label column = the widest unbreakable label piece + 24,
at least 440 pt on wide panes (42 % of the content under 720 pt), at most 50 %; a label longer than that wraps between words. Values start at the value
column; sliders fill it.

**Row heights.** Base row height 70 pt; a row grows with wrapped content, in steps of its own content height.

**Choices.** Words sit side by side while they fit the value column. When they do not, the row is a ◀ value ▶ stepper;
choices never wrap. Selected word white, others dim, no box.

**Sliders.** Keys and pointer: ◀ track ▶ value.

**Narrow panes.** A row stacks its control under the label when a label piece is wider than the label column, or
when the stepper with its widest word does not fit. A word is never broken inside; Japanese breaks only between BudouX
phrases, with kinsoku (`src/ui/wrap.rs`).

**Bars.** Tabs share the available width. Hints and the device line wrap where space permits.

**Lists scroll.** Key focus reveals its row. The paging marks also scroll the list. Rows fade at the list edge, and hit regions stay inside the viewport.

**Focus.** Exactly one focus bar, only after key or pad input. Pointer hover lights a row while it is there. The first key after pointer input shows the bar and moves nothing.

**Help line** follows the focused row (keys or hovered row). **Hint line:** the active device only: keycaps on keyboard, discs on pad.

**Danger actions** are text only, end in "…" and ask in place. A settings row: a second press confirms, anything else
cancels. The pause card (`ConfirmBlock`): question, note, then the safe answer, which holds the focus, and the action.

**Pause card.** Text ring only, no glow. Heading caption flush left with team name. Retry and Quit
exist only when the game's own pause path can take them. 16:9: right pillar; a short pillar drops help and device, then
the hints, last the notes (rows and the question always stay). 4:3: on the playfield, ending above the player; the device line goes first, then hints, then notes.

| Input | Does |
|---|---|
| ↑ ↓ / d-pad | move the row (up from the first row: tab bar) |
| ← → | change the value (on the tab bar: tab) |
| Z, Enter, Space / A | activate |
| X, Backspace / B | back |
| Q E, PgUp PgDn / LB RB | previous, next tab, wrapping |
| Wheel | scroll the list under the pointer |
| Click | activate the clicked row, choice, stepper, or tab |
| Drag | sideways on a slider track (past 8 pt) sets it |

Run `portmenushot` to render the in-game port menu over a game frame to a PNG. Scene tests in
`src/platform/portmenu/scene_card/check/tests.rs` exercise pointer and key input, tabs, scroll, and GPU
resource reuse. The former `uishots`, `launchershot`, and Android `menu_check` harnesses have been removed.
