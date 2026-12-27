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

/** Creates an interceptor that injects Authorization and client-scope headers. */
export function createAuthInterceptor(options: Pick<TransportOptions, "token" | "desktopClient">): Interceptor {
  return (next) => async (req) => {
    const token = typeof options.token === "function" ? options.token() : options.token;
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
    baseUrl: options.baseUrl.replace(/\/+$/, ""),
    useBinaryFormat: options.useBinaryFormat ?? true,
    fetch: options.fetch,
    interceptors: [createAuthInterceptor(options)],
  });
}
