# Search command mode

A leading `>` in search turns the field into a command palette. Commands cover capture, navigation, view toggles, Spaces, settings, backup, Trash, and samples. Ctrl/Cmd+Shift+P opens the same mode. Enter executes the first matching command; current source has no highlighted-command selection state. Escape returns to normal search.

## User path

- Press Ctrl/Cmd+Shift+P or type `>` in `search-input`.
- Filter commands by typing and execute the first match with Enter. Arrow keys do not choose a command in current source.

## Prove it live

Use fixture `demo`.

1. Press Ctrl/Cmd+Shift+P. Inspect command mode in `search_query` or the accessibility tree.
2. Type `note` after the `>` prefix and inspect matching commands. `New untitled note` is the first match, so Enter opens a blank detail editor. Use `quick` when the intended first match is `Quick capture note` and `Capture(Note)`. A multi-word query only matches as one contiguous substring, so `new note` currently matches nothing.
3. Press Enter. Inspect the exact first match produces its expected route or modal.
4. Snapshot and audit the palette before execution.
5. Repeat one navigation command and one toggle command when changing command registration.

## Automated coverage

- `inkling-qa run`: `command_palette_execution` opens the palette, filters, executes representative theme and New Space commands, and checks their effects.
- There are no dedicated current `inkling-app-state` command unit tests. Registration ordering, contiguous substring matching, disabled states, and destructive-command guards are not independently covered; say so when changing them.

## Left out

The palette shares the search field, so exact focus and selection details need PNG/accessibility evidence. Do not treat direct `qa_navigate` as proof that a command executed.
