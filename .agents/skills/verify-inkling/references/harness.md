# inkling-qa harness reference

Reference for [verify-inkling](../SKILL.md). Read this when driving without a recipe, when a tool call fails, or when updating the feature map.

## Runner

`scripts/qa.ts` is a small Bun MCP stdio client. For each doctor or batch it:

1. runs `cargo build -p inkling-qa`,
2. repairs oversized Windows GNU debug executables for `inkling-qa` and the default `inkling-app` with GNU `strip` when needed,
3. starts `target/debug/inkling-qa mcp --app-bin <app-binary>` directly,
4. speaks MCP over stdio and writes step results incrementally.

The interactive MCP tools run entirely in the `inkling-qa` process. `app-bin` is required by the CLI and is used for static scene capture, not for the live session. Pass `--app-bin` to the runner when the binary is outside `target/debug`.

Environment:

- `INKLING_QA_TOOLCHAIN`: rustup toolchain override. On Windows it must not select MSVC. Without an override the runner chooses an installed `1.101.0-x86_64-pc-windows-gnu` first, then `stable-x86_64-pc-windows-gnu`; if neither is installed, it fails rather than falling back to the host toolchain.
- `INKLING_QA_CARGO_ARGS`: extra space-separated Cargo build arguments.
- `INKLING_QA_TIMEOUT_MS`: per-call timeout, default `300000`.
- `ORT_LIB_LOCATION` or `ORT_LIB_PATH`: ONNX Runtime library directory. On this Windows machine the runner also recognizes the scratch ONNX Runtime 1.31.0 copy when present and prepends it to `PATH`.

On Windows the runner passes `--ignore-rust-version` so the stable GNU fallback (currently 1.100.1 on this machine) can build a workspace that declares 1.101.0. When the preferred 1.101.0 GNU toolchain is selected, the flag is redundant but harmless. Do not use or install MSVC for this workaround.

One runner process owns one MCP server. Starting a second `qa_start_session` in one batch replaces the first fixture; use separate batch files for independent states.

## Fixtures

| Fixture | Contents | Use |
|---|---|---|
| `empty` | 0 active items, 0 archived items, 0 Spaces, route `Everything` | capture creation, empty states |
| `demo` | 14 active items, 1 archived item, 4 Spaces | ordinary library workflows |
| `stress` | 180 active notes, 6 Smart Spaces named `Collection 1` through `Collection 6`; every body contains a token `zebra<i>` | scrolling, layout, selection and search volume |
| `fault` | the demo seed plus the error banner `Background capture service unavailable (simulated QA fault).` | error banner and sad Blot states |

The demo Spaces are one regular Pile, `Design & Craft`, and three Trails: `Reading Room` (articles), `Field Notes` (notes), and `Quotes` (quotes). Its active titles are:

- `Tools for Quiet Thought: Designing Software That Stays Out of the Way`
- `Kiyomizu-dera wooden hall, Kyoto`
- `Simplicity is about subtracting the obvious and adding the meaningful.`
- `Arashiyama cherry blossoms, Kyoto`
- `Timber joinery notes & cedar finish tests`
- `In Praise of Shadows`
- `Mara Okafor's post`
- `The Great Wave off Kanagawa`
- `The Elements of Typographic Style`
- `Earthrise over the lunar horizon`
- `Weekend espresso dialing log`
- `GPU-Accelerated Vector Rasterization with Analytic Anti-Aliasing`
- `Aurora over the Southern Horizon — ISS Time-Lapse`
- `studio-floorplan-v4.dxf`

The archived title is `Old conference travel itinerary (2025)`.

Interactive fixture rows are inserted through SQLite creation APIs. That currently loses the curated demo's file, image, book, PDF, video, and post kinds: images, books, PDFs, and generic files become notes; articles, videos, and posts with URLs become articles; quotes remain quotes. Titles and counts remain useful, but use static scenes for per-kind visual treatment.

The fixture then attaches the curated article Markdown to the first active article after reload. Those rows are recreated with fresh IDs and can tie on timestamps, so that title is not stable; in one pass it was `Aurora over the Southern Horizon — ISS Time-Lapse`, but future runs must discover the carrier rather than hard-code it. Use static `site-reader` for correct article presentation.

