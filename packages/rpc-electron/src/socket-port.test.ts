import { expect, test } from "bun:test";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { createConnection, createServer, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { hangUp, socketPort } from "./socket-port.ts";

test("a reply to what was sent last does not lose the rest", async () => {
  const directory = await mkdtemp(join(tmpdir(), "inkling-hang-up-"));
  const address =
    process.platform === "win32"
      ? `\\\\.\\pipe\\inkling-hang-up-${process.pid}`
      : join(directory, "socket");
  const accepted = Promise.withResolvers<Socket>();
  const server = createServer(accepted.resolve);
  await new Promise<void>((resolve) => server.listen(address, resolve));
  const socket = createConnection(address);
  const reader = socketPort(socket);
  const sender = await accepted.promise;
  const writer = socketPort(sender);

  writer.postMessage("first");
  expect(await reader.receive()).toBe("first");
  // Still unread when the sender has said all it will.
  socket.pause();
  writer.postMessage("last");
  const said = once(sender, "finish");
  const hungUp = hangUp([sender], 10_000);
  await said;
  reader.postMessage("a reply");
  socket.resume();

  expect(await reader.receive()).toBe("last");
  await hungUp;
  server.close();
  await rm(directory, { recursive: true, force: true });
});
