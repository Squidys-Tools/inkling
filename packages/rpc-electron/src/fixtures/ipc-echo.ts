import { Effect, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { ipcPort } from "../ipc-port.ts";
import { layerProtocol } from "../server.ts";
import { Echo } from "./echo-rpcs.ts";

// A forked child serving `Echo` over its IPC channel, for `ipc-port.test.ts`.
const server = RpcServer.layer(Echo).pipe(
  Layer.provide(
    Echo.toLayer({
      echo: ({ bytes }) => Effect.succeed({ bytes, length: bytes.length }),
      hang: () => Effect.never,
    }),
  ),
  Layer.provide(
    layerProtocol((onPort) => {
      onPort(ipcPort(process));
      return () => {};
    }),
  ),
);
const launched: Effect.Effect<never, unknown> = Layer.launch(server);
Effect.runFork(launched);
process.on("disconnect", () => process.exit(0));
