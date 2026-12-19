import { expect, test } from "bun:test";
import { EventEmitter } from "node:events";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { LibraryError, LibraryRpcs, UNSUPPORTED_IMAGE_ERROR } from "@inkling/contracts";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { layerProtocol, queuedPorts, type Port } from "@inkling/rpc-electron/server";
import { Effect, Exit, Fiber, Layer, PubSub, Scope } from "effect";
import { makeLibraryServer } from "./library-server.ts";

type ItemSpaceEvent =
  | readonly [tag: "ItemsChanged", ids: readonly string[]]
  | readonly [tag: "SpacesChanged"];

class MemoryPort implements Port {
  private readonly events = new EventEmitter();
  private pending: unknown[] | undefined = [];
  private open = true;
  private peer!: MemoryPort;

  static pair() {
    const first = new MemoryPort();
    const second = new MemoryPort();
    first.peer = second;
    second.peer = first;
    return [first, second] as const;
  }

  postMessage(message: unknown) {
    this.peer.receive(message);
  }

  private receive(message: unknown) {
    if (!this.open) return;
    if (this.pending) {
      this.pending.push(message);
      return;
    }
    queueMicrotask(() => {
      if (this.open) this.events.emit("message", { data: message });
    });
  }

  on(event: "message", listener: (event: { data: unknown }) => void): unknown;
  on(event: "close", listener: () => void): unknown;
  on(event: "message" | "close", listener: (event: { data: unknown }) => void) {
    return this.events.on(event, listener);
  }

  off(event: "message", listener: (event: { data: unknown }) => void): unknown;
  off(event: "close", listener: () => void): unknown;
  off(event: "message" | "close", listener: (event: { data: unknown }) => void) {
    return this.events.off(event, listener);
  }

  start() {
    const pending = this.pending ?? [];
    this.pending = undefined;
    for (const message of pending) this.receive(message);
  }

  close() {
    if (!this.open) return;
    this.open = false;
    queueMicrotask(() => this.events.emit("close"));
  }
}

async function captureServer() {
  const root = await mkdtemp(join(tmpdir(), "inkling-capture-invariants-"));
  const rendererDirectory = join(root, "renderer");
  await mkdir(rendererDirectory, { recursive: true });
  await writeFile(join(rendererDirectory, "index.html"), "<!doctype html>");
  const workerPorts = queuedPorts();
  const clients = queuedPorts();
  const { server, changes } = await makeLibraryServer({
    libraryDirectory: root,
    appVersion: "0.0.0-test",
    rendererDirectory,
    workerPorts: workerPorts.source,
    desktopProtocol: layerProtocol(clients.source),
  });
  const [serverPort, clientPort] = MemoryPort.pair();
  clients.offer(serverPort);
  const launched: Effect.Effect<never, unknown> = Layer.launch(server);
  const fiber = Effect.runFork(launched);
  try {
    const connection = await connect(LibraryRpcs, layerPlatform(clientPort));
    const scope = Effect.runSync(Scope.make());
    const subscription = Effect.runSync(PubSub.subscribe(changes).pipe(Scope.provide(scope)));
    const itemSpaceEvents = async (): Promise<ItemSpaceEvent[]> => {
      const taken = await Effect.runPromise(PubSub.takeUpTo(subscription, 1000));
      return taken.flatMap((change): ItemSpaceEvent[] => {
        if (change._tag === "ItemsChanged") return [["ItemsChanged", change.ids]];
        if (change._tag === "SpacesChanged") return [["SpacesChanged"]];
        return [];
      });
    };
    const activeTotal = async () =>
      (
        await connection.client.cards({
          scope: { _tag: "Active" },
          cursor: null,
          limit: 1,
        })
      ).total;
    const close = async () => {
      await connection.close();
      serverPort.close();
      clientPort.close();
      await Effect.runPromise(Scope.close(scope, Exit.void));
      await Effect.runPromise(Fiber.interrupt(fiber));
      await rm(root, { recursive: true, force: true });
    };
    return { client: connection.client, itemSpaceEvents, activeTotal, close };
  } catch (error) {
    serverPort.close();
    clientPort.close();
    await Effect.runPromise(Fiber.interrupt(fiber));
    await rm(root, { recursive: true, force: true });
    throw error;
  }
}

type Harness = Awaited<ReturnType<typeof captureServer>>;

