// Holds the Rust library service to the TypeScript one's answers, over the socket protocol the
// app speaks. Needs the Rust binary: set INKLING_RUST_LIBRARY to it, as CI and check:changed do.

import { Database } from "bun:sqlite";
import { LibraryRpcs } from "@inkling/contracts";
import { IMAGE_MODEL, TEXT_MODEL, WorkerRpcs } from "@inkling/contracts/jobs";
import type { NormalizedArticle } from "@inkling/ingestion/types";
import { workerHandlersLayer, type WorkerOptions } from "@inkling/jobs/handlers";
import { container, fixture, opf, zip } from "@inkling/jobs/test-fixtures";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { type ChildProcess, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { cp, mkdir, mkdtemp, rm } from "node:fs/promises";
import { createConnection, createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import sharp from "sharp";
import { serviceAddress, serviceToken } from "../../apps/desktop/src/service/address.ts";
import { acceptConnection, greetService } from "../../apps/desktop/src/service/handshake.ts";
import { makeLibraryServer } from "../../packages/library/src/library-server.ts";
import { seedLibrary } from "../dev/seeded-library.ts";

// Bun uses the system's SQLite on macOS, which leaves out what the TypeScript library needs.
if (process.platform === "darwin")
  Database.setCustomSQLite("/opt/homebrew/opt/sqlite/lib/libsqlite3.dylib");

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

/** Joins a library as its model worker, with what it computes and fetches made up. */
async function work(libraryDirectory: string, options: Partial<WorkerOptions> = {}) {
  const socket = createConnection(serviceAddress(libraryDirectory));
  const port = socketPort(socket);
  await greetService(port, await serviceToken(libraryDirectory), "worker");
  const server = RpcServer.layer(WorkerRpcs).pipe(
    Layer.provide(workerHandlersLayer({ ...madeUp, ...options })),
    Layer.provide(
      layerProtocol((onPort) => {
        onPort(port);
        return () => {};
      }),
    ),
  );
  const launched: Effect.Effect<never, unknown> = Layer.launch(server);
  const fiber = Effect.runFork(launched);
  return {
    stop: () => Effect.runPromise(Fiber.interrupt(fiber)),
    /** As if the process died. */
    kill: () => socket.destroy(),
  };
}

const refused = () => Object.assign(new Error("refused"), { permanent: true });
/** Says which text it was made from, so an embedding of the wrong words shows. */
const vectorOf = (model: string, of: string | Buffer) => {
  const vector = Float32Array.from(createHash("sha256").update(of).digest().subarray(0, 8));
  return { model, vector, bytes: Buffer.from(vector.buffer) };
};
/** As tall as a book's cover; a wider picture is passed over. */
const portrait = await sharp({
  create: { width: 200, height: 300, channels: 3, background: "#aa3322" },
})
  .png()
  .toBuffer();
const picture = async (url: string) => {
  if (url.includes("refused")) throw refused();
  if (url.includes("cover")) return portrait;
  return url.includes("nothing") ? null : fixture("image-meme-01.png");
};
const page = {
  description: "",
  author: "",
  publishedDate: null,
  html: "",
  text: "",
  imageUrls: [],
  imageDimensions: [],
  safeEmbeds: [],
  extractor: "defuddle" as const,
};
const pages: Record<string, Partial<NormalizedArticle>> = {
  "https://example.com/article": {
    canonicalUrl: "https://example.com/article?canonical=1#part",
    title: "  The page's title ",
    author: "A. Writer",
    // Cut between characters: TypeScript would store half of one it lands inside, and Rust none.
    text: `${"é".repeat(178)}😀 and the rest`,
    html: `<p>Read</p><img src="/one.png?a=1&amp;b=2"><img src="/one.png?a=1&amp;b=2">
      <img src="/refused.png"><img src="/nothing.png"><img alt="none">`,
    imageUrls: ["https://example.com/lead.png"],
    imageDimensions: [{ url: "https://example.com/lead.png", width: 3, height: 2 }],
  },
  "https://example.com/post": {
    title: "A post",
    description: "What the post says",
    social: {
      provider: "x",
      postUrl: "https://x.com/example/status/3",
      postId: "3",
      text: "What the post says",
      avatarUrl: "https://pbs.twimg.com/avatar.png",
      media: [
        { kind: "photo", url: "https://pbs.twimg.com/refused.png", width: 1, height: 1 },
        { kind: "photo", url: "https://pbs.twimg.com/two.png", width: 1, height: 1 },
      ],
      quote: {
        postId: "4",
        postUrl: "https://x.com/example/status/4",
        text: "",
        media: [{ kind: "photo", url: "https://pbs.twimg.com/four.png", width: 1, height: 1 }],
      },
      linkCard: {
        url: "https://example.com",
        imageUrl: "https://pbs.twimg.com/nothing.png",
        large: true,
      },
    },
  },
  "https://example.com/book": {
    title: "A book",
    book: {
      isbn: "9780000000000",
      pages: 12,
      coverUrls: ["https://example.com/wide.png", "https://example.com/cover.png"],
    },
  },
};
const madeUp: WorkerOptions = {
  modelCacheDirectory: "unused",
  ocr: { recognize: async (image) => (image.length % 2 ? "" : `  read ${image.length} bytes `) },
  embeddings: {
    embedText: async (text) => vectorOf(TEXT_MODEL, text),
    embedQuery: async (text) => vectorOf(TEXT_MODEL, text),
    embedImage: async (image) => vectorOf(IMAGE_MODEL, image),
  },
  extractUrl: async (url) => {
    const found = pages[url];
    if (!found) throw refused();
    return { ...page, sourceUrl: url, fetchedUrl: url, canonicalUrl: url, title: "", ...found };
  },
  downloadXMedia: picture,
  downloadArticleImage: picture,
  downloadBookCover: picture,
  videoDecoderPath: null,
};

/** The TypeScript library server, on the same address a service for this library would use. */
async function serveTypeScript(libraryDirectory: string) {
  const clients = queuedPorts();
  const worker = latestPort();
  const token = await serviceToken(libraryDirectory);
  const server = createServer((socket) => {
    const port = socketPort(socket);
    void acceptConnection(port, token, { build: "typescript", pid: process.pid }).then((role) => {
      if (role === "library") clients.offer(port);
      if (role === "worker") worker.offer(port);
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
    workerPorts: worker.source,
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
  // One saved link for each way a link is, or only looks like, a video's own page.
  const links = [
    "https://youtu.be/abc_DEF-1",
    "https://www.youtube.com./watch?t=1&v=abcdef",
    "https://m.youtube.com/shorts/abcdef/more",
    "https://youtube.com/@channel",
    "https://youtube.com/watch/?v=abcdef",
    "http://youtu.be/abcdef",
    "https://youtu.be:444/abcdef",
    "https://me@youtu.be/abcdef",
    "https://vimeo.com/123",
    "https://vimeo.com/channels/staff/123",
    "https://vimeo.com/someone/123",
    "https://vimeo.com/about",
  ];
  links.forEach((link, index) => {
    add(`link-${index}`, index % 2 ? "article" : "URL", "", "{}", 20 + index);
    db.run("UPDATE items SET source_url = ? WHERE id = ?", [link, `link-${index}`]);
  });
  add("a-tweet", "tweet", "", "{}", 40);
  add("an-image", "image", "", "{}", 41);
  add("a-pdf", "pdf", "", "{}", 42);
  const searched: [string, string, string, string][] = [
    ["kyoto", "note", "Kyoto winter", ""],
    ["kyoto-text", "article", "Old temples", "a walk through Kyoto in winter"],
    ["cafe", "note", "Café Zürich", ""],
    ["red-title", "note", "red bicycle ideas", ""],
    ["red-photo", "image", "IMG 1", "bicycle"],
    ["cat-photo", "image", "The cat’s nap", ""],
    ["cat-scan", "image", "Category list", "concatenate"],
  ];
  searched.forEach(([id, kind, title, ocr], index) => {
    add(id, kind, ocr, "{}", 50 + index);
    db.run("UPDATE items SET title = ? WHERE id = ?", [title, id]);
  });
  const color = db.prepare("INSERT INTO item_colors (item_id, family, coverage) VALUES (?, ?, ?)");
  color.run("red-photo", "red", 0.4);
  color.run("red-photo", "blue", 0.2);
  color.run("cat-photo", "blue", 0.6);
  color.run("cat-scan", "red", 0.01);
  const embedding = db.prepare(
    `INSERT INTO item_embeddings (item_id, kind, model, dimension, vector, created_at)
     VALUES (?, ?, ?, ?, ?, 1)`,
  );
  const vectors: [string, "text" | "image", string, number[]][] = [
    ["kyoto", "text", TEXT_MODEL, [1, 0]],
    ["kyoto-text", "text", TEXT_MODEL, [0.9, 0.1]],
    ["cafe", "text", TEXT_MODEL, [0.2, 0.8]],
    ["red-title", "text", "an-older-model", [1, 0]],
    ["a-tweet", "text", TEXT_MODEL, [1, 0]],
    ["red-photo", "text", TEXT_MODEL, [1, 0]],
    ["red-photo", "image", IMAGE_MODEL, [1, 0]],
    ["cat-photo", "image", IMAGE_MODEL, [0.5, 0.5]],
    ["cat-scan", "image", IMAGE_MODEL, [0.7, 0.1, 0.1]],
  ];
  for (const [id, by, model, vector] of vectors)
    embedding.run(id, by, model, vector.length, new Uint8Array(Float32Array.from(vector).buffer));
  const queue = db.prepare(
    `INSERT INTO jobs (id, item_id, kind, status, error_message, retry_count, created_at,
     started_at, completed_at, progress_current, progress_total, progress_message)
     VALUES (?, 'a-book', ?, ?, ?, 3, ?, 2, 3, 1, 2, 'said')`,
  );
  queue.run("replaced", "enrich_url", "failed", "no answer", 1);
  queue.run("done", "enrich_url", "completed", null, 2);
  queue.run("broken", "generate_embedding", "failed", "no model", 3);
  queue.run("silent", "book_cover", "failed", "no cover", 4);
  db.run("INSERT OR REPLACE INTO app_settings (key, value) VALUES ('onboarding_completed', '1')");
  db.close();
}

const searches = [
  "",
  "  ",
  '"',
  "k",
  "ky",
  "kyoto winter",
  "Kyoto\u00a0wint",
  "winter kyoto",
  'kyoto" OR (x*',
  "NEAR(a b)",
  "title:kyoto",
  "zurich",
  "kyotp",
  "kyoot wintre",
  "zürihc",
  "kyotp kyoto",
  "aaaa bbbb cccc dddd kyotp",
  "nothingatall",
  "red",
  "red bicycle",
  "Red, and blue",
  "light blue nap",
  "dark matter",
  "the",
  "red and the",
  "🚲",
];

describe.skipIf(!binary)("the Rust library service", () => {
  let root: string;
  let typescript: Awaited<ReturnType<typeof open>>;
  let rust: Awaited<ReturnType<typeof open>>;
  let stopTypeScript: () => Promise<void>;
  let child: ChildProcess;
  let rustDirectory: string;

  const startRust = (...more: string[]) =>
    spawn(binary!, ["--library-directory", rustDirectory, "--build", "contract", ...more], {
      stdio: ["ignore", "ignore", "inherit"],
    });
  const stopRust = async () => {
    if (!child || child.exitCode !== null || child.signalCode !== null) return;
    const gone = new Promise((exited) => child.once("exit", exited));
    child.kill();
    await gone;
  };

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

    // A job that was running when its service was killed.
    for (const directory of [typescriptDirectory, rustDirectory]) {
      const db = new Database(join(directory, "library.sqlite3"));
      db.run(`INSERT INTO jobs (id, item_id, kind, status, created_at, started_at, worker_id,
        lease_until, progress_current) VALUES ('stranded', 'kyoto', 'generate_embedding',
        'processing', 5, 6, 'gone', 99999999999999, 1)`);
      db.close();
    }

    stopTypeScript = await step("the second start", serveTypeScript(typescriptDirectory));
    typescript = await step("connecting to TypeScript", open(typescriptDirectory));
    child = startRust();
    rust = await step("connecting to Rust", open(rustDirectory));
  }, 90_000);

  afterAll(async () => {
    await typescript?.close();
    await rust?.close();
    await stopTypeScript?.();
    await stopRust();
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
    const kinds = await rust.client.kindCounts({});
    expect(kinds).toStrictEqual(await typescript.client.kindCounts({}));
    expect(kinds.find(({ kind }) => kind === "Video")!.count).toBeGreaterThan(4);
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
    expect(await message(rust.client.lastExport({}))).toBe(
      "LibraryError: lastExport is not available in this service yet",
    );
  });

  test("search finds the same cards in the same order", async () => {
    const found = async (input: Parameters<typeof rust.client.search>[0]) => {
      const cards = await rust.client.search(input);
      expect(cards, JSON.stringify(input)).toStrictEqual(await typescript.client.search(input));
      return cards.map((card) => card.id);
    };
    for (const query of searches) {
      for (const limit of [1, 100]) {
        await found({ query, limit, semantic: false });
        await found({ query, limit, instant: true });
      }
      await found({ query, limit: 5 });
    }
    // Several of those must have found something, or the two would agree on nothing.
    expect(await found({ query: "kyoot wintre", limit: 5 })).toEqual(["kyoto-text", "kyoto"]);
    expect((await found({ query: "kyoto winter", limit: 5 }))[0]).toBe("kyoto");
    expect(await found({ query: "red", limit: 100 })).toEqual(
      expect.arrayContaining(["red-photo", "red-title"]),
    );
  });

  test("similar items match", async () => {
    for (const by of ["text", "image"] as const) {
      for (const id of ["kyoto", "red-photo", "cat-scan", "red-title", "not-there"]) {
        for (const limit of [1, 10]) {
          const input = { id, by, limit };
          expect(await rust.client.similar(input)).toStrictEqual(
            await typescript.client.similar(input),
          );
        }
      }
    }
    const near = await rust.client.similar({ id: "kyoto", by: "text", limit: 10 });
    expect(near.map((card) => card.id)).toEqual(["kyoto-text", "cafe"]);
  });

  test("a window's change stream does not hold up its other calls", async () => {
    const unsubscribe = rust.client.changes(() => {});
    expect(await rust.client.sampleCount({})).toBe(1);
    unsubscribe();
    expect(await rust.client.sampleCount({})).toBe(1);
  });

  // From here on the two libraries change, by the same calls in the same order.
  type Client = typeof rust.client;
  const outcome = async (call: Promise<unknown>) =>
    call.catch((error: { _tag?: string; message: string }) => `${error._tag}: ${error.message}`);
  /** What both answer, with what each makes up for itself, ids and times, checked and left out. */
  const bothAnswer = async (call: (client: Client) => Promise<unknown>) => {
    const started = Date.now();
    const [ours, theirs] = [
      await outcome(call(rust.client)),
      await outcome(call(typescript.client)),
    ];
    const plain = (answer: unknown) => {
      if (typeof answer !== "object" || answer === null || !("updatedAt" in answer)) return answer;
      const { id: _, createdAt: _at, updatedAt, ...rest } = answer as Record<string, unknown>;
      return {
        ...rest,
        isTouched: Number(updatedAt) >= started,
      };
    };
    expect(plain(ours)).toStrictEqual(plain(theirs));
    return { ours, theirs } as { ours: { id: string }; theirs: { id: string } };
  };
  /** The columns no call answers with, and the jobs a write queued. */
  const stored = (directory: string, id: string) => {
    const db = new Database(join(directory, "library.sqlite3"), { readonly: true });
    try {
      return {
        item: db
          .query("SELECT content_fingerprint, url_key, metadata FROM items WHERE id = ?")
          .get(id),
        jobs: db.query("SELECT DISTINCT kind FROM jobs WHERE item_id = ? ORDER BY kind").all(id),
        found: db
          .query(
            "SELECT COUNT(*) AS n FROM items_fts WHERE rowid = (SELECT rowid FROM items WHERE id = ?)",
          )
          .get(id),
      };
    } finally {
      db.close();
    }
  };
  const bothStore = ({ ours, theirs }: Awaited<ReturnType<typeof bothAnswer>>) => {
    const kept = stored(rustDirectory, ours.id);
    expect(kept.item).not.toBeNull();
    expect(kept).toStrictEqual(stored(join(root, "typescript"), theirs.id));
  };

  test("captures match, new and repeated", async () => {
    const captures: ((client: Client) => Promise<unknown>)[] = [
      (client) =>
        client.createNote({
          title: "  A title  ",
          body: " # Kept *as* typed \n",
          metadata: { b: 1, sample: true, a: [null, 1.5], c: {} },
        }),
      (client) => client.createNote({ body: "a sample", sample: true }),
      // The same words again, now the user's own.
      (client) => client.createNote({ body: "a sample" }),
      (client) => client.createQuote({ body: " Said. ", attribution: " B. Speaker, A Book " }),
      (client) =>
        client.createQuote({
          body: 'Read \u2028 \b\u001f\u007f "here"',
          sourceUrl: "https://Example.com/a#b",
        }),
      ...[
        "https://EXAMPLE.com:443/a//?utm_source=x&b=2&a=%20+é&fbclid=1#part",
        "http://example.com/a?a=++%C3%A9&b=2",
        "https://bücher.example.:8080/%7Euser/ü/?q=a'b(c)*~",
        " https://user@example.com/ ",
      ].map((sourceUrl) => (client: Client) => client.captureUrl({ sourceUrl })),
      (client) =>
        client.captureUrl({ sourceUrl: "https://example.com/t", title: " T ", captureSource: "x" }),
    ];
    for (const capture of [...captures, ...captures]) bothStore(await bothAnswer(capture));
  });

  test("captures that cannot be saved are refused in the same words", async () => {
    await bothAnswer((client) => client.createNote({ body: " \ufeff\n" }));
    await bothAnswer((client) => client.createQuote({ body: " " }));
    await bothAnswer((client) => client.createQuote({ body: "😀".repeat(1001) }));
    await bothAnswer((client) => client.createQuote({ body: "a", attribution: "b".repeat(241) }));
    for (const sourceUrl of ["", "example.com", "ftp://example.com", "https://", "javascript:1"]) {
      await bothAnswer((client) => client.captureUrl({ sourceUrl }));
      await bothAnswer((client) => client.createQuote({ body: "a", sourceUrl }));
    }
  });

  test("a note's plain text matches, whatever is typed", async () => {
    const parts = [
      "*",
      "**",
      "***",
      "_",
      "__",
      "___",
      "~~",
      "`",
      "```",
      "```js\n",
      "\n",
      "\r\n",
      "\u2028",
      " ",
      "\u00a0",
      "\u0085",
      "\ufeff",
      "# ",
      "> ",
      "- ",
      "1. ",
      "[ ] ",
      "[x](y)",
      "![z](w)",
      "[",
      "](",
      ")",
      "<br>",
      "<em>",
      "</p>",
      "<!-- c -->",
      "<!--",
      "<",
      ">",
      "<https://e.com/a_b>",
      "<a@b.c>",
      "&amp;",
      "&lt;b&gt;",
      "&#0;",
      "&#x80;",
      "&#xd800;",
      "&#99999999999;",
      "&nope;",
      "&amp",
      "&nbsp;",
      "&NotEqualTilde;",
      "a",
      "word",
      "é",
      "𝐀",
      "😀",
      "9",
      ".",
      "!",
      "\0",
      "\u00000\u0000",
    ];
    let seed = 7;
    const next = (below: number) => {
      seed = (seed * 48271) % 2147483647;
      return seed % below;
    };
    for (let round = 0; round < 400; round++) {
      const body = `n${round} ${Array.from({ length: 1 + next(14) }, () => parts[next(parts.length)]).join("")}`;
      await bothAnswer((client) => client.createNote({ body }));
    }
  }, 60_000);

  test("edits match", async () => {
    const note = await bothAnswer((client) => client.createNote({ body: "to edit", sample: true }));
    const quote = await bothAnswer((client) => client.createQuote({ body: "to cite" }));
    const edit = async (
      item: Awaited<ReturnType<typeof bothAnswer>>,
      input: Omit<Parameters<Client["updateItem"]>[0], "id">,
    ) => {
      await bothAnswer((client) =>
        client.updateItem({ ...input, id: (client === rust.client ? item.ours : item.theirs).id }),
      );
      bothStore(item);
      await bothAnswer((client) =>
        client.item({ id: (client === rust.client ? item.ours : item.theirs).id }),
      );
    };
    await edit(note, { metadataPatch: { sample: false, z: 1 } });
    await edit(note, { body: " **new** words " });
    await edit(note, { note: "refused" });
    await edit(note, { body: " " });
    await edit(note, { title: " t ", description: " d ", bodyFormat: "MD" });
    await edit(note, { bodyFormat: "html" });
    await edit(quote, { sourceUrl: "https://example.com/cited#x", sourceLabel: "Cited" });
    await edit(quote, { sourceUrl: "nowhere" });
    await edit(quote, {
      note: "",
      metadata: { quoteText: " other ", sample: true, html: "<p>x</p>" },
    });
    await edit(quote, { sourceUrl: "https://example.com/again" });
    await bothAnswer((client) =>
      client.articleHtml({ id: (client === rust.client ? quote.ours : quote.theirs).id }),
    );
    await bothAnswer((client) => client.updateItem({ id: "not-there", title: "x" }));
    await bothAnswer((client) => client.updateItem({ id: "not-there", body: "x" }));
    await bothAnswer((client) => client.item({ id: "not-there" }));
  });

  test("jobs are listed, retried and queued alike", async () => {
    // The TypeScript service runs its jobs, so only those it leaves alone are compared whole.
    const settled = async (client: Client) =>
      (await client.jobsFor({ itemIds: ["a-book", "not-there"] })).filter(
        (job) => job.status === "failed" || job.status === "completed",
      );
    expect(await settled(rust.client)).toStrictEqual(await settled(typescript.client));
    expect((await settled(rust.client)).map((job) => job.id)).toEqual(["broken", "done"]);
    const before = await rust.client.activeJobs({});
    for (const jobId of ["replaced", "done", "not-there", "silent", "broken", "broken"])
      await bothAnswer((client) => client.retryJob({ jobId }));
    expect(await rust.client.activeJobs({})).toBe(before + 1);
    const [retried] = await rust.client.jobsFor({ itemIds: ["a-book"] });
    expect(retried).toMatchObject({
      id: "broken",
      status: "pending",
      retryCount: 0,
      errorMessage: null,
      progressCurrent: 0,
    });
    for (const itemId of ["a-book", "not-there"])
      await bothAnswer((client) => client.runOcr({ itemId }));
    for (const [itemId, kind] of [
      ["an-image", "ocr_image"],
      ["a-pdf", "ocr_pdf_page"],
    ] as const) {
      const id = await rust.client.runOcr({ itemId });
      expect(await rust.client.runOcr({ itemId })).toBe(id);
      expect(await rust.client.jobsFor({ itemIds: [itemId] })).toContainEqual(
        expect.objectContaining({ id, kind, status: "pending" }),
      );
    }
  });

  test("Spaces match through every change", async () => {
    type Both = Awaited<ReturnType<typeof bothAnswer>>;
    const of = (client: Client, both: Both) =>
      client === rust.client ? both.ours.id : both.theirs.id;
    // Ids and times are each library's own, so Spaces are compared by the rest, in order.
    const spaces = async (client: Client, call: Promise<unknown> = client.spaces({})) => {
      const answer = await outcome(call);
      return Array.isArray(answer)
        ? answer.map(({ id: _, createdAt: _at, updatedAt: _when, ...rest }) => rest)
        : answer;
    };
    const sameSpaces = (call?: (client: Client) => Promise<unknown>) =>
      bothAnswer((client) => spaces(client, call?.(client)));
    const members = ["a-book", "long-post", "damaged", "half-post", "sample"];

    const regular = await bothAnswer((client) =>
      client.createSpace({ name: " Shelf ", kind: "regular", color: "pink", query: { text: "x" } }),
    );
    const smart = await bothAnswer((client) =>
      client.createSpace({ name: "Found", query: { text: " book ", kind: null } }),
    );
    for (const name of [" ", "é".repeat(41)])
      await bothAnswer((client) => client.createSpace({ name }));
    await bothAnswer((client) =>
      client.createSpace({ name: "long", query: { text: "a".repeat(513) } }),
    );
    await sameSpaces();

    const update = (both: Both, input: Omit<Parameters<Client["updateSpace"]>[0], "id">) =>
      bothAnswer((client) => client.updateSpace({ ...input, id: of(client, both) }));
    await update(regular, { name: "Books", color: "green" });
    await update(regular, { query: { text: "y" } });
    await update(smart, { query: { kind: "book" }, position: 0.5 });
    await update(smart, { name: "" });
    await bothAnswer((client) => client.updateSpace({ id: "not-there", name: "x" }));
    await bothAnswer((client) => client.updateSpace({ id: "not-there", query: {} }));
    await sameSpaces();

    for (const both of [regular, smart]) {
      for (const itemIds of [[...members, "not-there"], ["a-book"], []]) {
        await bothAnswer(async (client) =>
          [
            ...(await client.removeManyFromSpace({ spaceId: of(client, both), itemIds })),
            "then",
            ...(await client.addManyToSpace({ spaceId: of(client, both), itemIds })),
          ].sort(),
        );
      }
      for (const itemId of ["a-book", "not-there"]) {
        const place = (client: Client) => ({ spaceId: of(client, both), itemId });
        const where = async (client: Client) => ({
          in: (await client.itemSpaces({ itemId })).length,
          keptOut: (await client.itemSpaceExclusions({ itemId })).length,
        });
        await bothAnswer((client) => client.removeFromSpace(place(client)));
        await bothAnswer(where);
        await bothAnswer((client) => client.addToSpace(place(client)));
        await bothAnswer(where);
      }
    }
    await bothAnswer((client) => client.addToSpace({ spaceId: "not-there", itemId: "a-book" }));
    await bothAnswer((client) => client.addManyToSpace({ spaceId: "not-there", itemIds: [] }));

    // Each time an item was added is its place, so both get the same times, two of them equal.
    for (const [directory, id] of [
      [rustDirectory, regular.ours.id],
      [join(root, "typescript"), regular.theirs.id],
    ]) {
      const db = new Database(join(directory, "library.sqlite3"));
      members.forEach((item, index) =>
        db.run("UPDATE space_items SET added_at = ? WHERE space_id = ? AND item_id = ?", [
          index >> 1,
          id,
          item,
        ]),
      );
      db.close();
    }
    const pages = async (client: Client, limit: number) => {
      const scope = { _tag: "Space", spaceId: of(client, regular) } as const;
      const seen: unknown[] = [];
      let cursor: string | null = null;
      do {
        const page: Awaited<ReturnType<Client["cards"]>> = await client.cards({
          scope,
          cursor,
          limit,
        });
        seen.push({
          ids: page.cards.map((card) => card.id),
          next: page.next,
          total: page.total,
        });
        cursor = page.next;
      } while (cursor !== null);
      return seen;
    };
    for (const limit of [0, 2, 5, 1000]) await bothAnswer((client) => pages(client, limit));
    expect(await pages(rust.client, 2)).toHaveLength(3);
    await bothAnswer((client) =>
      client.cards({
        scope: { _tag: "Space", spaceId: of(client, regular) },
        cursor: "[1,2,3]",
        limit: 5,
      }),
    );
    await bothAnswer((client) =>
      client.cards({ scope: { _tag: "Space", spaceId: "not-there" }, cursor: null, limit: 5 }),
    );

    await sameSpaces((client) =>
      client.swapSpaces({ firstId: of(client, regular), secondId: of(client, smart) }),
    );
    await sameSpaces((client) =>
      client.swapSpaces({ firstId: of(client, regular), secondId: of(client, regular) }),
    );
    await sameSpaces((client) =>
      client.swapSpaces({ firstId: of(client, regular), secondId: "not-there" }),
    );

    // Deleting keeps the items, and undo brings back what each Space held.
    for (const both of [regular, smart])
      await bothAnswer((client) => client.deleteSpace({ id: of(client, both) }));
    await sameSpaces();
    await bothAnswer((client) => client.item({ id: "a-book" }));
    await bothAnswer((client) => client.createSpace({ name: "In the old place" }));
    for (const both of [regular, smart])
      await sameSpaces((client) => client.restoreSpace({ id: of(client, both) }));
    const again = await outcome(rust.client.restoreSpace({ id: regular.ours.id }));
    expect(again).toBe(`LibraryError: space not found: ${regular.ours.id}`);
    await bothAnswer((client) => pages(client, 5));
    await bothAnswer((client) => client.deleteSpace({ id: "not-there" }));
    // Only the newest five deletes can be undone.
    const first = await bothAnswer((client) => client.createSpace({ name: "gone for good" }));
    await bothAnswer((client) => client.deleteSpace({ id: of(client, first) }));
    for (let index = 0; index < 5; index++) {
      const space = await bothAnswer((client) => client.createSpace({ name: `${index}` }));
      await bothAnswer((client) => client.deleteSpace({ id: of(client, space) }));
    }
    const restored = await outcome(rust.client.restoreSpace({ id: first.ours.id }));
    expect(restored).toBe(`LibraryError: space not found: ${first.ours.id}`);
    await sameSpaces();
  });

  test("Smart Spaces show the same matches, and shuffling draws from what is shown", async () => {
    const queries: [string, { text?: string; kind?: string }][] = [
      ["Everything", {}],
      ["Cats", {}],
      ["Pets", { text: "photos of the cats" }],
      ["Words", { text: "kyoto" }],
      ["Articles", { text: "kyoto", kind: "Article" }],
      ["Reading", { kind: "article" }],
      ["Images", { kind: "IMAGE" }],
      ["Quoted", { text: '"' }],
    ];
    for (const [name, query] of queries) {
      const space = await bothAnswer((client) => client.createSpace({ name, query }));
      const of = (client: Client) => (client === rust.client ? space.ours : space.theirs).id;
      const shown = (client: Client, cursor: string | null = null) =>
        client.cards({ scope: { _tag: "Space", spaceId: of(client) }, cursor, limit: 5 });
      const page = async (client: Client, cursor?: string) => {
        const { cards, ...rest } = await shown(client, cursor);
        return { ...rest, ids: cards.map((card) => card.id).filter((id) => seeded.has(id)) };
      };
      const seeded = new Set(["kyoto", "kyoto-text", "cat-photo", "cat-scan", "red-photo"]);
      await bothAnswer((client) => page(client));
      await bothAnswer((client) => page(client, "[]"));
      await bothAnswer((client) =>
        client.removeFromSpace({ spaceId: of(client), itemId: "cat-photo" }),
      );
      await bothAnswer((client) => page(client));
      const all = new Set((await shown(rust.client)).cards.map((card) => card.id));
      const drawn = await rust.client.shuffle({ spaceId: of(rust.client), limit: 100 });
      expect(drawn).toHaveLength(Math.min(100, all.size));
      expect(drawn.every((card) => all.has(card.id))).toBe(true);
    }
    const first = await rust.client.shuffle({ limit: 100 });
    expect(new Set(first.map((card) => card.id)).size).toBe(first.length);
    expect((await rust.client.shuffle({ limit: 3 })).length).toBe(3);
    expect(await rust.client.shuffle({ limit: 100 })).not.toEqual(first);
    expect(await outcome(rust.client.shuffle({ spaceId: "not-there", limit: 3 }))).toBe(
      "LibraryError: space not found: not-there",
    );
  });

  test("archiving and deleting match, and windows hear of the same changes", async () => {
    const listen = (client: Client) => {
      const heard: { _tag: string }[] = [];
      const last = Promise.withResolvers<void>();
      let lastId: string | undefined;
      const check = (change: { _tag: string; ids?: ReadonlyArray<string> }) => {
        if (lastId && change._tag === "ItemsChanged" && change.ids?.includes(lastId))
          last.resolve();
      };
      return {
        heard,
        /** Settles once it has heard of this item, and so of everything before it. */
        until: (id: string) => {
          lastId = id;
          heard.forEach(check);
          return last.promise;
        },
        stop: client.changes((change) => {
          heard.push(change);
          check(change);
        }),
      };
    };
    const [ours, theirs] = [listen(rust.client), listen(typescript.client)];
    const files = (directory: string, id: string) => join(directory, "assets", "items", id);
    for (const directory of [rustDirectory, join(root, "typescript")])
      await mkdir(files(directory, "a-book"), { recursive: true });

    await bothAnswer((client) => client.setArchived({ id: "not-there", archived: true }));
    await bothAnswer((client) => client.setArchived({ id: "a-book", archived: true }));
    const ids = ["a-book", "damaged", "not-there"];
    const moved = async (client: Client) =>
      (await client.setArchivedMany({ ids, archived: true })).map((card) => card.id);
    expect(await moved(rust.client)).toEqual(["damaged"]);
    expect(await moved(typescript.client)).toEqual(["damaged"]);
    expect(await moved(rust.client)).toEqual([]);
    expect(await moved(typescript.client)).toEqual([]);
    await bothAnswer((client) => client.deleteItem({ id: "long-post" }));
    await bothAnswer((client) => client.deleteItem({ id: "a-book" }));
    for (const directory of [rustDirectory, join(root, "typescript")])
      expect(existsSync(files(directory, "a-book"))).toBe(false);
    expect(stored(rustDirectory, "a-book").jobs).toEqual([]);
    const deleted = async (call: (client: Client) => Promise<ReadonlyArray<string>>) => {
      const removed = [...(await call(rust.client))].sort();
      expect(removed.length).toBeGreaterThan(0);
      expect(removed).toEqual([...(await call(typescript.client))].sort());
    };
    await deleted((client) => client.deleteArchived({}));
    await bothAnswer((client) => client.createNote({ body: "heard", sample: false }));
    const archivedNote = await bothAnswer((client) => client.createNote({ body: "saved again" }));
    await bothAnswer((client) =>
      client.setArchived({
        id: (client === rust.client ? archivedNote.ours : archivedNote.theirs).id,
        archived: true,
      }),
    );
    // Saving it again takes it back out of the archive.
    await bothAnswer((client) => client.createNote({ body: "saved again" }));
    const last = await bothAnswer((client) => client.createNote({ body: "the last change" }));
    await Promise.all([ours.until(last.ours.id), theirs.until(last.theirs.id)]);
    ours.stop();
    theirs.stop();
    // Jobs also change as the TypeScript service's own lanes look for work.
    const told = (heard: { _tag: string }[]) =>
      heard.map((change) => change._tag).filter((tag) => tag !== "JobsChanged");
    expect(told(ours.heard)).toEqual(told(theirs.heard));
    expect(ours.heard.map((change) => change._tag)).toContain("JobsChanged");
  });

  test("removing the samples leaves the user's own", async () => {
    const samples = async (client: Client) => (await client.removeSamples({})).length;
    expect(await samples(rust.client)).toBe(await samples(typescript.client));
    await bothAnswer((client) => client.sampleCount({}));
    await bothAnswer((client) => client.completeOnboarding({}));
  });

  const directories = () => [rustDirectory, join(root, "typescript")];
  const jobRow = (directory: string, id: string) => {
    const db = new Database(join(directory, "library.sqlite3"), { readonly: true });
    try {
      return db.query("SELECT * FROM jobs WHERE id = ?").get(id) as Record<string, unknown>;
    } finally {
      db.close();
    }
  };

  test("a job left running by a service that is gone waits to run again", () => {
    for (const directory of directories())
      expect(jobRow(directory, "stranded")).toMatchObject({
        status: "pending",
        retry_count: 0,
        worker_id: null,
        lease_until: null,
        started_at: null,
      });
  });

  test("every kind of job stores the same result", async () => {
    const epub = zip({
      "META-INF/container.xml": container("book.opf"),
      "book.opf": opf("<dc:title>Its own title</dc:title><dc:creator>B. Writer</dc:creator>", ""),
    });
    type Saved = {
      kind: string;
      jobs: string[];
      file?: [string, Buffer];
      values?: Record<string, string>;
    };
    const saved: Record<string, Saved> = {
      "w-image": {
        kind: "image",
        file: ["photo.png", fixture("image-rotated-01.png")],
        jobs: ["ocr_image", "generate_embedding", "image_thumbnail"],
      },
      // Neither reads as a picture, so its text is found and its card image is not.
      "w-torn": {
        kind: "image",
        file: ["torn.png", Buffer.from("not a picture!")],
        jobs: ["image_thumbnail", "ocr_image", "generate_embedding"],
      },
      "w-gone": { kind: "image", jobs: ["image_thumbnail"] },
      "w-outside": {
        kind: "image",
        jobs: ["image_thumbnail"],
        values: { local_asset_path: "assets/../library.sqlite3" },
      },
      "w-pdf": {
        kind: "pdf",
        file: ["paper.pdf", fixture("pdf-native-text-01.pdf")],
        jobs: ["ocr_pdf_page"],
      },
      // The backfill finds this one: nothing queued a card image for it.
      "w-old-pdf": { kind: "pdf", file: ["old.pdf", fixture("pdf-tables-01.pdf")], jobs: [] },
      "w-video": {
        kind: "video",
        file: ["clip.mp4", Buffer.from("no video")],
        jobs: ["video_poster"],
      },
      "w-epub": {
        kind: "book",
        file: ["novel.epub", epub],
        jobs: ["book_cover"],
        values: { title: "novel.epub", metadata: JSON.stringify({ fileName: "novel.epub" }) },
      },
      "w-article": {
        kind: "url",
        jobs: ["enrich_url"],
        values: {
          source_url: "https://example.com/article",
          title: "example.com",
          metadata: JSON.stringify({ pendingUrlCapture: { initialTitle: "example.com" }, own: 1 }),
        },
      },
      "w-post": {
        kind: "url",
        jobs: ["enrich_url"],
        values: {
          source_url: "https://example.com/post",
          title: "Mine",
          metadata: JSON.stringify({
            pendingUrlCapture: { initialTitle: "Mine", preserveTitle: true },
          }),
        },
      },
      "w-book": {
        kind: "url",
        jobs: ["enrich_url"],
        values: { source_url: "https://example.com/book", description: "My words" },
      },
      "w-refused": {
        kind: "url",
        jobs: ["enrich_url"],
        values: { source_url: "https://example.com/refused" },
      },
      "w-note": {
        kind: "note",
        jobs: ["generate_embedding"],
        values: {
          body: "# Plan\n\n- **buy** [ink](https://example.com)\n",
          note: " aside ",
          metadata: JSON.stringify({ text: "left out", imported: { tags: ["a", 1, "b"] } }),
        },
      },
      "w-link": {
        kind: "url",
        jobs: ["generate_embedding"],
        values: {
          description: "About it",
          metadata: JSON.stringify({
            text: " words ",
            extractedText: "other words",
            imported: { folder: ["x", "y"], note: " n " },
          }),
        },
      },
    };
    for (const directory of directories()) {
      const db = new Database(join(directory, "library.sqlite3"));
      // What the other tests queued has its one try, so nothing here waits to be tried again.
      db.run("UPDATE jobs SET max_retries = 0 WHERE status = 'pending'");
      db.run("UPDATE items SET local_asset_path = NULL WHERE id = 'me-clip'");
      let at = 1_000;
      for (const [id, { kind, file, jobs, values }] of Object.entries(saved)) {
        const path = file ? `assets/items/${id}/${file[0]}` : `assets/items/${id}/gone.png`;
        const row = {
          id,
          kind,
          title: id,
          local_asset_path: file || kind === "image" ? path : null,
          created_at: at,
          updated_at: at,
          ...values,
        };
        db.prepare(
          `INSERT INTO items (${Object.keys(row).join()})
           VALUES (${Object.keys(row)
             .map(() => "?")
             .join()})`,
        ).run(...Object.values(row));
        if (file) {
          mkdirSync(join(directory, "assets", "items", id), { recursive: true });
          writeFileSync(join(directory, path), file[1]);
        }
        for (const job of jobs)
          db.prepare(
            `INSERT INTO jobs (id, item_id, kind, status, max_retries, created_at)
             VALUES (?, ?, ?, 'pending', 0, ?)`,
          ).run(`${id}-${job}`, id, job, at++);
      }
      db.close();
    }
    const workers = await Promise.all(directories().map((directory) => work(directory)));
    await Promise.all([rust.client.waitForIdleJobs({}), typescript.client.waitForIdleJobs({})]);

    const made = (directory: string, id: string) => {
      const db = new Database(join(directory, "library.sqlite3"), { readonly: true });
      const all = (sql: string) => db.query(sql).all(id) as Record<string, unknown>[];
      const [item] = all("SELECT * FROM items WHERE id = ?");
      const metadata = JSON.parse(item.metadata as string);
      if (metadata.ocrCompletedAt) metadata.ocrCompletedAt = "then";
      const folder = join(directory, "assets", "items", id);
      const result = {
        item: { ...item, metadata: JSON.stringify(metadata) } as Record<string, unknown>,
        colors: all("SELECT family, coverage FROM item_colors WHERE item_id = ? ORDER BY family"),
        vectors: all(
          `SELECT kind, model, dimension, hex(vector) AS vector FROM item_embeddings
           WHERE item_id = ? ORDER BY kind`,
        ),
        jobs: all(
          `SELECT kind, status, retry_count, worker_id, lease_until, progress_current,
           progress_total, ${id === "w-gone" ? "" : "error_message, progress_message,"}
           started_at IS NULL AS unstarted, completed_at IS NULL AS unfinished
           FROM jobs WHERE item_id = ? ORDER BY kind, created_at`,
        ),
        files: existsSync(folder)
          ? readdirSync(folder)
              .sort()
              .map((name) => [
                name,
                createHash("sha256")
                  .update(readFileSync(join(folder, name)))
                  .digest("hex"),
              ])
          : [],
      };
      db.close();
      return result;
    };
    const results = Object.fromEntries(
      Object.keys(saved).map((id) => {
        const ours = made(rustDirectory, id);
        expect(ours, id).toStrictEqual(made(join(root, "typescript"), id));
        return [id, ours];
      }),
    );
    // Enough of each to know that the two did not merely both do nothing.
    const files = (id: string) => results[id].files.map(([name]) => name);
    const failed = (id: string) =>
      results[id].jobs.filter((job) => job.status === "failed").map((job) => job.kind);
    expect(results["w-image"].item.thumbnail_path).toBe("assets/items/w-image/thumbnail.webp");
    expect(results["w-image"].colors.length).toBeGreaterThan(0);
    expect(results["w-image"].vectors).toHaveLength(2);
    expect(failed("w-image")).toEqual([]);
    expect(failed("w-torn")).toContain("image_thumbnail");
    expect(failed("w-outside")).toEqual(["image_thumbnail"]);
    expect(failed("w-gone")).toEqual(["image_thumbnail"]);
    expect(failed("w-video")).toEqual(["video_poster"]);
    expect(failed("w-refused")).toEqual(["enrich_url"]);
    expect(files("w-pdf")).toContain("thumbnail.webp");
    expect(files("w-old-pdf")).toContain("thumbnail.webp");
    expect(results["w-epub"].item.title).toBe("Its own title");
    expect(results["w-article"].item.title).toBe("The page's title");
    expect(files("w-article")).toHaveLength(2);
    expect(files("w-post")).toEqual(["x-avatar.png", "x-media-1.png", "x-quote-media-0.png"]);
    expect(results["w-post"].item.title).toBe("Mine");
    expect(results["w-book"].item.kind).toBe("book");
    expect(files("w-book")).toEqual(["thumbnail.webp"]);
    expect(results["w-book"].colors.length).toBeGreaterThan(0);
    expect(readdirSync(rustDirectory).filter((name) => name.startsWith(".inkling-"))).toEqual([]);
    await Promise.all(workers.map((worker) => worker.stop()));
    // Hundreds of jobs, each written to disk more than once: a slow Windows disk takes 40 s.
  }, 150_000);

  test("a PDF read without its first page's picture gets one after", async () => {
    await Promise.all(
      directories().map(async (directory) => {
        const db = new Database(join(directory, "library.sqlite3"));
        db.run("UPDATE items SET thumbnail_path = NULL WHERE id = 'w-pdf'");
        db.run(`INSERT INTO jobs (id, item_id, kind, status, created_at)
          VALUES ('read-again', 'w-pdf', 'ocr_pdf_page', 'pending', 8000000000000)`);
        db.close();
        const worker = await work(directory, {
          extractPdf: async () => ({ text: "words", engine: "made up", pages: [], ocrPages: 0 }),
        });
        const client = directory === rustDirectory ? rust.client : typescript.client;
        await client.waitForIdleJobs({});
        const [card] = await client.cardsById({ ids: ["w-pdf"] });
        expect(card.thumbnailPath).toBe("assets/items/w-pdf/thumbnail.webp");
        await worker.stop();
      }),
    );
  }, 30_000);

  test("search by meaning, and photos of a subject, find the same", async () => {
    // Directions a query can point in, and the prompts that photos are judged against.
    const toward: Record<string, number[]> = {
      "a photo of a cat": [0.6, 0.8],
      "a photo of a dog": [1, 0],
      "a screenshot of a computer screen with text": [0, 1],
      "a photo of a temple": [0.8, 0.6],
      // Away from every photo, so only what a photo shows can find it.
      cats: [0, -1],
      kyoto: [1, 0],
      "kyoto winter": [0, 1],
    };
    const embedQuery = async (text: string) => {
      const [angle] = createHash("sha256").update(text).digest();
      const vector = Float32Array.from(
        toward[text] ??
          (text.startsWith("a photo of")
            ? [0.1, 0.1]
            : [Math.cos(angle / 160), Math.sin(angle / 160)]),
      );
      return { ...vectorOf(TEXT_MODEL, text), vector };
    };
    // As the photos point: at a cat, a dog, a screen, and something none of them is.
    const items: [string, "text" | "image", number[]][] = [
      ["kyoto", "text", [1, 0]],
      ["kyoto-text", "text", [0.9, 0.1]],
      ["cafe", "text", [0.2, 0.8]],
      ["red-title", "text", [0.7, 0.7]],
      ["cat-photo", "text", [1, 0]],
      ["cat-photo", "image", [0.6, 0.8]],
      ["red-photo", "image", [1, 0]],
      ["cat-scan", "image", [0, 1]],
      ["cat-scan", "text", [1, 0]],
      ["w-image", "image", [0.601, 0.799]],
      ["w-torn", "image", [-1, 0]],
      // As near a cat as the rules allow, and nearer still to a screen.
      ["w-gone", "image", [0.3145, 0.95]],
    ];
    const workers = await Promise.all(
      directories().map(async (directory) => {
        const db = new Database(join(directory, "library.sqlite3"));
        db.run("UPDATE jobs SET max_retries = 0 WHERE status = 'pending'");
        for (const [id, by, vector] of items) {
          const model = by === "text" ? TEXT_MODEL : IMAGE_MODEL;
          db.prepare("DELETE FROM item_embeddings WHERE item_id = ? AND kind = ?").run(id, by);
          db.prepare(
            `INSERT INTO item_embeddings (item_id, kind, model, dimension, vector, created_at)
             VALUES (?, ?, ?, 2, ?, 1)`,
          ).run(id, by, model, new Uint8Array(Float32Array.from(vector).buffer));
        }
        db.close();
        return work(directory, {
          embeddings: { ...madeUp.embeddings!, embedQuery },
        });
      }),
    );
    /** Items made during these tests have ids of their own in each library, and are left out. */
    const known = (cards: ReadonlyArray<{ id: string }>) =>
      cards.map((card) => card.id).filter((id) => !/^[0-9a-f]{8}-/.test(id));
    const found = async (input: Parameters<typeof rust.client.search>[0]) => {
      const ours = known(await rust.client.search(input));
      expect(ours, JSON.stringify(input)).toEqual(known(await typescript.client.search(input)));
      return ours;
    };
    // Until the worker has said what each prompt looks like, photos are left out.
    while (!(await rust.client.search({ query: "temple", limit: 200 })).length)
      await new Promise((retry) => setTimeout(retry, 20));
    for (const query of [...searches, "cats", "Dogs and cats", "temple", "my photos", "red cat"])
      await found({ query, limit: 200 });
    // By its words, then by meaning, nearest first; a photo only if its pixels agree.
    const near = await found({ query: "kyoto", limit: 200 });
    expect(
      near.filter((id) => ["cafe", "cat-photo", "cat-scan", "red-title"].includes(id)),
    ).toEqual(["cat-photo", "red-title"]);
    const cats = await found({ query: "cats", limit: 200 });
    expect(cats).toEqual(expect.arrayContaining(["cat-photo", "w-image"]));
    expect(cats).not.toContain("w-torn");
    expect(cats).not.toContain("w-gone");
    expect(await found({ query: "Dogs", limit: 200 })).toContain("red-photo");

    const spaces: [string, { text?: string; kind?: string }, string[]][] = [
      ["Cats", {}, ["cat-photo", "w-image"]],
      ["Dogs", { text: "photos of dogs" }, ["red-photo"]],
      ["Meaning", { text: "kyoto winter" }, ["cafe"]],
      ["Images", { text: "kyoto winter", kind: "Image" }, ["cat-scan"]],
    ];
    for (const [name, query, some] of spaces) {
      const space = await bothAnswer((client) => client.createSpace({ name, query }));
      const of = (client: Client) => (client === rust.client ? space.ours : space.theirs).id;
      const page = async (client: Client) => {
        const input = { scope: { _tag: "Space", spaceId: of(client) }, cursor: null, limit: 5 };
        const { cards, total } = await client.cards(input as Parameters<Client["cards"]>[0]);
        return { ids: known(cards), total };
      };
      await bothAnswer(page);
      expect((await page(rust.client)).ids, name).toEqual(expect.arrayContaining(some));
      await bothAnswer((client) =>
        client.removeFromSpace({ spaceId: of(client), itemId: some[0] }),
      );
      await bothAnswer(page);
      expect((await page(rust.client)).ids).not.toContain(some[0]);
      const drawn = await rust.client.shuffle({ spaceId: of(rust.client), limit: 100 });
      expect(drawn).toHaveLength(Math.min(100, (await page(rust.client)).total));
    }
    await Promise.all(workers.map((worker) => worker.stop()));
  }, 30_000);

  test("a job whose worker dies spends a retry, and one without a worker waits", async () => {
    const rows = await Promise.all(
      directories().map(async (directory) => {
        const db = new Database(join(directory, "library.sqlite3"));
        db.run(`INSERT INTO jobs (id, item_id, kind, status, created_at)
          VALUES ('interrupted', 'w-image', 'ocr_image', 'pending', 9000000000000)`);
        db.close();
        const reading = Promise.withResolvers<void>();
        const worker = await work(directory, {
          ocr: {
            recognize: () => {
              reading.resolve();
              return new Promise(() => {});
            },
          },
        });
        await reading.promise;
        if (directory === rustDirectory) {
          // A second service finds this one, and leaves without touching the library.
          const second = startRust();
          expect(await new Promise((exited) => second.once("exit", exited))).toBe(0);
        }
        expect(jobRow(directory, "interrupted").status).toBe("processing");
        worker.kill();
        while (jobRow(directory, "interrupted").status === "processing")
          await new Promise((retry) => setTimeout(retry, 10));
        const row = jobRow(directory, "interrupted");
        expect(row.lease_until as number).toBeGreaterThan(Date.now());
        await worker.stop();
        const client = directory === rustDirectory ? rust.client : typescript.client;
        await client.runOcr({ itemId: "a-pdf" });
        const [waiting] = await client.jobsFor({ itemIds: ["a-pdf"] });
        expect(waiting.status).toBe("pending");
        return { status: row.status, retries: row.retry_count, worker: row.worker_id };
      }),
    );
    expect(rows[0]).toEqual({ status: "pending", retries: 1, worker: null });
    expect(rows[1]).toEqual(rows[0]);
  }, 30_000);

  test("it runs its own worker, again after a crash, and takes it along when it goes", async () => {
    await rust.close();
    await stopRust();
    const db = new Database(join(rustDirectory, "library.sqlite3"));
    db.run("DELETE FROM jobs WHERE status IN ('pending', 'processing')");
    db.run("UPDATE items SET thumbnail_path = NULL WHERE id = 'w-image'");
    db.run(`INSERT INTO jobs (id, item_id, kind, status, created_at)
      VALUES ('drawn', 'w-image', 'image_thumbnail', 'pending', 7000000000000)`);
    db.close();
    const pids = join(root, "worker-pids");
    const entry = join(root, "worker.ts");
    // The first one dies as it starts.
    writeFileSync(
      entry,
      `import { appendFileSync, readFileSync } from "node:fs";
      appendFileSync(${JSON.stringify(pids)}, process.pid + "\\n");
      if (readFileSync(${JSON.stringify(pids)}, "utf8").trim().split("\\n").length === 1)
        process.exit(1);
      await import(${JSON.stringify(resolve("apps/desktop/src/service/worker.ts"))});`,
    );
    const command = [process.execPath, entry, "--library-directory", rustDirectory];
    command.push("--model-cache-directory", join(root, "models"));
    child = startRust(...command.flatMap((part) => ["--worker", part]));
    rust = await open(rustDirectory);
    while (jobRow(rustDirectory, "drawn").status !== "completed")
      await new Promise((retry) => setTimeout(retry, 20));
    const started = readFileSync(pids, "utf8").trim().split("\n").map(Number);
    expect(started).toHaveLength(2);
    await rust.close();
    await stopRust();
    const runs = () => {
      try {
        return process.kill(started[1], 0);
      } catch {
        return false;
      }
    };
    while (runs()) await new Promise((retry) => setTimeout(retry, 20));
  }, 30_000);
});
