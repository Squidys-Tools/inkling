// What the comparisons of the two library services share: both services, a client of either, and a
// model worker that makes up its answers. Needs the Rust binary: set INKLING_RUST_LIBRARY to it,
// as CI and check:changed do.

import { Database } from "bun:sqlite";
import { LibraryRpcs } from "@inkling/contracts";
import { AgentRpcs } from "@inkling/contracts/agent";
import { IMAGE_MODEL, TEXT_MODEL, WorkerRpcs } from "@inkling/contracts/jobs";
import type { NormalizedArticle } from "@inkling/ingestion/types";
import { workerHandlersLayer, type WorkerOptions } from "@inkling/jobs/handlers";
import { fixture } from "@inkling/jobs/test-fixtures";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer as createHttpServer, request } from "node:http";
import { createConnection, createServer, type AddressInfo } from "node:net";
import { join, resolve } from "node:path";
import sharp from "sharp";
import {
  prepareSocketDirectory,
  serviceAddress,
  serviceToken,
} from "../../apps/desktop/src/service/address.ts";
import {
  acceptConnection,
  greetService,
  type Role,
} from "../../apps/desktop/src/service/handshake.ts";
import { makeLibraryServer } from "../../packages/library/src/library-server.ts";

// Bun uses the system's SQLite on macOS, which leaves out what the TypeScript library needs.
if (process.platform === "darwin")
  Database.setCustomSQLite("/opt/homebrew/opt/sqlite/lib/libsqlite3.dylib");

export const binary = process.env.INKLING_RUST_LIBRARY && resolve(process.env.INKLING_RUST_LIBRARY);

