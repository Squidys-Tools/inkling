import { log } from "@inkling/rpc-electron/log";
import { Duration, Effect } from "effect";
import { stat, statfs } from "node:fs/promises";
import { join } from "node:path";
import { attempt } from "./storage/errors.ts";
import { Library } from "./storage/library.ts";

// Long after the first cards, so it costs the launch nothing.
const settled = Duration.minutes(1);
const megabytes = (bytes: number) => Math.round(bytes / 1024 ** 2);

const fileMegabytes = (path: string) =>
  stat(path).then(
    ({ size }) => megabytes(size),
    () => 0,
  );

/** One line on what this library holds up: how many items, how large, and the disk space left. */
export const logLibraryHealth = (libraryDirectory: string) =>
  Effect.gen(function* () {
    const library = yield* Library;
    yield* Effect.sleep(settled);
    const { total } = yield* library.cardsPage(false, null, 0);
    const [database, unmerged, disk] = yield* attempt(() =>
      Promise.all([
        fileMegabytes(join(libraryDirectory, "library.sqlite3")),
        fileMegabytes(join(libraryDirectory, "library.sqlite3-wal")),
        statfs(libraryDirectory),
      ]),
    );
    log("info", "library size", {
      items: total,
      databaseMB: database,
      walMB: unmerged,
      freeMB: megabytes(disk.bavail * disk.bsize),
    });
  }).pipe(
    Effect.catchCause((cause) => Effect.logWarning("the library's size could not be read", cause)),
  );
