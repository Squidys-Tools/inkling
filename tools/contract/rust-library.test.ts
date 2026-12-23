// Holds the Rust library service to the TypeScript one's answers, over the socket protocol the
// app speaks. Needs the Rust binary: set INKLING_RUST_LIBRARY to it, as CI and check:changed do.

import { Database } from "bun:sqlite";
import { LibraryRpcs } from "@inkling/contracts";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { type ChildProcess, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { createConnection, createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { serviceAddress, serviceToken } from "../../apps/desktop/src/service/address.ts";
import { acceptConnection, greetService } from "../../apps/desktop/src/service/handshake.ts";
import { makeLibraryServer } from "../../packages/library/src/library-server.ts";
import { seedLibrary } from "../dev/seeded-library.ts";

const binary = process.env.INKLING_RUST_LIBRARY && resolve(process.env.INKLING_RUST_LIBRARY);

/** Fails naming the part of the setup that hung, which the hook's own timeout does not. */
async function step<T>(name: string, work: Promise<T>) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(`${name} did not finish`)), 20_000);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}

/** A connected client, once something answers at the library's address. */
async function open(libraryDirectory: string) {
  const deadline = Date.now() + 15_000;
  for (;;) {
    const socket = createConnection(serviceAddress(libraryDirectory));
    try {
      await new Promise<void>((connected, failed) => {
        socket.once("connect", () => connected());
        socket.once("error", failed);
      });
      const port = socketPort(socket);
      const identity = await greetService(port, await serviceToken(libraryDirectory), "library");
      return { identity, ...(await connect(LibraryRpcs, layerPlatform(port))) };
    } catch (error) {
      socket.destroy();
      if (Date.now() > deadline) throw error;
      await new Promise((retry) => setTimeout(retry, 50));
    }
  }
}

/** The TypeScript library server, on the same address a service for this library would use. */
async function serveTypeScript(libraryDirectory: string) {
  const clients = queuedPorts();
  const token = await serviceToken(libraryDirectory);
  const server = createServer((socket) => {
    const port = socketPort(socket);
    void acceptConnection(port, token, { build: "typescript", pid: process.pid }).then((role) => {
      if (role === "library") clients.offer(port);
    });
  });
  await new Promise<void>((listening, failed) => {
    server.once("error", failed);
    server.listen(serviceAddress(libraryDirectory), listening);
  });
  const { server: layer } = await makeLibraryServer({
    libraryDirectory,
    appVersion: "0.0.0",
    rendererDirectory: join(libraryDirectory, "no-renderer"),
    workerPorts: latestPort().source,
    desktopProtocol: layerProtocol(clients.source),
  });
  const launched: Effect.Effect<never, unknown> = Layer.launch(layer);
  const fiber = Effect.runFork(launched);
  // A library that fails to open would otherwise leave every call unanswered.
  fiber.addObserver((exit) => {
    if (Exit.isFailure(exit) && !Cause.hasInterruptsOnly(exit.cause))
      console.error(Cause.pretty(exit.cause));
  });
  return async () => {
    await Effect.runPromise(Fiber.interrupt(fiber));
    server.close();
  };
}

/** Rows the demo seed lacks, each where the two could most easily differ. */
function addAwkwardItems(libraryDirectory: string) {
  const db = new Database(join(libraryDirectory, "library.sqlite3"));
  const insert = db.prepare(
    `INSERT INTO items (id, kind, title, body, ocr_text, metadata, created_at, updated_at)
     VALUES (?, ?, ?, '', ?, ?, ?, ?)`,
  );
  const add = (id: string, kind: string, ocr: string, metadata: string, at: number) =>
    insert.run(id, kind, id, ocr, metadata, at, at);
  const post = {
    provider: "x",
    postUrl: "https://x.com/example/status/1",
    postId: "1",
    // The clip at 1,000 units lands inside the emoji, and drops the entity past it.
    text: `${"a".repeat(999)}😀 tail`,
    entities: [
      { kind: "hashtag", start: 0, end: 4 },
      { kind: "url", start: 1001, end: 1005, url: "https://example.com" },
    ],
    media: [
      {
        kind: "video",
        url: "https://example.com/v",
        width: 1,
        height: 2,
        path: "v.jpg",
        durationSeconds: 0,
      },
      { kind: "photo", url: "https://example.com/p", width: 3, height: 4 },
    ],
    quote: {
      postId: "2",
      postUrl: "https://x.com/example/status/2",
      text: "b".repeat(500),
      media: [
        { kind: "photo", url: "https://example.com/1", width: 1, height: 1, path: "1.jpg" },
        { kind: "photo", url: "https://example.com/2", width: 1, height: 1, path: "2.jpg" },
      ],
    },
    linkCard: { url: "https://example.com", description: "left off the card", large: true },
    publishedDate: null,
    somethingNew: "left off the card",
  };
  add("long-post", "url", "", JSON.stringify({ social: post }), 10);
  // Not an X post by the contract, so the card keeps what is there.
  add("half-post", "url", "", JSON.stringify({ social: { provider: "x" } }), 11);
  add(
    "a-book",
    "book",
    "",
    JSON.stringify({ author: "A. Writer", book: { pages: 320, coverUrls: [] } }),
    12,
  );
  add("damaged", "image", `\uFEFF  ${"ø".repeat(200)}  `, "{not json", 13);
  add("sample", "note", "", JSON.stringify({ sample: true, html: "  ", palette: ["#000000"] }), 14);
  db.run("INSERT OR REPLACE INTO app_settings (key, value) VALUES ('onboarding_completed', '1')");
  db.close();
}

