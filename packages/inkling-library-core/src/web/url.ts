import ipaddr from "ipaddr.js";
import { UrlIngestionError } from "./errors.ts";

const MAX_URL_LENGTH = 8_192;
const SCHEME_RE = /^[a-zA-Z][a-zA-Z0-9+.-]*:/u;
const CONTROL_CHAR_RE = /[\u0000-\u001f\u007f]/u;
const PROTOCOL_RELATIVE_RE = /^(?:\/\/|\\\\|\/\\|\\\/)/u;
const UNSAFE_SCHEME_RE = /^(?:javascript|data|vbscript|file):/iu;
const STRIP_WS_CTRL_RE = /[\u0000-\u0020\u007f]+/gu;

/**
 * Returns true when a raw URL string uses protocol-relative syntax (`//`, `\\`, `/\`),
 * ASCII control characters, or dangerous URI schemes (`javascript:`, `data:`, `vbscript:`, `file:`).
 */
export function hasUnsafeUrlInput(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  if (CONTROL_CHAR_RE.test(trimmed) || PROTOCOL_RELATIVE_RE.test(trimmed)) return true;
  const compact = trimmed.replace(STRIP_WS_CTRL_RE, "");
  return PROTOCOL_RELATIVE_RE.test(compact) || UNSAFE_SCHEME_RE.test(compact);
}
const BARE_HOST_RE =
  /^(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}\.?(:\d+)?(?:\/[^\s]*)?$/u;
const TRAILING_DOTS_RE = /\.+$/u;
const TRAILING_DOTS_COLON_RE = /\.+:/u;
const TRAILING_SLASHES_RE = /\/+$/u;
const WHITESPACE_RUN_RE = /\s+/g;

export interface HttpUrlOptions {
  allowPrivateNetwork?: boolean;
}

// ipaddr.js calls deprecated IPv4-compatible addresses (::127.0.0.1) unicast.
const IPV4_COMPATIBLE = ipaddr.IPv6.parseCIDR("::/96");

// Only unicast is public: private, loopback, link-local, CGNAT, multicast,
// documentation and other reserved ranges all have a range name of their own.
export function isPublicIpAddress(value: string) {
  if (!ipaddr.isValid(value)) return false;
  let address = ipaddr.parse(value);
  if (address instanceof ipaddr.IPv6) {
    if (address.isIPv4MappedAddress()) address = address.toIPv4Address();
    else if (address.match(IPV4_COMPATIBLE)) return false;
  }
  return address.range() === "unicast";
}

// Text alone cannot tell where a name resolves; a process that can resolve
// names checks the addresses too (public-host.ts). A single-label name such as
// `router` only resolves on the user's own network, so it is refused here.
function stripTrailingDots(hostname: string): string {
  let start = 0;
  let end = hostname.length;
  if (start < end && hostname.charCodeAt(start) === 0x5b) start++;
  if (end > start && hostname.charCodeAt(end - 1) === 0x5d) end--;
  while (end > start && hostname.charCodeAt(end - 1) === 0x2e) end--;
  const slice = start === 0 && end === hostname.length ? hostname : hostname.slice(start, end);
  return slice.toLowerCase();
}

function isValidCleanedHostname(cleaned: string): boolean {
  return cleaned.length > 0 && cleaned.charCodeAt(0) !== 0x2e && !cleaned.includes("..");
}

function hasValidHostname(hostname: string): boolean {
  return isValidCleanedHostname(stripTrailingDots(hostname));
}

function isPrivateCleanedHostname(value: string): boolean {
  if (!value) return true;
  if (ipaddr.isValid(value)) return !isPublicIpAddress(value);
  return (
    !value.includes(".") ||
    value.endsWith(".localhost") ||
    value.endsWith(".local") ||
    value.endsWith(".internal")
  );
}

// A bare host such as `example.com/path` is saved as https; anything with a
// scheme or without a dotted host is left for the URL parser to judge.
function withHttpsScheme(value: string) {
  const trimmed = value.trim();
  return SCHEME_RE.test(trimmed) || !BARE_HOST_RE.test(trimmed) ? trimmed : `https://${trimmed}`;
}

export function parseHttpUrl(input: string, options: HttpUrlOptions = {}): URL {
  const trimmed = input.trim();
  if (hasUnsafeUrlInput(trimmed)) {
    throw new UrlIngestionError(
      "invalid-url",
      "Unsafe or protocol-relative URLs are not allowed.",
      {
        url: input,
      },
    );
  }
  const value = withHttpsScheme(trimmed);

  if (value.length === 0 || value.length > MAX_URL_LENGTH) {
    throw new UrlIngestionError("invalid-url", "The URL is empty or too long.", { url: input });
  }

  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch (cause) {
    throw new UrlIngestionError("invalid-url", "The URL could not be parsed.", {
      cause,
      url: input,
    });
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new UrlIngestionError("invalid-url", "Only HTTP and HTTPS URLs can be saved.", {
      url: input,
    });
  }

  const cleanedHost = stripTrailingDots(parsed.hostname);
  if (parsed.username || parsed.password || !isValidCleanedHostname(cleanedHost)) {
    throw new UrlIngestionError(
      "invalid-url",
      "The URL contains unsupported credentials or a missing host.",
      {
        url: input,
      },
    );
  }

  if (!options.allowPrivateNetwork && isPrivateCleanedHostname(cleanedHost)) {
    throw new UrlIngestionError("invalid-url", "Private network URLs are not supported.", {
      url: input,
    });
  }

  return parsed;
}

