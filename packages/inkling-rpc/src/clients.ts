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

/** Strips surrounding whitespace and trailing slashes to prevent double-slash RPC paths. */
export function normalizeBaseUrl(baseUrl: string): string {
  return baseUrl.trim().replace(/\/+$/u, "");
}

function normalizeTokenOption(
  token: TransportOptions["token"],
): TransportOptions["token"] {
  if (typeof token === "function") {
    return () => normalizeAuthToken(token());
  }
  return normalizeAuthToken(token);
}

function withNormalizedOptions(options: TransportOptions): TransportOptions {
  return {
    ...options,
    baseUrl: normalizeBaseUrl(options.baseUrl),
    token: normalizeTokenOption(options.token),
  };
}

/** Creates typed Connect-RPC clients for every `dev.getinkling.v1.*` service. */
export function createInklingClients(transportOrOptions: Transport | TransportOptions): InklingClients {
  const transport =
    "baseUrl" in transportOrOptions
      ? createInklingTransport(withNormalizedOptions(transportOrOptions))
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
  return createClient(CaptureService, createInklingTransport(withNormalizedOptions(options)));
}
