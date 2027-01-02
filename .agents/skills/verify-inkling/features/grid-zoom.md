# Grid card size

Ctrl/Cmd+- makes cards smaller, Ctrl/Cmd+= makes them larger, and Ctrl/Cmd+0 restores Balanced. Card sizes are Compact, Balanced, and Spacious, with target column widths of 210, 268, and 348 logical points. The setting persists and controls grid density together with viewport width.

Ctrl/Cmd+wheel over the grid steps one size per wheel notch. A pinch accumulates fractional scale and changes one size for each quarter of magnification; the accumulator resets when the gesture ends. While a PDF is open, those same Ctrl/Cmd +/-/0 shortcuts zoom the PDF pages instead of the cards.

## User path

- Use Ctrl/Cmd+-, Ctrl/Cmd+=, Ctrl/Cmd+0 on the library grid.
- Use Ctrl/Cmd+wheel or a pinch gesture over the grid.
- Settings, Appearance exposes the same density as `card-size-Small`, `card-size-Medium`, and `card-size-Large` labelled Compact, Balanced, and Spacious.

## Prove it live

Use fixture `demo` or `stress`.

1. Inspect starting `card_size` in `qa_inspect_state`.
2. Press Ctrl/Cmd+- twice, snapshot, and inspect smaller size and changed column layout.
3. Press Ctrl/Cmd+= twice, snapshot, and inspect larger size.
4. Press Ctrl/Cmd+0 and inspect the default restored.
5. Audit each state and use `stress` when changing masonry performance or spacing.
6. Open Settings, Appearance and click each density segment; inspect the same state changes.

Free-form MCP cannot send a modifier-held wheel or a pinch. Do not claim live wheel proof from plain `qa_scroll`; it scrolls the grid. Use the Runtime test below for gesture semantics.

## Automated coverage

- `cargo test -p inkling-app --test pick_circle`: direct app-state proof that one wheel notch is one card size and a pinch changes size after a quarter of magnification. It is not end-to-end gesture-input proof.
- `cargo test -p inkling-app --test pdf_pages`: the zoom and Fit controls resize open PDF pages. It clicks those controls; no current focused test sends Ctrl/Cmd+/-/0 while a PDF is open.
- `inkling-qa run`: `stress_180_cards_and_native_menus` covers dense layout.
- `inkling-qa run`: `settings_persistence_roundtrip` covers persisted card density and other appearance preferences. It does not press the zoom shortcuts; use live proof when changing them.
- Static `demo`, `light`, and `high-contrast-dark` scenes cover card rendering across themes.

## Left out

Real trackpad pinch delivery and OS wheel acceleration are host input integration. The harness proves Rune gesture semantics in the Runtime test, not physical input hardware.
