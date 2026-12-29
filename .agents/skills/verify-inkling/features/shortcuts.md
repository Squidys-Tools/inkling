# Keyboard shortcuts

The Keyboard Shortcuts modal lists Capture, Go to, View, and App shortcuts using platform-appropriate Ctrl/Cmd symbols. Every listed binding must work. Escape closes dialogs, leaves item detail, clears multi-selection, or clears search depending on the current state; Ctrl/Cmd+W closes a modal or item.

## User path

- Press Ctrl/Cmd+/ or trigger `help.shortcuts`.
- Close with `shortcuts-close-btn` or Escape.

Current listed bindings include Ctrl/Cmd+Shift+N, Ctrl/Cmd+N, Ctrl/Cmd+Shift+Q, Ctrl/Cmd+L, Ctrl/Cmd+K, Ctrl/Cmd+Shift+P, Ctrl/Cmd+1/2/9, Ctrl/Cmd+[ and ], Ctrl/Cmd+Shift+B, Ctrl/Cmd+Alt+I, Ctrl/Cmd+=/-/0, Ctrl/Cmd+,, Ctrl/Cmd+/, Escape, and Ctrl/Cmd+W.

## Prove it live

Use fixture `demo`.

1. Open the modal with Ctrl/Cmd+/. Inspect all groups visible in a scrollable modal. Snapshot and audit.
2. Close it with Escape.
3. Exercise one shortcut from each group through real `qa_press_key` input: capture note, find, Everything/Shuffle/Trash, card density, sidebar, settings, and close.
4. Use `cmd: true` for the shortcut modifier. Do not send both `cmd` and `ctrl` unless testing platform mismatch deliberately.
5. When changing a binding, update both its direct proof and the shortcuts sheet expectation.

## Automated coverage

- `inkling-qa run`: scenarios exercise instant-note capture, detail save/close, previous-item stepping, command-palette opening, quick preview, and Escape behavior through real key input. They do not exercise the view switching, sidebar, density, settings, or menu accelerators.
- Static scene `shortcuts` covers modal layout.
- `crates/inkling-app-state` platform tests cover shortcut formatting. Representative key dispatch is covered by the QA scenarios; there is no exhaustive current keymap test.

## Left out

The modal display is generated for the build platform. Windows, Linux, and macOS need separate platform evidence for symbols and native accelerator registration.
