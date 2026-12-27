// Builds and deploys the hosted web app: `bun tools/ci/web-app-deploy.ts stable|nightly`.
// Each channel is its own Vercel project, chosen by VERCEL_PROJECT_ID, serving static files.
import { clerkFrontendApi } from "inkling-library-core/signal";
import { deploy, promote } from "./site-deploy.ts";
import { env } from "./github.ts";

const domains = { stable: "app.getinkling.dev", nightly: "nightly.getinkling.dev" } as const;
const output = "dist/hosted";

function hostedContentSecurityPolicy(clerkHost: string): string {
  const clerkOrigin = `https://${clerkHost}`;
  return [
    "default-src 'self'",
    `script-src 'self' 'wasm-unsafe-eval' ${clerkOrigin} https://challenges.cloudflare.com`,
    "style-src 'self' 'unsafe-inline'",
    `img-src 'self' data: blob: ${clerkOrigin} https://img.clerk.com`,
    "media-src 'self' blob:",
    "font-src 'self' data:",
    `connect-src 'self' blob: wss: https: ${clerkOrigin}`,
    `frame-src ${clerkOrigin} https://challenges.cloudflare.com`,
    "worker-src 'self' blob:",
    "object-src 'none'",
    "base-uri 'self'",
  ].join("; ");
}

/** Vercel's config for the built app: its CSP, and a service worker that never goes stale. */
export function vercelConfig(clerkPublishableKey: string) {
  const clerkHost = clerkFrontendApi(clerkPublishableKey);
  if (!clerkHost) throw new Error("VITE_CLERK_PUBLISHABLE_KEY is not a Clerk publishable key.");
  return {
    headers: [
      {
        source: "/(.*)",
        headers: [
          { key: "Content-Security-Policy", value: hostedContentSecurityPolicy(clerkHost) },
          { key: "Referrer-Policy", value: "no-referrer" },
          { key: "X-Content-Type-Options", value: "nosniff" },
        ],
      },
      { source: "/sw.js", headers: [{ key: "Cache-Control", value: "no-cache" }] },
      {
        source: "/assets/(.*)",
        headers: [{ key: "Cache-Control", value: "public, max-age=31536000, immutable" }],
      },
    ],
  };
}

if (import.meta.main) {
  const channel = process.argv[2];
  if (channel !== "stable" && channel !== "nightly") {
    console.error("usage: bun tools/ci/web-app-deploy.ts stable|nightly");
    process.exit(64);
  }
  const key = env("VITE_CLERK_PUBLISHABLE_KEY");
  const build = Bun.spawn(
    ["bunx", "vite", "build", "--config", "apps/renderer/vite.config.ts", "--mode", "hosted"],
    { stdout: "inherit", stderr: "inherit" },
  );
  if ((await build.exited) !== 0) throw new Error("The hosted build failed.");
  await Bun.write(`${output}/vercel.json`, JSON.stringify(vercelConfig(key), null, 2));
  await promote(await deploy(true, env("GITHUB_SHA"), output), domains[channel]);
}
