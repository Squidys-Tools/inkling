# Grid card size

Ctrl/Cmd+- makes cards smaller, Ctrl/Cmd+= makes them larger, and Ctrl/Cmd+0 restores the default. The setting persists and controls grid density together with viewport width. Card layout must remain aligned and readable at every size.

## User path

- Use Ctrl/Cmd+-, Ctrl/Cmd+=, Ctrl/Cmd+0 on the library grid.
- Settings, Appearance exposes the same density/card-size preference.

## Prove it live

Use fixture `demo` or `stress`.

1. Inspect starting `card_size` in `qa_inspect_state`.
2. Press Ctrl/Cmd+- twice, snapshot, and inspect smaller size and changed column layout.
3. Press Ctrl/Cmd+= twice, snapshot, and inspect larger size.
4. Press Ctrl/Cmd+0 and inspect the default restored.
5. Audit each state and use `stress` when changing masonry performance or spacing.

## Automated coverage

- `inkling-qa run`: `stress_180_cards_and_native_menus` covers dense layout.
- `inkling-qa run`: `settings_persistence_roundtrip` covers persisted card density and other appearance preferences. It does not press the zoom shortcuts; use live proof when changing them.
- Static `demo`, `light`, and `high-contrast-dark` scenes cover card rendering across themes.

## Left out

Ctrl/Cmd+mouse-wheel zoom is not currently a proven binding in the Rune app. Do not carry forward the old Electron Ctrl+wheel recipe unless source reintroduces it.
