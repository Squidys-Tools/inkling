import { LibraryError } from "@inkling/contracts";
import { log } from "@inkling/rpc-electron/log";
import { Cause, Effect, Exit, Layer } from "effect";
import { RpcMiddleware } from "effect/rpc";
import { errorMessage, storageErrorCode } from "./storage/errors.ts";

// These last as long as the background work or the window does.
const lasting = new Set(["waitForIdleJobs", "changes"]);

const reasons = new WeakMap<LibraryError, unknown>();

/** Every failure reaches the renderer as one message it can show; a code is only for programs. */
export function requestFailure(cause: unknown) {
  const message = errorMessage(cause);
  const code = storageErrorCode(cause);
  const failure = new LibraryError(code ? { message, code } : { message });
  // Kept for the log: the message alone does not say where it broke.
  reasons.set(failure, cause);
  return failure;
}

export class RequestLog extends RpcMiddleware.Service<RequestLog>()("inkling/library/RequestLog") {}

/**
 * Logs each request that fails, or takes long enough for the user to notice, by its name. What it
 * asked for never reaches the log.
 */
export const layerRequestLog = ({ slowMillis = 1_000 } = {}) =>
  Layer.succeed(RequestLog)((effect, { rpc }) =>
    Effect.suspend(() => {
      const started = performance.now();
      return Effect.onExit(effect, (exit) =>
        Effect.sync(() => {
          const request = rpc._tag;
          const took = Math.round(performance.now() - started);
          if (Exit.isSuccess(exit)) {
            if (took >= slowMillis && !lasting.has(request))
              log("warn", "slow request", { request, took });
          } else if (!Cause.hasInterruptsOnly(exit.cause)) {
            const error = Cause.squash(exit.cause);
            const reason = error instanceof LibraryError ? (reasons.get(error) ?? error) : error;
            log("warn", "a request failed", { request, took }, reason);
          }
        }),
      );
    }),
  );
