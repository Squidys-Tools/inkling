import { expect, test } from "bun:test";
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { openLibraryCoverUrl } from "@inkling/ingestion/book";
import { container, opf, zip } from "@inkling/jobs/test-fixtures";
import sharp from "sharp";
import { ARTICLE_IMAGES_JOB, BOOK_COVER_JOB, IMAGE_PALETTE_JOB } from "../storage/jobs.ts";
import type { TestLibrary } from "../storage/test-library.ts";
import { cleanUpJobTests, createJobs, temporaryLibrary, thumbnailLane } from "./test-jobs.ts";

cleanUpJobTests();

const picture = (width: number, height: number) =>
  sharp({ create: { width, height, channels: 3, background: "#1f4a4a" } })
    .png()
    .toBuffer();

const bookUrl = "https://www.goodreads.com/book/show/1-the-quiet-coast";
const isbn = "9780306406157";
const bookArticle = (sourceUrl: string, coverUrls: string[]) => ({
  sourceUrl,
  fetchedUrl: sourceUrl,
  canonicalUrl: sourceUrl,
  title: "The Quiet Coast",
  description: "A novel about a coast.",
  text: "",
  html: "",
  author: "Ines Halvorsen",
  publishedDate: null,
  imageUrls: [],
  imageDimensions: [],
  safeEmbeds: [],
  extractor: "fallback" as const,
  book: { isbn, coverUrls, pages: 416 },
});

const jobStatus = (library: TestLibrary, kind: string) =>
  library.db.prepare("SELECT status FROM jobs WHERE kind = ?").all(kind);

test("a saved book page becomes a Book whose cover skips the page's banner for its real cover", async () => {
  const { root, library } = await temporaryLibrary();
  const captured = await library.captureUrl({ sourceUrl: bookUrl, captureSource: "quick link" });
  const requested: string[] = [];
  const jobs = await createJobs(root, {
    extractUrl: async (sourceUrl) => ({
      ...bookArticle(sourceUrl, [
        "https://cdn.example.com/banner.jpg",
        "https://cdn.example.com/cover.jpg",
      ]),
      imageUrls: ["https://cdn.example.com/banner.jpg"],
    }),
    downloadBookCover: async (url) => {
      requested.push(url);
      return url.includes("banner") ? picture(1200, 630) : picture(200, 300);
    },
  });
  await (await library.worker({ processors: jobs.processors })).drain();
  const enriched = await library.getItem(captured.id);
  expect(enriched).toMatchObject({ kind: "book", title: "The Quiet Coast", thumbnailPath: null });
  expect(enriched?.metadata).toMatchObject({ author: "Ines Halvorsen", book: { isbn } });
  expect(jobStatus(library, BOOK_COVER_JOB)).toEqual([{ status: "pending" }]);
  // A book page's pictures are shop banners; the book keeps its cover, not an offline page.
  expect(jobStatus(library, ARTICLE_IMAGES_JOB)).toEqual([]);

  await (await thumbnailLane(library, jobs)).drain();

  const item = await library.getItem(captured.id);
  expect(item?.thumbnailPath).toBe(`assets/items/${captured.id}/thumbnail.webp`);
  expect(item?.metadata).toMatchObject({ mediaWidth: 200, mediaHeight: 300 });
  // The page had a cover, so Open Library was never asked.
  expect(requested).toEqual([
    "https://cdn.example.com/banner.jpg",
    "https://cdn.example.com/cover.jpg",
  ]);
  expect(jobStatus(library, IMAGE_PALETTE_JOB)).toEqual([{ status: "pending" }]);
  expect(await library.kindCounts()).toEqual([{ kind: "Book", count: 1 }]);
  // Search reaches a book by its author. The card carries the author, for its drawn cover, and
  // the page count, for its thickness, but not the page's cover URLs.
  const cards = await library.searchItems("halvorsen", 20);
  expect(cards.map((card) => card.id)).toEqual([captured.id]);
  expect(cards[0].metadata).toMatchObject({ author: "Ines Halvorsen", book: { pages: 416 } });
  expect(cards[0].metadata.book).toEqual({ pages: 416 });
});

