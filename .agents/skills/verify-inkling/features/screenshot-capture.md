# Screenshot capture

Capture's Screenshot button hides the app window, opens the screen overlay across the correct displays, and saves either a dragged region or a whole screen as an Image card. Cancelling or a capture failure leaves the library unchanged and tells the user. A screenshot taken over a regular Pile is filed there.

## User path

- Open Capture and click `capture-screenshot-btn` (`Screenshot`).
- Choose a display or drag a region in the native overlay; cancel with Escape.

## Prove it live

The free-form harness must never capture the person's screen. Prove only the entry point interactively, then use the simulated screen tests.

1. In fixture `empty`, open Capture and inspect that `capture-screenshot-btn` exists and is enabled.
2. Audit and snapshot the Capture modal.
3. Do not click the button in free-form MCP on a machine with a real desktop unless the run owns a disposable nested desktop. The harness cannot operate the overlay.
4. For behavior proof, run the automated tests below.

## Automated coverage

- `cargo test -p inkling-app host::tests::a_screenshot_lands_in_the_space_that_was_open`: missing screen host reports an error; a simulated screen saves an Image card into the active Pile.
- `cargo test -p inkling-screenshots`: display matching, scale mapping, region cropping, primary whole-screen fallback, cancel/refusal behavior, and window restoration.
- Static scene `capture` covers the visible Capture entry point.

## Left out

Real multi-monitor coordinates, OS privacy permission prompts, HDR/color fidelity, overlay focus, and window hiding are machine-level and need a disposable desktop. Never verify them on the user's live screen.
