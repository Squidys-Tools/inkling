import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { type PdfEvent, WorkerError, WorkerRpcs } from "@inkling/contracts/jobs";
import type { NormalizedArticle } from "@inkling/ingestion/types";
import { Effect, Queue, Stream } from "effect";
import { createEmbeddingEngine } from "./embeddings.ts";
import { extractUrlOnThread } from "./extract-url.ts";
import { createTesseractOcr } from "./ocr.ts";
import type { extractPdfTextByPages } from "./pdf.ts";
import { createVideoPoster, type ShellThumbnail } from "./video-poster.ts";

export type Ocr = {
  recognize: (image: Buffer) => Promise<string>;
  close?: () => unknown;
};
export type Embeddings = Pick<
  ReturnType<typeof createEmbeddingEngine>,
  "embedText" | "embedQuery" | "embedImage"
> & { close?: () => unknown };

export type WorkerOptions = {
  modelCacheDirectory: string;
  bundledModelDirectory?: string;
  sharedModelCacheDirectory?: string;
  ocr?: Ocr;
  embeddings?: Embeddings;
  extractPdf?: typeof extractPdfTextByPages;
  extractUrl?: (url: string) => Promise<NormalizedArticle>;
  downloadXMedia?: (url: string) => Promise<Uint8Array | null>;
  downloadArticleImage?: (url: string) => Promise<Uint8Array | null>;
  downloadBookCover?: (url: string) => Promise<Uint8Array | null>;
  downloadImage?: (
    url: string,
  ) => Promise<{ fileName: string; mimeType: string; bytes: Uint8Array }>;
  shell?: ShellThumbnail;
  videoDecoderPath?: string | null;
};

const failure = (cause: unknown) =>
  new WorkerError({
    message: cause instanceof Error ? cause.message : String(cause),
    permanent: cause instanceof Error && "permanent" in cause && cause.permanent === true,
  });
const attempt = <A>(run: () => Promise<A>) => Effect.tryPromise({ try: run, catch: failure });
const read = (path: string) => attempt(() => readFile(path));

// pdf.js and the canvas package load on first use: the canvas entry scans every
// system font, which costs seconds and crashes under Electron's Linux fontconfig.
const thumbnails = () => import("./thumbnail.ts");
const pdf = () => import("./pdf.ts");
const xPostMedia = () => import("@inkling/ingestion/x-post-media");
const articleImages = () => import("@inkling/ingestion/article-images");
const imageDownload = () => import("@inkling/ingestion/image-download");
const bookCover = () => import("@inkling/ingestion/book-cover");
const epub = () => import("./epub.ts");

async function cardThumbnail(image: Buffer) {
  const { bytes, width, height } = await (await thumbnails()).createImageThumbnail(image);
  return { bytes, width: width ?? null, height: height ?? null };
}

const vector = (embedding: { model: string; bytes: Buffer; vector: Float32Array }) => ({
  model: embedding.model,
  bytes: embedding.bytes,
  dimension: embedding.vector.length,
});

