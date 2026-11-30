import { afterEach, expect, test } from "bun:test";
import { once } from "node:events";
import { type AddressInfo, connect, createServer, type Server, type Socket } from "node:net";
import { WebSocket } from "ws";
import { type TunnelStatus, connectTunnel } from "./client.ts";
import { captureClientHello } from "./client-hello.test-helper.ts";
import { createRelay, hashToken } from "./relay.ts";

const cleanups: Array<() => unknown> = [];
afterEach(async () => {
  for (const cleanup of cleanups.splice(0).reverse()) await cleanup();
});

const tokens = { library: "library-token-0123456789abcdef", other: "other-token-0123456789abcdef" };

const listen = async (server: Server) => {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return (server.address() as AddressInfo).port;
};

async function startRelay() {
  const libraries: Record<string, string> = {
    "lib.relay.test": hashToken(tokens.library),
    "other.relay.test": hashToken(tokens.other),
  };
  const relay = createRelay({ loadConfig: async () => ({ libraries }) });
  cleanups.push(relay.close);
  const controlPort = await listen(relay.control as unknown as Server);
  const publicPort = await listen(relay.publicServer);
  return { relay, relayUrl: `ws://127.0.0.1:${controlPort}/`, publicPort, libraries };
}

/** The library's TLS server, standing in: it records what arrives, answers "ping", and hangs up on "bye". */
async function startTarget() {
  const received: Buffer[] = [];
  const server = createServer((socket) => {
    socket.on("data", (chunk) => {
      received.push(chunk);
      const text = Buffer.concat(received).toString("latin1");
      if (text.endsWith("ping")) socket.write("pong");
      if (text.endsWith("bye")) socket.end();
    });
  });
  cleanups.push(() => server.close());
  return { port: await listen(server), received };
}

function tunnel(relayUrl: string, token: string, port: number) {
  const statuses: TunnelStatus[] = [];
  const settled = Promise.withResolvers<TunnelStatus>();
  const refused = Promise.withResolvers<void>();
  const client = connectTunnel({
    relayUrl,
    token,
    target: { host: "127.0.0.1", port },
    onStatus: (status) => {
      statuses.push(status);
      if (status !== "connecting") settled.resolve(status);
      if (status === "refused") refused.resolve();
    },
  });
  cleanups.push(client.close);
  return { settled: settled.promise, refused: refused.promise, statuses };
}

const reply = (socket: Socket) =>
  new Promise<string>((resolve) => {
    let text = "";
    socket.on("data", (chunk) => {
      text += String(chunk);
    });
    socket.on("close", () => resolve(text));
    socket.on("error", () => {});
  });

test("a browser's bytes reach the library through its tunnel untouched, both ways", async () => {
  const { relayUrl, publicPort } = await startRelay();
  const target = await startTarget();
  expect(await tunnel(relayUrl, tokens.library, target.port).settled).toBe("connected");

  const hello = await captureClientHello("lib.relay.test");
  const browser = connect(publicPort, "127.0.0.1");
  const answer = new Promise<string>((resolve) =>
    browser.once("data", (data) => resolve(String(data))),
  );
  browser.write(hello);
  browser.write("ping");
  expect(await answer).toBe("pong");
  expect(Buffer.concat(target.received).equals(Buffer.concat([hello, Buffer.from("ping")]))).toBe(
    true,
  );
  browser.destroy();
});

test("a library hanging up frees the relay's socket, even when the browser never does", async () => {
  const { relay, relayUrl, publicPort } = await startRelay();
  const target = await startTarget();
  expect(await tunnel(relayUrl, tokens.library, target.port).settled).toBe("connected");
  const [[accepted]] = await Promise.all([
    once(relay.publicServer, "connection") as Promise<[Socket]>,
    (async () => {
      const browser = connect({ port: publicPort, host: "127.0.0.1", allowHalfOpen: true });
      cleanups.push(() => browser.destroy());
      browser.write(await captureClientHello("lib.relay.test"));
      browser.write("bye");
    })(),
  ]);
  await once(accepted, "close");
});

test("a hostname without a tunnel, or no ClientHello at all, is dropped unanswered", async () => {
  const { relayUrl, publicPort } = await startRelay();
  const target = await startTarget();
  expect(await tunnel(relayUrl, tokens.library, target.port).settled).toBe("connected");

  const unserved = connect(publicPort, "127.0.0.1");
  unserved.write(await captureClientHello("other.relay.test"));
  expect(await reply(unserved)).toBe("");

  const plain = connect(publicPort, "127.0.0.1");
  plain.write("GET / HTTP/1.1\r\nHost: lib.relay.test\r\n\r\n");
  expect(await reply(plain)).toBe("");
  expect(target.received).toEqual([]);
});

test("a token the relay does not know is refused and not retried", async () => {
  const { relayUrl } = await startRelay();
  const { settled, statuses } = tunnel(relayUrl, "not-a-library-token", 1);
  expect(await settled).toBe("refused");
  expect(statuses).toEqual(["connecting", "refused"]);
});

test("a library given a new token loses its tunnel at its next connection", async () => {
  const { relayUrl, publicPort, libraries } = await startRelay();
  const target = await startTarget();
  const { settled, refused } = tunnel(relayUrl, tokens.library, target.port);
  expect(await settled).toBe("connected");

  libraries["lib.relay.test"] = hashToken("a-new-token-0123456789abcdef");
  const browser = connect(publicPort, "127.0.0.1");
  browser.write(await captureClientHello("lib.relay.test"));
  expect(await reply(browser)).toBe("");
  await refused;
  expect(target.received).toEqual([]);
});

test("one library cannot take a connection meant for another", async () => {
  const { relayUrl, publicPort } = await startRelay();
  const headers = (token: string) => ({ headers: { Authorization: `Bearer ${token}` } });
  const control = new WebSocket(`${relayUrl}tunnel`, headers(tokens.library));
  await once(control, "open");
  cleanups.push(() => control.terminate());
  const announced = once(control, "message");

  const browser = connect(publicPort, "127.0.0.1");
  cleanups.push(() => browser.destroy());
  browser.write(await captureClientHello("lib.relay.test"));
  const { id } = JSON.parse(String((await announced)[0])) as { id: string };

  const thief = new WebSocket(`${relayUrl}stream/${id}`, headers(tokens.other));
  thief.on("error", () => {});
  const [, response] = (await once(thief, "unexpected-response")) as [
    unknown,
    { statusCode: number },
  ];
  expect(response.statusCode).toBe(404);
  thief.terminate();

  // The rightful library can still take it.
  const owner = new WebSocket(`${relayUrl}stream/${id}`, headers(tokens.library));
  cleanups.push(() => owner.terminate());
  await once(owner, "open");
});
