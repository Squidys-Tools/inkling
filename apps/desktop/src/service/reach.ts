import { log } from "@inkling/rpc-electron/log";
import { LibraryServedElsewhere } from "./handshake.ts";

/** A connected service, as far as choosing one needs to know it. */
type Reached = {
  build: string;
  /** Tells it to stop, and settles once it has gone. */
  stop: () => Promise<void>;
};

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Connects to the library service, starting one when none answers. A service that was
 * already running from another build is stopped and replaced.
 */
export async function reachService<S extends Reached>({
  build,
  dial,
  start,
  timeoutMillis = 15_000,
}: {
  /** The build of the app asking, or null to take whichever service runs, as a command does. */
  build: string | null;
  dial: () => Promise<S>;
  /** Starts a service process; `running` turns false once it has exited. */
  start: () => { running: () => boolean };
  timeoutMillis?: number;
}): Promise<S> {
  let deadline = Date.now() + timeoutMillis;
  let child: { running: () => boolean } | undefined;
  let startedAt = 0;
  for (;;) {
    try {
      const service = await dial();
      // One this call started is whatever is installed now, which differs from the
      // app's own build once an update has replaced the files. Replacing it would
      // start the same one again, for ever.
      if (build === null || service.build === build || child) return service;
      log("info", "replacing the library service of another version");
      await service.stop();
      deadline = Date.now() + timeoutMillis;
    } catch (error) {
      if (error instanceof LibraryServedElsewhere || Date.now() > deadline) throw error;
      if (!child?.running() && Date.now() - startedAt > 500) {
        startedAt = Date.now();
        child = start();
      }
      await pause(50);
    }
  }
}
