export const captureCompanionPort = 41929;
export const captureReceiverPorts = [41930, 41931, 41932, 41933, 41934] as const;

export const TOKEN_KEY = "inkling.token";
export const PORT_KEY = "inkling.port";

// Pure ASCII alphanumeric (no Unicode case folding) so Bearer headers stay valid HTTP ByteStrings.
const PAIRING_TOKEN_RE = /^[A-Za-z0-9]{32,128}$/u;

const RECEIVER_URL_CACHE = new Map<number, string>([
  [captureCompanionPort, `http://127.0.0.1:${captureCompanionPort}`],
]);
const PORTS_TO_TRY_CACHE = new Map<number, readonly number[]>();
const DELIVERY_PORTS_CACHE = new Map<number, readonly number[]>();
const DEFAULT_DELIVERY_PORTS: readonly number[] = [captureCompanionPort, ...captureReceiverPorts];

for (const port of captureReceiverPorts) {
  RECEIVER_URL_CACHE.set(port, `http://127.0.0.1:${port}`);
  const ordered = [port, ...captureReceiverPorts.filter((candidate) => candidate !== port)];
  PORTS_TO_TRY_CACHE.set(port, ordered);
  DELIVERY_PORTS_CACHE.set(port, [captureCompanionPort, ...ordered]);
}

export const receiverUrl = (port: number): string => {
  const cached = RECEIVER_URL_CACHE.get(port);
  if (cached !== undefined) return cached;
  const resolved = `http://127.0.0.1:${port}`;
  RECEIVER_URL_CACHE.set(port, resolved);
  return resolved;
};

/** The app's ports, the one that last answered first. A stored port outside the list is ignored. */
export function portsToTry(lastPort: unknown): readonly number[] {
  if (typeof lastPort === "number") {
    const cached = PORTS_TO_TRY_CACHE.get(lastPort);
    if (cached !== undefined) return cached;
  }
  return captureReceiverPorts;
}

/** Delivery prefers the always-on companion, then the app's own receiver in its usual order. */
export function deliveryPortsToTry(lastPort: unknown): readonly number[] {
  if (typeof lastPort === "number") {
    const cached = DELIVERY_PORTS_CACHE.get(lastPort);
    if (cached !== undefined) return cached;
  }
  return DEFAULT_DELIVERY_PORTS;
}

export function isPairingToken(value: unknown): value is string {
  return typeof value === "string" && PAIRING_TOKEN_RE.test(value);
}

/** Returns the validated bearer token or `null` when the format is invalid. */
export function validatePairingToken(value: unknown): string | null {
  return isPairingToken(value) ? value : null;
}