async function withHarness(run: (harness: Harness) => Promise<void>) {
  const harness = await captureServer();
  try {
    await run(harness);
  } finally {
    await harness.close();
  }
}

const itemsChanged = (id: string): ItemSpaceEvent[] => [["ItemsChanged", [id]]];
const restoreChanged = (id: string): ItemSpaceEvent[] => [
  ["ItemsChanged", [id]],
  ["SpacesChanged"],
];

async function expectCaptureMatrix(
  { client, itemSpaceEvents, activeTotal }: Harness,
  capture: () => Promise<{ id: string; existing: boolean; archived: boolean; updatedAt: number }>,
) {
  const before = await activeTotal();
  const created = await capture();
  expect(created.existing).toBe(false);
  expect(created).not.toHaveProperty("_tag");
  expect(created).not.toHaveProperty("restored");
  expect(await itemSpaceEvents()).toEqual(itemsChanged(created.id));
  expect(await activeTotal()).toBe(before + 1);

  const duplicate = await capture();
  expect(duplicate).toMatchObject({
    id: created.id,
    existing: true,
    archived: false,
    updatedAt: created.updatedAt,
  });
  expect(duplicate).not.toHaveProperty("_tag");
  expect(duplicate).not.toHaveProperty("restored");
  expect(await itemSpaceEvents()).toEqual([]);
  expect(await activeTotal()).toBe(before + 1);

  await client.setArchived({ id: created.id, archived: true });
  await itemSpaceEvents();
  const archivedTotal = await activeTotal();
  const restored = await capture();
  expect(restored).toMatchObject({ id: created.id, existing: true, archived: false });
  expect(restored).not.toHaveProperty("_tag");
  expect(restored).not.toHaveProperty("restored");
  expect(await itemSpaceEvents()).toEqual(restoreChanged(created.id));
  expect((await client.item({ id: created.id }))?.archived).toBe(false);
  expect(await activeTotal()).toBe(archivedTotal + 1);
}

// regression: #557
test("URL capture publishes exact outcome events across the duplicate matrix", async () => {
  await withHarness(async (harness) => {
    await expectCaptureMatrix(harness, () =>
      harness.client.captureUrl({
        sourceUrl: "https://example.com/capture-invariant",
        captureSource: "capture invariant test",
      }),
    );
  });
});

// regression: #557
test("note capture publishes exact outcome events across the duplicate matrix", async () => {
  await withHarness(async (harness) => {
    await expectCaptureMatrix(harness, () =>
      harness.client.createNote({
        body: "capture invariant note",
        metadata: { captureSource: "capture invariant test" },
      }),
    );
  });
});

// regression: #557
test("quote capture publishes exact outcome events across the duplicate matrix", async () => {
  await withHarness(async (harness) => {
    await expectCaptureMatrix(harness, () =>
      harness.client.createQuote({
        body: "capture invariant quote",
        attribution: "Capture invariant test",
        sourceUrl: "https://example.com/capture-invariant-quote",
      }),
    );
  });
});

// regression: #557
test("file capture publishes exact outcome events across the duplicate matrix", async () => {
  await withHarness(async (harness) => {
    await expectCaptureMatrix(harness, () =>
      harness.client.saveFile({
        fileName: "capture-invariant.txt",
        mimeType: "text/plain",
        kind: "file",
        bytes: new TextEncoder().encode("capture invariant file"),
      }),
    );
  });
});

