# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

delegated: Windows-first Electron desktop application, with Linux packages and an Apple silicon macOS build, a React/TypeScript frontend, Node.js main, library and worker processes, and SQLite local storage; keep domain boundaries portable for a future web version.

## Users

People who collect articles, images, screenshots, notes, PDFs, quotes, and references and want to retrieve them later without maintaining a filing system.

## Product Purpose

Provide a private visual library for saving anything worth remembering and finding it later through search, visual browsing, semantic connections, and automatic collections.

## Positioning

Save without organizing. The product treats search and associative memory as the organizing system instead of requiring users to maintain folders and metadata.

## Operating Context

The primary experience is a Windows desktop application used during browsing, research, creative work, writing, and everyday information capture. Users should be able to capture quickly, continue working while processing happens in the background, and rediscover older material through visual browsing.

## Capabilities and Constraints

- Support URLs, articles, images, screenshots, PDFs, notes, quotes, and video links.
- Render specialized card types rather than generic bookmarks.
- Provide exact, OCR, structured, semantic, and visual search over local content.
- Provide Piles, filled by hand, and Trails, which update themselves from a saved search.
- Provide article reading and a full-page note editor.
- Process locally and support CPU-only operation.

## Brand Commitments

- Product name: inkling.
- Quiet, visual, private, and low-maintenance experience.
- Inspired by the product behavior and experience of mymind, while using original implementation and assets.

## Evidence on Hand

- Product behavior specification: [product-behavior.md](product-behavior.md)
- Visual system: [design.md](design.md)
- Technical decisions: [tech-stack.md](tech-stack.md)
- Benchmark corpus and harness: [benchmarks/README.md](../benchmarks/README.md)

## Product Principles

[product-behavior.md](product-behavior.md#product-principles) lists them, including the rules for AI and local-first messaging.

## Accessibility & Inclusion

- Support keyboard-first operation for capture, navigation, search, and focus states.
- Maintain readable contrast and visible focus indicators.
- Do not rely on color alone to communicate item type or state.
