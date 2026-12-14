import { lstat, lutimes, mkdir, readdir, readFile, rename, rm } from "node:fs/promises";
import { join } from "node:path";
import type { FailedCapture } from "@inkling/contracts/desktop";
import { Predicate, Schema } from "effect";
import type { OutsideCapture } from "./deep-link.ts";
import { MAX_JSON_BYTES, validateCapturePayload } from "./payload.ts";

const INBOX_FILE = /^[0-9a-f]{64}\.json$/u;
const REJECTED_RETENTION_MS = 30 * 24 * 60 * 60 * 1000;
const SAVE_ATTEMPTS = 3;
const SAVE_RETRY_DELAYS = [100, 300];

const CaptureIntent = Schema.fromJsonString(
  Schema.Struct({
    version: Schema.Int,
    receivedAt: Schema.String,
    source: Schema.String,
    payload: Schema.Unknown,
  }),
);
const decodeCaptureIntent = Schema.decodeUnknownSync(CaptureIntent);

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : "The capture could not be saved.";
const missing = (error: unknown) => Predicate.hasProperty(error, "code") && error.code === "ENOENT";

const utf8 = new TextDecoder("utf-8", { fatal: true });

/** Reads the companion's envelope, then validates its payload as strictly as a receiver request. */
function captureFromInbox(bytes: Uint8Array): OutsideCapture {
  let text: string;
  try {
    text = utf8.decode(bytes);
  } catch {
    throw new Error("the inbox file is not valid UTF-8");
  }
  let intent: typeof CaptureIntent.Type;
  try {
    intent = decodeCaptureIntent(text);
  } catch {
    throw new Error("the inbox file is not a JSON capture intent");
  }
  if (intent.version !== 1) throw new Error("unsupported inbox capture version");
  if (Number.isNaN(Date.parse(intent.receivedAt)))
    throw new Error("the inbox capture has an invalid receivedAt time");
  if (!intent.source.trim()) throw new Error("the inbox capture does not name its source");
  return validateCapturePayload(JSON.stringify(intent.payload));
}

function saveFailureIsTransient(error: unknown) {
  return (
    error instanceof Error &&
    /busy|locked|unavailable|timed? ?out|closed|disconnected/iu.test(error.message)
  );
}

export type InboxImportSummary = {
  imported: number;
  existing: number;
  rejected: number;
  retained: number;
  purgedRejected: number;
};

export async function importInbox({
  libraryDirectory,
  save,
  onFailure,
  onExisting,
  sleep = pause,
}: {
  libraryDirectory: string;
  save: (capture: OutsideCapture) => Promise<{ id: string; existing?: boolean }>;
  onFailure: (failure: FailedCapture) => void;
  onExisting?: (itemId: string) => void;
  sleep?: (ms: number) => Promise<void>;
}): Promise<InboxImportSummary> {
  const inboxDirectory = join(libraryDirectory, "inbox");
  const rejectedDirectory = join(inboxDirectory, "rejected");
  const summary: InboxImportSummary = {
    imported: 0,
    existing: 0,
    rejected: 0,
    retained: 0,
    purgedRejected: 0,
  };

  const reject = async (fileName: string, message: string, url = fileName) => {
    try {
      await mkdir(rejectedDirectory, { recursive: true });
      const rejectedPath = join(rejectedDirectory, fileName);
      await rename(join(inboxDirectory, fileName), rejectedPath);
      const rejectedAt = new Date();
      // The purge ages a rejection, not the companion's original write; lutimes never follows a link.
      await lutimes(rejectedPath, rejectedAt, rejectedAt).catch(() => undefined);
    } catch {
      // A file that cannot be moved is still in the inbox; reporting it now would repeat every pass.
      return false;
    }
    onFailure({ url, message });
    return true;
  };

  const purgeRejected = async () => {
    let names: string[];
    try {
      names = await readdir(rejectedDirectory);
    } catch (error) {
      if (missing(error)) return 0;
      throw error;
    }
    let purged = 0;
    const now = Date.now();
    for (const name of names) {
      if (!INBOX_FILE.test(name)) continue;
      const path = join(rejectedDirectory, name);
      const info = await lstat(path).catch(() => null);
      if (
        info &&
        (info.isFile() || info.isSymbolicLink()) &&
        now - info.mtimeMs >= REJECTED_RETENTION_MS
      ) {
        const removed = await rm(path, { force: true }).then(
          () => true,
          () => false,
        );
        if (removed) purged += 1;
      }
    }
    return purged;
  };

  const saveWithRetries = async (capture: OutsideCapture) => {
    let lastError: unknown;
    for (let attempt = 0; attempt < SAVE_ATTEMPTS; attempt += 1) {
      try {
        return await save(capture);
      } catch (error) {
        if (saveFailureIsTransient(error)) return null;
        lastError = error;
        if (attempt + 1 < SAVE_ATTEMPTS) await sleep(SAVE_RETRY_DELAYS[attempt] ?? 300);
      }
    }
    throw lastError;
  };

  const importFile = async (fileName: string) => {
    const path = join(inboxDirectory, fileName);
    const rejectFile = async (message: string, url?: string) =>
      (await reject(fileName, message, url)) ? "rejected" : "retained";
    const info = await lstat(path).catch((error: unknown) => {
      if (missing(error)) return null;
      throw error;
    });
    if (!info) return "skipped";
    if (info.isSymbolicLink()) return rejectFile("The inbox capture is a link, not a file.");
    if (!info.isFile()) return rejectFile("The inbox capture is not a regular file.");
    if (info.size > MAX_JSON_BYTES)
      return rejectFile("The inbox capture exceeds the capture size limit.");

    let capture: OutsideCapture;
    try {
      capture = captureFromInbox(await readFile(path));
    } catch (error) {
      return rejectFile(`The inbox capture is invalid: ${errorMessage(error)}`);
    }

    let saved: { id: string; existing?: boolean };
    try {
      const result = await saveWithRetries(capture);
      // The library is busy or unavailable: leave the file for the importer's next pass.
      if (!result) return "retained";
      saved = result;
    } catch (error) {
      const url =
        capture.kind === "note"
          ? undefined
          : capture.kind === "image"
            ? capture.pageUrl
            : capture.url;
      return rejectFile(`The inbox capture could not be saved: ${errorMessage(error)}`, url);
    }

    // If the process stops here, the next import saves the same content as "existing"
    // and converges on the same delete. Only after the delete is the import done.
    try {
      await rm(path, { force: true });
    } catch {
      return "retained";
    }
    if (saved.existing) onExisting?.(saved.id);
    return saved.existing ? "existing" : "imported";
  };

  summary.purgedRejected = await purgeRejected();
  let names: string[];
  try {
    names = await readdir(inboxDirectory);
  } catch (error) {
    if (missing(error)) return summary;
    throw error;
  }
  for (const fileName of names.sort()) {
    if (!INBOX_FILE.test(fileName)) continue;
    const result = await importFile(fileName);
    if (result === "imported") summary.imported += 1;
    else if (result === "existing") summary.existing += 1;
    else if (result === "rejected") summary.rejected += 1;
    else if (result !== "skipped") summary.retained += 1;
  }
  return summary;
}