test("a book page with no usable cover falls back to Open Library by ISBN", async () => {
  const { root, library } = await temporaryLibrary();
  const captured = await library.captureUrl({ sourceUrl: bookUrl, captureSource: "quick link" });
  const requested: string[] = [];
  const jobs = await createJobs(root, {
    extractUrl: async (sourceUrl) => bookArticle(sourceUrl, ["https://cdn.example.com/logo.png"]),
    downloadBookCover: async (url) => {
      requested.push(url);
      return url.includes("logo") ? picture(300, 300) : picture(180, 280);
    },
  });
  await (await library.worker({ processors: jobs.processors })).drain();
  await (await thumbnailLane(library, jobs)).drain();
  expect(requested).toEqual(["https://cdn.example.com/logo.png", openLibraryCoverUrl(isbn)]);
  expect((await library.getItem(captured.id))?.thumbnailPath).not.toBeNull();
});

test("a book with no cover anywhere keeps its drawn cover; a network failure retries", async () => {
  const { root, library } = await temporaryLibrary();
  const captured = await library.captureUrl({ sourceUrl: bookUrl, captureSource: "quick link" });
  let failures = 1;
  const jobs = await createJobs(root, {
    extractUrl: async (sourceUrl) => bookArticle(sourceUrl, []),
    downloadBookCover: async () => {
      if (failures-- > 0) throw new Error("socket hang up");
      return null;
    },
  });
  await (await library.worker({ processors: jobs.processors })).drain();
  await (await thumbnailLane(library, jobs)).drain();
  // The first run failed on the network and the retry found Open Library had no cover.
  expect(jobStatus(library, BOOK_COVER_JOB)).toEqual([{ status: "completed" }]);
  expect((await library.getItem(captured.id))?.thumbnailPath).toBeNull();
});

const epub = async (metadata: string, withCover: boolean) =>
  zip({
    "META-INF/container.xml": container("OEBPS/content.opf"),
    "OEBPS/content.opf": opf(
      metadata,
      withCover
        ? `<item id="c" href="cover.png" media-type="image/png" properties="cover-image"/>`
        : "",
    ),
    ...(withCover ? { "OEBPS/cover.png": await picture(160, 240) } : {}),
  });

test("an EPUB is a Book titled by its metadata, with the cover from inside the file", async () => {
  const { root, library } = await temporaryLibrary();
  const bytes = await epub(
    `<dc:title>Notes on Weather</dc:title><dc:creator>Sara Lind</dc:creator>
     <dc:description>Clouds, mostly.</dc:description>`,
    true,
  );
  const saved = await library.saveFile({
    fileName: "notes-on-weather.epub",
    mimeType: null,
    bytes,
  });
  expect(saved.kind).toBe("book");
  const requested: string[] = [];
  const jobs = await createJobs(root, {
    downloadBookCover: async (url) => {
      requested.push(url);
      return null;
    },
  });
  await (await thumbnailLane(library, jobs)).drain();

  const item = await library.getItem(saved.id);
  expect(item).toMatchObject({
    title: "Notes on Weather",
    description: "Clouds, mostly.",
    thumbnailPath: `assets/items/${saved.id}/thumbnail.webp`,
  });
  expect(item?.metadata.author).toBe("Sara Lind");
  expect(requested).toEqual([]);
  expect(readdirSync(join(root, "assets", "items", saved.id)).sort()).toEqual([
    "notes-on-weather.epub",
    "thumbnail.webp",
  ]);
});

test("an EPUB with no cover looks its ISBN up, and keeps a title the user already gave it", async () => {
  const { root, library } = await temporaryLibrary();
  const bytes = await epub(
    `<dc:title>Notes on Weather</dc:title><dc:identifier>urn:isbn:0306406152</dc:identifier>`,
    false,
  );
  const saved = await library.saveFile({
    fileName: "weather.epub",
    mimeType: "application/epub+zip",
    bytes,
  });
  await library.updateItem({ id: saved.id, title: "Grandma's weather book" });
  const requested: string[] = [];
  const jobs = await createJobs(root, {
    downloadBookCover: async (url) => {
      requested.push(url);
      return picture(200, 310);
    },
  });
  await (await thumbnailLane(library, jobs)).drain();
  const item = await library.getItem(saved.id);
  expect(item?.title).toBe("Grandma's weather book");
  expect(item?.metadata.book).toEqual({ coverUrls: [], isbn });
  expect(requested).toEqual([openLibraryCoverUrl(isbn)]);
  expect(item?.thumbnailPath).not.toBeNull();
});