export const makeWorkerHandlers = Effect.fnUntraced(function* ({
  modelCacheDirectory,
  bundledModelDirectory,
  sharedModelCacheDirectory,
  ocr = createTesseractOcr({ cacheDirectory: join(modelCacheDirectory, "tesseract") }),
  embeddings = createEmbeddingEngine(
    modelCacheDirectory,
    bundledModelDirectory,
    sharedModelCacheDirectory,
  ),
  extractPdf,
  extractUrl = extractUrlOnThread,
  downloadXMedia = async (url) => (await xPostMedia()).downloadXPostImage(url),
  downloadArticleImage = async (url) => (await articleImages()).downloadArticleImage(url),
  downloadBookCover = async (url) => (await bookCover()).downloadBookCover(url),
  // Node's own fetch returns a redirect unfollowed, so each hop is checked first.
  downloadImage = async (url) => (await imageDownload()).downloadImage(url, fetch),
  shell,
  videoDecoderPath,
}: WorkerOptions) {
  // The process exits once these have closed.
  yield* Effect.addFinalizer(() =>
    Effect.promise(() =>
      Promise.allSettled([(async () => ocr.close?.())(), (async () => embeddings.close?.())()]),
    ),
  );

  return WorkerRpcs.of({
    recognizeImage: ({ path }) =>
      read(path).pipe(
        Effect.flatMap((image) => attempt(() => ocr.recognize(image))),
        Effect.map((text) => text.trim()),
      ),

    readPdf: ({ path, firstPageThumbnail }) =>
      Stream.callback<PdfEvent, WorkerError>((queue) =>
        Effect.gen(function* () {
          const bytes = yield* read(path);
          const extract = extractPdf ?? (yield* attempt(pdf)).extractPdfTextByPages;
          const result = yield* attempt(() =>
            extract(bytes, {
              recognize: (image) => ocr.recognize(image),
              onFirstPageThumbnail: firstPageThumbnail
                ? async (png) => {
                    const thumbnail = await cardThumbnail(png);
                    Queue.offerUnsafe(queue, { _tag: "FirstPage", thumbnail });
                  }
                : undefined,
              onProgress: (current, total, message) =>
                Queue.offerUnsafe(queue, { _tag: "Progress", current, total, message }),
            }),
          );
          const { text, engine, pages } = result;
          Queue.offerUnsafe(queue, { _tag: "Text", text, engine, pageCount: pages.length });
          yield* Queue.end(queue);
        }),
      ),

    pdfThumbnail: ({ path }) =>
      read(path).pipe(
        Effect.flatMap((bytes) =>
          attempt(async () => cardThumbnail(await (await pdf()).renderPdfFirstPage(bytes))),
        ),
      ),

    imageThumbnail: ({ path }) =>
      read(path).pipe(Effect.flatMap((image) => attempt(() => cardThumbnail(image)))),

    imagePalette: ({ path }) =>
      read(path).pipe(
        Effect.flatMap((image) =>
          attempt(async () => (await thumbnails()).dominantImageColors(image)),
        ),
      ),

    videoPoster: ({ path }) =>
      attempt(() => createVideoPoster(path, { shell, decoderPath: videoDecoderPath })).pipe(
        Effect.flatMap((png) => (png ? attempt(() => cardThumbnail(png)) : Effect.succeed(null))),
      ),

    embedText: ({ text }) => attempt(() => embeddings.embedText(text)).pipe(Effect.map(vector)),

    embedImage: ({ path }) =>
      read(path).pipe(
        Effect.flatMap((image) => attempt(() => embeddings.embedImage(image))),
        Effect.map(vector),
      ),

    embedQuery: ({ text }) =>
      attempt(() => embeddings.embedQuery(text)).pipe(
        Effect.map(({ vector }) => Array.from(vector)),
      ),

    extractUrl: ({ url }) => attempt(() => extractUrl(url)),

    downloadXMedia: ({ url }) => attempt(() => downloadXMedia(url)),
    downloadArticleImage: ({ url }) => attempt(() => downloadArticleImage(url)),
    downloadImage: ({ url }) => attempt(() => downloadImage(url)),

    readEpub: ({ path }) =>
      read(path).pipe(
        Effect.flatMap((bytes) =>
          attempt(async () => {
            const { cover, ...book } = (await epub()).readEpubContents(bytes);
            // A cover the decoder refuses leaves the book its metadata and the drawn cover.
            const thumbnail = cover ? await cardThumbnail(cover).catch(() => null) : null;
            return { ...book, cover: thumbnail };
          }),
        ),
      ),

    bookCover: ({ url }) =>
      attempt(() => downloadBookCover(url)).pipe(
        Effect.flatMap((bytes) =>
          bytes ? attempt(() => cardThumbnail(Buffer.from(bytes))) : Effect.succeed(null),
        ),
      ),
  });
});

export const workerHandlersLayer = (options: WorkerOptions) =>
  WorkerRpcs.toLayer(makeWorkerHandlers(options));
