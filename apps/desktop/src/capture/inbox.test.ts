import { afterEach, expect, test } from "bun:test";
import {
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { FailedCapture } from "@inkling/contracts/desktop";
import type { OutsideCapture } from "./deep-link.ts";
import { importInbox } from "./inbox.ts";

const fixtures = fileURLToPath(
  new URL("../../../../packages/contracts/fixtures/inbox", import.meta.url),
);
const fixtureName = (char: string) => `${char.repeat(64)}.json`;
const validNames = ["a", "b", "c", "d"].map(fixtureName);

const roots: string[] = [];
const scratch = () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-inbox-"));
  roots.push(root);
  const libraryDirectory = join(root, "library");
  const inbox = join(libraryDirectory, "inbox");
  mkdirSync(inbox, { recursive: true });
  return { root, libraryDirectory, inbox, rejected: join(inbox, "rejected") };
};

afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true });
});

const copyFixture = (inbox: string, name: string) =>
  copyFileSync(join(fixtures, name), join(inbox, name));

function harness(libraryDirectory: string) {
  const saves: OutsideCapture[] = [];
  const failures: FailedCapture[] = [];
  const existing: string[] = [];
  const run = (
    save: (capture: OutsideCapture) => Promise<{ id: string; existing: boolean }> = async () => ({
      id: `item-${saves.length}`,
      existing: false,
    }),
  ) =>
    importInbox({
      libraryDirectory,
      save: async (capture) => {
        saves.push(capture);
        return save(capture);
      },
      onFailure: (failure) => failures.push(failure),
      onExisting: (id) => existing.push(id),
      sleep: async () => {},
    });
  return { saves, failures, existing, run };
}

test("valid page, quote, image, and note fixtures import in order; wrong names and temp files stay untouched", async () => {
  const { libraryDirectory, inbox } = scratch();
  for (const name of validNames) copyFixture(inbox, name);
  copyFixture(inbox, "not-a-capture.json");
  const temporaryName = `${"0".repeat(64)}.json.tmp`;
  writeFileSync(join(inbox, temporaryName), '{"version":1');
  const { saves, failures, existing, run } = harness(libraryDirectory);

  const summary = await run();

  expect(summary).toEqual({
    imported: 4,
    existing: 0,
    rejected: 0,
    retained: 0,
    purgedRejected: 0,
  });
  expect(saves).toEqual([
    {
      kind: "url",
      url: "https://example.com/articles/inbox-page",
      title: "A page saved while inkling was closed",
    },
    {
      kind: "quote",
      url: "https://example.com/articles/inbox-quote",
      selection: "The capture outlives the browser tab.",
      attribution: "Inbox Fixture",
    },
    {
      kind: "image",
      pageUrl: "https://example.com/articles/inbox-image",
      imageUrl: "https://images.example.com/inbox.png",
      alt: "A small fixture image",
    },
    {
      kind: "note",
      text: "A quick note saved for later.\n\nWhitespace is part of the note.",
    },
  ]);
  expect(failures).toEqual([]);
  expect(existing).toEqual([]);
  for (const name of validNames) expect(existsSync(join(inbox, name))).toBe(false);
  expect(readdirSync(inbox).sort()).toEqual(["not-a-capture.json", temporaryName].sort());
  expect(lstatSync(join(inbox, temporaryName)).size).toBe(12);
});

test("malformed and oversized fixtures move to rejected once and old rejected files purge", async () => {
  const { libraryDirectory, inbox, rejected } = scratch();
  for (const name of [fixtureName("e"), fixtureName("f")]) {
    copyFixture(inbox, name);
    const writtenLongAgo = new Date(Date.now() - 40 * 24 * 60 * 60 * 1000);
    utimesSync(join(inbox, name), writtenLongAgo, writtenLongAgo);
  }
  const { saves, failures, run } = harness(libraryDirectory);

  const summary = await run();

  expect(summary).toMatchObject({ rejected: 2, retained: 0 });
  expect(saves).toEqual([]);
  expect(failures).toHaveLength(2);
  expect(readdirSync(rejected).sort()).toEqual([fixtureName("e"), fixtureName("f")].sort());
  expect(lstatSync(join(rejected, fixtureName("e"))).mtimeMs).toBeGreaterThan(Date.now() - 60_000);
  expect(readdirSync(inbox)).toEqual(["rejected"]);

  await run();
  expect(failures).toHaveLength(2);

  const old = new Date(Date.now() - 31 * 24 * 60 * 60 * 1000);
  for (const name of readdirSync(rejected)) utimesSync(join(rejected, name), old, old);
  await run();
  expect(readdirSync(rejected)).toEqual([]);
});