/** Fails naming the part of the setup that hung, which the hook's own timeout does not. */
export async function step<T>(name: string, work: Promise<T>) {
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

export const until = async (is: () => boolean | Promise<boolean>) => {
  while (!(await is())) await new Promise((later) => setTimeout(later, 20));
};

/** A connection for `role`, once something answers at the library's address. */
export async function dial(libraryDirectory: string, role: Role) {
  const deadline = Date.now() + 15_000;
  for (;;) {
    const socket = createConnection(serviceAddress(libraryDirectory));
    try {
      await new Promise<void>((connected, failed) => {
        socket.once("connect", () => connected());
        socket.once("error", failed);
      });
      const port = socketPort(socket);
      const identity = await greetService(port, await serviceToken(libraryDirectory), role);
      return { port, identity };
    } catch (error) {
      socket.destroy();
      if (Date.now() > deadline) throw error;
      await new Promise((retry) => setTimeout(retry, 50));
    }
  }
}

export async function open(libraryDirectory: string) {
  const { port, identity } = await dial(libraryDirectory, "library");
  return { identity, ...(await connect(LibraryRpcs, layerPlatform(port))) };
}

/** An AI tool's connection. */
export async function openAgent(libraryDirectory: string) {
  const { port } = await dial(libraryDirectory, "agent");
  return connect(AgentRpcs, layerPlatform(port));
}

/** Joins a library as its model worker, with what it computes and fetches made up. */
export async function work(libraryDirectory: string, options: Partial<WorkerOptions> = {}) {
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

export const refused = () => Object.assign(new Error("refused"), { permanent: true });
/** Says which text it was made from, so an embedding of the wrong words shows. */
export const vectorOf = (model: string, of: string | Buffer) => {
  const vector = Float32Array.from(createHash("sha256").update(of).digest().subarray(0, 8));
  return { model, vector, bytes: Buffer.from(vector.buffer) };
};
/** As tall as a book's cover; a wider picture is passed over. */
export const portrait = await sharp({
  create: { width: 200, height: 300, channels: 3, background: "#aa3322" },
})
  .png()
  .toBuffer();
export const picture = async (url: string) => {
  if (url.includes("refused")) throw refused();
  if (url.includes("cover")) return portrait;
  return url.includes("nothing") ? null : fixture("image-meme-01.png");
};
export const page = {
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
export const pages: Record<string, Partial<NormalizedArticle>> = {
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
export const madeUp: WorkerOptions = {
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
export async function serveTypeScript(libraryDirectory: string) {
  const clients = queuedPorts();
  const agents = queuedPorts();
  const worker = latestPort();
  const token = await serviceToken(libraryDirectory);
  const server = createServer((socket) => {
    const port = socketPort(socket);
    void acceptConnection(port, token, { build: "typescript", pid: process.pid }).then((role) => {
      if (role === "library") clients.offer(port);
      if (role === "agent") agents.offer(port);
      if (role === "worker") worker.offer(port);
    });
  });
  const address = serviceAddress(libraryDirectory);
  await prepareSocketDirectory(address, libraryDirectory);
  await new Promise<void>((listening, failed) => {
    server.once("error", failed);
    server.listen(address, listening);
  });
  const { server: layer } = await makeLibraryServer({
    libraryDirectory,
    appVersion: "0.0.0",
    rendererDirectory: join(libraryDirectory, "renderer"),
    workerPorts: worker.source,
    desktopProtocol: layerProtocol(clients.source),
    agentProtocol: layerProtocol(agents.source),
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

/** One request, its path sent as it is: `fetch` would take the dots out. */
export function ask(origin: string, path: string, headers: Record<string, string> = {}, more = {}) {
  const { method = "GET", body = "" } = more as { method?: string; body?: string };
  const { hostname, port } = new URL(origin);
  return new Promise<{ status?: number; headers: Record<string, unknown>; body: string }>(
    (resolve, reject) => {
      const asked = request({ hostname, port, path, method, headers }, (answer) => {
        const chunks: Buffer[] = [];
        answer.on("data", (chunk: Buffer) => chunks.push(chunk));
        answer.on("end", () => {
          // What Node and hyper each say of the connection itself.
          const {
            date: _,
            connection: _connection,
            "keep-alive": _alive,
            ...rest
          } = answer.headers;
          const text = Buffer.concat(chunks).toString("latin1");
          resolve({ status: answer.statusCode, headers: rest, body: text });
        });
      });
      asked.on("error", reject);
      asked.end(body);
    },
  );
}

/**
 * The web as the Rust service sees it, with the same pictures `madeUp` answers with. The inbox's
 * own fixtures name a host that is on neither side's web.
 */
export const sites: Record<
  string,
  { status?: number; headers: Record<string, string>; body: string | Buffer }
> = {};
const web = createHttpServer((asked, answer) => {
  const url = new URL(asked.url!, "http://stand-in").searchParams.get("url")!;
  const site = sites[url.split("#")[0]!];
  if (site) {
    answer.writeHead(site.status ?? 200, site.headers).end(site.body);
    return;
  }
  const found =
    new URL(url).hostname === "images.example.com" ? Promise.resolve(null) : picture(url);
  void found.then(
    (bytes) => answer.writeHead(bytes ? 200 : 404, { "content-type": "image/png" }).end(bytes),
    () => answer.writeHead(403).end(),
  );
});
await new Promise<void>((listening) => web.listen(0, "127.0.0.1", listening));
web.unref();

/** A library's tables, indexes and triggers, without how each service lays out its SQL. */
export const schemaOf = (all: (sql: string) => Record<string, unknown>[]) =>
  all("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name").map((row) => ({
    ...row,
    sql: String(row.sql)
      .replaceAll(/\s+/gu, " ")
      .replaceAll(/ ?([(),]) ?/gu, "$1")
      .replace(/;$/u, ""),
  }));

/** The Rust service on a library of its own. */
export const startRustIn = (directory: string, ...more: string[]) =>
  spawn(
    binary!,
    [
      "--library-directory",
      directory,
      "--build",
      "contract",
      "--app-version",
      "0.0.0",
      "--renderer-directory",
      join(directory, "renderer"),
      "--web-stand-in",
      `http://127.0.0.1:${(web.address() as AddressInfo).port}/`,
      ...more,
    ],
    { stdio: ["ignore", "ignore", "inherit"] },
  );
