import { describe, expect, test } from "bun:test";
import {
  buildCaptureDeepLink,
  findReceiver,
  postPayloadViaConnectRpc,
} from "./transport.ts";

describe("inkling-extension Connect-RPC transport", () => {
  test("builds inkling://capture deep-link fallback", () => {
    const link = buildCaptureDeepLink({
      kind: "quote",
      url: "https://rust-lang.org",
      selection: "Fearless concurrency",
      attribution: "Rust",
    });
    expect(link).toContain("inkling://capture?");
    expect(link).toContain("selection=Fearless+concurrency");
    expect(link).toContain("via=extension");
  });

  test("posts page capture natively to dev.getinkling.v1.CaptureService/CapturePage", async () => {
    const seen = { url: "", auth: "" };
    const mockFetch: typeof globalThis.fetch = (async (input, init) => {
      seen.url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      seen.auth = new Headers(init?.headers).get("authorization") ?? "";
      return new Response(JSON.stringify({ result: { id: "item_42", existing: false } }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }) as typeof globalThis.fetch;

    const clientResult = await postPayloadViaConnectRpc(
      "http://127.0.0.1:41930",
      "pair-tok",
      { kind: "page", url: "https://getinkling.dev", title: "Inkling" },
      mockFetch,
      false,
    );
    expect(seen.url).toBe("http://127.0.0.1:41930/dev.getinkling.v1.CaptureService/CapturePage");
    expect(seen.auth).toBe("Bearer pair-tok");
    expect(clientResult.itemId).toBe("item_42");
  });

  test("probes grpc.health.v1.Health/Check across ports", async () => {
    const mockFetch: typeof globalThis.fetch = (async (input) => {
      const u = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      if (u.includes(":41930/grpc.health.v1.Health/Check")) {
        return new Response(JSON.stringify({ status: "SERVING" }), { status: 200 });
      }
      return new Response(null, { status: 404 });
    }) as typeof globalThis.fetch;

    const found = await findReceiver([41929, 41930], "tok", mockFetch);
    expect(found).toEqual({ state: "connected", port: 41930 });
  });
});
