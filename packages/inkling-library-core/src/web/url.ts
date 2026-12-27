import ipaddr from "ipaddr.js";
import { UrlIngestionError } from "./errors.ts";

const MAX_URL_LENGTH = 8_192;
const SCHEME_RE = /^[a-zA-Z][a-zA-Z0-9+.-]*:/u;
const BARE_HOST_RE =
  /^(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}\.?(:\d+)?(?:\/[^\s]*)?$/u;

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
  return hostname.toLowerCase().replace(/^\[/u, "").replace(/\]$/u, "").replace(/\.+$/u, "");
}

function hasValidHostname(hostname: string): boolean {
  const cleaned = stripTrailingDots(hostname);
  return cleaned.length > 0 && !cleaned.startsWith(".") && !cleaned.includes("..");
}

function isPrivateNetworkHostname(hostname: string): boolean {
  const value = stripTrailingDots(hostname);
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
  const value = withHttpsScheme(input);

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

  if (parsed.username || parsed.password || !hasValidHostname(parsed.hostname)) {
    throw new UrlIngestionError(
      "invalid-url",
      "The URL contains unsupported credentials or a missing host.",
      {
        url: input,
      },
    );
  }

  if (!options.allowPrivateNetwork && isPrivateNetworkHostname(parsed.hostname)) {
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
  if (!candidate || candidate.startsWith("#")) {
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

/**
 * The key two captures of the same page share: scheme, host case, default port, trailing
 * slash, fragment, parameter order and tracking parameters do not tell pages apart.
 */
export function urlKey(value: string) {
  let url: URL;
  try {
    url = new URL(value.trim());
  } catch {
    return null;
  }
  if ((url.protocol !== "http:" && url.protocol !== "https:") || !hasValidHostname(url.hostname)) {
    return null;
  }
  const params = [...url.searchParams].filter(
    ([name]) => !name.toLowerCase().startsWith("utm_") && !TRACKING_PARAMS.has(name.toLowerCase()),
  );
  params.sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0));
  const query = new URLSearchParams(params).toString();
  const host = url.host.replace(/\.+$/u, "").replace(/\.+:/u, ":");
  const path = url.pathname.length > 1 ? url.pathname.replace(/\/+$/u, "") : "";
  return `${host}${path}${query ? `?${query}` : ""}`;
}

export function isWebUrl(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  try {
    const { protocol, hostname } = new URL(trimmed);
    return (protocol === "http:" || protocol === "https:") && hasValidHostname(hostname);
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
  return value?.replace(/\s+/g, " ").trim() ?? "";
}

export function uniqueStrings(values: Iterable<string>): string[] {
  return [...new Set([...values].filter(Boolean))];
}
