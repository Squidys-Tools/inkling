import { createClient, type Client, type Transport } from "@connectrpc/connect";
import { AgentService } from "./gen/dev/getinkling/v1/agent_pb.ts";
import { CaptureService } from "./gen/dev/getinkling/v1/capture_pb.ts";
import { DesktopService } from "./gen/dev/getinkling/v1/desktop_pb.ts";
import { LibraryService } from "./gen/dev/getinkling/v1/library_pb.ts";
import { SignalService } from "./gen/dev/getinkling/v1/signal_pb.ts";
import { createInklingTransport, normalizeAuthToken, type TransportOptions } from "./transport.ts";

export interface InklingClients {
  library: Client<typeof LibraryService>;
  capture: Client<typeof CaptureService>;
  agent: Client<typeof AgentService>;
  desktop: Client<typeof DesktopService>;
  signal: Client<typeof SignalService>;
}

const MAX_CACHE_ENTRIES = 64;
const normalizedBaseUrlCache = new Map<string, string>();
const sharedTransportCache = new Map<string, Transport>();

/** Strips surrounding whitespace and trailing slashes to prevent double-slash RPC paths. */
export function normalizeBaseUrl(baseUrl: string): string {
  const cached = normalizedBaseUrlCache.get(baseUrl);
  if (cached !== undefined) return cached;

  const trimmed = baseUrl.trim();
  let end = trimmed.length;
  while (end > 0 && trimmed.charCodeAt(end - 1) === 0x2f) {
    end--;
  }
  const normalized = end === trimmed.length ? trimmed : trimmed.slice(0, end);

  if (normalizedBaseUrlCache.size >= MAX_CACHE_ENTRIES) {
    normalizedBaseUrlCache.clear();
  }
  normalizedBaseUrlCache.set(baseUrl, normalized);
  return normalized;
}

function getOrCreateTransport(options: TransportOptions): Transport {
  const baseUrl = normalizeBaseUrl(options.baseUrl);
  const useBinaryFormat = options.useBinaryFormat ?? true;
  const desktopClient = Boolean(options.desktopClient);

  // Only cache transports with static options and default fetch so custom fetch
  // mocks and dynamic token closures remain strictly isolated.
  if (options.fetch === undefined && typeof options.token !== "function") {
    const token = normalizeAuthToken(options.token);
    const cacheKey = `${baseUrl}\0${token ?? ""}\0${desktopClient ? "1" : "0"}\0${useBinaryFormat ? "1" : "0"}`;
    const cached = sharedTransportCache.get(cacheKey);
    if (cached) return cached;

    const transport = createInklingTransport({
      baseUrl,
      token,
      desktopClient,
      useBinaryFormat,
    });
    if (sharedTransportCache.size >= MAX_CACHE_ENTRIES) {
      sharedTransportCache.clear();
    }
    sharedTransportCache.set(cacheKey, transport);
    return transport;
  }

  return createInklingTransport({
    baseUrl,
    token: typeof options.token === "function" ? options.token : normalizeAuthToken(options.token),
    desktopClient,
    fetch: options.fetch,
    useBinaryFormat,
  });
}

/** Creates typed Connect-RPC clients for every `dev.getinkling.v1.*` service. */
export function createInklingClients(
  transportOrOptions: Transport | TransportOptions,
): InklingClients {
  const transport =
    "baseUrl" in transportOrOptions
      ? getOrCreateTransport(transportOrOptions)
      : transportOrOptions;
  return {
    library: createClient(LibraryService, transport),
    capture: createClient(CaptureService, transport),
    agent: createClient(AgentService, transport),
    desktop: createClient(DesktopService, transport),
    signal: createClient(SignalService, transport),
  };
}

/** Creates a lightweight CaptureService-only client for the browser extension. */
export function createExtensionCaptureClient(
  options: TransportOptions,
): Client<typeof CaptureService> {
  return createClient(CaptureService, getOrCreateTransport(options));
}
