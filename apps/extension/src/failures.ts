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

const VALID_REASONS = new Set<FailureReason>([
  "refused",
  "rejected",
  "lost",
  "not-connected",
  "link-failed",
]);

function isFailureReason(value: unknown): value is FailureReason {
  return typeof value === "string" && VALID_REASONS.has(value as FailureReason);
}

/** Validates and caps stored failure ledger entries, discarding corrupt records safely. */
export function sanitizeStoredFailures(raw: unknown): StoredFailure[] {
  if (!Array.isArray(raw)) return [];
  const valid: StoredFailure[] = [];
  for (const item of raw) {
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
    valid.push({
      reason: candidate.reason,
      ...(status !== undefined ? { status } : {}),
      at: candidate.at,
    });
  }
  return valid.slice(-MAX_STORED_FAILURES);
}

function toPbReason(reason: FailureReason): ExtensionFailureReason {
  switch (reason) {
    case "refused":
      return ExtensionFailureReason.REFUSED;
    case "rejected":
      return ExtensionFailureReason.REJECTED;
    case "lost":
      return ExtensionFailureReason.LOST;
    case "not-connected":
      return ExtensionFailureReason.NOT_CONNECTED;
    case "link-failed":
      return ExtensionFailureReason.LINK_FAILED;
  }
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
  const next = [
    ...list,
    { reason, ...(safeStatus !== undefined ? { status: safeStatus } : {}), at: Date.now() },
  ].slice(-MAX_STORED_FAILURES);
  await store.set({ [FAILURES_KEY]: next });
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
      reason: toPbReason(f.reason),
      status: f.status,
      at: f.at,
    })),
  );
  await store.remove(FAILURES_KEY);
}
