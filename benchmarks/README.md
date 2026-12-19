# Benchmarks

The corpus and harness that score inkling's article extraction and OCR, and the evidence for choosing models.

Commit only files and URLs we may use for local testing, and no private or copyrighted material without permission.

## Corpus

[corpus/README.md](corpus/README.md) lists what the corpus holds and where each kind of fixture lives. `manifest.json` records every item and its expected values.

## Adding an item

1. Add the file to `corpus/`.
2. Record it in `manifest.json` with a stable `id`, its `path`, `type` and `language`, an optional `similarity_group`, `notes` on known edge cases, and the `expected` values the harness scores: title, author, search terms that must and must not match, an OCR text file, and image and embed counts. `harness/manifest.ts` defines the shape.
3. Put expected OCR text in `expected/ocr/`.
4. Run `bun run bench quality`.

## What it measures

`bun run bench quality` scores extraction against the expected values and OCR by token recall and precision, and records OCR and PDF latency with the machine it ran on. It skips the eight photo and similarity items, which have no text to score.

`bun run bench embeddings` scores embedding models on the same manifest: semantic retrieval quality (recall@1, recall@5, MRR, nDCG@10) for every search term, every item's terms together, photo descriptions against image vectors, and image-to-image similarity groups, plus download size, cold-start time, per-item and whole-corpus time, and peak RSS. Summaries are still unmeasured.

## Running the embeddings benchmark

`bun run bench embeddings [model...]` runs every model in `harness/embeddings/models.ts` unless given names: `nomic-v1.5-int8` is the app's pair through the production `createEmbeddingEngine`; the `embeddinggemma-2-*` configs run [onnx-community/embeddinggemma-2-ONNX](https://huggingface.co/onnx-community/embeddinggemma-2-ONNX), a community ONNX conversion of `google/embeddinggemma-2`, through Transformers.js with the model card's prompts (`task: search result | query: ...`, `title: ... | text: ...`), no audio encoder, and text capped at 2048 tokens like the Nomic window.

Search is semantic only: no FTS and no lexical boost. Each item's text is what the embedding job would embed, with expected OCR text standing in for engine output so OCR errors do not count against a model. An item with a text and an image vector scores its better one, as `searchItems` does. Each model runs in its own process, once to fill its cache under `.artifacts/` and once measured, so load time and peak RSS are its own. The floor columns show how many query-item scores clear search's semantic floor (0.55), which was tuned on Nomic. Results go into the embeddings section of `results/summary.md` and the `embeddings` key of `results/results-latest.json`; `bench quality` keeps both.

## Running the harness

From the repository root, run `bun run bench quality`. It serves `corpus/` over a local HTTP server so fixture pages are fetched like live pages, then:

- runs article, recipe and video items through the production URL pipeline (`ingestUrl`, Defuddle, sanitizing);
- runs PDFs through the app's PDF.js extraction and scanned-page OCR in `packages/jobs/src/pdf.ts`;
- runs image and screenshot OCR through every available engine and keeps the best-scoring result. Tesseract.js, with the app's settings from `packages/jobs/src/ocr.ts`, runs everywhere; Windows also runs the built-in `Windows.Media.Ocr` through `harness/win-ocr.ps1`.

Search terms match against the extracted title, description and text with whitespace normalized, the way a saved item is searched. OCR is scored by token recall and precision against `expected/ocr/`. Each run writes `results/results-latest.json` and `results/summary.md`, which are tracked, and a timestamped JSON copy, which git ignores.

## Findings

[results/summary.md](results/summary.md) has the latest scores. What earlier runs established:

- On Windows, JSON-LD article metadata, `<noscript>` fallback text, byline heuristics, multi-engine OCR and more legible generated fixtures took the score from 0.940 on 42 items to 0.992 on 48. The six live MacRumors articles pass at 1.000, with authors from their own JSON-LD.
- The remaining partials are OCR engine limits, not fixture errors: dense screenshot text, rotated text and stylized meme text.
- Neither OCR engine wins everywhere. Tesseract.js won on the two-column layout and the scanned PDF; Windows OCR won on the meme, handwriting, rotated image and screenshots. The harness keeps the best of both for that reason; the app runs Tesseract only.
- EmbeddingGemma 2 against the Nomic pair, on 2 Neoverse-V2 cores (Linux arm64, CPU only): Gemma ranks better everywhere except must-not terms. MRR on term queries is 0.718 (q8) and 0.706 (q4) against Nomic's 0.641; on item queries 0.939 and 0.927 against 0.823; text to image 1.000 against 0.906; image to image 1.000 against 0.750. Must-not terms still rank their item in the top 3 for 6% of pairs against Nomic's 1%. The image sets are small (8 text-to-image queries, 4 image-to-image), so read their numbers as direction, not size.
- Its cost is the blocker. At the default 280 vision tokens an image takes about 10 s against Nomic's 0.12 s, and peak RSS is 2.0 GB (q4) or 2.4 GB (q8) against 1.0 GB. A 70-token vision budget cuts that to 1.9 s and 1.6 GB but gives back the image gains (image to image MRR 0.750, like Nomic). Text is close: 0.32 s per item for q4 against 0.25 s, queries 47 ms against 33 ms. Downloads are 316 MB (q4) and 542 MB (q8) against 235 MB.
- Gemma's scores sit much higher: 91–94% of irrelevant term-query scores clear the 0.55 floor, against 9% for Nomic, so it needs its own floor before it can drive search. Nomic's text-to-image scores never clear the floor, so photos without text are never semantic matches today; every Gemma text-to-image match does.
- Switching would also need a re-embed of every item (new model ids; `TEXT_MODEL` has no backfill), Transformers.js in the app (it pins onnxruntime-node 1.30.0 against the app's 1.31.1, and the two cannot load in one process), and a GPU and x64 Windows/Mac measurement this run could not make.

## Refreshing fixtures

```sh
# Regenerate deterministic images/screenshots/PDFs and expected/ocr/*.txt
pwsh -File benchmarks/generate-corpus.ps1

# Fetch the N (default 6) newest MacRumors articles as live fixtures
bun benchmarks/fetch-macrumors.ts 6
```

The generator overwrites its files and `expected/ocr/*.txt`, and leaves the hand-written fixtures in `articles/`, `videos/` and `notes/` alone.

`fetch-macrumors.ts` re-runs are incremental: it skips articles already in
the manifest, rewrites only the `article-live-macrumors-*` entries, and
verifies every fixture through the production ingestion pipeline before
updating the manifest. Delete the `corpus/live/macrumors/*.html` files and
the `article-live-macrumors-*` manifest entries to drop them.
