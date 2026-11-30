import { afterEach, expect, test } from "bun:test";
import { Effect, Fiber, Layer, Schema } from "effect";
import { Rpc, RpcClient, RpcGroup, RpcSerialization, RpcServer } from "effect/rpc";
import { Socket } from "effect/socket";
import { SocketServer } from "effect/socket/SocketServer";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { WebSocket } from "ws";
import { createWebHost, sameOrigin } from "./web-host.ts";

const cleanups: Array<() => Promise<unknown>> = [];
afterEach(async () => {
  for (const cleanup of cleanups.splice(0).reverse()) await cleanup();
});

async function startHost() {
  const directory = await mkdtemp(join(tmpdir(), "inkling-web-host-"));
  cleanups.push(() => rm(directory, { recursive: true, force: true }));
  const renderer = join(directory, "renderer");
  const assets = join(directory, "assets");
  await mkdir(renderer, { recursive: true });
  await mkdir(join(assets, "items", "a"), { recursive: true });
  await writeFile(join(renderer, "index.html"), "<!doctype html>");
  await writeFile(join(assets, "items", "a", "thumbnail.webp"), "image");
  const options = {
    settingsPath: join(directory, "web-access.json"),
    rendererDirectory: renderer,
    assetsDirectory: assets,
  };
  const host = await createWebHost(options);
  cleanups.push(host.close);
  const access = await host.setEnabled(true);
  if (!access.url) throw new Error(access.error ?? "no url");
  const url = new URL(access.url);
  const token = url.hash.slice("#pair=".length);
  return { host, options, origin: url.origin, token };
}

async function pair(origin: string, token: string, from = origin) {
  const response = await fetch(`${origin}/api/pair`, {
    method: "POST",
    headers: { Origin: from, "Content-Type": "application/json" },
    body: JSON.stringify({ token }),
  });
  return { status: response.status, cookie: response.headers.get("set-cookie")?.split(";")[0] };
}

const opened = (socket: WebSocket) =>
  new Promise<"open" | "refused">((resolve) => {
    socket.once("open", () => resolve("open"));
    socket.once("error", () => resolve("refused"));
    socket.once("unexpected-response", () => resolve("refused"));
  });

test("only the pairing link's token signs a browser in, and only from the host's own page", async () => {
  const { origin, token } = await startHost();

  expect((await fetch(`${origin}/`)).status).toBe(200);
  expect((await fetch(`${origin}/library-assets/items/a/thumbnail.webp`)).status).toBe(401);
  expect((await fetch(`${origin}/api/session`)).status).toBe(401);

  expect((await pair(origin, token, "https://evil.example")).status).toBe(403);
  expect((await pair(origin, "wrong".repeat(10))).status).toBe(401);
  const { status, cookie } = await pair(origin, token);
  expect(status).toBe(204);
  if (!cookie) throw new Error("no cookie");

  const asset = await fetch(`${origin}/library-assets/items/a/thumbnail.webp`, {
    headers: { Cookie: cookie },
  });
  expect(asset.status).toBe(200);
  expect(await asset.text()).toBe("image");
  expect(
    (await fetch(`${origin}/library-assets/../web-access.json`, { headers: { Cookie: cookie } }))
      .status,
  ).not.toBe(200);

  const rpc = origin.replace("http", "ws") + "/rpc";
  const foreign = new WebSocket(rpc, {
    headers: { Cookie: cookie, Origin: "https://evil.example" },
  });
  expect(await opened(foreign)).toBe("refused");
  const unpaired = new WebSocket(rpc, { headers: { Origin: origin } });
  expect(await opened(unpaired)).toBe("refused");
});

test("a new pairing link signs out every browser paired with the old one", async () => {
  const { host, origin, token } = await startHost();
  const { cookie } = await pair(origin, token);
  if (!cookie) throw new Error("no cookie");

  const reset = await host.reset();
  expect(reset.url).not.toContain(token);
  expect((await fetch(`${origin}/api/session`, { headers: { Cookie: cookie } })).status).toBe(401);
  expect((await pair(origin, token)).status).toBe(401);
});

test("the saved port and token survive a restart, and a host that is off serves nothing", async () => {
  const { host, options, origin } = await startHost();
  await host.close();
  const again = await createWebHost(options);
  cleanups.push(again.close);
  const access = await again.status();
  expect(access.url && new URL(access.url).origin).toBe(origin);

  const off = await again.setEnabled(false);
  expect(off).toEqual({ enabled: false, url: null, error: null });
  expect(
    await fetch(`${origin}/`).then(
      () => "served",
      () => "refused",
    ),
  ).toBe("refused");
});

