import { describe, expect, test } from "bun:test";
import worker from "./worker.ts";

const fakeEnv = {
  ASSETS: {
    async fetch(request: Request) {
      const path = new URL(request.url).pathname;
      if (path === "/missing") {
        return new Response("<!doctype html><html><body>404</body></html>", {
          status: 404,
          headers: { "Content-Type": "text/html; charset=utf-8" },
        });
      }
      return new Response("ok", {
        status: 200,
        headers: { "Content-Type": "text/plain; charset=utf-8" },
      });
    },
  },
};

describe("inkling-site Cloudflare Worker", () => {
  test("redirects www.getinkling.dev to apex preserving path and query", async () => {
    const resp = await worker.fetch(
      new Request("https://www.getinkling.dev/download?channel=beta"),
      fakeEnv,
    );
    expect(resp.status).toBe(301);
    expect(resp.headers.get("Location")).toBe("https://getinkling.dev/download?channel=beta");
    expect(resp.headers.get("Strict-Transport-Security")).toContain("max-age=63072000");
    expect(resp.headers.get("X-Frame-Options")).toBe("DENY");
  });

  test("serves all permanent redirects with security headers", async () => {
    const cases: Array<[string, string]> = [
      ["/features", "/"],
      ["/privacy", "/legal/privacy"],
      ["/credits", "/legal/open-source"],
      ["/waitlist", "/cloud"],
      ["/media/stories/credits.html", "/legal/open-source"],
      ["/media/stories/credits", "/legal/open-source"],
    ];
    for (const [src, dst] of cases) {
      const resp = await worker.fetch(new Request(`https://getinkling.dev${src}`), fakeEnv);
      expect(resp.status).toBe(308);
      expect(resp.headers.get("Location")).toBe(dst);
      expect(resp.headers.get("X-Content-Type-Options")).toBe("nosniff");
    }
  });

  test("applies immutable cache headers strictly to 8-char hashed assets", async () => {
    const hashed = await worker.fetch(
      new Request("https://getinkling.dev/assets/app-Ab12Cd34.js"),
      fakeEnv,
    );
    expect(hashed.status).toBe(200);
    expect(hashed.headers.get("Cache-Control")).toBe("public, max-age=31536000, immutable");

    const demoHashed = await worker.fetch(
      new Request("https://getinkling.dev/demo/assets/rune-Xy90_-12.wasm"),
      fakeEnv,
    );
    expect(demoHashed.headers.get("Cache-Control")).toBe("public, max-age=31536000, immutable");

    const page = await worker.fetch(new Request("https://getinkling.dev/download"), fakeEnv);
    expect(page.headers.get("Cache-Control")).toBeNull();
    expect(page.headers.get("Referrer-Policy")).toBe("strict-origin-when-cross-origin");
    expect(page.headers.get("X-Robots-Tag")).toBeNull();
  });

  test("stamps X-Robots-Tag noindex on *.workers.dev preview deployments", async () => {
    const preview = await worker.fetch(
      new Request("https://inkling-site-pr-1634.d5c.workers.dev/"),
      fakeEnv,
    );
    expect(preview.status).toBe(200);
    expect(preview.headers.get("X-Robots-Tag")).toBe("noindex, nofollow");
  });
});