## MCP tools

| Tool | Purpose and notes |
|---|---|
| `qa_start_session` | `{fixture, width?, height?}`. Unknown fixture names fall back to `demo`; default viewport is 1440x900. |
| `qa_hover` / `qa_click` / `qa_right_click` | Pointer input at logical coordinates. Right-click has no key or role variant. |
| `qa_drag` | Smooth drag between logical coordinates, optional `steps`. |
| `qa_click_key` | Primary-click the center of a keyed element. |
| `qa_click_role` | Primary-click an exact WAI-ARIA role and accessible name. Cards are `button` controls named by title. |
| `qa_type_text` | Type UTF-8 text into the current focus. It sends characters only; use `qa_press_key` for Enter. |
| `qa_press_key` | `{key, cmd?, shift?, alt?, ctrl?}`. Key names include `Escape`, `Enter`, `Tab`, `Backspace`, `Delete`, arrows, `Home`, `End`, `Space`, or text such as `k`, `1`, `,`, `/`. Use `cmd` for Ctrl/Cmd shortcuts. |
| `qa_scroll` | Wheel delta at a coordinate. |
| `qa_resize` | Resize the live viewport and lay out again. |
| `qa_advance_time` | Advance animation time across frames. |
| `qa_trigger_menu` | Fire a native-menu action by ID. |
| `qa_navigate` | Jump directly to a route or modal. |
| `qa_set_theme` | `dark`, `light`, `dark-hc`, or `light-hc`. |
| `qa_inject_chaos` | Set or clear an error banner and simulated active-job count. |
| `qa_snapshot_png` | CPU-render the live frame to `png_path` and pixel-audit it. The harness creates missing parent directories. |
| `qa_inspect_state` | Read route, modal, theme, card size, search, filter, visible/selected counts, pane state, toast, error banner, and SQLite active/archived/space counts. |
| `qa_audit` | Audit the live frame for accessibility, duplicate/key warnings, required-key visibility and overlap. Read severities; warnings can exist in a passing doctor. |
| `qa_get_a11y` | Dump Rune's web accessibility mirror as compact JSON. Path key `p` ends in element keys; `k` is the semantic node kind (such as `button`, `text`, or `heading`), `t` text or label, `g` the HTML tag when present, and `o` the ARIA role when present. `r` is the logical document rectangle `[x, y, width, height]`; scrolling groups carry their scroll translation in `sc`, so subtract it before using a rectangle as viewport coordinates. These are logical points, not PNG pixels. |
| `qa_diff_png` | Compare two PNGs and return RMSE plus changed-pixel percentage. |
| `qa_run_suite` | Run the full scenario suite inside the MCP process. Prefer the CLI for broad passes so the output can go to a dossier; use MCP when combining the suite with free-form drives in one session. |

`qa_inspect_state` reads SQLite directly. UI mutations write through a FIFO asynchronous persistence task, so the first inspect immediately after a mutation can lag behind visible state. There is no MCP flush, sleep, or wait tool. `qa_advance_time` moves only the animation clock; it does not flush SQLite or advance wall-clock `Instant` timers such as margin-note autosave. Use visible state for immediate proof, inspect SQLite again after another MCP step before treating a count as missing, and use Rust scenarios when exact persistence timing or reload proof matters.

Escape is not always a one-press close while a text field owns input. Inspect state after the first Escape before judging behavior; when proving close, use the feature file's exact expectation or an explicit close control rather than assuming the key reached the modal or detail layer.

Transient card context menus do not appear as a modal in `qa_inspect_state`. Prove them from `qa_get_a11y` and a snapshot, then click or close their keyed rows.

## Menu IDs and navigation targets

Menu IDs:

`qa_trigger_menu` currently accepts only these IDs:

```text
app.about app.updates app.settings
file.new-note file.new-quote file.capture-url file.import
edit.find
view.everything view.shuffle view.trash view.sidebar view.inspector
view.theme-dark view.theme-light
help.shortcuts help.licenses
```

