import type { WebAccess } from "@inkling/contracts";
import { log } from "@inkling/rpc-electron/log";
import { Effect, Fiber } from "effect";
import { inetAddressFromIpStringUnsafe } from "effect/net/NetAddress";
import { Socket } from "effect/socket";
import type { SocketServer } from "effect/socket/SocketServer";
import { randomBytes, randomUUID, timingSafeEqual } from "node:crypto";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import type { IncomingMessage, Server, ServerResponse } from "node:http";
import { dirname } from "node:path";
import { type Duplex, Readable } from "node:stream";
import type { ReadableStream as NodeReadableStream } from "node:stream/web";
import { WebSocketServer, type WebSocket } from "ws";
import { appContentTypes } from "./app-content-types.ts";
import { serveAssetFile } from "./asset-response.ts";
import { contentSecurityPolicy } from "./content-security-policy.ts";
import { isMissing } from "./storage/shared.ts";

// Not an ESM import of node:http: its namespace object reads every lazy export,
// which loads undici (fetch, WebSocket) at startup for nothing.
const { createServer } = process.getBuiltinModule("node:http");

// Loopback by default: reaching it from elsewhere goes through something the user
// runs (Tailscale Serve, a TLS reverse proxy), which also brings the TLS.
const loopback = "127.0.0.1";
const cookieName = "inkling_web";
const assetPrefix = "/library-assets/";
// A 50 MB file (the capture limit) grows by a third as base64 inside a JSON frame.
const maxFrameBytes = 80 * 1024 * 1024;
const maxPairBodyBytes = 1024;
const pairAttemptsPerMinute = 10;

type Settings = { enabled: boolean; port: number; token: string };

/**
 * A self-hosted library is always on, at the address its operator gives. A port
 * given here is the one it takes or it fails, unlike the desktop's remembered one.
 */
export type WebHostListen = { hostname: string; port?: number; publicUrl?: string };

const newToken = () => randomBytes(32).toString("base64url");

function tokensEqual(given: string | undefined, expected: string) {
  if (!given) return false;
  const a = Buffer.from(given);
  const b = Buffer.from(expected);
  return a.length === b.length && timingSafeEqual(a, b);
}

function readCookie(header: string | undefined, name: string) {
  for (const part of header?.split(";") ?? []) {
    const separator = part.indexOf("=");
    if (separator > 0 && part.slice(0, separator).trim() === name)
      return part.slice(separator + 1).trim();
  }
  return undefined;
}

/**
 * True when the browser says the request comes from this host's own page. A page on
 * another site cannot forge `Origin`, and a proxy in front may rewrite `Host`, so
 * the forwarded host counts too.
 */
export function sameOrigin(headers: IncomingMessage["headers"]) {
  const origin = headers.origin;
  if (!origin) return false;
  let originHost: string;
  try {
    originHost = new URL(origin).host;
  } catch {
    return false;
  }
  const forwarded = headers["x-forwarded-host"];
  const hosts = [headers.host, ...(Array.isArray(forwarded) ? forwarded : [forwarded])];
  return hosts.some((host) => host?.split(",")[0]?.trim() === originHost);
}

async function loadSettings(path: string): Promise<Settings> {
  try {
    const parsed = JSON.parse(await readFile(path, "utf8")) as Partial<Settings>;
    if (
      typeof parsed.enabled === "boolean" &&
      Number.isInteger(parsed.port) &&
      typeof parsed.token === "string" &&
      parsed.token.length >= 32
    )
      return { enabled: parsed.enabled, port: parsed.port ?? 0, token: parsed.token };
    log("warn", "the web access settings are not valid, so it starts turned off");
  } catch (cause) {
    if (!isMissing(cause))
      log("warn", "the web access settings could not be read, so it starts turned off", {}, cause);
  }
  return { enabled: false, port: 0, token: newToken() };
}

async function saveSettings(path: string, settings: Settings) {
  await mkdir(dirname(path), { recursive: true });
  const temporary = `${path}.${randomUUID()}.tmp`;
  try {
    await writeFile(temporary, JSON.stringify(settings), { flag: "wx", mode: 0o600 });
    await rename(temporary, path);
  } finally {
    await rm(temporary, { force: true }).catch(() => {});
  }
}

async function sendResponse(response: ServerResponse, answer: Response) {
  response.writeHead(answer.status, Object.fromEntries(answer.headers));
  if (!answer.body) return void response.end();
  // Node's web stream type and the DOM's differ only in their declarations.
  Readable.fromWeb(answer.body as unknown as NodeReadableStream).pipe(response);
}

function sendStatus(
  response: ServerResponse,
  status: number,
  headers: Record<string, string> = {},
) {
  response.writeHead(status, { "Content-Length": "0", "Cache-Control": "no-store", ...headers });
  response.end();
}

