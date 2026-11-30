import { createRemoteJWKSet, jwtVerify } from "jose";

/** The Frontend API host a Clerk publishable key names: `pk_<env>_` then base64 of `host$`. */
export function clerkFrontendApi(publishableKey: string) {
  const match = /^pk_(?:test|live)_([A-Za-z0-9+/=_-]+)$/u.exec(publishableKey);
  if (!match) return null;
  try {
    const decoded = atob(match[1].replaceAll("-", "+").replaceAll("_", "/"));
    return decoded.endsWith("$") && /^[\w.-]+$/u.test(decoded.slice(0, -1))
      ? decoded.slice(0, -1)
      : null;
  } catch {
    return null;
  }
}

export type Verifier = (token: string | null) => Promise<string | null>;

/**
 * Checks a Clerk session token and returns its user id. Clerk signs with keys from
 * the instance's JWKS, and `azp` names the origin the browser signed in on.
 */
export function clerkVerifier(publishableKey: string, origins: readonly string[]): Verifier {
  const host = clerkFrontendApi(publishableKey);
  if (!host) throw new Error("CLERK_PUBLISHABLE_KEY is not a Clerk publishable key.");
  const issuer = `https://${host}`;
  const keys = createRemoteJWKSet(new URL(`${issuer}/.well-known/jwks.json`));
  return async (token) => {
    if (!token) return null;
    try {
      const { payload } = await jwtVerify(token, keys, { issuer, clockTolerance: 5 });
      if (origins.length > 0 && !origins.includes(String(payload.azp))) return null;
      return typeof payload.sub === "string" ? payload.sub : null;
    } catch {
      return null;
    }
  };
}

/** The settings a signaling host reads from its environment. Unset means open to anyone. */
export type SignalConfig = {
  CLERK_PUBLISHABLE_KEY?: string;
  /** Comma-separated origins allowed to open browser sockets, such as the hosted app. */
  ALLOWED_ORIGINS?: string;
  TURN_KEY_ID?: string;
  TURN_KEY_API_TOKEN?: string;
};

export const originsOf = (config: SignalConfig) =>
  (config.ALLOWED_ORIGINS ?? "")
    .split(",")
    .map((origin) => origin.trim())
    .filter(Boolean);
