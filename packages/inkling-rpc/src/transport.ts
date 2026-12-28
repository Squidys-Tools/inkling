import type { Interceptor, Transport } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";

const TRAILING_SLASHES_RE = /\/+$/u;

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
  if (token === undefined) return undefined;
  const trimmed = token.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

/** Creates an interceptor that injects Authorization and client-scope headers. */
export function createAuthInterceptor(
  options: Pick<TransportOptions, "token" | "desktopClient">,
): Interceptor {
  const desktopClient = Boolean(options.desktopClient);
  if (typeof options.token === "function") {
    const tokenGetter = options.token;
    let cachedRaw: string | undefined;
    let cachedHeader: string | undefined;
    return (next) => (req) => {
      const rawToken = tokenGetter();
      if (rawToken !== cachedRaw) {
        cachedRaw = rawToken;
        const normalized = normalizeAuthToken(rawToken);
        cachedHeader = normalized ? `Bearer ${normalized}` : undefined;
      }
      if (cachedHeader) {
        req.header.set("Authorization", cachedHeader);
      }
      if (desktopClient) {
        req.header.set("X-Inkling-Client", "desktop");
      }
      return next(req);
    };
  }

  const staticToken = normalizeAuthToken(options.token);
  const staticAuthHeader = staticToken ? `Bearer ${staticToken}` : undefined;
  if (!staticAuthHeader && !desktopClient) {
    return (next) => next;
  }

  return (next) => (req) => {
    if (staticAuthHeader) {
      req.header.set("Authorization", staticAuthHeader);
    }
    if (desktopClient) {
      req.header.set("X-Inkling-Client", "desktop");
    }
    return next(req);
  };
}

/** Creates a Connect-Web transport targeting `dev.getinkling.v1.*`. */
export function createInklingTransport(options: TransportOptions): Transport {
  const hasAuthOrScope =
    typeof options.token === "function" ||
    normalizeAuthToken(options.token) !== undefined ||
    Boolean(options.desktopClient);

  return createConnectTransport({
    baseUrl: options.baseUrl.trim().replace(TRAILING_SLASHES_RE, ""),
    useBinaryFormat: options.useBinaryFormat ?? true,
    fetch: options.fetch,
    interceptors: hasAuthOrScope ? [createAuthInterceptor(options)] : undefined,
  });
}
