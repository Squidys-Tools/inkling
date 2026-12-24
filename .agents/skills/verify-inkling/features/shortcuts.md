# Keyboard shortcuts

`?` or `Ctrl+/` opens `dialog "Keyboard shortcuts"`, a reference of every command with its binding, rendered from `packages/contracts/src/shortcuts.ts` — the same table that drives the key handler (`shell/useCommands.ts`) and the macOS menu. Status: **driven** on 2026-11-21 on the Linux box (the dialog rows then present, `Ctrl+/` via `ad press ctrl+slash`, `Close keyboard shortcuts`, `n`, `Ctrl+Shift+N`, `/` via `ad press slash`, `Ctrl+,`, `Alt+Left`/`Alt+Right` between grid and item view), and again on 2026-12-12 on Windows through `$I command press` (`Ctrl+/`, `?`, `n`, `Ctrl+Shift+N`, `Ctrl+,`, `Ctrl+\`, `Alt+Left`/`Alt+Right`), and the dialog's rows were shown again on 2026-12-21 on Windows. On 2026-12-23 on Windows the dialog listed 19 rows including Shuffle, and Ctrl+Shift+S was driven to `/shuffle`. Earlier passes: `Ctrl+K` in the search pass, `Alt+Left` inside the Settings sheet kept the sheet open (the claim it passed through was wrong), `Alt+Left` blocked inside the shortcuts dialog. On 2026-12-24 on the Linux instabox the dialog again listed exactly those 19 rows; `Ctrl+N`, bare `/`, and `Delete` on an open item were driven with real key input. Not driven: `Ctrl+O` (native picker), the macOS menu path and mouse side-buttons.

## Sub-features

- `shortcuts-dialog` `?`/`Ctrl+/` opens the binding reference; `Close keyboard shortcuts` or Escape leaves.
- `shortcut-search` `Ctrl+K` or `/` focuses `Search your library` (see [search](./search.md)).
- `shortcut-add` `Ctrl+N` or `n` opens the note editor, `Ctrl+Shift+N` the quote form. Links have no shortcut: they go in the add tile.
- `shortcut-nav` `Alt+Left`/`Alt+Right` move history back/forward, `Ctrl+,` opens [settings](./settings.md).
- `shortcut-trash` `Delete` or `Backspace` (⌘⌫ or ⌫ on macOS) moves the focused card or the open item to the Trash (see [archive-restore](./archive-restore.md)). Added 2026-12-18; driven in the desktop app on the Linux instabox on 2026-12-24 (`Delete` on an open item).

## How to get to it (user POV)

- Press **?** anywhere outside a field. The dialog lists: Search `Ctrl+K` or `/`, New note `Ctrl+N` or `N`, New quote `Ctrl+Shift+N`, Add files `Ctrl+O`, sidebar `Ctrl+\`, this dialog `Ctrl+/` or `?`, Settings `Ctrl+,`, Shuffle `Ctrl+Shift+S` ([shuffle](./shuffle.md)), Back `Alt+←`, Forward `Alt+→` (⌘[/⌘] on macOS), Move to Trash `Delete` or `Backspace` (⌘⌫ or ⌫ on macOS), Larger cards `Ctrl+=` or `Ctrl++`, Smaller cards `Ctrl+-`, Default card size `Ctrl+0` ([grid-zoom](./grid-zoom.md)), Previous item `←`, Next item `→`, Quick preview `Space`, Select all `Ctrl+A` (⌘A), Clear selection `Escape`. The last five are answered by the focused card, the quick preview, the item view and the grid, not the window-wide handler, so `Space` still presses a focused button and `Ctrl+A` still selects a field's text; `$I command quickPreview`, `previousItem`, `nextItem`, `selectAll` and `clearSelection` run them by name. Their behavior and the selection bar are covered in [grid-keyboard](./grid-keyboard.md) and [multi-select](./multi-select.md). `Ctrl+wheel`, the PDF viewer's page keys (Left/Right and PageUp/PageDown) and sidebar row arrows exist too but are not commands, so they are not listed.

## Driving it through the app

Preconditions: any launched run. Each command is proven by `$I state`, not by reading the tree; `$I snap <name>` is the evidence.

- `$I command showShortcuts` → `dialogs: ["Keyboard shortcuts"]`, focus `button "Close keyboard shortcuts"`. Close it before the next command (`$I command press key=Escape`, then read `state` until `dialogs` is empty): commands are declined under it.
- `$I command openSettings` → route `/?settings=general`, `dialogs: ["Settings"]`; `$I command back` closes it (route `/`, no dialogs).
- `$I command search` → focus `textbox "Search your library"`.
- `$I command addNote` → route `/add/note`, focus `textbox "Note"`, `cards: []` (the grid stays mounted but inert); `$I command back` returns. `addQuote` → `/add/quote`. `forward` likewise; `toggleSidebar` changes nothing `state` reads, so prove it with `$I snap <name>`; `addFile` opens the native picker, which only agent-desktop reaches.
- A command under a dialog answers 202 but the window declines it: with the shortcuts dialog open, `command openSettings` leaves `dialogs: ["Keyboard shortcuts"]`. Close it with `$I command press key=Escape` (never declined), or `Close keyboard shortcuts` below.

This proves each command, not its key. The bindings are proven with keys below.

## Proving the bindings with real key input

Preconditions: any launched run; focus off a text field for bare keys. Prefer `$I command press`: it is real Chromium key input, needs no OS foreground focus, and takes the same `key`/`mod`/`shift`/`alt` spellings as the binding table. Windows `ad press` often refuses letters too when the window is not foreground (`STALE_REF` / `exact_window_focus_unconfirmed`), and headed delivery is not needed for these bindings.

- **Dialog.** `$I command press key=/ mod=true` (Ctrl+/) or `$I command press key=?` opens `dialog "Keyboard shortcuts"` with the description "Single keys work when you’re not typing in a field." (the `’` is a curly quote — match it byte-exact when asserting on the description) and lists an `option "<command>"` per row on Windows (a `term "<command>"`/`definition "<keys>"` pair on Linux) — the 19 rows listed above, in the table's order — with `button "Close keyboard shortcuts"` focused. `$I command press key=Escape` or that button closes it.
- **Commands.** Each binding is proven by its effect: `$I command press key=, mod=true` → `dialog "Settings"`; `$I command press key=n` → the note editor (leave with `Back` or Escape — the editor has no `Cancel`; Escape on a dirty draft opens the discard confirm instead of leaving — see [capture-note](./capture-note.md)); `$I command press key=ArrowLeft alt=true` and `key=ArrowRight alt=true` → back/forward between grid and item view; `$I command press key=n mod=true shift=true` → the quote form (leave with `Back`; `Discard` and `Save to library` appear only once it is dirty, and the discard dialog's `Cancel` is the only `Cancel` — see [capture-quote](./capture-quote.md)). `$I command press 'key=\' mod=true` toggles the sidebar; prove it with `$I snap` because `state` does not expose the collapse. Driven on Windows on 2026-12-12.

## Gotchas

- Bare keys (`n`, `/`, `?`) only fire outside editable fields — `useHotkeys` `ignoreInputs` applies unless the binding has `mod` or `alt`. Move to Trash's keys edit text, so they never fire in a field, ⌘⌫ included, and the macOS menu leaves ⌘⌫ to the renderer. A paste-probe tab order can leave focus in `Search your library`.
- On Windows, `ad press` names only letters, digits and named keys — `,`, `/`, `?`, `\`, `-`, `=` all fail `INVALID_ARGS` — and even letters can refuse delivery when the window is not foreground. `$I command press` covers all of those key values as Chromium input. `$I press <combo>` remains only an OS-level SendKeys fallback after activating the run's window by pid; on Linux `ad press` takes xdotool names (`ctrl+comma`, `ctrl+slash`, `shift+slash`, `question`) directly.
- While a dialog is open all commands are blocked — `useCommands.ts` special-cases `settings-sheet` only so back/forward still run for the mouse side-buttons and menus, because Base UI keeps keyboard Alt+arrows inside the sheet (proven 2026-11-20 on Windows and Linux: `ad press alt+Left` with the sheet open left it open, same section). The Keyboard shortcuts dialog and the confirm dialogs block them outright (proven 2026-11-19: `alt+Left` inside the shortcuts dialog left the dialog open and did not navigate).
- The handler runs commands, not text: `command press key=n` or `ad press n` while a form's field is focused types `n` instead of opening the note editor.
- macOS gives Cmd shortcuts to the menu, not the key handler — verify that path on a Mac, not here.
