import type { CaptureReceiver, WindowState } from "@inkling/contracts/desktop";
import type { IncomingMessage, ServerResponse } from "node:http";
import { join } from "node:path";
import {
  captureReceiverPorts,
  extensionFailureReasons,
  extensionFailuresPath,
  maxExtensionFailures,
} from "@inkling/contracts/capture";
import { log } from "@inkling/rpc-electron/log";
import { type Action, parseAction } from "@inkling/contracts/shortcuts";
import {
  bearerToken,
  corsHeaders,
  createRateLimiter,
  extensionOrigin,
  hostAllowed,
  originAllowed,
  tokensEqual,
} from "./gate.ts";
import { createPairRequests } from "./pair-requests.ts";
import type { OutsideCapture } from "./deep-link.ts";
import { MAX_JSON_BYTES, validateCapturePayload } from "./payload.ts";
import { openPairingToken } from "./pairing-token.ts";

// Not an ESM import of node:http: its namespace object reads every lazy export,
// which loads undici (fetch, WebSocket) at startup for nothing.
const { createServer } = process.getBuiltinModule("node:http");

const MAX_HEAD_BYTES = 64 * 1024;
const READ_TIMEOUT = 10_000;
const SAVE_TIMEOUT = 45_000;
const HEALTH_PATH = "/v1/health";
const CAPTURES_PATH = "/v1/captures";
const PAIR_PATH = "/v1/pair";
const COMMANDS_PATH = "/v1/commands";
const STATE_PATH = "/v1/state";
const SCREENSHOT_PATH = "/v1/screenshot";
// What a request asked for, as the log names it: an unknown path could hold anything.
const knownPaths = [
  CAPTURES_PATH,
  PAIR_PATH,
  COMMANDS_PATH,
  STATE_PATH,
  SCREENSHOT_PATH,
  extensionFailuresPath,
];
const DRIVER_PATHS = new Set([COMMANDS_PATH, STATE_PATH, SCREENSHOT_PATH]);

function send(
  response: ServerResponse,
  status: number,
  headers: Record<string, string>,
  value?: unknown,
) {
  const body = Buffer.from(value === undefined ? "" : JSON.stringify(value), "utf8");
  response.writeHead(status, {
    "Content-Type": "application/json",
    "Content-Length": body.length,
    Connection: "close",
    ...headers,
  });
  response.end(body);
}

