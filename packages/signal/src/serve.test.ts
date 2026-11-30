import { afterEach, describe, expect, it } from "bun:test";
import { clerkFrontendApi, signalProtocol } from "@inkling/contracts/signal";
import { serveSignal } from "./serve.ts";

const room = "a".repeat(43);
const offer = { description: { type: "offer", sdp: "v=0" } };
const answer = { description: { type: "answer", sdp: "v=0" } };
const servers: Array<ReturnType<typeof serveSignal>> = [];

afterEach(() => {
  for (const server of servers.splice(0)) void server.stop(true);
});

function start(config = {}) {
  const server = serveSignal({ hostname: "127.0.0.1", config });
  servers.push(server);
  return server;
}

/** A client whose messages and close are awaited in order, so no test sleeps. */
function client(
  server: ReturnType<typeof serveSignal>,
  role: string,
  options: { headers?: Record<string, string>; protocols?: string[] } = {},
) {
  const url = new URL(`/rooms/${room}?role=${role}`, server.url).href.replace(/^http/u, "ws");
  const socket = new WebSocket(url, {
    headers: options.headers,
    protocols: options.protocols ?? (role === "browser" ? [signalProtocol] : []),
  } as unknown as string[]);
  const inbox: unknown[] = [];
  const waiting: Array<(message: unknown) => void> = [];
  socket.addEventListener("message", ({ data }) => {
    const message: unknown = JSON.parse(String(data));
    const next = waiting.shift();
    if (next) next(message);
    else inbox.push(message);
  });
  const closed = new Promise<number>((resolve) =>
    socket.addEventListener("close", ({ code }) => resolve(code)),
  );
  const opened = new Promise<void>((resolve, reject) => {
    socket.addEventListener("open", () => resolve());
    socket.addEventListener("error", () => reject(new Error("refused")));
  });
  return {
    socket,
    opened,
    closed,
    next: () =>
      inbox.length > 0
        ? Promise.resolve(inbox.shift())
        : new Promise<unknown>((resolve) => waiting.push(resolve)),
    send: (message: unknown) => socket.send(JSON.stringify(message)),
  };
}

describe("signaling rooms", () => {
  it("introduces a browser to the library and passes the handshake both ways", async () => {
    const server = start();
    const library = client(server, "library");
    await library.opened;
    const browser = client(server, "browser");
    await browser.opened;
    expect(browser.socket.protocol).toBe(signalProtocol);
    expect(await browser.next()).toEqual({
      type: "ice",
      iceServers: [{ urls: "stun:stun.cloudflare.com:3478" }],
    });
    expect(await browser.next()).toEqual({ type: "library", online: true });
    const joined = (await library.next()) as { type: string; peer: string };
    expect(joined.type).toBe("joined");

    browser.send({ type: "signal", data: offer });
    expect(await library.next()).toEqual({ type: "signal", peer: joined.peer, data: offer });
    library.send({ type: "signal", peer: joined.peer, data: answer });
    expect(await browser.next()).toEqual({ type: "signal", data: answer });

    browser.socket.close();
    expect(await library.next()).toEqual({ type: "left", peer: joined.peer });
  });

  it("tells a waiting browser when the library comes and goes, and a newer library replaces an older", async () => {
    const server = start();
    const browser = client(server, "browser");
    await browser.next();
    expect(await browser.next()).toEqual({ type: "library", online: false });
    const first = client(server, "library");
    expect(await browser.next()).toEqual({ type: "library", online: true });
    expect(((await first.next()) as { type: string }).type).toBe("joined");

    const second = client(server, "library");
    expect(await first.closed).toBe(4000);
    expect(await browser.next()).toEqual({ type: "library", online: true });
    expect(((await second.next()) as { type: string }).type).toBe("joined");

    second.socket.close();
    expect(await browser.next()).toEqual({ type: "library", online: false });
  });

  it("closes a socket that sends something other than a handshake step", async () => {
    const server = start();
    const browser = client(server, "browser");
    await browser.opened;
    browser.send({ type: "signal", data: { description: { type: "rollback", sdp: "" } } });
    expect(await browser.closed).toBe(4002);
  });

  it.each([
    ["a malformed room", `/rooms/short?role=library`, {}, 404],
    ["an unknown role", `/rooms/${room}?role=admin`, {}, 400],
    [
      "a browser from another origin",
      `/rooms/${room}?role=browser`,
      { origin: "https://evil.example" },
      403,
    ],
    [
      "a browser without a session",
      `/rooms/${room}?role=browser`,
      { origin: "https://app.getinkling.dev" },
      401,
    ],
  ])("refuses %s", async (_, path, headers, status) => {
    const server = start({
      ALLOWED_ORIGINS: "https://app.getinkling.dev",
      CLERK_PUBLISHABLE_KEY: `pk_test_${btoa("example.clerk.accounts.dev$")}`,
    });
    const response = await fetch(new URL(path, server.url), {
      headers: { upgrade: "websocket", connection: "upgrade", ...headers },
    });
    expect(response.status).toBe(status);
  });
});

describe("clerkFrontendApi", () => {
  it.each([
    [`pk_test_${btoa("example.clerk.accounts.dev$")}`, "example.clerk.accounts.dev"],
    [`pk_live_${btoa("clerk.getinkling.dev$")}`, "clerk.getinkling.dev"],
    [`pk_test_${btoa("evil.example/path$")}`, null],
    [`pk_test_${btoa("no-dollar")}`, null],
    ["sk_test_abc", null],
  ])("reads %s", (key, host) => {
    expect(clerkFrontendApi(key)).toBe(host);
  });
});
