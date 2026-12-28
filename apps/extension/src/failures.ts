import { ExtensionFailureReason } from "inkling-rpc";
import browser from "webextension-polyfill";
import { receiverUrl } from "./connection.ts";
import { reportFailuresViaConnectRpc } from "./transport.ts";

export type FailureReason = "refused" | "rejected" | "lost" | "not-connected" | "link-failed";

export type StoredFailure = {
  reason: FailureReason;
  status?: number;
  at: number;
};

export interface FailureStorage {
  get: (key: string) => Promise<Record<string, unknown>>;
  set: (items: Record<string, unknown>) => Promise<void>;
  remove: (key: string) => Promise<void>;
}

export const FAILURES_KEY = "inkling.extensionFailures";
export const MAX_STORED_FAILURES = 24;

const PB_FAILURE_REASONS: Record<FailureReason, ExtensionFailureReason> = {
  refused: ExtensionFailureReason.REFUSED,
  rejected: ExtensionFailureReason.REJECTED,
  lost: ExtensionFailureReason.LOST,
  "not-connected": ExtensionFailureReason.NOT_CONNECTED,
  "link-failed": ExtensionFailureReason.LINK_FAILED,
};

function isFailureReason(value: unknown): value is FailureReason {
  return typeof value === "string" && Object.hasOwn(PB_FAILURE_REASONS, value);
}

/** Validates and caps stored failure ledger entries, discarding corrupt records safely. */
export function sanitizeStoredFailures(raw: unknown): StoredFailure[] {
  if (!Array.isArray(raw) || raw.length === 0) return [];
  const valid: StoredFailure[] = [];
  // Scan newest-first and stop once the ledger cap is filled to avoid cloning or slicing excess rows.
  for (let i = raw.length - 1; i >= 0 && valid.length < MAX_STORED_FAILURES; i--) {
    const item: unknown = raw[i];
    if (!item || typeof item !== "object") continue;
    const candidate = item as Record<string, unknown>;
    if (!isFailureReason(candidate.reason)) continue;
    if (typeof candidate.at !== "number" || !Number.isFinite(candidate.at) || candidate.at < 0) {
      continue;
    }
    const status =
      typeof candidate.status === "number" &&
      Number.isInteger(candidate.status) &&
      candidate.status >= 0
        ? candidate.status
        : undefined;
    valid.push(
      status !== undefined
        ? { reason: candidate.reason, status, at: candidate.at }
        : { reason: candidate.reason, at: candidate.at },
    );
  }
  valid.reverse();
  return valid;
}

async function readLedger(storage: FailureStorage): Promise<StoredFailure[]> {
  try {
    const stored = await storage.get(FAILURES_KEY);
    if (!stored || typeof stored !== "object") return [];
    return sanitizeStoredFailures(stored[FAILURES_KEY]);
  } catch {
    try {
      await storage.remove(FAILURES_KEY);
    } catch {
      // Ignore cleanup errors on corrupt storage backends.
    }
    return [];
  }
}

export async function noteFailure(
  reason: FailureReason,
  status?: number,
  storage?: FailureStorage,
): Promise<void> {
  const store = storage ?? browser.storage.local;
  const list = await readLedger(store);
  const safeStatus =
    typeof status === "number" && Number.isInteger(status) && status >= 0 ? status : undefined;
  const entry: StoredFailure =
    safeStatus !== undefined
      ? { reason, status: safeStatus, at: Date.now() }
      : { reason, at: Date.now() };
  if (list.length >= MAX_STORED_FAILURES) {
    list.splice(0, list.length - MAX_STORED_FAILURES + 1);
  }
  list.push(entry);
  await store.set({ [FAILURES_KEY]: list });
}

export async function sendFailures(
  locate: () => Promise<{ state: "connected"; port: number; token: string } | { state: string }>,
  storage?: FailureStorage,
  report: typeof reportFailuresViaConnectRpc = reportFailuresViaConnectRpc,
): Promise<void> {
  const store = storage ?? browser.storage.local;
  const list = await readLedger(store);
  if (list.length === 0) return;
  const receiver = await locate();
  if (receiver.state !== "connected" || !("port" in receiver) || !("token" in receiver)) return;
  await report(
    receiverUrl(receiver.port),
    receiver.token,
    list.map((f) => ({
      url: "",
      reason: PB_FAILURE_REASONS[f.reason],
      status: f.status,
      at: f.at,
    })),
  );
  await store.remove(FAILURES_KEY);
}