describe.skipIf(!binary)("the Rust library service", () => {
  let root: string;
  let typescript: Awaited<ReturnType<typeof open>>;
  let rust: Awaited<ReturnType<typeof open>>;
  let stopTypeScript: () => Promise<void>;
  let child: ChildProcess;
  let rustDirectory: string;

  beforeAll(async () => {
    root = await mkdtemp(join(tmpdir(), "inkling-contract-"));
    const typescriptDirectory = join(root, "typescript");
    // A path too long for a Unix socket beside the library, so both find the other place.
    rustDirectory = join(root, `rust-${"x".repeat(90)}`);
    await step("seeding", seedLibrary(typescriptDirectory));
    addAwkwardItems(typescriptDirectory);
    // The first start builds the search index; the copy is taken once it is done.
    const stopFirst = await step("the first start", serveTypeScript(typescriptDirectory));
    const first = await step("connecting to it", open(typescriptDirectory));
    await step(
      "indexing",
      (async () => {
        while ((await first.client.status({})).searchIndexing)
          await new Promise((retry) => setTimeout(retry, 20));
      })(),
    );
    await step("closing its client", first.close());
    await step("stopping it", stopFirst());
    await cp(typescriptDirectory, rustDirectory, {
      recursive: true,
      filter: (source) => !source.endsWith(".sock"),
    });

    stopTypeScript = await step("the second start", serveTypeScript(typescriptDirectory));
    typescript = await step("connecting to TypeScript", open(typescriptDirectory));
    child = spawn(binary!, ["--library-directory", rustDirectory, "--build", "contract"], {
      stdio: ["ignore", "ignore", "inherit"],
    });
    rust = await step("connecting to Rust", open(rustDirectory));
  }, 90_000);

  afterAll(async () => {
    await typescript?.close();
    await rust?.close();
    await stopTypeScript?.();
    if (child && child.exitCode === null) {
      const gone = new Promise((exited) => child.once("exit", exited));
      child.kill();
      await gone;
    }
    await rm(root, { recursive: true, force: true });
  });

  test("the app reaches it where it looks, and it says which build it is", () => {
    expect(rust.identity).toEqual({ build: "contract", pid: child.pid! });
  });

  test("status and counts match", async () => {
    const { databasePath, ...status } = await rust.client.status({});
    const { databasePath: _, ...expected } = await typescript.client.status({});
    expect(status).toEqual(expected);
    expect(databasePath).toBe(join(rustDirectory, "library.sqlite3"));
    expect(await rust.client.sampleCount({})).toBe(await typescript.client.sampleCount({}));
    expect(await rust.client.onboardingCompleted({})).toBe(true);
  });

  test("every page of cards matches", async () => {
    for (const scope of [{ _tag: "Active" }, { _tag: "Archived" }] as const) {
      let cursor: string | null = null;
      do {
        const input = { scope, cursor, limit: 7 };
        const page: Awaited<ReturnType<typeof rust.client.cards>> = await rust.client.cards(input);
        expect(page).toStrictEqual(await typescript.client.cards(input));
        cursor = page.next;
      } while (cursor !== null);
    }
  });

  test("cards and content asked for by id match", async () => {
    const ids = ["long-post", "half-post", "a-book", "damaged", "sample", "not-there"];
    const byId = (cards: ReadonlyArray<{ id: string }>) =>
      [...cards].sort((a, b) => a.id.localeCompare(b.id));
    const cards = byId(await rust.client.cardsById({ ids }));
    expect(cards).toStrictEqual(byId(await typescript.client.cardsById({ ids })));
    expect(cards).toHaveLength(5);
    expect(await rust.client.itemContent({ id: "a-book" })).toStrictEqual(
      await typescript.client.itemContent({ id: "a-book" }),
    );
  });

  test("spaces match", async () => {
    const spaces = await rust.client.spaces({});
    expect(spaces.length).toBeGreaterThan(0);
    expect(spaces).toStrictEqual(await typescript.client.spaces({}));
  });

  test("failures arrive as the library's own errors", async () => {
    const message = async (call: Promise<unknown>) =>
      call.then(
        () => "no error",
        (error: { _tag?: string; message: string }) => `${error._tag}: ${error.message}`,
      );
    for (const call of [
      (client: typeof rust.client) => client.itemContent({ id: "not-there" }),
      (client: typeof rust.client) =>
        client.cards({ scope: { _tag: "Active" }, cursor: "[1]", limit: 5 }),
    ])
      expect(await message(call(rust.client))).toBe(await message(call(typescript.client)));
    expect(await message(rust.client.deleteItem({ id: "sample" }))).toBe(
      "LibraryError: deleteItem is not available in this service yet",
    );
  });

  test("a window's change stream does not hold up its other calls", async () => {
    const unsubscribe = rust.client.changes(() => {});
    expect(await rust.client.sampleCount({})).toBe(1);
    unsubscribe();
    expect(await rust.client.sampleCount({})).toBe(1);
  });

  test("it saved a copy of the database before opening it", () => {
    expect(existsSync(join(rustDirectory, "backups", "before-rust.sqlite3"))).toBe(true);
  });
});
