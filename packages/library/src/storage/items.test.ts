import { afterAll, afterEach, expect, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { join } from "node:path";
import { TEXT_MODEL } from "@inkling/contracts/jobs";
import { URL_ENRICHMENT_JOB } from "./jobs.ts";
import { isSampleSql } from "./shared.ts";
import {
  closeAll,
  count,
  ids,
  removeTemporaryRoots,
  temporaryLibrary,
  trackedLibrary,
  vector,
} from "./test-helpers.ts";
import type { TestLibrary } from "./test-library.ts";

async function enrichUrl(library: TestLibrary, itemId: string, article: object) {
  const workerId = `url-test-${randomUUID()}`;
  const job = await library.jobs.claimNext(workerId);
  if (!job) throw new Error("URL enrichment job was not available");
  expect(job).toMatchObject({ itemId, kind: URL_ENRICHMENT_JOB, status: "processing" });
  expect(await library.applyUrlEnrichment(job.id, workerId, article)).toBe(true);
  expect(await library.jobs.complete(job.id, workerId)).toBe(true);
}

afterEach(closeAll);
afterAll(removeTemporaryRoots);

test("list rows keep card fields while full content stays available by item id", async () => {
  const { root, library } = await temporaryLibrary();
  const article = await library.captureUrl({
    sourceUrl: "https://example.com/reader",
    captureSource: "quick link",
    title: "A saved article",
  });
  await enrichUrl(library, article.id, {
    canonicalUrl: "https://example.com/reader",
    title: "An extracted title",
    description: "A short card summary.",
    text: "indextextneedle",
    html: "<article><p>indexhtmlneedle</p></article>",
    author: "A. Reader",
    publishedDate: "2026-10-18",
    extractor: "defuddle",
    imageUrls: [],
    imageDimensions: [],
    safeEmbeds: [],
  });
  const note = await library.createNote({
    title: "A saved note",
    body: "Private **note** on snake_case &amp; body.",
  });
  library.db
    .prepare("UPDATE items SET ocr_text = ? WHERE id = ?")
    .run("OCR-PRIVATE-".repeat(100), article.id);
  await library.storeEmbedding(article.id, "text", TEXT_MODEL, vector([1, 0]), 2);
  await library.storeEmbedding(note.id, "text", TEXT_MODEL, vector([0.9, Math.sqrt(0.19)]), 2);
  const active = await library.listActiveItems();
  const articleCard = active.find((item) => item.id === article.id);
  const noteCard = active.find((item) => item.id === note.id);

  expect(articleCard).toMatchObject({
    id: article.id,
    kind: "url",
    title: "A saved article",
    description: "A short card summary.",
    hasArticleContent: true,
    metadata: { imageUrls: [], imageDimensions: [] },
  });
  expect(articleCard).not.toHaveProperty("body");
  expect(articleCard).not.toHaveProperty("bodyFormat");
  expect(articleCard?.updatedAt).toBe((await library.getItem(article.id))?.updatedAt);
  expect(articleCard?.ocrText).toHaveLength(180);
  for (const field of ["html", "text", "extractedText", "author", "publishedDate"]) {
    expect(articleCard?.metadata).not.toHaveProperty(field);
  }
  expect(JSON.stringify(articleCard)).not.toContain("indexhtmlneedle");
  expect(JSON.stringify(articleCard)).not.toContain("indextextneedle");
  expect(noteCard).not.toHaveProperty("body");
  expect(noteCard?.description).toBe("Private note on snake_case & body.");
  const textSearch = await library.searchItems("indextextneedle");
  const smartSpace = await library.createSpace({ name: "Reading", query: { kind: "article" } });
  const regularSpace = await library.createSpace({ name: "Saved", kind: "regular" });
  if (!smartSpace || !regularSpace) throw new Error("Spaces were not created");
  await library.addSpaceItem(regularSpace.id, article.id);
  expect(ids(textSearch)).toContain(article.id);
  expect(textSearch[0]).not.toHaveProperty("body");
  expect(textSearch[0]?.metadata).not.toHaveProperty("html");
  expect(textSearch[0]?.metadata).not.toHaveProperty("text");
  expect(ids(await library.listSpaceItems(smartSpace.id))).toEqual([article.id]);
  expect(ids(await library.listSpaceItems(regularSpace.id))).toEqual([article.id]);
  const similarItems = await library.searchSimilar(article.id, "text");
  expect(ids(similarItems)).toEqual([note.id]);
  expect(similarItems[0]).not.toHaveProperty("body");
  const withoutFts = await trackedLibrary(join(root, "library.sqlite3"), { useFts5: false });
  const fallbackSearch = await withoutFts.searchItems("indextextneedle");
  expect(ids(fallbackSearch)).toContain(article.id);
  expect(fallbackSearch[0]).not.toHaveProperty("body");
  expect(fallbackSearch[0]?.metadata).not.toHaveProperty("html");
  await library.archiveItem(article.id);
  const archivedCard = (await library.listArchivedItems()).find((item) => item.id === article.id);
  expect(archivedCard?.metadata).not.toHaveProperty("html");
  expect(archivedCard?.hasArticleContent).toBe(true);
  expect(await library.getItemCards([article.id, "missing-item"])).toMatchObject([
    { id: article.id, archived: true },
  ]);
  expect(await library.getItem(article.id)).toMatchObject({
    metadata: {
      html: "<article><p>indexhtmlneedle</p></article>",
      text: "indextextneedle",
      extractedText: "indextextneedle",
    },
  });
  expect(await library.getItem(note.id)).toMatchObject({
    body: "Private **note** on snake_case &amp; body.",
  });
  expect(await library.getItem("missing-item")).toBeNull();
});

test("URL capture commits the fallback item with a pending enrichment job", async () => {
  const events: string[] = [];
  const { library } = await temporaryLibrary({
    jobQueue: { onUpdated: (id: string) => events.push(id) },
  });

  const item = await library.captureUrl({
    sourceUrl: "https://example.com/article",
    captureSource: "quick link",
  });

  expect(item).toMatchObject({
    kind: "url",
    title: "example.com",
    description: null,
    sourceUrl: "https://example.com/article",
    sourceLabel: "example.com",
    metadata: { captureSource: "quick link", text: "", html: "" },
  });
  expect(await library.jobs.getForItem(item.id)).toMatchObject([
    { kind: URL_ENRICHMENT_JOB, status: "pending" },
  ]);
  expect(events).toEqual([item.id]);
});

test("URL capture rolls back the item and its announcement when its job cannot be queued", async () => {
  const events: string[] = [];
  const { library } = await temporaryLibrary({
    jobQueue: { onUpdated: (id: string) => events.push(id) },
  });
  library.db.exec(`CREATE TRIGGER reject_jobs BEFORE INSERT ON jobs BEGIN
    SELECT RAISE(ABORT, 'queue unavailable');
  END;`);

  await expect(
    library.captureUrl({ sourceUrl: "https://example.com/article", captureSource: "quick link" }),
  ).rejects.toThrow("queue unavailable");
  expect(count(library, "items")).toBe(0);
  expect(count(library, "jobs")).toBe(0);
  expect(events).toEqual([]);
});

test("update_item refuses a source URL that is not HTTP or HTTPS", async () => {
  const { library } = await temporaryLibrary();
  const note = await library.createNote({ title: "Saved", body: "Body" });

  await expect(
    library.updateItem({ id: note.id, sourceUrl: "javascript:alert(1)" }),
  ).rejects.toThrow("sourceUrl must use HTTP or HTTPS");
  expect((await library.getItem(note.id))?.sourceUrl).toBeNull();
});

test("a note on any item is kept verbatim apart from extracted text, found by search and re-embedded", async () => {
  for (const useFts5 of [true, false]) {
    const { library } = await temporaryLibrary({ useFts5 });
    const page = await library.captureUrl({ sourceUrl: "https://example.com/cabins" });
    const words = "  Where we stayed, ask about the\nlakeside sauna  ";
    await library.updateItem({ id: page.id, note: words });

    expect(ids(await library.searchItems("sauna"))).toEqual([page.id]);
    expect(ids(await library.searchItems("lakeside sauna"))).toEqual([page.id]);
    // Extraction writes the page's own words and never the user's.
    await enrichUrl(library, page.id, {
      canonicalUrl: "https://example.com/cabins",
      title: "Cabins by the lake",
      description: "Extracted summary",
      text: "Article text",
    });
    const item = await library.getItem(page.id);
    expect(item).toMatchObject({ note: words, description: "Extracted summary" });
    expect(await library.jobs.getForItem(page.id)).toContainEqual(
      expect.objectContaining({ kind: "generate_embedding", status: "pending" }),
    );

    await library.updateItem({ id: page.id, note: "" });
    expect((await library.getItem(page.id))?.note).toBe("");
    expect(ids(await library.searchItems("sauna"))).toEqual([]);

    const note = await library.createNote({ body: "Its words are its body" });
    await expect(library.updateItem({ id: note.id, note: "A second note" })).rejects.toThrow(
      "a note keeps its words in its body",
    );
  }
});

test("kind counts follow the card kinds, skip archived items and survive broken metadata", async () => {
  const { library } = await temporaryLibrary();
  await library.createNote({ title: "A note", body: "text" });
  await library.createNote({ title: "Another note", body: "more" });
  await library.createQuote({ body: "A quote worth keeping" });
  await library.captureUrl({ sourceUrl: "https://example.com/read", captureSource: "quick link" });
  await library.captureUrl({
    sourceUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    captureSource: "quick link",
  });
  const post = await library.captureUrl({
    sourceUrl: "https://x.com/someone/status/1",
    captureSource: "quick link",
  });
  const broken = await library.captureUrl({
    sourceUrl: "https://example.com/broken",
    captureSource: "quick link",
  });
  const archived = await library.createNote({ title: "Gone", body: "archived" });
  library.db.prepare("UPDATE items SET metadata = ? WHERE id = ?").run(
    JSON.stringify({
      social: { provider: "x", postUrl: "https://x.com/someone/status/1", postId: "1" },
    }),
    post.id,
  );
  library.db.prepare("UPDATE items SET metadata = 'not json' WHERE id = ?").run(broken.id);
  await library.archiveItem(archived.id);

  expect(await library.kindCounts()).toEqual([
    { kind: "Article", count: 2 },
    { kind: "Note", count: 2 },
    { kind: "Quote", count: 1 },
    { kind: "Video", count: 1 },
    { kind: "Post", count: 1 },
  ]);
});

test("deleting the archive deletes only archived items, and their Space memberships", async () => {
  const { library } = await temporaryLibrary();
  const kept = await library.createNote({ title: "Kept", body: "still here" });
  const first = await library.createNote({ title: "First", body: "archived" });
  const second = await library.createNote({ title: "Second", body: "also archived" });
  const filed = await library.createSpace({ name: "Filed", kind: "regular" });
  await library.addSpaceItem(filed.id, kept.id);
  await library.addSpaceItem(filed.id, first.id);
  await library.archiveItem(first.id);
  await library.archiveItem(second.id);

  expect([...(await library.deleteArchived())].sort()).toEqual([first.id, second.id].sort());
  expect(count(library, "items")).toBe(1);
  expect(ids(await library.listSpaceItems(filed.id))).toEqual([kept.id]);
  expect(await library.deleteArchived()).toEqual([]);
});

test("archiving many moves only what it changes, all or none, and its answer undoes it", async () => {
  const { library } = await temporaryLibrary();
  const first = await library.createNote({ title: "First", body: "first" });
  const second = await library.createNote({ title: "Second", body: "second" });
  const already = await library.createNote({ title: "Already", body: "already archived" });
  await library.archiveItem(already.id);

  const moved = await library.archiveItems([first.id, second.id, already.id, "missing"], true);
  expect(ids(moved).sort()).toEqual([first.id, second.id].sort());
  expect(moved.every((card) => card.archived)).toBe(true);
  expect(ids(await library.listActiveItems())).toEqual([]);

  // Undo moves back the answer only: the item archived before stays archived.
  await library.archiveItems(ids(moved), false);
  expect(ids(await library.listActiveItems()).sort()).toEqual([first.id, second.id].sort());
  expect(ids(await library.listArchivedItems())).toEqual([already.id]);

  library.db.exec(`CREATE TRIGGER refuse_second BEFORE UPDATE ON items
    WHEN NEW.id = '${second.id}' BEGIN SELECT RAISE(ABORT, 'refused'); END`);
  await expect(library.archiveItems([first.id, second.id], true)).rejects.toThrow();
  expect(ids(await library.listActiveItems()).sort()).toEqual([first.id, second.id].sort());
  expect(await library.archiveItems([], true)).toEqual([]);
});

test("removing samples deletes only items still marked as samples", async () => {
  const { library } = await temporaryLibrary();
  const mine = await library.createNote({ body: "my own note" });
  const claimed = await library.createNote({ body: "claims", metadata: { sample: true } });
  const patched = await library.createNote({ body: "patched later" });
  await library.updateItem({ id: patched.id, metadataPatch: { sample: true } });
  const note = await library.createNote({ body: "a sample note", sample: true });
  const quote = await library.createQuote({ body: "A sample quote", sample: true });
  const image = await library.saveFile({
    fileName: "sample.png",
    mimeType: "image/png",
    bytes: new TextEncoder().encode("sample image"),
    sample: true,
  });
  const archived = await library.createNote({ body: "an archived sample", sample: true });
  await library.archiveItem(archived.id);
  // The user saving a sample again, or writing in one, makes it theirs.
  const resaved = await library.createQuote({ body: "Saved twice", sample: true });
  expect(await library.createQuote({ body: "Saved twice" })).toMatchObject({ id: resaved.id });
  const renamed = await library.createNote({ body: "renamed sample", sample: true });
  await library.updateItem({ id: renamed.id, title: "Mine now" });
  // Saving a sample the user already has leaves their item unmarked.
  expect(await library.createNote({ body: "my own note", sample: true })).toMatchObject({
    _tag: "existing",
    id: mine.id,
  });
  // A metadata write keeps a sample's mark.
  await library.updateItem({ id: note.id, metadata: { text: "replaced" } });

  expect(await library.sampleCount()).toBe(4);
  const plan = library.db
    .prepare(`EXPLAIN QUERY PLAN SELECT COUNT(*) FROM items WHERE ${isSampleSql}`)
    .all();
  expect(plan.map((row) => row.detail).join(" ")).toContain("idx_items_sample");
  const filed = await library.createSpace({ name: "Filed", kind: "regular" });
  await library.addSpaceItem(filed.id, quote.id);
  expect([...(await library.removeSamples())].sort()).toEqual(
    [note.id, quote.id, image.id, archived.id].sort(),
  );
  expect(ids(await library.listActiveItems()).sort()).toEqual(
    [mine.id, claimed.id, patched.id, resaved.id, renamed.id].sort(),
  );
  expect(await library.listSpaceItems(filed.id)).toEqual([]);
  expect(await library.sampleCount()).toBe(0);
  expect(await library.removeSamples()).toEqual([]);
});

test("a page captured again answers the item it repeats, or restores it from the archive, never a quote", async () => {
  const { library } = await temporaryLibrary();
  const quote = await library.createQuote({ body: "Cited", sourceUrl: "https://example.com/a" });
  const first = await library.captureUrl({ sourceUrl: "https://example.com/a?id=1" });
  expect(first).toMatchObject({ _tag: "created" });
  expect(first.id).not.toBe(quote.id);
  await library.updateItem({ id: first.id, title: "My title" });

  // Two at once: the lookup and the insert share one transaction, so they make one item.
  const [again, alongside] = await Promise.all([
    library.captureUrl({ sourceUrl: "HTTPS://Example.com:443/a/?utm_source=feed&id=1#top" }),
    library.captureUrl({ sourceUrl: "http://example.com/a?id=1&fbclid=x", title: "Other" }),
  ]);
  for (const repeat of [again, alongside])
    expect(repeat).toMatchObject({
      id: first.id,
      _tag: "existing",
      title: "My title",
    });
  expect(count(library, "items")).toBe(2);
  expect(
    (await library.jobs.getForItem(first.id)).filter((job) => job.kind === URL_ENRICHMENT_JOB),
  ).toHaveLength(1);

  expect((await library.captureUrl({ sourceUrl: "https://example.com/a?id=2" }))._tag).toBe(
    "created",
  );
  await library.archiveItem(first.id);
  const restored = await library.captureUrl({ sourceUrl: "https://example.com/a?id=1" });
  expect(restored).toMatchObject({ id: first.id, _tag: "restored", archived: false });
  expect(count(library, "items")).toBe(3);
});

test("identical notes and quotes captured at once make one item each, and archived ones restore", async () => {
  const { library } = await temporaryLibrary();

  const [note, alongsideNote] = await Promise.all([
    library.createNote({ body: "exactly these words" }),
    library.createNote({ body: "exactly these words" }),
  ]);
  expect([note._tag, alongsideNote._tag].sort()).toEqual(["created", "existing"]);
  expect(alongsideNote.id).toBe(note.id);
  expect(count(library, "items")).toBe(1);

  const withTrailingSpace = await library.createNote({ body: "exactly these words " });
  expect(withTrailingSpace._tag).toBe("created");
  expect(withTrailingSpace.id).not.toBe(note.id);

  const [quote, alongsideQuote] = await Promise.all([
    library.createQuote({
      body: "  repeated words  ",
      attribution: "First spelling",
      sourceUrl: "https://example.com/story#comments",
    }),
    library.createQuote({
      body: "repeated words",
      attribution: "Another spelling",
      sourceUrl: "HTTPS://example.com:443/story",
    }),
  ]);
  expect([quote._tag, alongsideQuote._tag].sort()).toEqual(["created", "existing"]);
  expect(alongsideQuote.id).toBe(quote.id);
  expect(count(library, "items")).toBe(3);

  await library.archiveItem(note.id);
  const restoredNote = await library.createNote({ body: "exactly these words" });
  expect(restoredNote).toMatchObject({ id: note.id, _tag: "restored", archived: false });
  await library.archiveItem(quote.id);
  const restoredQuote = await library.createQuote({
    body: "repeated words",
    sourceUrl: "https://example.com/story",
  });
  expect(restoredQuote).toMatchObject({ id: quote.id, _tag: "restored", archived: false });
  expect(count(library, "items")).toBe(3);
});

test("editing a note moves its fingerprint, so the old text can be saved again", async () => {
  const { library } = await temporaryLibrary();
  const note = await library.createNote({ body: "before the edit" });
  expect(note._tag).toBe("created");
  await library.updateItem({ id: note.id, body: "after the edit" });

  expect(await library.createNote({ body: "after the edit" })).toMatchObject({
    id: note.id,
    _tag: "existing",
  });
  expect((await library.createNote({ body: "before the edit" }))._tag).toBe("created");
});

test("editing a note preserves exact whitespace in storage and identity", async () => {
  const { library } = await temporaryLibrary();
  const note = await library.createNote({ body: "before the edit" });
  const exact = "  after the edit  \n";
  await library.updateItem({ id: note.id, body: exact });

  expect((await library.getItem(note.id))?.body).toBe(exact);
  expect(await library.createNote({ body: exact })).toMatchObject({
    id: note.id,
    _tag: "existing",
  });
  expect((await library.createNote({ body: exact.trim() }))._tag).toBe("created");
});

test("updating a quote source moves its fingerprint and archived duplicates still restore", async () => {
  const { library } = await temporaryLibrary();
  const quote = await library.createQuote({
    body: "quoted words",
    sourceUrl: "https://example.com/first",
  });
  expect(quote._tag).toBe("created");

  await library.updateItem({ id: quote.id, sourceUrl: "https://example.com/second" });

  expect(
    await library.createQuote({ body: "quoted words", sourceUrl: "https://example.com/second" }),
  ).toMatchObject({ id: quote.id, _tag: "existing" });
  expect(count(library, "items")).toBe(1);

  await library.archiveItem(quote.id);
  expect(
    await library.createQuote({ body: "quoted words", sourceUrl: "https://example.com/second" }),
  ).toMatchObject({ id: quote.id, _tag: "restored", archived: false });
  expect(count(library, "items")).toBe(1);
});
