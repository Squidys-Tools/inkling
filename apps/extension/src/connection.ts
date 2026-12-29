import { captureReceiverPorts } from "inkling-library-core/capture";

export { captureReceiverPorts };

export const TOKEN_KEY = "inkling.token";
export const PORT_KEY = "inkling.port";

// Pure ASCII alphanumeric (no Unicode case folding) so Bearer headers stay valid HTTP ByteStrings.
const PAIRING_TOKEN_RE = /^[A-Za-z0-9]{32,128}$/u;

const LOOPBACK_HOSTS = new Set(["127.0.0.1", "localhost", "::1", "[::1]"]);
const CONTROL_CHARS_RE = /[\u0000-\u001f\u007f]/u;

/**
 * Returns true only when `rawUrl` targets an `https://` endpoint or a loopback
 * `http://` endpoint (`127.0.0.1`, `localhost`, `[::1]`) with no embedded credentials.
 */
export function isAllowedServerEndpointUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed || CONTROL_CHARS_RE.test(trimmed)) return false;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return false;
  }
  if (parsed.username || parsed.password || !parsed.hostname) return false;
  if (parsed.protocol === "https:") return true;
  if (parsed.protocol === "http:") {
    return LOOPBACK_HOSTS.has(parsed.hostname.toLowerCase());
  }
  return false;
}

/** Validates and normalizes an extension server endpoint URL (loopback HTTP or HTTPS only). */
export function validateServerEndpointUrl(rawUrl: string): string {
  if (!isAllowedServerEndpointUrl(rawUrl)) {
    throw new Error("Extension endpoint URL must be HTTPS or loopback HTTP");
  }
  return rawUrl.trim().replace(/\/+$/u, "");
}

export const receiverUrl = (port: number): string => {
  if (!Number.isInteger(port) || port < 1 || port > 65_535) {
    throw new RangeError(`Invalid receiver port: ${port}`);
  }
  return `http://127.0.0.1:${port}`;
};

/** The app's ports, the one that last answered first. A stored port outside the list is ignored. */
export function portsToTry(lastPort: unknown): readonly number[] {
  if (typeof lastPort !== "number" || !captureReceiverPorts.includes(lastPort))
    return captureReceiverPorts;
  return [lastPort, ...captureReceiverPorts.filter((port) => port !== lastPort)];
}

export function isPairingToken(value: unknown): value is string {
  return typeof value === "string" && PAIRING_TOKEN_RE.test(value);
}

/** Returns the validated bearer token or `null` when the format is invalid. */
export function validatePairingToken(value: unknown): string | null {
  return isPairingToken(value) ? value : null;
}
