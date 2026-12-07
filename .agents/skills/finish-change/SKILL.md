---
name: finish-change
description: "inkling's bar for done: which surfaces to check, what to test and how, when docs change, and how to open a PR. Use when writing or changing tests, before calling any code change done or reporting it, and when opening a PR."
---

# Finish a change

## Hit every surface

The usual defect works on the tested path and is missing elsewhere. Before calling capture or display work done, check each entry that applies and name it in your report:

- **Entry points.** Add button, paste, drag and drop, clipboard, screenshot, deep link.
- **Capture paths.** URL, article, image, screenshot, PDF, note, quote, video link, X post, other file. An extractor change needs a decision for each.
- **Search.** Say how search reaches a newly indexed field.
- **Card kinds.** Shared thumbnail logic stays in one place.
- **Reverse states.** A way in needs a way out and a way to see it: trash needs restore, and a Space needs rename and a delete that keeps its items.
- **Modes.** A feature must not silently do nothing in preview (`bun run dev`, demo seed in memory, no desktop backend) or in the full app (`bun run dev:app`, where OCR, embeddings and file access run).

## Tests and checks

- While iterating, run `bun test <files>`. Before pushing, run `bun run check:changed`. Leave `bun run check`, a full `bun test` and a full `tsc` to CI unless asked.
- Test what breaks quietly: extraction and sanitizing, embed allowlists, OCR scoring, queue leases and recovery, migrations, asset path containment and range requests, deep link and external-format parsing, and ordering and races. Leave out tests of what the types prove, trivial logic, static renders, mock-call mirrors, smoke tests and timing.
- A logic, data, state or protocol bug gets a test that fails on `main`, then the fix; mark it `// regression: #NNN` if its name does not say so. A visual bug gets before and after screenshots instead. Capture and background changes ship with focused tests.
- Add a row or assertion to an existing test before writing a new `it`, at the lowest layer that fails.
- Wait for the real signal of async work: a job drain, a lease state, an event. `inkling/no-test-sleep` rejects sleeps; do not route around it with retries, polling or clock deltas.
- A UI change is not done until you have driven it with the `verify-inkling` skill and put its screenshot in your report. Run it yourself after integrating a subagent's work, even when the subagent reports success. If it cannot run here, say so in the report.

## Docs

Most code changes need no docs change. `docs/README.md` says which doc owns which fact; keep each fact in that one place. Write down only what a maintainer would get wrong without it, and when a decision changes, rewrite the text that described it. Keep plans and scratch notes outside the worktree.

## Pull requests

- One PR per request. Write the title as a release note. The body gives the problem, the fix, and the model and harness that did the work, and `Closes #N` when an issue tracks the task. UI changes need before and after images and motion needs a short video, uploaded to GitHub rather than committed.
- A merge of site, renderer or shared UI code is a production release of the site (`Deploy site`).
