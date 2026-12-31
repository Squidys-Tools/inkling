# Workspace layout

The workspace combines sidebar, masonry library, item stage, and right Inspector. Sidebar and Inspector can be toggled and resized. Pane edges resize by drag, double-click resets width, and dragging below half the minimum collapses the pane. Narrow widths preserve reachability without overlap. Dark, light, and high-contrast themes recolor the whole app. The Blot mascot is neutral at rest, curious while search is active, attentive while background jobs run, and sad when a backend failure is shown. It moves for a few seconds after a change and while jobs run, then rests; reduced motion keeps it still. Background jobs also use the quiet jobs card, while backend failures appear as dismissible error banners. The real app also saves the window's settled placement and opens there again; maximized or full-screen windows keep the frame they restore to, and minimizing does not overwrite it.

## User path

- `sidebar-toggle` toggles the sidebar and `inspector-toggle` toggles Inspector. Native menu actions toggle both.
- Drag `sidebar-grip` or `inspector-grip` coordinates to resize. Resize the window with `qa_resize` in QA.
- Settings, Appearance chooses theme and card density.

## Prove it live

Use fixture `demo`.

1. Inspect starting `sidebar_open` and `inspector_open`.
2. Trigger `view.sidebar`, snapshot and inspect layout; trigger it again to restore.
3. Select/open a card, toggle Inspector, audit and snapshot. If changing pane resizing, read the grip rectangle from `qa_get_a11y`, correct it for scroll if needed, drag it, inspect changed width, and record that coordinate targeting is weaker evidence.
4. Resize through 1440x900, 1100x760, 820x700, and a narrow mobile-like width. At each size inspect visible counts and audit overlap/clipping.
5. Set light, dark high-contrast, and dark themes with `qa_set_theme`; snapshot each.
6. Use `qa_inject_chaos` for an error banner and background jobs. Inspect the banner, jobs card, and Blot mood in the PNG; use `qa_advance_time` when changing motion. Dismiss the banner if a control exists, then clear chaos.

## Automated coverage

- `inkling-qa run`: `responsive_viewports_and_themes_matrix` covers viewport and theme combinations.
- `inkling-qa run`: `fault_resilience_and_error_recovery` covers fault injection and banners.
- Static scenes `light` and `high-contrast-dark` cover full-theme rendering.
- `cargo test -p inkling-app-state state::window::tests` covers placement encoding, maximized/minimized behavior, and settled-write timing.
- `cargo test -p inkling-app-state state::blot::tests` covers Blot move/rest timing, movement during jobs, and reduced-motion stillness. `crates/inkling-rune-kit` blot tests cover emitted body and eye shapes.

## Left out

Real window resizing, placement restoration, minimum window size, display scale changes, and native theme-change events are host integration. The harness starts at scale 2.0 and resizes the logical viewport in-process.