test("a self-hosted host is on at the port it is given, or fails rather than move", async () => {
  const { host, options, origin } = await startHost();
  const taken = Number(new URL(origin).port);
  const directory = await mkdtemp(join(tmpdir(), "inkling-web-host-"));
  cleanups.push(() => rm(directory, { recursive: true, force: true }));
  const settingsPath = join(directory, "web-access.json");

  const busy = await createWebHost({
    ...options,
    settingsPath,
    listen: { hostname: "127.0.0.1", port: taken },
  });
  cleanups.push(busy.close);
  const refused = await busy.status();
  expect(refused.url).toBeNull();
  expect(refused.error).toContain(String(taken));

  // A port that binds as given still saves the token, so a restart keeps browsers signed in.
  const fixed = {
    ...options,
    settingsPath: join(directory, "fixed.json"),
    listen: { hostname: "127.0.0.1", port: taken },
  };
  await host.close();
  const first = await createWebHost(fixed);
  const link = (await first.status()).url;
  await first.close();
  const again = await createWebHost(fixed);
  cleanups.push(again.close);
  expect(link).toContain(`:${taken}/`);
  expect((await again.status()).url).toBe(link);

  const proxied = await createWebHost({
    ...options,
    settingsPath,
    listen: { hostname: "0.0.0.0", publicUrl: "https://desk.tail1.ts.net/ignored" },
  });
  cleanups.push(proxied.close);
  const access = await proxied.status();
  expect(access.enabled).toBe(true);
  expect(access.url).toStartWith("https://desk.tail1.ts.net/#pair=");
});

test("the Origin check accepts the host a proxy forwarded and nothing else", () => {
  expect(sameOrigin({ origin: "http://127.0.0.1:5000", host: "127.0.0.1:5000" })).toBe(true);
  expect(
    sameOrigin({
      origin: "https://desk.tail1.ts.net",
      host: "127.0.0.1:5000",
      "x-forwarded-host": "desk.tail1.ts.net",
    }),
  ).toBe(true);
  expect(sameOrigin({ origin: "https://evil.example", host: "127.0.0.1:5000" })).toBe(false);
  expect(sameOrigin({ host: "127.0.0.1:5000" })).toBe(false);
  expect(sameOrigin({ origin: "null", host: "127.0.0.1:5000" })).toBe(false);
});

class Echo extends RpcGroup.make(
  Rpc.make("echo", {
    payload: { bytes: Schema.Uint8Array },
    success: Schema.Struct({ bytes: Schema.Uint8Array, length: Schema.Number }),
  }),
) {}

test("RPC calls carry bytes over a paired WebSocket", async () => {
  const { host, origin, token } = await startHost();
  const { cookie } = await pair(origin, token);
  if (!cookie) throw new Error("no cookie");

  const server = Effect.runFork(
    Layer.launch(
      RpcServer.layer(Echo).pipe(
        Layer.provide(
          Echo.toLayer({ echo: ({ bytes }) => Effect.succeed({ bytes, length: bytes.length }) }),
        ),
        Layer.provide(RpcServer.layerProtocolSocketServer),
        Layer.provide(RpcSerialization.layerJson),
        Layer.provide(Layer.succeed(SocketServer)(host.socketServer)),
      ),
    ),
  );
  cleanups.push(() => Effect.runPromise(Fiber.interrupt(server)));

  const ws = new WebSocket(`${origin.replace("http", "ws")}/rpc`, {
    headers: { Cookie: cookie, Origin: origin },
  });
  expect(await opened(ws)).toBe("open");
  const bytes = new Uint8Array([0, 1, 2, 254, 255]);
  const answer = await Effect.runPromise(
    Effect.scoped(
      Effect.flatMap(RpcClient.make(Echo), (client) => client.echo({ bytes })).pipe(
        Effect.provide(
          RpcClient.layerProtocolSocket().pipe(
            Layer.provide(
              Layer.effect(Socket.Socket)(
                Socket.fromWebSocket(Effect.succeed(ws as unknown as Socket.WebSocketLike), {
                  disableReconnects: true,
                }),
              ),
            ),
            Layer.provide(RpcSerialization.layerJson),
          ),
        ),
      ),
    ),
  );
  expect(answer.length).toBe(5);
  expect([...answer.bytes]).toEqual([...bytes]);
});