test("a symlink with a capture name is refused without following it", async () => {
  const { root, libraryDirectory, inbox, rejected } = scratch();
  const outside = join(root, "outside.json");
  writeFileSync(outside, '{"version":1');
  const outsideWritten = new Date(Date.now() - 60_000);
  utimesSync(outside, outsideWritten, outsideWritten);
  const name = fixtureName("9");
  symlinkSync(outside, join(inbox, name), "file");
  const { saves, failures, run } = harness(libraryDirectory);

  await run();

  expect(saves).toEqual([]);
  expect(failures).toHaveLength(1);
  expect(failures[0]?.message).toContain("link");
  expect(existsSync(join(inbox, name))).toBe(false);
  expect(lstatSync(join(rejected, name)).isSymbolicLink()).toBe(true);
  expect(lstatSync(outside).isSymbolicLink()).toBe(false);
  expect(lstatSync(outside).mtimeMs).toBe(outsideWritten.getTime());
});

test("a transient library failure keeps the file for the next import; other save failures retry then reject", async () => {
  const transientScratch = scratch();
  copyFixture(transientScratch.inbox, fixtureName("d"));
  let attempts = 0;
  const transient = harness(transientScratch.libraryDirectory);

  const retained = await transient.run(async () => {
    attempts += 1;
    if (attempts === 1) throw new Error("database is locked");
    return { id: "note-id", existing: false };
  });
  expect(retained).toMatchObject({ retained: 1, imported: 0 });
  expect(attempts).toBe(1);
  expect(existsSync(join(transientScratch.inbox, fixtureName("d")))).toBe(true);
  expect(transient.failures).toEqual([]);

  await transient.run(async () => {
    attempts += 1;
    return { id: "note-id", existing: false };
  });
  expect(attempts).toBe(2);
  expect(existsSync(join(transientScratch.inbox, fixtureName("d")))).toBe(false);

  const rejectingScratch = scratch();
  copyFixture(rejectingScratch.inbox, fixtureName("a"));
  let rejectAttempts = 0;
  const rejecting = harness(rejectingScratch.libraryDirectory);
  const rejected = await rejecting.run(async () => {
    rejectAttempts += 1;
    throw new Error("save exploded");
  });
  expect(rejected).toMatchObject({ rejected: 1, retained: 0 });
  expect(rejectAttempts).toBe(3);
  expect(readdirSync(rejectingScratch.rejected)).toEqual([fixtureName("a")]);
  expect(rejecting.failures).toHaveLength(1);
});

test("when a crash already saved a file, its re-import surfaces the existing item and removes the file", async () => {
  const { libraryDirectory, inbox } = scratch();
  copyFixture(inbox, fixtureName("b"));
  const { failures, existing, run } = harness(libraryDirectory);

  const summary = await run(async () => ({ id: "already-saved", existing: true }));

  expect(summary).toMatchObject({ imported: 0, existing: 1 });
  expect(existing).toEqual(["already-saved"]);
  expect(failures).toEqual([]);
  expect(existsSync(join(inbox, fixtureName("b")))).toBe(false);
});

test("an unknown intent version is rejected without reaching the library", async () => {
  const { libraryDirectory, inbox, rejected } = scratch();
  const name = fixtureName("8");
  writeFileSync(
    join(inbox, name),
    JSON.stringify({
      version: 99,
      receivedAt: "2026-01-02T03:04:05.000Z",
      source: "browser extension",
      payload: { version: 1, kind: "note", text: "not yet" },
    }),
  );
  const { saves, failures, run } = harness(libraryDirectory);

  await run();

  expect(saves).toEqual([]);
  expect(failures).toHaveLength(1);
  expect(readdirSync(rejected)).toEqual([name]);
});
