# Search command mode

Typing `>` at the start of the search field switches it from library search to a command list. The list is not a search: it offers the commands the current context can run, destinations under **Go to** (Everything, every Space, Trash), and every Settings section except General. Typing after the `>` filters the rows fuzzily, **↑**/**↓** move the highlight with wraparound, **Enter** or a row click runs the highlighted row, and Escape, or Backspace with the caret before the first filter letter, leaves command mode. The query typed before the `>` is still there when the mode ends. Status: **driven** on 2026-12-21 on Windows 11 (empty and filtered lists, a Go to row by Enter, a Settings row by `choose`, and a Commands row by its named control), and the list rows including `go:trash` redriven on 2026-12-23 on Windows 11. Redriven end to end on 2026-12-24 on the Linux instabox: the leading `>` command list, Enter activation of a Space row, Settings-row activation through `choose` and a named control, and returning with Back.

## Sub-features

- `command-mode-open` a `>` at the start of the field shows the command list, grouped under Commands, Go to and Settings.
- `command-mode-filter` the letters after `>` rank rows by close matches first, then scattered letters; no match shows “No command matches”.
- `command-mode-run` Enter runs the highlighted row and a row click runs that row. A destination clears any library search; a command runs through the same dispatch as its shortcut.
- `command-mode-leave` Escape leaves the mode, blurring the field when there was no earlier query; Backspace at the start leaves it without blurring.
- `command-mode-context` rows depend on context: Back and Forward need history, Add files and the card-size commands need a grid that answers them, and commands answered by a focused card or an open item never appear while the field has focus.

## How to get to it (user POV)

- Focus **Search your library** and type **>** first. The field shows the `>` as a separate mark, the prompt becomes `Type a command…`, and the hint reads `↑↓ Enter esc`. Type part of a name, move with **↑**/**↓**, and press **Enter** or choose a row.

## Driving it through the app

Preconditions: seeded library. Use `$I command search` first and read `state` until `focus` is `{textbox, Search your library}`.

- **Open.** `$I command type 'text=>'` enters the leading `>`. `state.focus` stays on the search field, `state.menu` is `Commands` with row ids such as `openSettings`, `go:everything`, `space:<spaceId>`, `go:trash` and `settings:appearance`, and `state.controls` carries the same rows as `command-openSettings`, `command-go:everything`, `command-space:<spaceId>`, `command-go:trash` and `command-settings:appearance`. Their state labels are the full phrases (`Go to Space: Kyoto`, `Open Settings: Appearance`) even when the visible row label is shorter. `$I snap <name>`.
- **Filter and run by keys.** Type the filter without another `>`: the mark owns it, so after the step above `$I command type text=kyo` filters to the Kyoto destination. `$I command press key=Enter` runs the highlighted row; `state.route` is `/space/seed-smart-kyoto`. `$I snap <name>`.
- **Choose a row as a menu item.** With the command list open, `$I command choose id=settings:appearance` runs the Settings destination; `state.route` ends `?settings=appearance` and `dialogs` includes `Settings`. The `choose` id has no `command-` prefix; the clickable control id does.
- **Click a command row.** Filter to `sett`; `state.controls` includes `command-openSettings` beside the `command-settings:*` destinations. `$I command click control=command-openSettings` opens the sheet on General: `state.route` ends `?settings=general` and `dialogs` includes `Settings`. `$I command back` closes it.

## Gotchas

- `type` inserts at the caret. Once command mode is open the field's value is only the filter, because the `>` is drawn separately; a second `>` becomes filter text.
- Escape in command mode does not clear an earlier search query. Escape again after leaving mode clears the search field itself.
- A command row runs the command, not its key: `command-openSettings` proves the row and dispatch, not Ctrl+,.
- The rows are rendered in a listbox whose rows keep focus in the search field through `aria-activedescendant`. Read them from `state.menu` or `state.controls`, not from focus.
