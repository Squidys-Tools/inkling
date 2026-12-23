import { type SocketPort, socketPort } from "@inkling/rpc-electron/socket-port";
import { afterAll, expect, test } from "bun:test";
import { mkdtemp, rm } from "node:fs/promises";
import { createConnection, createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { serviceAddress } from "./address.ts";
import { acceptConnection, greetService, type Role } from "./handshake.ts";

const directory = await mkdtemp(join(tmpdir(), "inkling-handshake-"));
const address = serviceAddress(directory);
const token = "a".repeat(64);
let accept: (port: SocketPort) => void;
const server = createServer((socket) => accept(socketPort(socket)));
await new Promise<void>((resolve) => server.listen(address, resolve));
afterAll(async () => {
  server.close();
  await rm(directory, { recursive: true, force: true });
});

const connect = (greeting: string, role: Role = "library") => {
  const accepted = new Promise<{ port: SocketPort; role: string | null }>((resolve) => {
    accept = (port) =>
      void acceptConnection(port, token, { build: "1", pid: 1 }).then(
        (accepted) => resolve({ port, role: accepted }),
        () => resolve({ port, role: null }),
      );
  });
  const socket = createConnection(address);
  const port = socketPort(socket);
  const greeted = greetService(port, greeting, role);
  return { accepted, greeted, port, socket };
};

test("a large first request waits for a library that is still opening", async () => {
  const { accepted, greeted, port } = connect(token);
  expect(await greeted).toEqual({ build: "1", pid: 1 });
  // The app sends as soon as it is welcomed; the service reads only once the database is open.
  port.postMessage(new Uint8Array(1024 * 1024));
  const service = (await accepted).port;
  // `receive` reads as the service does before `start`.
  const received = (await service.receive()) as Uint8Array;
  expect(received.byteLength).toBe(1024 * 1024);
  port.close();
});

test("an AI tool's connection is told apart from the app's", async () => {
  const { accepted, greeted, port } = connect(token, "agent");
  await greeted;
  expect((await accepted).role).toBe("agent");
  port.close();
});

test("neither end accepts one without the token", async () => {
  const { accepted, greeted, socket } = connect("b".repeat(64));
  await expect(greeted).rejects.toThrow("not this library's service");
  socket.destroy();
  expect((await accepted).role).toBeNull();
});
