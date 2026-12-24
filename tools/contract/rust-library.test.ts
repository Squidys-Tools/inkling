// Holds the Rust library service to the TypeScript one's answers, over the socket protocol the
// app speaks. Needs the Rust binary: set INKLING_RUST_LIBRARY to it, as CI and check:changed do.

import { Database } from "bun:sqlite";
import { LibraryRpcs } from "@inkling/contracts";
import { IMAGE_MODEL, TEXT_MODEL } from "@inkling/contracts/jobs";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { type ChildProcess, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { cp, mkdir, mkdtemp, rm } from "node:fs/promises";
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
    const queries = [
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
    for (const query of queries) {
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
});
