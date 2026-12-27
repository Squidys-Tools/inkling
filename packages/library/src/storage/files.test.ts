import { afterAll, afterEach, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { imageFingerprint, inspectImage } from "@inkling/jobs/thumbnail";
import sharp from "sharp";
import { join } from "node:path";
import { IMAGE_THUMBNAIL_JOB } from "./jobs.ts";
import { closeAll, count, removeTemporaryRoots, temporaryLibrary } from "./test-helpers.ts";

afterEach(closeAll);
afterAll(removeTemporaryRoots);

test("file capture persists its item and asset before queued processing becomes visible", async () => {
  const { root, library } = await temporaryLibrary();
  const item = await library.saveFile({
    fileName: "quick note.txt",
    mimeType: "text/plain",
    kind: "other",
    bytes: new TextEncoder().encode("captured immediately"),
  });

  expect(item).toMatchObject({
    kind: "file",
    localAssetPath: `assets/items/${item.id}/quick note.txt`,
  });
  expect(readFileSync(join(root, "assets", "items", item.id, "quick note.txt"), "utf8")).toBe(
    "captured immediately",
  );
  expect(await library.jobs.getForItem(item.id)).toMatchObject([
    { kind: "generate_embedding", status: "pending" },
  ]);
  expect(await library.jobs.countActive()).toBe(1);
});

test("a long name in any script is cut to what a disk can store", async () => {
  const { root, library } = await temporaryLibrary();
  const bytes = new TextEncoder().encode("kept");
  const item = await library.saveFile({ fileName: `${"図".repeat(150)}.txt`, bytes });
  expect(readFileSync(join(root, item.localAssetPath!), "utf8")).toBe("kept");
});

test("a typed array view saves only its own window of the buffer", async () => {
  const { root, library } = await temporaryLibrary();
  const text = new TextEncoder().encode("exact bytes");
  // A view into a larger buffer, as a pooled Buffer is: only its window is the file.
  const padded = new Uint8Array(text.length + 8);
  padded.set(text, 4);
  const saved = (name: string, bytes: Uint8Array) =>
    library.saveFile({ fileName: name, mimeType: "text/plain", kind: "other", bytes });

  const view = await saved("view.txt", padded.subarray(4, 4 + text.length));
  expect(readFileSync(join(root, "assets", "items", view.id, "view.txt"), "utf8")).toBe(
    "exact bytes",
  );
  await expect(saved("empty.txt", new Uint8Array())).rejects.toThrow("cannot be empty");
});

test("image capture saves the item and header-read size without resizing", async () => {
  const { root, library } = await temporaryLibrary({
    media: { inspectImage: async () => ({ width: 1200, height: 800 }) },
  });
  const item = await library.saveFile({
    fileName: "photo.png",
    mimeType: "image/png",
    bytes: new TextEncoder().encode("source image"),
  });

  expect(item).toMatchObject({
    kind: "image",
    thumbnailPath: null,
    metadata: { mediaWidth: 1200, mediaHeight: 800 },
  });
  expect(readdirSync(join(root, "assets", "items", item.id))).toEqual(["photo.png"]);
  expect(
    library.db
      .prepare("SELECT kind, status FROM jobs WHERE item_id = ? ORDER BY kind")
      .all(item.id),
  ).toEqual([
    { kind: "generate_embedding", status: "pending" },
    { kind: IMAGE_THUMBNAIL_JOB, status: "pending" },
    { kind: "ocr_image", status: "pending" },
  ]);
  expect((await library.jobs.getForItem(item.id)).map((job) => job.kind)).not.toContain(
    IMAGE_THUMBNAIL_JOB,
  );
});

test("image capture refuses what inspection rejects before it stores anything", async () => {
  const { root, library } = await temporaryLibrary({
    media: {
      inspectImage: async () => {
        throw new Error("Input buffer contains unsupported image format");
      },
    },
  });
  await expect(
    library.saveFile({
      fileName: "fake.png",
      kind: "image",
      bytes: new TextEncoder().encode("not really"),
    }),
  ).rejects.toThrow("unsupported image format");

  expect(count(library, "items")).toBe(0);
  expect(count(library, "jobs")).toBe(0);
  expect(existsSync(join(root, "assets", "items"))).toBe(false);
});

test("a repeated file or near-identical image answers the item it repeats, and leaves no asset", async () => {
  const { root, library } = await temporaryLibrary({
    media: { inspectImage, fingerprintImage: imageFingerprint },
  });
  const picture = (color: string) =>
    sharp({ create: { width: 320, height: 200, channels: 3, background: color } })
      .composite([
        {
          input: { create: { width: 80, height: 60, channels: 3, background: "#222" } },
          left: 40,
          top: 30,
        },
      ])
      .png()
      .toBuffer();
  const png = await picture("#d8e0ec");
  const save = (fileName: string, bytes: Uint8Array) =>
    library.saveFile({ fileName, mimeType: null, bytes });

  // Two at once: the lookup and the insert share one transaction, so they make one item.
  const [first, alongside] = await Promise.all([save("a.png", png), save("b.png", png)]);
  const original = first._tag !== "created" ? alongside : first;
  expect([first._tag, alongside._tag].sort()).toEqual(["created", "existing"]);
  expect(alongside.id).toBe(first.id);
  const resized = await sharp(png).resize(160).jpeg({ quality: 80 }).toBuffer();
  expect(await save("copy.jpg", resized)).toMatchObject({ id: original.id, _tag: "existing" });
  const other = await save("other.png", await picture("#304050"));
  expect(other._tag).toBe("created");
  const text = new TextEncoder().encode("same words");
  const file = await save("notes.txt", text);
  expect(await save("renamed.txt", text)).toMatchObject({ id: file.id, _tag: "existing" });
  expect(readdirSync(join(root, "assets", "items")).sort()).toEqual(
    [original.id, other.id, file.id].sort(),
  );
  expect(count(library, "items")).toBe(3);
  expect(original.title).toBe(first._tag !== "created" ? "b.png" : "a.png");

  await library.archiveItem(original.id);
  expect(await save("again.png", png)).toMatchObject({
    id: original.id,
    _tag: "restored",
    archived: false,
  });
  // Deleting forever takes the fingerprint with it.
  await library.archiveItem(original.id);
  await library.deleteItem(original.id);
  expect(
    library.db.prepare("SELECT 1 FROM item_image_fingerprints WHERE item_id = ?").get(original.id),
  ).toBeUndefined();
});
