import { afterEach, expect, test } from "bun:test";
import { Effect, Exit, Layer, Scope } from "effect";
import { RpcClient } from "effect/rpc";
import { type ChildProcess, fork } from "node:child_process";
import { EventEmitter } from "node:events";
import { fileURLToPath } from "node:url";
import { layerPlatform } from "./client-main.ts";
import { Echo } from "./fixtures/echo-rpcs.ts";
import { ipcPort } from "./ipc-port.ts";

const children: ChildProcess[] = [];
afterEach(() => {
  for (const child of children.splice(0)) child.kill();
});

const exited = (child: ChildProcess) =>
  new Promise<void>((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) resolve();
    else child.once("exit", () => resolve());
  });

async function connectChild() {
  const child = fork(fileURLToPath(new URL("./fixtures/ipc-echo.ts", import.meta.url)), [], {
    serialization: "advanced",
  });
  children.push(child);
  const scope = Effect.runSync(Scope.make());
  const client = await Effect.runPromise(
    Effect.gen(function* () {
      const protocol = yield* Layer.buildWithScope(
        RpcClient.layerProtocolWorker({ size: 1, concurrency: Number.MAX_SAFE_INTEGER }).pipe(
          Layer.provide(layerPlatform(ipcPort(child))),
        ),
        scope,
      );
      return yield* RpcClient.make(Echo).pipe(
        Effect.provideContext(protocol),
        Scope.provide(scope),
      );
    }),
  );
  return { child, client, close: () => Effect.runPromise(Scope.close(scope, Exit.void)) };
}

test("RPC calls carry bytes to a forked child and back", async () => {
  const { client, close } = await connectChild();
  const bytes = new Uint8Array([0, 1, 2, 254, 255]);
  const answer = await Effect.runPromise(client.echo({ bytes }));
  expect(answer.bytes).toBeInstanceOf(Uint8Array);
  expect([...answer.bytes]).toEqual([...bytes]);
  await close();
});

// A worker that crashes mid-job must fail the call, so the job spends a retry instead of waiting forever.
test("a call in flight fails when the child dies", async () => {
  const { child, client, close } = await connectChild();
  await Effect.runPromise(client.echo({ bytes: new Uint8Array([1]) }));
  const hanging = Effect.runPromise(Effect.exit(client.hang()));
  child.kill("SIGKILL");
  await exited(child);
  expect(Exit.isFailure(await hanging)).toBe(true);
  await close();
});

// The worker can die before the client starts listening; the client must still hear it close.
test("a channel that closes before start reports the close once start runs", () => {
  const channel = Object.assign(new EventEmitter(), { connected: true });
  const port = ipcPort(channel);
  let closed = 0;
  channel.connected = false;
  channel.emit("disconnect");
  port.on("close", () => closed++);
  port.start();
  expect(closed).toBe(1);
});
