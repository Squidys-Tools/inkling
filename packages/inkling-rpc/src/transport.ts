import type { Interceptor, Transport } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";

export interface TransportOptions {
  /** Base HTTP(S) URL of the Inkling Rust backend (e.g. `http://127.0.0.1:41930`). */
  baseUrl: string;
  /** Optional pairing/session bearer token attached to every RPC request. */
  token?: string | (() => string | undefined);
  /** Marks local desktop callers so desktop-only procedures are permitted. */
  desktopClient?: boolean;
  /** Optional custom fetch implementation (e.g. Tauri/Extension/test fetch). */
  fetch?: typeof globalThis.fetch;
  /** Use binary Protobuf on the wire (default true; JSON available for debugging). */
  useBinaryFormat?: boolean;
}

/** Trims bearer tokens and treats empty or whitespace-only tokens as absent. */
export function normalizeAuthToken(token: string | undefined): string | undefined {
  const trimmed = token?.trim();
  return trimmed ? trimmed : undefined;
}

/** Creates an interceptor that injects Authorization and client-scope headers. */
export function createAuthInterceptor(options: Pick<TransportOptions, "token" | "desktopClient">): Interceptor {
  return (next) => async (req) => {
    const rawToken = typeof options.token === "function" ? options.token() : options.token;
    const token = normalizeAuthToken(rawToken);
    if (token) {
      req.header.set("Authorization", `Bearer ${token}`);
    }
    if (options.desktopClient) {
      req.header.set("X-Inkling-Client", "desktop");
    }
    return next(req);
  };
}

/** Creates a Connect-Web transport targeting `dev.getinkling.v1.*`. */
export function createInklingTransport(options: TransportOptions): Transport {
  return createConnectTransport({
    baseUrl: options.baseUrl.trim().replace(/\/+$/u, ""),
    useBinaryFormat: options.useBinaryFormat ?? true,
    fetch: options.fetch,
    interceptors: [createAuthInterceptor(options)],
  });
}
