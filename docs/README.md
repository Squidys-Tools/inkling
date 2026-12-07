# docs

Index of project documentation. Product docs describe what inkling is; operations docs describe how to work on it.

## Product and behavior

- [product.md](product.md) — who it's for and why it exists.
- [product-behavior.md](product-behavior.md) — how each feature should behave.
- [design.md](design.md) — visual system.
- [models.md](models.md) — the embedding models and how the app loads them.

## Architecture

- [tech-stack.md](tech-stack.md) — the stack and the reasons for it.

## Planning

GitHub issues track planned work and bugs; GitHub releases record what shipped.

## Contributor operations

- [operations/development.md](operations/development.md) — setup, commands, checks, CI and releases.
- [CONTRIBUTING.md](../CONTRIBUTING.md) — which contributions we take and what a PR needs.
- [benchmarks/README.md](../benchmarks/README.md) — the extraction and OCR benchmark corpus and harness.
- [extension/README.md](../extension/README.md) — loading and pairing the Chrome extension.

Each fact lives in the one doc above that owns its kind; link to it instead of repeating it. Most code changes need no docs change: write down only what a maintainer would get wrong without it, and when a decision changes, rewrite the text that described it. Plans and scratch notes stay outside the repo.
