import { randomBytes } from "node:crypto";
import { constants } from "node:fs";
import { lstat, lutimes, mkdir, open, readdir, realpath, rename, rm } from "node:fs/promises";
import { join } from "node:path";
import type { FailedCapture } from "@inkling/contracts/desktop";
import { isInside } from "@inkling/library/paths";
import { Predicate, Schema } from "effect";
import type { OutsideCapture } from "./deep-link.ts";
import { MAX_JSON_BYTES, validateCapturePayload } from "./payload.ts";

const INBOX_FILE = /^[0-9a-f]{64}\.json$/u;
const REJECTED_RETENTION_MS = 30 * 24 * 60 * 60 * 1000;
const SAVE_ATTEMPTS = 3;
const SAVE_RETRY_DELAYS = [100, 300];
const activeClaims = new Set<string>();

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
function captureFromInbox(bytes: Uint8Array): { capture: OutsideCapture; source: string } {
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
  const source = intent.source.trim();
  if (!source) throw new Error("the inbox capture does not name its source");
  return { capture: validateCapturePayload(JSON.stringify(intent.payload)), source };
}

function saveFailureIsTransient(error: unknown) {
  return (
    error instanceof Error &&
    /busy|locked|unavailable|timed? ?out|closed|disconnected/iu.test(error.message)
  );
}

type CaptureFileHandle = {
  stat: () => Promise<{ dev: number; ino: number; size: number; isFile: () => boolean }>;
  read: (
    buffer: Buffer,
    offset: number,
    length: number,
    position: number,
  ) => Promise<{ bytesRead: number }>;
  close: () => Promise<void>;
};
type OpenCaptureFile = (path: string, flags: number) => Promise<CaptureFileHandle>;
const openCaptureFile: OpenCaptureFile = (path, flags) => open(path, flags);

type InboxFileRead =
  | { kind: "missing" }
  | { kind: "retry" }
  | { kind: "invalid"; message: string }
  | { kind: "file"; bytes: Buffer };

const noFollowFlag = constants.O_NOFOLLOW ?? 0;

/**
 * Reads one candidate through its opened description, never by an unchecked path alone.
 * libuv exposes no O_NOFOLLOW on Windows; there the descriptor's identity is compared
 * with the candidate before any byte is read, so replacement is detected without the
 * atomic no-follow guarantee platforms with O_NOFOLLOW have.
 */
export async function readInboxCaptureFile(
  path: string,
  openFile: OpenCaptureFile = openCaptureFile,
): Promise<InboxFileRead> {
  let before;
  try {
    before = await lstat(path);
  } catch (error) {
    return missing(error) ? { kind: "missing" } : { kind: "retry" };
  }
  if (before.isSymbolicLink()) {
    return { kind: "invalid", message: "The inbox capture is a link, not a file." };
  }
  if (!before.isFile()) {
    return { kind: "invalid", message: "The inbox capture is not a regular file." };
  }
  if (before.size > MAX_JSON_BYTES) {
    return { kind: "invalid", message: "The inbox capture exceeds the capture size limit." };
  }

  let file: CaptureFileHandle;
  try {
    file = await openFile(path, constants.O_RDONLY | noFollowFlag);
  } catch (error) {
    return missing(error) ? { kind: "missing" } : { kind: "retry" };
  }
  try {
    let opened;
    try {
      opened = await file.stat();
    } catch {
      return { kind: "retry" };
    }
    if (!opened.isFile()) {
      return { kind: "invalid", message: "The inbox capture is not a regular file." };
    }
    if (!noFollowFlag && (before.dev !== opened.dev || before.ino !== opened.ino)) {
      return { kind: "retry" };
    }
    if (opened.size > MAX_JSON_BYTES) {
      return { kind: "invalid", message: "The inbox capture exceeds the capture size limit." };
    }

    const buffer = Buffer.alloc(Math.min(opened.size + 1, MAX_JSON_BYTES + 1));
    let length = 0;
    while (length < buffer.length) {
      let read;
      try {
        read = await file.read(buffer, length, buffer.length - length, length);
      } catch {
        return { kind: "retry" };
      }
      if (read.bytesRead === 0) break;
      length += read.bytesRead;
    }
    if (length > MAX_JSON_BYTES) {
      return { kind: "invalid", message: "The inbox capture exceeds the capture size limit." };
    }
    if (length !== opened.size) return { kind: "retry" };
    return { kind: "file", bytes: buffer.subarray(0, length) };
  } finally {
    await file.close().catch(() => {});
  }
}

type DirectoryState = "missing" | "available" | "unavailable";

const comparisonPath = (path: string) => (process.platform === "win32" ? path.toLowerCase() : path);

