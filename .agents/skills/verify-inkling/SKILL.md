---
name: verify-inkling
description: Verify user-visible Inkling desktop changes by driving the native Rust/Rune UI through crates/inkling-qa: isolated SQLite fixtures, keyboard and pointer input, live CPU-rendered PNGs, accessibility and layout audits, and real SQLite persistence. Use for capture, search, Piles and Trails, cards, item detail and editing, settings, themes, menus, trash, shuffle, import, backup, shortcuts, and visual-only layout work. Needs doctor, drive, evidence, and cleanup.
---

# verify-inkling

Inkling's desktop app is native Rust and Rune. Its verification harness is `crates/inkling-qa`, not Electron, Playwright, browser automation, or computer use. The harness owns an in-process `Runtime<InklingApp>` backed by a temporary SQLite library, so pointer and keyboard events are real app input but never touch the person's screen, focus, clipboard, or library.

Start at [features/README.md](features/README.md) and drive the feature file for the surface you changed. If no file covers that surface, drive it with the same workflow and name the entry point in the proof where a feature ID would go. Read [references/harness.md](references/harness.md) when you need fixture contents, exact MCP tools, menu IDs, routes, static scenes, or troubleshooting.

## Workflow

1. Run doctor before the first drive. It builds `inkling-qa`, starts a demo session, inspects state, audits the frame, renders a PNG, and writes incremental JSON evidence:

   ```sh
   bun .claude/skills/verify-inkling/scripts/qa.ts doctor .artifacts/verify-inkling/doctor
   ```

   Doctor must exit 0. If it does not, fix the build, toolchain, or harness before judging app behavior. A failing doctor is never product evidence. Build `inkling-app` as well before static `snap` work; [references/harness.md](references/harness.md) has the required Windows GNU/ONNX Runtime details.

2. Write a batch file in the run's evidence directory and run it. A batch is a JSON object with one `session` and ordered MCP tool calls:

   ```json
   {
     "session": { "fixture": "demo", "width": 1440, "height": 900 },
     "steps": [
       { "tool": "qa_inspect_state", "arguments": {} },
       { "tool": "qa_press_key", "arguments": { "key": "k", "cmd": true } },
       { "tool": "qa_type_text", "arguments": { "text": "kyoto" } },
       { "tool": "qa_inspect_state", "arguments": {} },
       { "tool": "qa_snapshot_png", "arguments": { "png_path": "C:/path/to/evidence/search.png" } }
     ]
   }
   ```

   ```sh
   bun .claude/skills/verify-inkling/scripts/qa.ts run .artifacts/verify-inkling/<run>/<feature>.steps.json
   ```

   The runner writes `<feature>.results.json` after every step. It stops at the first MCP error; read the partial results before retrying. Use forward slashes in Windows PNG paths; backslashes are JSON escapes.

3. Prove both sides of a mutation: the visible result (`qa_inspect_state`, `qa_get_a11y`, and usually `qa_snapshot_png`) and the stored result (`sqlite` counts in `qa_inspect_state`, or the focused Rust integration test named in the feature file). A card without a row, or a row without a card, is not a pass.

4. For visual changes, look at the PNG before reporting. For a before/after comparison use:

   ```sh
   target/debug/inkling-qa diff <before.png> <after.png>
   ```

   Use `target/debug/inkling-qa.exe` on Windows.

5. Run the focused automated coverage named in the feature file when the change affects persistence, backend events, paste/drop, deep links, extension capture, backup, or behavior the free-form harness cannot reach. Runtime integration tests that send user input and SQLite reload round-trip tests count as live evidence. Pure logic unit tests alone do not.

6. Clean up by letting the runner exit. It closes the MCP child, and `QaWorkspace`'s temporary library drops with the session. Evidence stays under `.artifacts/verify-inkling/`. There is no `.dev/` library in the Rust app. If a run is interrupted, check for a leftover `inkling-qa` or Cargo child before starting another expensive build; never kill the user's Inkling or another worktree's process.

## Driving rules

- Prefer user input: `qa_click_key`, `qa_click_role`, `qa_press_key`, `qa_type_text`, pointer clicks, scrolls, and drags. Use `qa_trigger_menu` for native-menu behavior and `qa_navigate` only to reach a starting page; name either route in the proof because neither proves the sidebar row or card click that a person would use.
- `qa_click_role` needs the exact WAI-ARIA role and accessible name. Library cards are `button` controls named by their title. Use `qa_get_a11y` when a name is uncertain.
- `qa_press_key` uses Rune's platform-neutral command modifier: pass `cmd: true` for shortcuts written as Ctrl/Cmd in the interface. `qa_type_text` types into the currently focused field; focus it first.
- End a visual drive with `qa_audit` and `qa_snapshot_png`. The PNG audit fails blank or frozen frames; the runtime audit reports accessibility, key, layout, visibility, and overlap findings.
- Interactive fixture libraries are real SQLite, but their IDs are regenerated on every session. Do not hard-code item or space IDs except in tests that create their own rows. Titles, fixture counts, stable element keys, roles, and names are stable enough to drive. SQLite writes queue through the persistence sink, so counts can lag visible state; inspect them again after settling or a later step before using them as stored proof.
- The interactive `demo` fixture round-trips through SQLite. Its images, books, PDFs, and generic files currently seed as notes; articles, videos, and posts with URLs seed as articles; quotes remain quotes. Use it for workflows, not per-kind card treatment. Baseline per-kind editorial composition is covered by the static `demo` scene; use `site-library` for preloaded sample imagery and richer editorial states, plus product tests.
- `qa_start_session` always creates a fresh fixture. It cannot restart the same SQLite library in one MCP session. Persistence reload proofs belong to the Rust scenarios and integration tests named in the feature files.

## Evidence

Keep generated batches, results, PNGs, and dossiers under `.artifacts/verify-inkling/<run>/`; that tree is gitignored. A proof names the feature ID, fixture, entry point, commands, before/after state, SQLite evidence, audit result, and artifact paths. Include the image or video in the user-facing report when the change is visual. If the harness cannot reach a real user path, report that path as unverified rather than calling a shortcut equivalent proof.

Useful broad evidence commands:

```sh
target/debug/inkling-qa run --dossier-dir .artifacts/verify-inkling/<run>/suite
target/debug/inkling-qa snap --app-bin target/debug/inkling-app --out-dir .artifacts/verify-inkling/<run>/snap
```

`run` executes the full Runtime + SQLite scenario suite. `snap` renders the static scene matrix, writes tree JSON and a visual dossier, and then also runs the scenario suite. On Windows the binaries are `target/debug/inkling-qa.exe` and `target/debug/inkling-app.exe`.

## Mirrors

`.claude/skills` is a symlink to `.agents/skills` in this repository. Edit only the `.agents` copy; the `.claude` paths used in commands are the same files.
