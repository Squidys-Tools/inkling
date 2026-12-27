import { Code, ConnectError } from "@connectrpc/connect";
import {
  createExtensionCaptureClient,
  ExtensionFailureReason,
} from "inkling-rpc";
import { isPairingToken, receiverUrl } from "./connection.ts";

export type ExtensionCapturePayload =
  | { kind: "page"; url: string; title: string }
  | { kind: "quote"; url: string; selection: string; attribution: string }
  | { kind: "image"; url: string; imageUrl: string; alt: string };

export class CaptureResponseError extends Error {
  constructor(
    readonly status: number,
    message?: string,
  ) {
    super(message ?? `loopback capture failed: status ${status}`);
    this.name = "CaptureResponseError";
  }
}

/** Builds the `inkling://capture` deep-link fallback parsed by `inkling-deeplink`. */
export function buildCaptureDeepLink(payload: ExtensionCapturePayload): string {
  const params = new URLSearchParams({ url: payload.url });
  if (payload.kind === "page") params.set("title", payload.title);
  if (payload.kind === "quote") {
    params.set("title", payload.attribution);
    params.set("selection", payload.selection);
  }
  if (payload.kind === "image") {
    params.set("image", payload.imageUrl);
    params.set("alt", payload.alt);
  }
  params.set("via", "extension");
  return `inkling://capture?${params.toString()}`;
}

/** Sends a capture natively over Connect-RPC (`dev.getinkling.v1.CaptureService`). */
export async function postPayloadViaConnectRpc(
  baseUrl: string,
  token: string,
  payload: ExtensionCapturePayload,
  customFetch?: typeof globalThis.fetch,
  useBinaryFormat = true,
): Promise<{ itemId: string; existing: boolean }> {
  const client = createExtensionCaptureClient({
    baseUrl,
    token,
    fetch: customFetch,
    useBinaryFormat,
  });

  try {
    if (payload.kind === "page") {
      const res = await client.capturePage({ url: payload.url, title: payload.title });
      return { itemId: res.result?.id ?? "", existing: res.result?.existing ?? false };
    }
    if (payload.kind === "quote") {
      const res = await client.captureQuote({
        url: payload.url,
        selection: payload.selection,
        attribution: payload.attribution,
      });
      return { itemId: res.result?.id ?? "", existing: res.result?.existing ?? false };
    }
    const res = await client.captureImage({
      url: payload.url,
      imageUrl: payload.imageUrl,
      alt: payload.alt,
    });
    return { itemId: res.result?.id ?? "", existing: res.result?.existing ?? false };
  } catch (error) {
    if (error instanceof ConnectError) {
      const httpStatus = connectCodeToHttpStatus(error.code);
      throw new CaptureResponseError(httpStatus, error.message);
    }
    throw error;
  }
}

/** Reports recent browser-extension capture failures over Connect-RPC. */
export async function reportFailuresViaConnectRpc(
  baseUrl: string,
  token: string,
  failures: ReadonlyArray<{
    url: string;
    reason: ExtensionFailureReason;
    status?: number;
    at: number;
  }>,
  customFetch?: typeof globalThis.fetch,
): Promise<void> {
  if (failures.length === 0) return;
  const client = createExtensionCaptureClient({ baseUrl, token, fetch: customFetch });
  await client.reportExtensionFailures({
    failures: failures.map((f) => ({
      reason: f.reason,
      status: f.status,
      at: BigInt(f.at),
    })),
  });
}

function connectCodeToHttpStatus(code: Code): number {
  switch (code) {
    case Code.Unauthenticated:
      return 401;
    case Code.PermissionDenied:
      return 403;
    case Code.InvalidArgument:
      return 422;
    case Code.ResourceExhausted:
      return 429;
    default:
      return 500;
  }
}

/** Checks standard `grpc.health.v1.Health/Check` over Connect JSON. */
async function loopbackHealth(
  baseUrl: string,
  token: string,
  customFetch: typeof globalThis.fetch = globalThis.fetch,
) {
  try {
    const response = await customFetch(`${baseUrl}/grpc.health.v1.Health/Check`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        authorization: `Bearer ${token}`,
      },
      body: JSON.stringify({ service: "dev.getinkling.v1.CaptureService" }),
      signal: AbortSignal.timeout(500),
    });
    if (response.ok) return "connected";
    return response.status === 401 ? "refused" : "silent";
  } catch {
    return "silent";
  }
}

export async function findReceiver(
  ports: readonly number[],
  token: string,
  customFetch?: typeof globalThis.fetch,
) {
  let refused = false;
  for (const port of ports) {
    const health = await loopbackHealth(receiverUrl(port), token, customFetch);
    if (health === "connected") return { state: "connected" as const, port };
    refused ||= health === "refused";
  }
  return { state: refused ? ("refused" as const) : ("silent" as const) };
}

export { isPairingToken };