/** A directory is usable only as a real directory contained in its library parent. */
async function directoryState(path: string, parent: string): Promise<DirectoryState> {
  let info;
  try {
    info = await lstat(path);
  } catch (error) {
    return missing(error) ? "missing" : "unavailable";
  }
  if (info.isSymbolicLink() || !info.isDirectory()) return "unavailable";
  try {
    const [realDirectory, realParent] = await Promise.all([realpath(path), realpath(parent)]);
    return isInside(comparisonPath(realDirectory), comparisonPath(realParent))
      ? "available"
      : "unavailable";
  } catch {
    return "unavailable";
  }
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
  save: (capture: OutsideCapture, source: string) => Promise<{ id: string; existing?: boolean }>;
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

  const inboxUsable = async () =>
    (await directoryState(inboxDirectory, libraryDirectory)) === "available";
  const rejectedUsable = async (create: boolean) => {
    const existing = await directoryState(rejectedDirectory, inboxDirectory);
    if (existing !== "missing" || !create) return existing === "available";
    // Create only a missing directory: a link or plain file is never opened as a way out.
    await mkdir(rejectedDirectory, { recursive: true }).catch(() => undefined);
    return (await directoryState(rejectedDirectory, inboxDirectory)) === "available";
  };

  const reject = async (fileName: string, sourcePath: string, message: string, url = fileName) => {
    try {
      if (!(await inboxUsable()) || !(await rejectedUsable(true))) return false;
      const rejectedPath = join(rejectedDirectory, fileName);
      await rename(sourcePath, rejectedPath);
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
    if (!(await rejectedUsable(false))) return 0;
    let names: string[];
    try {
      names = await readdir(rejectedDirectory);
    } catch {
      return 0;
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
        // Node has no directory-handle unlink API, so containment is repeated at the mutation.
        if (!(await rejectedUsable(false))) break;
        const removed = await rm(path, { force: true }).then(
          () => true,
          () => false,
        );
        if (removed) purged += 1;
      }
    }
    return purged;
  };

  const saveWithRetries = async (capture: OutsideCapture, source: string) => {
    let lastError: unknown;
    for (let attempt = 0; attempt < SAVE_ATTEMPTS; attempt += 1) {
      try {
        return await save(capture, source);
      } catch (error) {
        if (saveFailureIsTransient(error)) return null;
        lastError = error;
        if (attempt + 1 < SAVE_ATTEMPTS) await sleep(SAVE_RETRY_DELAYS[attempt] ?? 300);
      }
    }
    throw lastError;
  };

  const importFile = async (fileName: string) => {
    if (!(await inboxUsable())) return "retained";
    const claimedName = `${randomBytes(32).toString("hex")}.json`;
    const path = join(inboxDirectory, claimedName);
    try {
      await rename(join(inboxDirectory, fileName), path);
    } catch (error) {
      return missing(error) ? "skipped" : "retained";
    }
    activeClaims.add(claimedName);
    try {
      const rejectFile = async (message: string, url?: string) =>
        (await reject(fileName, path, message, url)) ? "rejected" : "retained";
      const read = await readInboxCaptureFile(path);
      if (read.kind === "missing") return "skipped";
      if (read.kind === "retry") return "retained";
      if (read.kind === "invalid") return rejectFile(read.message);

      let parsed: { capture: OutsideCapture; source: string };
      try {
        parsed = captureFromInbox(read.bytes);
      } catch (error) {
        return rejectFile(`The inbox capture is invalid: ${errorMessage(error)}`);
      }

      let saved: { id: string; existing?: boolean };
      try {
        const result = await saveWithRetries(parsed.capture, parsed.source);
        // The library is busy or unavailable: leave the file for the importer's next pass.
        if (!result) return "retained";
        saved = result;
      } catch (error) {
        const url =
          parsed.capture.kind === "note"
            ? undefined
            : parsed.capture.kind === "image"
              ? parsed.capture.pageUrl
              : parsed.capture.url;
        return rejectFile(`The inbox capture could not be saved: ${errorMessage(error)}`, url);
      }

      // If the process stops here, the next import saves the same content as "existing"
      // and converges on the same delete. Only after the delete is the import done.
      try {
        if (!(await inboxUsable())) return "retained";
        await rm(path, { force: true });
      } catch {
        return "retained";
      }
      if (saved.existing) onExisting?.(saved.id);
      return saved.existing ? "existing" : "imported";
    } finally {
      activeClaims.delete(claimedName);
    }
  };

  const inboxState = await directoryState(inboxDirectory, libraryDirectory);
  if (inboxState === "missing") return summary;
  if (inboxState !== "available") {
    // The shape is wrong or escaping now, but a directory being swapped in is transient.
    summary.retained = 1;
    return summary;
  }
  summary.purgedRejected = await purgeRejected();
  if (!(await inboxUsable())) {
    summary.retained = 1;
    return summary;
  }
  let names: string[];
  try {
    names = await readdir(inboxDirectory);
  } catch (error) {
    if (missing(error)) return summary;
    summary.retained = 1;
    return summary;
  }
  for (const fileName of names.sort()) {
    if (!INBOX_FILE.test(fileName) || activeClaims.has(fileName)) continue;
    const result = await importFile(fileName);
    if (result === "imported") summary.imported += 1;
    else if (result === "existing") summary.existing += 1;
    else if (result === "rejected") summary.rejected += 1;
    else if (result !== "skipped") summary.retained += 1;
  }
  return summary;
}
