import { Code, ConnectError } from "@connectrpc/connect";
import {
  createExtensionCaptureClient,
  ExtensionFailureReason,
} from "inkling-rpc";
import { isPairingToken, receiverUrl, validateServerEndpointUrl } from "./connection.ts";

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
  const safeBaseUrl = validateServerEndpointUrl(baseUrl);
  const client = createExtensionCaptureClient({
    baseUrl: safeBaseUrl,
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
  const safeBaseUrl = validateServerEndpointUrl(baseUrl);
  const client = createExtensionCaptureClient({ baseUrl: safeBaseUrl, token, fetch: customFetch });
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
    const safeBaseUrl = validateServerEndpointUrl(baseUrl);
    const response = await customFetch(`${safeBaseUrl}/grpc.health.v1.Health/Check`, {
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

export type PairingRequest = { port: number; id: string };

/** Requests a pairing handshake against the first responding local Inkling CaptureService. */
export async function requestPairing(
  ports: readonly number[],
  customFetch: typeof globalThis.fetch = globalThis.fetch,
): Promise<PairingRequest | null> {
  for (const port of ports) {
    try {
      const response = await customFetch(
        `${receiverUrl(port)}/dev.getinkling.v1.CaptureService/RequestPairing`,
        {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({}),
          signal: AbortSignal.timeout(1000),
        },
      );
      if (!response.ok) continue;
      const body = (await response.json()) as { id?: string; requestId?: string };
      const id = body.id ?? body.requestId;
      if (typeof id === "string" && id.length > 0) {
        return { port, id };
      }
    } catch {
      continue;
    }
  }
  return null;
}

/** Polls a single pairing status check over Connect-RPC. */
export async function pairingAnswer(
  port: number,
  id: string,
  customFetch: typeof globalThis.fetch = globalThis.fetch,
): Promise<{ status: "approved"; token: string } | { status: "pending" | "denied" | "expired" }> {
  try {
    const response = await customFetch(
      `${receiverUrl(port)}/dev.getinkling.v1.CaptureService/PollPairing`,
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ requestId: id }),
        signal: AbortSignal.timeout(3000),
      },
    );
    if (!response.ok) return { status: "expired" };
    const body = (await response.json()) as { status?: string; token?: string };
    if (body.status === "approved" && isPairingToken(body.token)) {
      return { status: "approved", token: body.token };
    }
    if (body.status === "pending") return { status: "pending" };
    if (body.status === "denied") return { status: "denied" };
    return { status: "expired" };
  } catch {
    return { status: "expired" };
  }
}