The real native menu builder has additional action IDs, including `file.new-untitled`, `file.save`, `file.screenshot`, `file.new-space`, `file.export`, `edit.command-palette`, `edit.select-all`, `edit.clear-selection`, `edit.restore-all-trash`, the zoom actions, `view.high-contrast`, and macOS Dock actions. They are not dispatchable through `qa_trigger_menu` today. `MENU_DESCRIPTORS` is a 17-entry audit subset and is not the same allowlist: it includes `file.screenshot` and `edit.command-palette`, which MCP cannot trigger, and omits the two theme actions, which MCP can trigger. Treat this as a harness coverage gap, not proof that the real menu items work.

Navigation targets:

```text
everything shuffle trash onboarding about shortcuts settings capture new-space
space:<id> item:<id>
```

Direct navigation is a state transition, not proof that the user control works. It closes modals and clears selection plus focused-card state, so do not use it inside a keyboard-focus recipe. Use a card, sidebar row, menu action, or shortcut for the entry point you changed whenever the harness can reach it.

## Stable keys

Keys come from current source. Use `qa_get_a11y` when a click reports `element not found`; dynamic IDs are valid only for that session.

### Shell, search, and sidebar

```text
inkling-root workspace-topbar workspace-topbar-root search-bar-pill search-input search-clear-btn
command-palette-list command-item-<CommandId> kind-filter-bar filter-chip-<KindFilter> save-as-trail-btn
inkling-sidebar sidebar-header sidebar-toggle sidebar-grip inspector-grip sidebar-add-btn
sidebar-new-space-btn sidebar-new-trail-btn sidebar-spaces-list sidebar-trails-list sidebar-goo-jobs sidebar-error-banner sidebar-error-dismiss
sidebar-update sidebar-update-card sidebar-update-cancel
nav-everything nav-shuffle nav-trash nav-settings nav-space-<space id>
space-menu space-menu-up space-menu-down space-menu-shuffle
inspector-toggle inkling-toast toast-action-btn toast-dismiss-btn
pairing-prompt pairing-allow-btn pairing-deny-btn modal-scrim
```

### Capture and New Space

```text
capture-modal capture-close-btn capture-body-scroll capture-validation-error capture-files-btn capture-screenshot-btn
capture-tab-Note capture-tab-Quote capture-tab-Url capture-tab-Import
capture-note-title capture-note-body capture-quote-text capture-quote-attribution capture-quote-url
capture-url-input capture-url-title capture-import-urls capture-import-file-btn
capture-footer capture-untitled-btn capture-cancel-btn capture-submit-btn
new-space-modal new-space-close-btn new-space-name-input new-space-validation-error
new-space-smart-fields new-space-smart-text new-space-footer new-space-cancel-btn new-space-submit-btn
space-kind-Regular space-kind-Smart space-color-<SpaceColor>
smart-kind-Any smart-kind-Article smart-kind-Note smart-kind-Quote smart-kind-Image
smart-kind-PDF smart-kind-Book smart-kind-Video smart-kind-File
```

### Library grid, cards, and selection

```text
library-scroll library-grid-container library-masonry masonry-lane-<n> library-add-tile add-tile-input
card-<item id> card-select-<item id> card-date-<item id> picture-<library picture path>
card-menu card-menu-open card-menu-open-link card-menu-pile-<space id> card-menu-archive
card-menu-copy-link card-menu-copy-image card-menu-show-file card-menu-delete
card-menu-trail-remove card-menu-trail-add-<space id>
empty-clear-search empty-clear-filter empty-untitled-note-btn empty-new-note space-empty-root
samples-banner samples-remove-btn samples-dismiss-btn
trash-banner trash-restore-all-btn trash-empty-btn
space-bar-color-<SpaceColor> space-rename-input space-rename-btn space-delete-btn
space-header-bar space-smart-query-row space-query-input space-query-save-btn space-query-matching
selection-bar selection-pile-btn selection-pile-<space id> selection-unpile-btn
selection-copy-btn selection-archive-btn selection-clear-btn
```

### Detail, Inspector, quick preview, and Shuffle