export function tryParseHttpUrl(input: string, options?: HttpUrlOptions) {
  try {
    return parseHttpUrl(input, options);
  } catch {
    return null;
  }
}

/**
 * The URL as inkling saves it, or null unless it is http(s), has no credentials
 * and names a public host. Any web page can open an `inkling://` link, so a link
 * must not make inkling fetch a device on the user's network. Unlike the Add
 * page, a link from outside must spell out its scheme.
 */
export const publicWebUrl = (value: string) =>
  URL.canParse(value.trim()) ? (tryParseHttpUrl(value)?.toString() ?? null) : null;

export function safePublicImageUrl(value: unknown) {
  return typeof value === "string" ? tryParseHttpUrl(value)?.toString() : undefined;
}

export function normalizeHttpUrl(
  value: string | null | undefined,
  baseUrl?: string,
): string | null {
  const candidate = value?.trim();
  if (
    !candidate ||
    candidate.length > MAX_URL_LENGTH ||
    candidate.startsWith("#") ||
    hasUnsafeUrlInput(candidate)
  ) {
    return null;
  }
  if (baseUrl !== undefined && hasUnsafeUrlInput(baseUrl)) {
    return null;
  }

  let parsed: URL;
  try {
    parsed = baseUrl ? new URL(candidate, baseUrl) : new URL(candidate);
  } catch {
    return null;
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return null;
  }

  if (parsed.username || parsed.password || !hasValidHostname(parsed.hostname)) {
    return null;
  }

  parsed.hash = "";
  return parsed.toString();
}

// Query parameters that only say where a click came from, never which page it is.
const TRACKING_PARAMS = new Set([
  "fbclid",
  "gclid",
  "dclid",
  "gbraid",
  "wbraid",
  "msclkid",
  "mc_cid",
  "mc_eid",
  "igshid",
  "yclid",
  "twclid",
  "ttclid",
  "_ga",
  "_gl",
]);

/** Builds a canonical deduplication key from an already-validated HTTP(S) `URL`. */
export function urlKeyFromParsed(url: URL): string {
  let query = "";
  if (url.search.length > 1) {
    const params: Array<[string, string]> = [];
    for (const [name, val] of url.searchParams) {
      const lower = name.toLowerCase();
      if (!lower.startsWith("utm_") && !TRACKING_PARAMS.has(lower)) {
        params.push([name, val]);
      }
    }
    if (params.length > 0) {
      if (params.length > 1) {
        params.sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0));
      }
      query = new URLSearchParams(params).toString();
    }
  }
  const rawHost = url.host;
  const host = rawHost.includes(".")
    ? rawHost.replace(TRAILING_DOTS_RE, "").replace(TRAILING_DOTS_COLON_RE, ":")
    : rawHost;
  const path = url.pathname.length > 1 ? url.pathname.replace(TRAILING_SLASHES_RE, "") : "";
  return query ? `${host}${path}?${query}` : `${host}${path}`;
}

/**
 * The key two captures of the same page share: scheme, host case, default port, trailing
 * slash, fragment, parameter order and tracking parameters do not tell pages apart.
 */
export function urlKey(value: string) {
  const trimmed = value.trim();
  if (!trimmed || hasUnsafeUrlInput(trimmed)) return null;
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return null;
  }
  if ((url.protocol !== "http:" && url.protocol !== "https:") || !hasValidHostname(url.hostname)) {
    return null;
  }
  return urlKeyFromParsed(url);
}

export function isWebUrl(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > MAX_URL_LENGTH || hasUnsafeUrlInput(trimmed)) return false;
  try {
    const { protocol, hostname, username, password } = new URL(trimmed);
    return (
      (protocol === "http:" || protocol === "https:") &&
      !username &&
      !password &&
      hasValidHostname(hostname)
    );
  } catch {
    return false;
  }
}

export function normalizePublishedDate(value: string | null | undefined): string | null {
  const candidate = value?.trim();
  if (!candidate) {
    return null;
  }

  const timestamp = Date.parse(candidate);
  return Number.isNaN(timestamp) ? null : new Date(timestamp).toISOString();
}

export function normalizeText(value: string | null | undefined): string {
  return value?.replace(WHITESPACE_RUN_RE, " ").trim() ?? "";
}

export function uniqueStrings(values: Iterable<string>): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const value of values) {
    if (value && !seen.has(value)) {
      seen.add(value);
      out.push(value);
    }
  }
  return out;
}
