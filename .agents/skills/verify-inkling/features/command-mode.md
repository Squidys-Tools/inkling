# Search command mode

A leading `>` in search turns the field into a command palette. Commands cover capture, navigation, view toggles, Spaces, settings, backup, Trash, and samples. Ctrl/Cmd+Shift+P opens the same mode. Clicking a command executes it. Source has an Enter branch for the first matching command, but free-form typed-input evidence shows Enter does not execute while the focused search field owns the key. Treat that as a product suspect or coverage gap, not as proof that keyboard execution works. Current source has no highlighted-command selection state. When the search field owns keyboard focus, the first Escape leaves the query unchanged and the second clears it. A click-opened modal can need two Escapes; record the state after each press before treating that as a defect.

## User path

- Press Ctrl/Cmd+Shift+P or type `>` in `search-input`.
- Filter commands by typing and click a command row. Arrow keys do not choose a command in current source. Focused typed Enter is currently a product suspect.

## Prove it live

Use fixture `demo`.

1. Press Ctrl/Cmd+Shift+P. Inspect command mode in `search_query` or the accessibility tree.
2. Type `note` after the `>` prefix and inspect matching commands. `New untitled note` is the first match. Use `quick` when the intended first match is `Quick capture note`. A multi-word query only matches as one contiguous substring, so `new note` currently matches nothing.
3. Snapshot and audit the palette before execution.
4. Press Enter and record current behavior honestly: in free-form typed input it leaves the query and modal unchanged.
5. Press Escape twice. Inspect that the first leaves the typed query unchanged and the second clears it.
6. Reopen command mode, type the query again, and click the exact command row. Inspect its expected route or modal plus cleared query.
7. Repeat one navigation command and one toggle command when changing command registration.

## Automated coverage

- `inkling-qa run`: `command_palette_execution` opens the palette through a real shortcut, injects command text directly, presses Enter, clicks a command, and checks their effects. It does not prove typed filtering or Enter execution while the search field keeps focus.
- There are no dedicated current `inkling-app-state` command unit tests. Registration ordering, contiguous substring matching, disabled states, and destructive-command guards are not independently covered; say so when changing them.

## Left out

The palette shares the search field, so exact focus and selection details need PNG/accessibility evidence. Do not treat direct `qa_navigate` as proof that a command executed.