// regression: #558
test("screenshot capture publishes exact outcome events across the duplicate matrix", async () => {
  await withHarness(async ({ client, itemSpaceEvents, activeTotal }) => {
    const screenshotBytes = Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
      "base64",
    );
    const screenshot = {
      fileName: "screen.png",
      mimeType: "image/png",
      bytes: screenshotBytes,
    };
    const screenshotBefore = await activeTotal();
    expect(await client.saveScreenshot(screenshot)).toBe(true);
    const createdEvents = await itemSpaceEvents();
    expect(createdEvents).toHaveLength(1);
    const [createdEvent] = createdEvents;
    if (createdEvent?.[0] !== "ItemsChanged") {
      throw new Error("screenshot creation did not publish exactly one ItemsChanged event");
    }
    expect(createdEvent[1]).toHaveLength(1);
    const screenshotId = createdEvent[1][0];
    expect(await activeTotal()).toBe(screenshotBefore + 1);
    const screenshotItem = await client.item({ id: screenshotId });
    if (!screenshotItem) throw new Error("screenshot creation did not persist its item");

    expect(await client.saveScreenshot({ ...screenshot, fileName: "same.png" })).toBe(false);
    expect(await itemSpaceEvents()).toEqual([]);
    expect((await client.item({ id: screenshotId }))?.updatedAt).toBe(screenshotItem.updatedAt);
    expect(await activeTotal()).toBe(screenshotBefore + 1);

    await client.setArchived({ id: screenshotId, archived: true });
    await itemSpaceEvents();
    const archivedScreenshotTotal = await activeTotal();
    expect(await client.saveScreenshot(screenshot)).toBe(false);
    expect(await itemSpaceEvents()).toEqual([]);
    // A file still sitting in the watched folder must not undo the user's archive.
    expect((await client.item({ id: screenshotId }))?.archived).toBe(true);
    expect(await activeTotal()).toBe(archivedScreenshotTotal);

    const droppedBytes = Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYPgPAAEDAQAIicLsAAAAAElFTkSuQmCC",
      "base64",
    );
    const dropped = await client.saveFile({
      fileName: "dropped.png",
      mimeType: "image/png",
      kind: "image",
      bytes: droppedBytes,
    });
    await itemSpaceEvents();
    await client.setArchived({ id: dropped.id, archived: true });
    await itemSpaceEvents();
    const archivedDroppedTotal = await activeTotal();
    expect(
      await client.saveScreenshot({
        fileName: "screenshot.png",
        mimeType: "image/png",
        bytes: droppedBytes,
      }),
    ).toBe(false);
    expect(await itemSpaceEvents()).toEqual(restoreChanged(dropped.id));
    expect((await client.item({ id: dropped.id }))?.archived).toBe(false);
    expect(await activeTotal()).toBe(archivedDroppedTotal + 1);
  });
});

test("an unsupported image save failure keeps its machine-readable code across RPC", async () => {
  await withHarness(async ({ client }) => {
    const error = await client
      .saveFile({
        fileName: "fake.png",
        mimeType: "image/png",
        kind: "image",
        bytes: new TextEncoder().encode("not really an image"),
      })
      .then(
        () => null,
        (cause: unknown) => cause,
      );

    expect(error).toBeInstanceOf(LibraryError);
    expect(error).toMatchObject({ code: UNSUPPORTED_IMAGE_ERROR });
  });
});

test("search over RPC reads tokens, takes the same filters as fields, and searches inside a Space", async () => {
  await withHarness(async ({ client }) => {
    const teaNote = await client.createNote({ title: "Tea", body: "Green tea from Uji" });
    const coffeeNote = await client.createNote({ title: "Coffee", body: "Coffee from Kona" });
    const teaQuote = await client.createQuote({
      body: "Tea is a hug in a cup",
      sourceUrl: "https://quotes.example.com/tea",
    });
    const space = await client.createSpace({ name: "Kept", kind: "regular" });
    await client.addToSpace({ spaceId: space.id, itemId: teaQuote.id });
    const found = async (input: Partial<Parameters<typeof client.search>[0]>) =>
      (await client.search({ query: "", limit: 20, semantic: false, ...input }))
        .map((card) => card.id)
        .toSorted();

    expect(await found({ query: "tea" })).toEqual([teaNote.id, teaQuote.id].toSorted());
    expect(await found({ query: "type:note tea" })).toEqual([teaNote.id]);
    expect(await found({ query: "type:notes" })).toEqual([teaNote.id, coffeeNote.id].toSorted());
    expect(await found({ query: "tea", kind: "quote" })).toEqual([teaQuote.id]);
    expect(await found({ query: "tea", site: "example.com" })).toEqual([teaQuote.id]);
    expect(await found({ query: "tea", date: "today" })).toEqual(
      [teaNote.id, teaQuote.id].toSorted(),
    );
    expect(await found({ query: "tea", spaceId: space.id })).toEqual([teaQuote.id]);
    expect(await found({ query: "type:note", spaceId: space.id })).toEqual([]);
    const refused = await client.search({ query: "tea", limit: 20, kind: "spreadsheet" }).then(
      () => null,
      (cause: unknown) => cause,
    );
    expect(refused).toBeInstanceOf(LibraryError);
  });
});