async function readSmallBody(request: IncomingMessage) {
  const chunks: Buffer[] = [];
  let length = 0;
  for await (const chunk of request as AsyncIterable<Buffer>) {
    length += chunk.length;
    if (length > maxPairBodyBytes) return null;
    chunks.push(chunk);
  }
  return Buffer.concat(chunks).toString("utf8");
}

/**
 * Serves this library to a browser: the renderer's page, the library's assets, and
 * the library RPC over a WebSocket at `/rpc`. Everything but the page itself needs
 * the cookie that opening the pairing link sets, and the RPC also needs the page's
 * own origin, so another site the user visits cannot drive the library.
 */
export async function createWebHost({
  settingsPath,
  rendererDirectory,
  assetsDirectory,
  listen,
}: {
  settingsPath: string;
  rendererDirectory: string;
  assetsDirectory: string;
  listen?: WebHostListen;
}) {
  let settings = await loadSettings(settingsPath);
  const hostname = listen?.hostname ?? loopback;
  if (listen) {
    // Saved now: a port that binds as given is never saved by `start`, and the token must survive a restart.
    settings = { ...settings, enabled: true, port: listen.port ?? settings.port };
    await saveSettings(settingsPath, settings);
  }
  let server: Server | undefined;
  let listening: Promise<void> | undefined;
  let error: string | null = null;
  const sockets = new Set<WebSocket>();
  let onConnection: ((socket: WebSocket) => void) | undefined;
  const upgrades = new WebSocketServer({ noServer: true, maxPayload: maxFrameBytes });
  let pairAttempts: number[] = [];

  const paired = (request: IncomingMessage) =>
    tokensEqual(readCookie(request.headers.cookie, cookieName), settings.token);

  const closeSockets = () => {
    for (const socket of sockets) socket.close(4401, "signed out");
    sockets.clear();
  };

  async function pair(request: IncomingMessage, response: ServerResponse) {
    const refuse = (status: number, reason: string) => {
      log("warn", "a browser could not sign in", { status, reason });
      sendStatus(response, status);
    };
    if (!sameOrigin(request.headers)) return refuse(403, "another site asked");
    const now = Date.now();
    pairAttempts = pairAttempts.filter((time) => time > now - 60_000);
    if (pairAttempts.length >= pairAttemptsPerMinute) return refuse(429, "too many attempts");
    pairAttempts.push(now);
    const body = await readSmallBody(request);
    let token: unknown;
    try {
      token = body === null ? undefined : (JSON.parse(body) as { token?: unknown }).token;
    } catch {}
    if (typeof token !== "string" || !tokensEqual(token, settings.token))
      return refuse(401, "the link is not the current one");
    log("info", "a browser signed in");
    const secure = request.headers["x-forwarded-proto"] === "https" ? "; Secure" : "";
    sendStatus(response, 204, {
      "Set-Cookie": `${cookieName}=${settings.token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000${secure}`,
    });
  }

  async function handle(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url ?? "/", "http://host");
    if (url.pathname === "/api/pair" && request.method === "POST") return pair(request, response);
    if (url.pathname === "/api/session") return sendStatus(response, paired(request) ? 204 : 401);

    let path: string;
    try {
      path = decodeURIComponent(url.pathname);
    } catch {
      return sendStatus(response, 400);
    }
    const isAsset = path.startsWith(assetPrefix);
    if (isAsset && !paired(request)) return sendStatus(response, 401);
    if (path === "/" || path.endsWith("/")) path += "index.html";
    const answer = await serveAssetFile(
      new Request(`http://host${url.pathname}`, {
        method: request.method,
        headers: Object.entries(request.headers).flatMap(([name, value]) =>
          typeof value === "string" ? [[name, value] as [string, string]] : [],
        ),
      }),
      {
        root: isAsset ? assetsDirectory : rendererDirectory,
        path: isAsset ? `/${path.slice(assetPrefix.length)}` : path,
        contentTypes: appContentTypes,
        headers: {
          "Content-Security-Policy": contentSecurityPolicy,
          "Referrer-Policy": "no-referrer",
          ...(isAsset ? { "Cache-Control": "private, no-cache" } : {}),
        },
      },
    );
    await sendResponse(response, answer);
  }

  function upgrade(request: IncomingMessage, socket: Duplex, head: Buffer) {
    const url = new URL(request.url ?? "/", "http://host");
    if (url.pathname !== "/rpc" || !sameOrigin(request.headers) || !paired(request)) {
      log("warn", "a browser connection was refused", {
        reason: paired(request) ? "another site asked" : "not signed in",
      });
      socket.end("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
      return;
    }
    upgrades.handleUpgrade(request, socket, head, (ws) => {
      sockets.add(ws);
      log("info", "a browser connected", { open: sockets.size });
      ws.on("error", (cause) => log("warn", "a browser connection failed", {}, cause));
      ws.once("close", (code) => {
        sockets.delete(ws);
        log("info", "a browser disconnected", { code, open: sockets.size });
      });
      if (onConnection) onConnection(ws);
      else ws.close(1013, "starting");
    });
  }

  const listenOn = (port: number) =>
    new Promise<Server>((resolve, reject) => {
      const next = createServer((request, response) => {
        handle(request, response).catch((cause: unknown) => {
          log("warn", "web access could not answer a request", {}, cause);
          if (!response.headersSent) sendStatus(response, 500);
          else response.destroy();
        });
      });
      next.on("upgrade", upgrade);
      next.once("error", reject);
      next.listen(port, hostname, () => {
        next.off("error", reject);
        resolve(next);
      });
    });

  async function start() {
    error = null;
    try {
      server = await listenOn(settings.port).catch((cause: NodeJS.ErrnoException) => {
        // The saved port is taken: take any free one, and the link changes with it.
        if (cause.code === "EADDRINUSE" && settings.port !== 0 && listen?.port === undefined)
          return listenOn(0);
        throw cause;
      });
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : settings.port;
      log("info", "web access opened", {
        port,
        moved: (settings.port !== 0 && port !== settings.port) || undefined,
      });
      if (port !== settings.port) {
        settings = { ...settings, port };
        await saveSettings(settingsPath, settings);
      }
    } catch (cause) {
      server = undefined;
      log("error", "web access could not open", { port: settings.port }, cause);
      error = `inkling could not open web access: ${cause instanceof Error ? cause.message : String(cause)}`;
    }
  }

  async function stop() {
    closeSockets();
    const closing = server;
    server = undefined;
    if (!closing) return;
    await new Promise<void>((resolve) => closing.close(() => resolve()));
    log("info", "web access closed");
  }

  const origin = () => {
    if (listen?.publicUrl) return new URL(listen.publicUrl).origin;
    // A host bound to every interface is still reachable on loopback.
    const shown =
      hostname === "0.0.0.0" || hostname === "::"
        ? loopback
        : hostname.includes(":")
          ? `[${hostname}]`
          : hostname;
    return `http://${shown}:${settings.port}`;
  };
  const status = (): WebAccess => ({
    enabled: settings.enabled,
    url: settings.enabled && server ? `${origin()}/#pair=${settings.token}` : null,
    error: settings.enabled ? error : null,
  });

  /** Runs one change to the host at a time, so a toggle cannot race a reset. */
  let queue = Promise.resolve();
  const serial = (change: () => Promise<void>) => {
    const run = queue.then(change);
    queue = run.catch(() => {});
    return run.then(status);
  };

  if (settings.enabled) listening = start();

  /** The RPC server's view of the host: every paired WebSocket becomes one client. */
  const socketServer: SocketServer["Service"] = {
    address: inetAddressFromIpStringUnsafe(loopback, 0),
    run: <R, E, _>(handler: (socket: Socket.Socket) => Effect.Effect<_, E, R>) =>
      Effect.gen(function* () {
        const runFork = Effect.runForkWith(yield* Effect.context<R>());
        const fibers = new Set<Fiber.Fiber<unknown, unknown>>();
        onConnection = (ws) => {
          const fiber = runFork(
            Effect.flatMap(
              Socket.fromWebSocket(Effect.succeed(ws), { disableReconnects: true }),
              handler,
            ),
          );
          fibers.add(fiber);
          fiber.addObserver(() => fibers.delete(fiber));
        };
        return yield* Effect.never.pipe(
          Effect.onInterrupt(() =>
            Effect.sync(() => {
              onConnection = undefined;
              closeSockets();
            }).pipe(Effect.andThen(Fiber.interruptAll(fibers))),
          ),
        );
      }),
  };

  return {
    socketServer,
    status: () => (listening ?? Promise.resolve()).then(status),
    setEnabled: (enabled: boolean) =>
      serial(async () => {
        await listening;
        if (enabled === settings.enabled && (!enabled || server)) return;
        settings = { ...settings, enabled };
        await saveSettings(settingsPath, settings);
        if (enabled) await start();
        else await stop();
      }),
    reset: () =>
      serial(async () => {
        await listening;
        settings = { ...settings, token: newToken() };
        await saveSettings(settingsPath, settings);
        closeSockets();
      }),
    close: async () => {
      await listening;
      await queue;
      await stop();
      upgrades.close();
    },
  };
}