```text
detail-root detail-header detail-back-btn detail-prev-btn detail-next-btn detail-reader-toggle
detail-save-btn detail-archive-btn detail-delete-forever-btn detail-missing-back
detail-reader-scroll detail-editor-scroll detail-title-input detail-body-editor
detail-saved-page detail-note-page detail-picture detail-video detail-video-failed
detail-video-play detail-video-seek detail-video-mute
detail-pdf-scroll detail-pdf-rail pdf-thumb-<index> pdf-page-<index>-<path> pdf-zoom--1 pdf-zoom-0 pdf-zoom-1
reader-width-Narrow reader-width-Comfortable reader-width-Wide
detail-open-link-btn detail-copy-link-btn detail-show-file-btn
inspector-empty inspector-panel inspector-close-btn inspector-item-text inspector-palette inspector-imported
inspector-margin-note-section inspector-margin-note inspector-save-note-btn
inspector-spaces-section inspector-space-<space id> inspector-details-table
inspector-similar-wrap inspector-similar-list inspector-similar-<item id>
inspector-footer-wrap inspector-footer-save-btn inspector-footer-trash-btn
quick-preview-modal quick-preview-missing quick-preview-close-btn quick-preview-picture quick-preview-body
quick-preview-trash-btn quick-preview-cancel-btn quick-preview-open-btn
shuffle-root shuffle-active-card shuffle-controls shuffle-prev-btn shuffle-open-btn shuffle-pile-btn
shuffle-pile-<space id> shuffle-restore-btn shuffle-trash-btn shuffle-next-btn shuffle-done-btn
shuffle-picture shuffle-picture-box-<path> shuffle-done-card shuffle-library-btn shuffle-again-btn shuffle-empty-add shuffle-gone
```

### Settings, About, and confirmations

```text
settings-modal settings-close-btn settings-content-scroll settings-nav settings-pane-<SettingsTab>
settings-tab-General settings-tab-Appearance settings-tab-Library settings-tab-Extension
settings-tab-AiMcp settings-tab-Updates settings-tab-OpenSource settings-tab-About
setting-launch-login setting-keep-in-tray setting-auto-screenshots setting-reduced-motion setting-automatic-updates
theme-option-Dark theme-option-Light theme-option-DarkHighContrast theme-option-LightHighContrast
card-size-Small card-size-Medium card-size-Large
library-kind-bar library-kind-legend settings-export-backup-btn settings-restore-backup-btn
settings-show-library-btn settings-show-log-btn settings-import-file-btn settings-undo-import-btn
extension-disconnect-btn setting-mcp-enabled setting-agent-read setting-agent-save
setting-mcp-connect setting-mcp-copy setting-ai-apps setting-ai-<app key>
setting-ai-<app key>-question setting-ai-keep setting-ai-remove setting-ai-copy-command
settings-update-action-btn settings-update-cancel-btn settings-check-updates-btn
update-channel-Stable update-channel-Beta
bom-component-list bom-empty-match bom-truncated-note bom-search-input bom-<name>-<version>
about-modal about-close-btn about-licenses-btn about-done-btn shortcuts-modal shortcuts-close-btn
confirm-delete-btn confirm-delete-cancel-btn confirm-import-btn confirm-undo-import-btn
```

Card-size key suffixes are the enum names `Small`, `Medium`, and `Large`; their visible labels are Compact, Balanced, and Spacious.

Confirmation modal keys are formatted as `<name>-modal` and `<name>-cancel-btn`; the delete confirm uses `confirm-delete-cancel-btn`.

### Onboarding and screenshot overlay

```text
onboarding-root onboarding-demo-btn onboarding-empty-btn
screenshot-frame screenshot-selection screenshot-size screenshot-toolbar screenshot-save screenshot-cancel screenshot-surface screenshot-overlay
```

The screenshot overlay keys document the native capture surface. Do not drive it on the user's live display.

## Static scenes

All current scene names:

```text
demo light high-contrast-dark high-contrast-light empty onboarding space shuffle trash
detail-article detail-note quick-preview capture capture-quote capture-url capture-import new-space
settings-general settings-appearance settings-library settings-extension settings-ai-mcp settings-updates
update-available update-downloading connect-browser settings-bom settings-about about shortcuts
site-library site-kyotospace site-searchkyoto site-reader site-pdf site-detail site-quote site-add
```

