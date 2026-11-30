const encoder = new TextEncoder();

function base64url(bytes: ArrayBuffer) {
  let binary = "";
  for (const byte of new Uint8Array(bytes)) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/u, "");
}

function fromBase64url(text: string) {
  try {
    const binary = atob(text.replaceAll("-", "+").replaceAll("_", "/"));
    return Uint8Array.from(binary, (char) => char.charCodeAt(0));
  } catch {
    return null;
  }
}

/** The signaling room for a pairing key: its hash, so the server never sees the key. */
export async function roomFor(key: string) {
  return base64url(await crypto.subtle.digest("SHA-256", encoder.encode(`inkling-room\0${key}`)));
}

/**
 * The DTLS certificate fingerprint an SDP announces, as `sha-256 AB:CD:…`, or null
 * unless every fingerprint line in it agrees: one section's line can override another's.
 */
export function fingerprintOf(sdp: string | undefined) {
  const found = new Set(
    [...(sdp ?? "").matchAll(/^a=fingerprint:(\S+) ([0-9A-Fa-f:]+)\s*$/gmu)].map(
      (match) => `${match[1].toLowerCase()} ${match[2].toUpperCase()}`,
    ),
  );
  const [only] = found;
  return found.size === 1 && only ? only : null;
}

export type PeerRole = "library" | "browser";

const proofKey = (key: string) =>
  crypto.subtle.importKey("raw", encoder.encode(key), { name: "HMAC", hash: "SHA-256" }, false, [
    "sign",
    "verify",
  ]);

const proofMessage = (role: PeerRole, own: string, other: string) =>
  encoder.encode(`inkling-peer\0${role}\0${own}\0${other}`);

/**
 * Proves to the other end that this one holds the pairing key, bound to both ends'
 * DTLS fingerprints as this end sees them. A signaling server that put itself in the
 * middle sees different fingerprints on each side, so its relayed proof fails.
 */
export async function proveKey(key: string, role: PeerRole, own: string, other: string) {
  return base64url(
    await crypto.subtle.sign("HMAC", await proofKey(key), proofMessage(role, own, other)),
  );
}

/** Checks the other end's proof: it signed its own fingerprint and the one it sees for us. */
export async function checkProof(
  key: string,
  role: PeerRole,
  proof: string,
  theirs: string,
  ours: string,
) {
  const signature = fromBase64url(proof);
  if (!signature) return false;
  return crypto.subtle.verify(
    "HMAC",
    await proofKey(key),
    signature,
    proofMessage(role, theirs, ours),
  );
}
