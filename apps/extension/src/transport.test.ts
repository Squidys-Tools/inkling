import { describe, expect, test } from "bun:test";
import {
  captureCompanionPort,
  captureReceiverPorts,
  deliveryPortsToTry,
  isAllowedServerEndpointUrl,
  isPairingToken,
  portsToTry,
  validatePairingToken,
} from "./connection.ts";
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

  test("prioritizes known receiver port in portsToTry and deliveryPortsToTry", () => {
    expect(portsToTry(undefined)).toEqual(captureReceiverPorts);
    expect(portsToTry(99999)).toEqual(captureReceiverPorts);
    expect(portsToTry(41932)).toEqual([41932, 41930, 41931, 41933, 41934]);
    expect(deliveryPortsToTry(41933)).toEqual([
      captureCompanionPort,
      41933,
      41930,
      41931,
      41932,
      41934,
    ]);
  });

  test("validates ASCII alphanumeric bearer pairing tokens strictly", () => {
    const valid32 = "aB12cD34eF56gH78iJ90kL12mN34oP56";
    const valid128 = "A".repeat(128);
    expect(isPairingToken(valid32)).toBe(true);
    expect(isPairingToken(valid128)).toBe(true);
    expect(validatePairingToken(valid32)).toBe(valid32);

    for (const bad of [
      null,
      undefined,
      12345,
      "",
      "short-token",
      "A".repeat(31),
      "A".repeat(129),
      `${valid32} `,
      ` ${valid32}`,
      `${valid32.slice(0, 31)}-`,
      `${valid32.slice(0, 31)}
`,
      // Unicode case-fold characters (K Kelvin K, ſ long s) must be rejected.
      `${valid32.slice(0, 31)}K`,
      `${valid32.slice(0, 31)}ſ`,
    ]) {
      expect(isPairingToken(bad)).toBe(false);
      expect(validatePairingToken(bad)).toBeNull();
    }
  });

  test("restricts server endpoint URLs to loopback HTTP or HTTPS", async () => {
    expect(isAllowedServerEndpointUrl("http://127.0.0.1:41930")).toBe(true);
    expect(isAllowedServerEndpointUrl("http://localhost:41930")).toBe(true);
    expect(isAllowedServerEndpointUrl("http://[::1]:41930")).toBe(true);
    expect(isAllowedServerEndpointUrl("https://sync.getinkling.dev")).toBe(true);

    for (const bad of [
      "http://evil.example:41930",
      "http://192.168.1.50:41930",
      "http://127.0.0.1.evil.example:41930",
      "javascript:alert(1)",
      "file:///etc/passwd",
      "https://user:pass@sync.getinkling.dev",
    ]) {
      expect(isAllowedServerEndpointUrl(bad)).toBe(false);
    }

    await expect(
      postPayloadViaConnectRpc(
        "http://evil.example:41930",
        "pair-tok",
        { kind: "page", url: "https://getinkling.dev", title: "Inkling" },
      ),
    ).rejects.toThrow(/HTTPS or loopback HTTP/);
  });
});
