interface AssetsBinding {
  fetch(request: Request): Promise<Response>;
}

interface Env {
  readonly ASSETS: AssetsBinding;
}

const PERMANENT_REDIRECTS: Readonly<Record<string, string>> = {
  "/features": "/",
  "/privacy": "/legal/privacy",
  "/credits": "/legal/open-source",
  "/waitlist": "/cloud",
  "/media/stories/credits.html": "/legal/open-source",
  "/media/stories/credits": "/legal/open-source",
};

const IMMUTABLE_ASSET_RE = /^\/(?:demo\/)?assets\/[^/]+-[A-Za-z0-9_-]{8}\.[a-z0-9]+$/;

function applySecurityHeaders(headers: Headers, isPreview: boolean): void {
  headers.set("Strict-Transport-Security", "max-age=63072000; includeSubDomains; preload");
  headers.set("X-Content-Type-Options", "nosniff");
  headers.set("X-Frame-Options", "DENY");
  headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
  headers.set("Cross-Origin-Opener-Policy", "same-origin");
  headers.set("Permissions-Policy", "camera=(), microphone=(), geolocation=()");
  if (isPreview) {
    headers.set("X-Robots-Tag", "noindex, nofollow");
  }
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const host = url.hostname.toLowerCase();
    const isPreview = host !== "getinkling.dev" && host !== "www.getinkling.dev";

    if (host === "www.getinkling.dev") {
      const target = `https://getinkling.dev${url.pathname}${url.search}`;
      const headers = new Headers({
        Location: target,
        "Cache-Control": "public, max-age=3600",
      });
      applySecurityHeaders(headers, false);
      return new Response(null, { status: 301, headers });
    }

    const redirectTo = PERMANENT_REDIRECTS[url.pathname];
    if (redirectTo !== undefined) {
      const headers = new Headers({
        Location: `${redirectTo}${url.search}`,
        "Cache-Control": "public, max-age=3600",
      });
      applySecurityHeaders(headers, isPreview);
      return new Response(null, { status: 308, headers });
    }

    const assetResp = await env.ASSETS.fetch(request);
    const headers = new Headers(assetResp.headers);
    applySecurityHeaders(headers, isPreview);

    if (IMMUTABLE_ASSET_RE.test(url.pathname)) {
      headers.set("Cache-Control", "public, max-age=31536000, immutable");
    }

    return new Response(assetResp.body, {
      status: assetResp.status,
      statusText: assetResp.statusText,
      headers,
    });
  },
};
