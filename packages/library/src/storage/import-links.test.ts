import { afterAll, afterEach, expect, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { URL_ENRICHMENT_JOB } from "./jobs.ts";
import { closeAll, count, ids, removeTemporaryRoots, temporaryLibrary } from "./test-helpers.ts";
import type { TestLibrary } from "./test-library.ts";

afterEach(closeAll);
afterAll(removeTemporaryRoots);

const pocket = {
  from: "Pocket",
  links: [
    {
      url: "https://example.com/soup?utm_source=pocket",
      title: "My soup list",
      savedAt: Date.UTC(2021, 0, 2),
      tags: ["cooking", "winter"],
      folder: ["Kitchen", "Soups"],
    },
    { url: "https://example.org/untitled", note: "read before the trip" },
    { url: "javascript:alert(1)", title: "Bookmarklet" },
    { url: "https://example.com/soup", title: "The same page again" },
    { url: "https://example.net/future", savedAt: Date.now() + 10 * 86_400_000 },
  ],
};

const rows = (library: TestLibrary) =>
  library.db
    .prepare(
      `SELECT id, kind, title, source_url, source_label, created_at, updated_at, metadata
       FROM items ORDER BY source_url`,
    )
    .all() as {
    id: string;
    kind: string;
    title: string;
    source_url: string;
    source_label: string;
    created_at: number;
    updated_at: number;
    metadata: string;
  }[];

async function enrich(library: TestLibrary, article: object) {
  const workerId = `import-test-${randomUUID()}`;
  // Reading a page queues its embedding, which can share a millisecond with the next import's
  // read and then be claimed first, so claim the read itself.
  const job = await library.jobs.claimNext(workerId, [URL_ENRICHMENT_JOB]);
  if (!job) throw new Error("no enrichment job was queued");
  expect(job.kind).toBe(URL_ENRICHMENT_JOB);
  expect(await library.applyUrlEnrichment(job.id, workerId, article)).toBe(true);
  expect(await library.jobs.complete(job.id, workerId)).toBe(true);
  return job.itemId;
}

test("a dry run counts what an import would add and writes nothing", async () => {
  const { library } = await temporaryLibrary();
  await library.captureUrl({ sourceUrl: "https://example.org/untitled#top" });
  expect(await library.importLinks({ ...pocket, dryRun: true })).toEqual({
    batch: null,
    added: 2,
    // The repeat of the soup page, and the page captured before.
    existing: 2,
    rejected: 1,
  });
  expect(count(library, "items")).toBe(1);
  expect(count(library, "jobs")).toBe(1);
});

test("imported links become link items at once, dated when saved, with one queued read each", async () => {
  const { library } = await temporaryLibrary();
  const before = Date.now();
  const report = await library.importLinks(pocket);
  expect(report).toMatchObject({ added: 3, existing: 1, rejected: 1 });
  expect(report.batch).toBeString();

  const [soup, future, untitled] = rows(library);
  expect(soup).toMatchObject({
    kind: "url",
    title: "My soup list",
    source_url: "https://example.com/soup?utm_source=pocket",
    source_label: "example.com",
    created_at: Date.UTC(2021, 0, 2),
  });
  // A date in the future is no saved date.
  expect(future.created_at).toBeGreaterThanOrEqual(before);
  expect(untitled.title).toBe("example.org");
  // Every item arrives at the same moment, so the import shows at the top, newest saves first.
  expect(new Set([soup, untitled, future].map((row) => row.updated_at)).size).toBe(1);
  expect(JSON.parse(soup.metadata).imported).toEqual({
    from: "Pocket",
    batch: report.batch,
    at: soup.updated_at,
    tags: ["cooking", "winter"],
    folder: ["Kitchen", "Soups"],
  });
  expect(JSON.parse(untitled.metadata).imported.note).toBe("read before the trip");

  // Queued only: nothing here reads a page.
  const jobs = library.db.prepare("SELECT kind, status FROM jobs").all();
  expect(jobs).toEqual(
    Array.from({ length: 3 }, () => ({ kind: URL_ENRICHMENT_JOB, status: "pending" })),
  );

  // Importing the same file again adds nothing.
  expect(await library.importLinks(pocket)).toEqual({
    batch: null,
    added: 0,
    existing: 4,
    rejected: 1,
  });
});

test("a page read after import keeps the other app's title, and does not move its card", async () => {
  const { library } = await temporaryLibrary();
  await library.importLinks({
    from: "Raindrop",
    links: [{ url: "https://example.com/kept", title: "My own title" }],
  });
  const [before] = rows(library);
  await enrich(library, {
    canonicalUrl: "https://example.com/kept",
    title: "The page's title",
    description: "What the page says about itself.",
  });
  const [after] = rows(library);
  expect(after.title).toBe("My own title");
  expect(after.updated_at).toBe(before.updated_at);

  await library.importLinks({ from: "Raindrop", links: [{ url: "https://example.com/bare" }] });
  await enrich(library, { canonicalUrl: "https://example.com/bare", title: "Filled in" });
  expect(rows(library).find((row) => row.source_url === "https://example.com/bare")?.title).toBe(
    "Filled in",
  );
});

for (const useFts5 of [true, false])
  test(`search finds an imported link by its tags, folder and note (FTS ${useFts5})`, async () => {
    const { library } = await temporaryLibrary({ useFts5 });
    await library.importLinks({
      from: "your bookmarks",
      links: [
        { url: "https://example.com/a", title: "A", tags: ["dovetails"], folder: ["Woodworking"] },
        { url: "https://example.com/b", title: "B", note: "ask Sam about the marquetry" },
      ],
    });
    const [a, b] = rows(library);
    expect(ids(await library.searchItems("dovetails", 10, null))).toEqual([a.id]);
    expect(ids(await library.searchItems("woodworking", 10, null))).toEqual([a.id]);
    expect(ids(await library.searchItems("marquetry", 10, null))).toEqual([b.id]);
    // Bookkeeping is not searchable.
    expect(await library.searchItems("bookmarks", 10, null)).toEqual([]);
  });

test("undo deletes exactly one import's items, and nothing captured or imported apart", async () => {
  const { library } = await temporaryLibrary();
  const captured = await library.captureUrl({ sourceUrl: "https://example.com/mine" });
  const first = await library.importLinks({
    from: "Pocket",
    links: [{ url: "https://example.com/1" }, { url: "https://example.com/mine" }],
  });
  const second = await library.importLinks({
    from: "Pocket",
    links: [{ url: "https://example.com/2" }],
  });
  const { removed, kept } = await library.undoLinkImport(first.batch!);
  expect(removed).toHaveLength(1);
  expect(kept).toBe(0);
  expect(rows(library).map((row) => row.source_url)).toEqual([
    "https://example.com/2",
    "https://example.com/mine",
  ]);
  expect(rows(library).find((row) => row.source_url.endsWith("/mine"))?.id).toBe(captured.id);
  // Its queued reads go with it.
  expect(
    library.db.prepare("SELECT COUNT(*) AS n FROM jobs WHERE item_id = ?").get(removed[0]),
  ).toEqual({ n: 0 });
  expect(await library.undoLinkImport(first.batch!)).toEqual({ removed: [], kept: 0 });
  expect((await library.undoLinkImport(second.batch!)).removed).toHaveLength(1);
});

test("undo keeps the links the user renamed, archived or filed in a Space since", async () => {
  const { library } = await temporaryLibrary();
  expect(await library.lastLinkImport()).toBeNull();
  const report = await library.importLinks({
    from: "Raindrop",
    links: [1, 2, 3, 4, 5].map((n) => ({ url: `https://example.com/${n}` })),
  });
  // Reading a page is not the user's doing: it leaves the item removable.
  const workerId = `import-test-${randomUUID()}`;
  const job = (await library.jobs.claimNext(workerId))!;
  const read = rows(library).find((row) => row.id === job.itemId)!;
  await library.applyUrlEnrichment(job.id, workerId, {
    canonicalUrl: read.source_url,
    title: "Read",
  });
  const [renamed, archived, filed, untouched] = rows(library).filter((row) => row.id !== read.id);
  // The import ran a minute ago, so the edits below cannot share its millisecond.
  library.db.exec(`UPDATE items SET updated_at = updated_at - 60000,
    metadata = json_set(metadata, '$.imported.at', json_extract(metadata, '$.imported.at') - 60000)`);
  await library.updateItem({ id: renamed.id, title: "My name for it" });
  await library.archiveItem(archived.id);
  const space = await library.createSpace({ name: "Keep", kind: "regular" });
  await library.addSpaceItem(space.id, filed.id);

  expect(await library.lastLinkImport()).toMatchObject({
    batch: report.batch,
    from: "Raindrop",
    count: 2,
    kept: 3,
  });
  const undone = await library.undoLinkImport(report.batch!);
  expect(undone.removed.toSorted()).toEqual([read.id, untouched.id].toSorted());
  expect(undone.kept).toBe(3);
  expect(ids(rows(library)).toSorted()).toEqual([renamed.id, archived.id, filed.id].toSorted());
  // Undone, the import has nothing more to offer.
  expect(await library.lastLinkImport()).toBeNull();
});

test("a large import commits in batches and queues one read per new page", async () => {
  const { library } = await temporaryLibrary();
  const links = Array.from({ length: 1_200 }, (_, i) => ({
    url: `https://example.com/page/${i}`,
    title: `Page ${i}`,
  }));
  expect(await library.importLinks({ from: "Pocket", links })).toMatchObject({ added: 1_200 });
  expect(count(library, "items")).toBe(1_200);
  expect(count(library, "jobs")).toBe(1_200);
});
