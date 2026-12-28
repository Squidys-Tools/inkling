export const captureCompanionPort = 41929;
export const captureReceiverPorts = [41930, 41931, 41932, 41933, 41934] as const;

export const TOKEN_KEY = "inkling.token";
export const PORT_KEY = "inkling.port";

// Pure ASCII alphanumeric (no Unicode case folding) so Bearer headers stay valid HTTP ByteStrings.
const PAIRING_TOKEN_RE = /^[A-Za-z0-9]{32,128}$/u;

export const receiverUrl = (port: number) => `http://127.0.0.1:${port}`;

/** The app's ports, the one that last answered first. A stored port outside the list is ignored. */
export function portsToTry(lastPort: unknown) {
  const known = captureReceiverPorts.find((port) => port === lastPort);
  return known === undefined
    ? captureReceiverPorts
    : [known, ...captureReceiverPorts.filter((port) => port !== known)];
}

/** Delivery prefers the always-on companion, then the app's own receiver in its usual order. */
export function deliveryPortsToTry(lastPort: unknown) {
  return [captureCompanionPort, ...portsToTry(lastPort)];
}

export function isPairingToken(value: unknown): value is string {
  return typeof value === "string" && PAIRING_TOKEN_RE.test(value);
}

/** Returns the validated bearer token or `null` when the format is invalid. */
export function validatePairingToken(value: unknown): string | null {
  return isPairingToken(value) ? value : null;
}
