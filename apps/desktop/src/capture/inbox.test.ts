import { afterEach, expect, test } from "bun:test";
import {
  appendFileSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { open } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { FailedCapture } from "@inkling/contracts/desktop";
import type { OutsideCapture } from "./deep-link.ts";
import { importInbox, readInboxCaptureFile } from "./inbox.ts";
import { MAX_JSON_BYTES } from "./payload.ts";
import { saveCapture } from "./save.ts";

const fixtures = fileURLToPath(
  new URL("../../../../packages/contracts/fixtures/inbox", import.meta.url),
);
const fixtureName = (char: string) => `${char.repeat(64)}.json`;
const captureNames = (directory: string) =>
  readdirSync(directory).filter((name) => /^[0-9a-f]{64}\.json$/u.test(name));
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
  const sources: string[] = [];
  const failures: FailedCapture[] = [];
  const existing: string[] = [];
  const run = (
    save: (
      capture: OutsideCapture,
      source: string,
    ) => Promise<{ id: string; existing?: boolean }> = async () => ({
      id: `item-${saves.length}`,
      existing: false,
    }),
  ) =>
    importInbox({
      libraryDirectory,
      save: async (capture, source) => {
        saves.push(capture);
        sources.push(source);
        return save(capture, source);
      },
      onFailure: (failure) => failures.push(failure),
      onExisting: (id) => existing.push(id),
      sleep: async () => {},
    });
  return { saves, sources, failures, existing, run };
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

test("the validated intent source reaches the save callback", async () => {
  const { libraryDirectory, inbox } = scratch();
  const name = fixtureName("6");
  writeFileSync(
    join(inbox, name),
    JSON.stringify({
      version: 1,
      receivedAt: "2026-01-02T03:04:05.000Z",
      source: "companion quick save",
      payload: { version: 1, kind: "note", text: "keep the provenance" },
    }),
  );
  const { saves, sources, run } = harness(libraryDirectory);

  await run();

  expect(saves).toEqual([{ kind: "note", text: "keep the provenance" }]);
  expect(sources).toEqual(["companion quick save"]);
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

test("a capture file replaced by a link before open is not read", async () => {
  const { root, inbox } = scratch();
  const candidate = join(inbox, fixtureName("5"));
  writeFileSync(
    candidate,
    JSON.stringify({
      version: 1,
      receivedAt: "2026-01-02T03:04:05.000Z",
      source: "companion quick save",
      payload: { version: 1, kind: "note", text: "original" },
    }),
  );
  const victim = join(root, "victim.json");
  writeFileSync(
    victim,
    JSON.stringify({
      version: 1,
      receivedAt: "2026-01-02T03:04:05.000Z",
      source: "outside victim",
      payload: { version: 1, kind: "note", text: "victim" },
    }),
  );

  const result = await readInboxCaptureFile(candidate, async (path, flags) => {
    rmSync(candidate);
    symlinkSync(victim, candidate, "file");
    return open(path, flags);
  });

  expect(result).toEqual({ kind: "retry" });
  expect(lstatSync(candidate).isSymbolicLink()).toBe(true);
});

test("a capture file growing during read is rejected after at most the cap plus one byte", async () => {
  const { inbox } = scratch();
  const candidate = join(inbox, fixtureName("4"));
  writeFileSync(candidate, Buffer.alloc(MAX_JSON_BYTES, 120));
  let bytesRead = 0;

  const result = await readInboxCaptureFile(candidate, async (path, flags) => {
    const file = await open(path, flags);
    const stat = file.stat.bind(file);
    const read = file.read.bind(file);
    let measured = false;
    return {
      stat: async () => {
        const info = await stat();
        if (!measured) {
          measured = true;
          appendFileSync(candidate, "x".repeat(1024 * 1024));
        }
        return info;
      },
      read: async (buffer: Buffer, offset: number, length: number, position: number) => {
        const outcome = await read(buffer, offset, length, position);
        bytesRead += outcome.bytesRead;
        return outcome;
      },
      close: () => file.close(),
    };
  });

  expect(result).toEqual({
    kind: "invalid",
    message: "The inbox capture exceeds the capture size limit.",
  });
  expect(bytesRead).toBe(MAX_JSON_BYTES + 1);
});

test("a rejected directory link is never purged through, and valid captures still import", async () => {
  const { root, libraryDirectory, inbox } = scratch();
  const outside = join(root, "outside-rejected");
  mkdirSync(outside);
  const victimName = fixtureName("7");
  const victim = join(outside, victimName);
  writeFileSync(victim, "{}");
  const old = new Date(Date.now() - 31 * 24 * 60 * 60 * 1000);
  utimesSync(victim, old, old);
  symlinkSync(outside, join(inbox, "rejected"), process.platform === "win32" ? "junction" : "dir");
  copyFixture(inbox, fixtureName("d"));
  const { saves, failures, run } = harness(libraryDirectory);

  const summary = await run();

  expect(summary).toMatchObject({ imported: 1, rejected: 0, retained: 0, purgedRejected: 0 });
  expect(saves).toHaveLength(1);
  expect(failures).toEqual([]);
  expect(existsSync(victim)).toBe(true);
  expect(lstatSync(join(inbox, "rejected")).isSymbolicLink()).toBe(true);
});

test("a plain file named rejected does not stop valid captures; invalid captures stay for retry", async () => {
  const { libraryDirectory, inbox } = scratch();
  writeFileSync(join(inbox, "rejected"), "not a directory");
  copyFixture(inbox, fixtureName("d"));
  copyFixture(inbox, fixtureName("e"));
  const { saves, failures, run } = harness(libraryDirectory);

  const summary = await run();

  expect(summary).toMatchObject({ imported: 1, rejected: 0, retained: 1, purgedRejected: 0 });
  expect(saves).toHaveLength(1);
  expect(failures).toEqual([]);
  expect(existsSync(join(inbox, fixtureName("d")))).toBe(false);
  expect(captureNames(inbox).map((name) => readFileSync(join(inbox, name), "utf8"))).toEqual([
    readFileSync(join(fixtures, fixtureName("e")), "utf8"),
  ]);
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
  expect(captureNames(transientScratch.inbox)).toHaveLength(1);
  expect(transient.failures).toEqual([]);

  await transient.run(async () => {
    attempts += 1;
    return { id: "note-id", existing: false };
  });
  expect(attempts).toBe(2);
  expect(captureNames(transientScratch.inbox)).toEqual([]);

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

test("an image save failure is retained and retried instead of downgraded to a page", async () => {
  const { libraryDirectory, inbox } = scratch();
  copyFixture(inbox, fixtureName("c"));
  let saveFileAttempts = 0;
  let captureUrlCalls = 0;
  const library = {
    captureUrl: async () => {
      captureUrlCalls += 1;
      return { id: "page", existing: false };
    },
    createNote: async () => ({ id: "note", existing: false }),
    createQuote: async () => ({ id: "quote", existing: false }),
    saveFile: async () => {
      saveFileAttempts += 1;
      if (saveFileAttempts === 1) throw new Error("database is locked");
      return { id: "image", existing: false };
    },
  };
  const saveImageCapture = (capture: OutsideCapture) =>
    saveCapture(capture, library, async () => ({
      fileName: "inbox.png",
      mimeType: "image/png",
      bytes: Buffer.from([1]),
    }));
  const { run } = harness(libraryDirectory);

  const first = await run(saveImageCapture);

  expect(first).toMatchObject({ imported: 0, retained: 1, rejected: 0 });
  expect(saveFileAttempts).toBe(1);
  expect(captureUrlCalls).toBe(0);
  expect(captureNames(inbox)).toHaveLength(1);

  const second = await run(saveImageCapture);

  expect(second).toMatchObject({ imported: 1, retained: 0, rejected: 0 });
  expect(saveFileAttempts).toBe(2);
  expect(captureUrlCalls).toBe(0);
  expect(captureNames(inbox)).toEqual([]);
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

test("a capture atomically replaced during save survives the import of the file it replaced", async () => {
  const { libraryDirectory, inbox } = scratch();
  const name = fixtureName("6");
  const envelope = (text: string) =>
    JSON.stringify({
      version: 1,
      receivedAt: "2026-01-02T03:04:05.000Z",
      source: "companion quick save",
      payload: { version: 1, kind: "note", text },
    });
  writeFileSync(join(inbox, name), envelope("original capture"));
  const { saves, run } = harness(libraryDirectory);

  const summary = await run(async () => {
    const temporary = join(inbox, "replacement.tmp");
    writeFileSync(temporary, envelope("replacement capture"));
    renameSync(temporary, join(inbox, name));
    return { id: "original-id", existing: false };
  });

  expect(summary).toMatchObject({ imported: 1, retained: 0 });
  expect(saves).toEqual([{ kind: "note", text: "original capture" }]);
  expect(JSON.parse(readFileSync(join(inbox, name), "utf8")).payload.text).toBe(
    "replacement capture",
  );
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
