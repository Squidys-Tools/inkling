import { FRAME_ORIGINS } from "@inkling/ingestion/frame-origins";

const policy = ({ scripts, connections, frames }: Record<string, string>) =>
  [
    "default-src 'self'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
    "object-src 'none'",
    `script-src 'self'${scripts}`,
    // StyleX injects no runtime styles in production; inline style attributes
    // still carry per-card values such as aspect ratios.
    "style-src 'self' 'unsafe-inline'",
    "font-src 'self' data:",
    "img-src 'self' data: blob: https:",
    "media-src 'self' data: blob: https:",
    `connect-src 'self' https:${connections}`,
    "worker-src 'self' blob:",
    `frame-src ${Object.values(FRAME_ORIGINS).join(" ")}${frames}`,
  ].join("; ");

// X posts render in X's own sandboxed frame, so no third-party script runs here. `https:` does
// not cover `wss:`: remote access's page needs it for signaling, and loopback `ws:` for development.
export const contentSecurityPolicy = policy({
  scripts: "",
  connections: " wss: ws://127.0.0.1:* ws://localhost:*",
  frames: "",
});

/**
 * The hosted web app's policy: Clerk's sign-in script from the instance's own Frontend
 * API, its bot and fraud checks from Cloudflare and Clerk, and signaling over `wss:`.
 */
export const hostedContentSecurityPolicy = (clerkHost: string) =>
  policy({
    scripts: ` https://${clerkHost} https://challenges.cloudflare.com https://*.protect.clerk.com`,
    connections: " wss:",
    frames: " https://challenges.cloudflare.com https://*.protect.clerk.com",
  });