function requestPath(target: string) {
  const stripped = target.split(/[?#]/u, 1)[0];
  if (stripped.includes("://")) {
    try {
      return new URL(stripped).pathname;
    } catch {
      return stripped;
    }
  }
  return stripped;
}

async function readBody(request: IncomingMessage) {
  const declaredLength = request.headers["content-length"];
  const contentLength = declaredLength === undefined ? 0 : Number(declaredLength);
  if (
    !Number.isSafeInteger(contentLength) ||
    contentLength <= 0 ||
    contentLength > MAX_JSON_BYTES
  ) {
    throw new Error("body-too-large");
  }
  const chunks: Buffer[] = [];
  let length = 0;
  for await (const chunk of request) {
    length += chunk.length;
    if (length <= MAX_JSON_BYTES) chunks.push(chunk);
  }
  if (length > MAX_JSON_BYTES) throw new Error("body-too-large");
  if (length !== contentLength) throw new Error("bad-request");
  return Buffer.concat(chunks, length);
}

type SaveCapture = (capture: OutsideCapture) => Promise<{ id: string }>;
/** Drives the first ready window for local programs. Each answers false or null when none is ready. */
export type WindowDriver = {
  run: (action: Action) => boolean | Promise<boolean>;
  state: () => Promise<WindowState | null>;
  screenshot: () => Promise<Uint8Array | null>;
};

async function handleRequest(
  request: IncomingMessage,
  response: ServerResponse,
  {
    token,
    allowRequest,
    save,
    driver,
    pairing,
  }: {
    token: string;
    allowRequest: () => boolean;
    save: SaveCapture;
    driver: WindowDriver;
    pairing: ReturnType<typeof createPairRequests>;
  },
) {
  const origin = request.headers.origin;
  const cors = corsHeaders(origin);
  if (!hostAllowed(request.headers.host, request.socket.localPort ?? 0)) {
    send(response, 403, {}, { error: "host-not-allowed" });
    return;
  }
  if (request.method === "OPTIONS") {
    send(response, 204, {
      ...cors,
      "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
      "Access-Control-Allow-Headers": "Authorization, Content-Type",
      "Access-Control-Max-Age": "600",
    });
    return;
  }
  if (!originAllowed(origin)) {
    send(response, 403, cors, { error: "origin-not-allowed" });
    return;
  }
  const path = requestPath(request.url ?? "/");
  // Pairing is how the extension gets the token, so it cannot ask for one. The user's
  // approval in the app is its gate, and the request id is the secret that reads the answer.
  if (path === PAIR_PATH || path.startsWith(`${PAIR_PATH}/`)) {
    if (request.method === "POST" && path === PAIR_PATH) {
      if (!extensionOrigin(origin)) {
        send(response, 403, cors, { error: "origin-not-allowed" });
      } else if (!allowRequest()) {
        send(response, 429, { ...cors, "Retry-After": "60" }, { error: "rate-limited" });
      } else {
        const id = pairing.start();
        if (id) send(response, 202, cors, { app: "inkling", id });
        else send(response, 409, cors, { error: "pairing-cancelled" });
      }
    } else if (request.method === "GET") {
      // Not rate-limited: the extension asks every second for as long as the user takes.
      const status = pairing.read(path.slice(PAIR_PATH.length + 1));
      if (!status) send(response, 404, cors, { error: "not-found" });
      else send(response, 200, cors, status === "approved" ? { status, token } : { status });
    } else {
      send(response, 404, cors, { error: "not-found" });
    }
    return;
  }
  const presentedToken = bearerToken(request.headers);
  if (!presentedToken || !tokensEqual(presentedToken, token)) {
    send(response, 401, cors, { error: "unauthorized" });
    return;
  }
  if (DRIVER_PATHS.has(path)) {
    // The extension's token lets it save, not drive the window: only local programs, which
    // send no Origin, drive it. Not rate-limited: a driver asks after every step.
    if (origin !== undefined) send(response, 403, cors, { error: "origin-not-allowed" });
    else await drive(request, response, path, driver);
    return;
  }
  if (!allowRequest()) {
    send(response, 429, { ...cors, "Retry-After": "60" }, { error: "rate-limited" });
    return;
  }
  if (request.method === "GET" && path === HEALTH_PATH) {
    send(response, 200, cors, { status: "ok" });
    return;
  }
  if (request.method === "POST" && path === extensionFailuresPath) {
    const body = await readJson(request, response, cors);
    if (!body) return;
    const taken = logExtensionFailures(body);
    send(response, taken ? 204 : 422, cors);
    return;
  }
  if (request.method !== "POST" || path !== CAPTURES_PATH) {
    send(response, 404, cors, { error: "not-found" });
    return;
  }
  const body = await readJson(request, response, cors);
  if (!body) return;
  let capture: OutsideCapture;
  try {
    capture = validateCapturePayload(body);
  } catch (error) {
    send(response, 422, cors, {
      error: "invalid-capture",
      message: error instanceof Error ? error.message : "invalid capture payload",
    });
    return;
  }
  // The whole request is in, and an image capture downloads for up to 30 seconds
  // before it answers, so the idle timer that guards reading must not cut it off.
  // It stays bounded: quitting waits for this request.
  request.setTimeout(SAVE_TIMEOUT);
  try {
    const { id } = await save(capture);
    send(response, 201, cors, { id });
  } catch (error) {
    log("error", "the browser extension could not save", { kind: capture.kind }, error);
    send(response, 503, cors, { error: "storage-unavailable" });
  }
}

/**
 * Takes the extension's failed saves into the log. Each is a reason from a fixed list, a status and
 * a time; anything else in the request is dropped.
 */
function logExtensionFailures(body: Buffer) {
  let failures: unknown;
  try {
    failures = (JSON.parse(body.toString("utf8")) as { failures?: unknown } | null)?.failures;
  } catch {
    return false;
  }
  if (!Array.isArray(failures)) return false;
  for (const failure of failures.slice(0, maxExtensionFailures) as unknown[]) {
    const { at, reason, status } = (failure ?? {}) as Record<string, unknown>;
    const known = extensionFailureReasons.find((name) => name === reason);
    if (!known || !Number.isSafeInteger(at)) continue;
    log("warn", "the browser extension had a problem saving", {
      reason: known,
      status: Number.isSafeInteger(status) ? Number(status) : undefined,
      secondsAgo: Math.max(0, Math.round((Date.now() - Number(at)) / 1_000)),
    });
  }
  return true;
}

async function readJson(
  request: IncomingMessage,
  response: ServerResponse,
  headers: Record<string, string>,
) {
  const contentType = request.headers["content-type"]?.split(";", 1)[0].trim().toLowerCase();
  if (contentType !== "application/json") {
    send(response, 415, headers, { error: "json-only" });
    return null;
  }
  try {
    return await readBody(request);
  } catch (error) {
    const tooLarge = error instanceof Error && error.message === "body-too-large";
    send(response, tooLarge ? 413 : 400, headers, {
      error: tooLarge ? "body-too-large" : "bad-request",
    });
    return null;
  }
}

async function drive(
  request: IncomingMessage,
  response: ServerResponse,
  path: string,
  driver: WindowDriver,
) {
  const noWindow = () => send(response, 409, {}, { error: "no-window" });
  if (request.method === "POST" && path === COMMANDS_PATH) {
    const body = await readJson(request, response, {});
    if (!body) return;
    const action = parseCommand(body);
    if (!action) send(response, 422, {}, { error: "unknown-command" });
    // Accepted, not done: the window still declines commands on the welcome screen or under a dialog.
    else if (await driver.run(action)) send(response, 202, {}, { command: action.command });
    else noWindow();
  } else if (request.method === "GET" && path === STATE_PATH) {
    const state = await driver.state().catch(() => null);
    if (state) send(response, 200, {}, state);
    else noWindow();
  } else if (request.method === "GET" && path === SCREENSHOT_PATH) {
    // A window closing or crashing mid-capture rejects; that is no window to show.
    const png = await driver.screenshot().catch(() => null);
    if (!png) return noWindow();
    response.writeHead(200, {
      "Content-Type": "image/png",
      "Content-Length": png.length,
      Connection: "close",
    });
    response.end(png);
  } else {
    send(response, 404, {}, { error: "not-found" });
  }
}

function parseCommand(body: Buffer) {
  try {
    return parseAction(JSON.parse(body.toString("utf8")));
  } catch {
    return null;
  }
}

/**
 * The loopback receiver the browser extension posts captures to. It answers
 * only extension origins holding the pairing token, and saves through `save`.
 * Local programs holding the token can also drive the window through `driver`.
 * `approvePairing` asks the user whether an extension may be handed that token.
 */
export async function startCaptureServer({
  libraryDirectory,
  save,
  driver,
  approvePairing,
  ports = captureReceiverPorts,
}: {
  libraryDirectory: string;
  save: SaveCapture;
  driver: WindowDriver;
  approvePairing: (signal: AbortSignal) => Promise<boolean>;
  ports?: readonly number[];
}) {
  const pairing = await openPairingToken(join(libraryDirectory, "pairing_token"));
  const pairRequests = createPairRequests(approvePairing);
  const allowRequest = createRateLimiter();
  const server = createServer({ maxHeaderSize: MAX_HEAD_BYTES }, (request, response) => {
    // Another inkling's extension asks here too, so a health check that is refused says nothing.
    response.once("finish", () => {
      const path = requestPath(request.url ?? "/");
      if (response.statusCode >= 400 && path !== HEALTH_PATH)
        log("warn", "a request to the capture receiver was refused", {
          request: knownPaths.find((known) => path.startsWith(known)),
          status: response.statusCode,
        });
    });
    request.setTimeout(READ_TIMEOUT, () => {
      if (!response.headersSent) {
        send(response, 400, {}, { error: "bad-request" });
      }
      request.destroy();
    });
    void handleRequest(request, response, {
      token: pairing.current(),
      allowRequest,
      save,
      driver,
      pairing: pairRequests,
    });
  });
  server.headersTimeout = READ_TIMEOUT;
  server.requestTimeout = READ_TIMEOUT;
  server.keepAliveTimeout = 1_000;
  // Any free port when the known ones are taken: the app's own check still works,
  // and the extension, which cannot find it, saves through the capture link.
  for (const port of [...ports, 0]) {
    const listening = Promise.withResolvers<boolean>();
    const refused = () => listening.resolve(false);
    server.once("error", refused);
    server.listen(port, "127.0.0.1", () => listening.resolve(true));
    const bound = await listening.promise;
    server.removeListener("error", refused);
    if (bound) break;
    if (port === 0) throw new Error("no loopback port is free");
  }

  const status = (): CaptureReceiver => {
    const address = server.address();
    if (!server.listening || !address || typeof address === "string")
      return { running: false, port: null };
    return { running: true, port: address.port };
  };

  return {
    status,
    getPairingToken: pairing.current,
    regeneratePairingToken: pairing.regenerate,
    async answersHealthCheck() {
      const { port } = status();
      if (port === null) return false;
      try {
        const response = await fetch(`http://127.0.0.1:${port}${HEALTH_PATH}`, {
          headers: { Authorization: `Bearer ${pairing.current()}` },
          signal: AbortSignal.timeout(READ_TIMEOUT),
        });
        return response.ok;
      } catch {
        return false;
      }
    },
    close() {
      pairRequests.cancel();
      if (!server.listening) return Promise.resolve();
      return new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()));
      });
    },
  };
}
