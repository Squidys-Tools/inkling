import { Deferred, Effect, Layer, Scope } from "effect";
import { Worker, WorkerError } from "effect/workers";
import type { Port } from "./server.ts";

// The client half for Node-side callers (main, the library process), whose ports
// are MessagePortMain or another `Port`: an EventEmitter that reports `close` when
// the other end dies.
export const layerPlatform = (port: Port) =>
  Layer.merge(
    Layer.succeed(Worker.WorkerPlatform)(
      Worker.makePlatform<Port>()({
        setup: ({ worker, scope }) =>
          Effect.as(
            Scope.addFinalizer(
              scope,
              Effect.sync(() => worker.postMessage([1])),
            ),
            {
              port: worker,
              // Nothing here transfers: MessagePortMain can only move ports, and
              // it throws on an explicit `undefined` transfer list.
              postMessage: (message: unknown) => worker.postMessage(message),
            },
          ),
        listen: ({ port: { port: listening }, emit, deferred, scope }) => {
          const onMessage = ({ data }: { data: unknown }) => emit(data);
          const onClose = () =>
            Deferred.doneUnsafe(
              deferred,
              Effect.fail(
                new WorkerError.WorkerError({
                  reason: new WorkerError.WorkerReceiveError({ message: "the port closed" }),
                }),
              ),
            );
          listening.on("message", onMessage);
          listening.on("close", onClose);
          listening.start();
          return Scope.addFinalizer(
            scope,
            Effect.sync(() => {
              listening.off("message", onMessage);
              listening.off("close", onClose);
            }),
          );
        },
      }),
    ),
    Worker.layerSpawner(() => port),
  );