Default `snap` scenes are:

```text
demo light high-contrast-dark detail-article detail-note shuffle capture
settings-appearance settings-bom about shortcuts onboarding
```

Render a subset with:

```sh
target/debug/inkling-qa snap --app-bin target/debug/inkling-app --out-dir <out> --scenes demo,capture-url,settings-library
```

Static scenes use the curated in-memory demo library, so they preserve all nine card kinds. They do not use the interactive fixture's SQLite round-trip.

## Important limits

- There is no MCP tool for resolving a native file picker, injecting clipboard content, dropping files, or posting to the extension inbox. Those paths are covered by focused Rust integration tests or backend tests named in the feature files.
- `qa_right_click` and `qa_drag` take coordinates only. There is no right-click-by-key or drag-by-key. `qa_get_a11y` exposes logical document rectangles, but scrolled content needs its `sc` offset subtracted and coordinate hits remain weaker evidence than key/role input.
- Pointer clicks cannot carry Ctrl/Cmd/Shift modifiers, and MCP cannot synthesize Ctrl/Cmd+wheel or pinch gestures. Use focused Runtime tests for modifier-click selection, the pick circle, and wheel/pinch card sizing.
- The QA session has no background job worker. Capture rows appear immediately, but OCR, extraction, thumbnails, embeddings, and enrichment do not finish there.
- The interactive harness does not boot the loopback ConnectRPC server, tray, login item, updater, real screenshots, OS file dialogs, or OS-registered `inkling://` handler.
- `qa_start_session` cannot restart the same SQLite library within one MCP process. Persistence reload proof belongs to Rust scenarios/integration tests.
- Free-form sessions normally have no host AI-app integration state, MCP config text, or host log file. Settings keys for those host-supplied controls are absent there; use focused host/Runtime tests rather than treating their absence as a product bug.
- MCP standard output is protocol traffic. Do not write log lines to stdout in a wrapper or helper that shares it.

## Toolchain notes

The workspace pins Rust 1.101.0 in `rust-toolchain.toml`. On this Windows machine that pin resolves to MSVC by host default, but the machine rule requires GNU. Use the runner, or use the same shape manually:

```sh
cargo +1.101.0-x86_64-pc-windows-gnu build -p inkling-qa -p inkling-app
```

If only stable GNU is installed, use it with the same rust-version override as the runner:

```sh
cargo +stable-x86_64-pc-windows-gnu build -p inkling-qa -p inkling-app --ignore-rust-version
```

ONNX Runtime's automatic prebuilt Windows binaries are MSVC-oriented. For GNU builds, point Cargo at a dynamic ONNX Runtime library directory and put it on `PATH`:

```sh
export ORT_LIB_LOCATION='C:/path/to/onnxruntime/lib'
export ORT_PREFER_DYNAMIC_LINK=1
export PATH="/c/path/to/onnxruntime/lib:$PATH"
```

GNU debug executables in this workspace can exceed 2 GB because of debug information. Windows may refuse them as invalid Win32 applications even when `objdump` recognizes the PE file. Stripping the debug sections reduces them to a loadable size. The runner does this automatically for `inkling-qa` and the default `target/debug/inkling-app` when GNU `strip` is available. Cargo test executables need the same repair: build the package or test target you intend to run with `cargo test --no-run -j1`, strip every test executable over 512 MiB in place, then run the same `cargo test -j1` selection. Do not compile the whole workspace just to prepare a small crate; workspace feature unification can trigger an unnecessary Rune rebuild. In the current Cargo layout, test executables are under `target/debug/build/<crate>/<hash>/out`. Building several test executables at once can also exhaust the machine's paging file, which is why `-j1` matters here. Run only one Cargo build or test command at a time in a worktree; a second one waits on the target-directory lock and then can trigger a different feature-unification rebuild. If you build `inkling-app` manually for `snap`, strip it the same way or build with stripped debug information. Never solve this by switching to MSVC.
