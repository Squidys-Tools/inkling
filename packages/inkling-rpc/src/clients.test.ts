import { describe, expect, test } from "bun:test";
import {
  createExtensionCaptureClient,
  createInklingClients,
  normalizeBaseUrl,
  DesktopService,
  LibraryService,
} from "./index.ts";

describe("inkling-rpc Connect-RPC clients", () => {
  test("creates typed clients for all dev.getinkling.v1 services", () => {
    const clients = createInklingClients({
      baseUrl: "http://127.0.0.1:41930",
      token: "test-token",
      desktopClient: true,
    });
    expect(typeof clients.library.listCards).toBe("function");
    expect(typeof clients.library.watchChanges).toBe("function");
    expect(typeof clients.capture.capturePage).toBe("function");
    expect(typeof clients.capture.reportExtensionFailures).toBe("function");
    expect(typeof clients.agent.agentSearch).toBe("function");
    expect(typeof clients.desktop.checkForUpdates).toBe("function");
    expect(typeof clients.desktop.watchUpdateState).toBe("function");
    expect(typeof clients.signal.relay).toBe("function");
  });

  test("attaches Authorization and desktop headers on wire requests", async () => {
    const captured: { auth: string | null; client: string | null; url: string } = {
      auth: null,
      client: null,
      url: "",
    };

    const mockFetch: typeof globalThis.fetch = (async (input, init) => {
      captured.url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const headers = new Headers(init?.headers);
      captured.auth = headers.get("authorization");
      captured.client = headers.get("x-inkling-client");
      return new Response(JSON.stringify({ totalItems: "0", activeJobs: "0" }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }) as typeof globalThis.fetch;

    const clients = createInklingClients({
      baseUrl: "http://127.0.0.1:41930/",
      token: () => "secret-pair-token",
      desktopClient: true,
      useBinaryFormat: false,
      fetch: mockFetch,
    });

    await clients.library.getStatus({});
    expect(captured.url).toBe("http://127.0.0.1:41930/dev.getinkling.v1.LibraryService/GetStatus");
    expect(captured.auth).toBe("Bearer secret-pair-token");
    expect(captured.client).toBe("desktop");
  });

  test("exports service descriptors and extension capture client", () => {
    expect(LibraryService.typeName).toBe("dev.getinkling.v1.LibraryService");
    expect(DesktopService.typeName).toBe("dev.getinkling.v1.DesktopService");
    const ext = createExtensionCaptureClient({ baseUrl: "http://127.0.0.1:41930" });
    expect(typeof ext.captureQuote).toBe("function");
  });

  test("strips trailing slashes from baseUrl to avoid double-slash Connect paths", async () => {
    expect(normalizeBaseUrl("http://127.0.0.1:41930/")).toBe("http://127.0.0.1:41930");
    expect(normalizeBaseUrl("  http://127.0.0.1:41930///  ")).toBe("http://127.0.0.1:41930");

    let seenUrl = "";
    const mockFetch: typeof globalThis.fetch = (async (input) => {
      seenUrl = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      return new Response(JSON.stringify({ result: { id: "item_1", existing: false } }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }) as typeof globalThis.fetch;

    const ext = createExtensionCaptureClient({
      baseUrl: "http://127.0.0.1:41930///",
      useBinaryFormat: false,
      fetch: mockFetch,
    });
    await ext.capturePage({ url: "https://getinkling.dev", title: "Inkling" });
    expect(seenUrl).toBe("http://127.0.0.1:41930/dev.getinkling.v1.CaptureService/CapturePage");
    expect(seenUrl).not.toContain("//dev.getinkling.v1");
  });

  test("omits Authorization header for empty or whitespace tokens and trims padded tokens", async () => {
    const authHeaders: Array<string | null> = [];
    const mockFetch: typeof globalThis.fetch = (async (_input, init) => {
      authHeaders.push(new Headers(init?.headers).get("authorization"));
      return new Response(JSON.stringify({ totalItems: "0", activeJobs: "0" }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }) as typeof globalThis.fetch;

    for (const token of ["", "   ", () => "", () => "  \t\n "]) {
      const clients = createInklingClients({
        baseUrl: "http://127.0.0.1:41930///",
        token,
        useBinaryFormat: false,
        fetch: mockFetch,
      });
      await clients.library.getStatus({});
    }
    expect(authHeaders).toEqual([null, null, null, null]);

    const padded = createInklingClients({
      baseUrl: "  http://127.0.0.1:41930/  ",
      token: () => "  trimmed-token  ",
      useBinaryFormat: false,
      fetch: mockFetch,
    });
    await padded.library.getStatus({});
    expect(authHeaders[authHeaders.length - 1]).toBe("Bearer trimmed-token");
  });
});

describe("inkling-rpc auth interceptor fast paths", () => {
  test("passes through without attaching headers when no token or desktopClient is configured", async () => {
    const { createAuthInterceptor, createInklingTransport } = await import("./transport.ts");
    const noop = createAuthInterceptor({});
    const sentinel = (req: Parameters<ReturnType<typeof noop>>[0]) => Promise.resolve(req as never);
    expect(noop(sentinel)).toBe(sentinel);

    let seenAuth: string | null = "unset";
    let seenClient: string | null = "unset";
    const transport = createInklingTransport({
      baseUrl: "http://127.0.0.1:41930",
      useBinaryFormat: false,
      fetch: (async (_input: string | URL | Request, init?: RequestInit) => {
        const headers = new Headers(init?.headers);
        seenAuth = headers.get("authorization");
        seenClient = headers.get("x-inkling-client");
        return new Response("{}", {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }) as unknown as typeof globalThis.fetch,
    });
    const clients = createInklingClients(transport);
    await clients.desktop.checkForUpdates({});
    expect(seenAuth).toBeNull();
    expect(seenClient).toBeNull();
  });

  test("handles rotating dynamic tokens cleanly and omits cleared tokens", async () => {
    let currentToken: string | undefined = "  tok-1  ";
    const seen: Array<string | null> = [];
    const clients = createInklingClients({
      baseUrl: "http://127.0.0.1:41930",
      token: () => currentToken,
      useBinaryFormat: false,
      fetch: (async (_input: string | URL | Request, init?: RequestInit) => {
        seen.push(new Headers(init?.headers).get("authorization"));
        return new Response("{}", {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }) as unknown as typeof globalThis.fetch,
    });
    await clients.desktop.checkForUpdates({});
    await clients.desktop.checkForUpdates({});
    currentToken = "tok-2";
    await clients.desktop.checkForUpdates({});
    currentToken = "   ";
    await clients.desktop.checkForUpdates({});
    expect(seen).toEqual(["Bearer tok-1", "Bearer tok-1", "Bearer tok-2", null]);
  });
});

describe("inkling-rpc baseUrl caching and transport reuse", () => {
  test("normalizes repeated baseUrl values consistently across trailing slashes and whitespace", () => {
    expect(normalizeBaseUrl("  http://127.0.0.1:41930///  ")).toBe("http://127.0.0.1:41930");
    expect(normalizeBaseUrl("  http://127.0.0.1:41930///  ")).toBe("http://127.0.0.1:41930");
    expect(normalizeBaseUrl("http://127.0.0.1:41930")).toBe("http://127.0.0.1:41930");
    expect(normalizeBaseUrl("///")).toBe("");
  });

  test("creates clients with static options cleanly while isolating custom fetch instances", async () => {
    const a = createInklingClients({ baseUrl: "http://127.0.0.1:41930/", token: "shared" });
    const b = createExtensionCaptureClient({ baseUrl: "http://127.0.0.1:41930", token: " shared " });
    expect(typeof a.capture.capturePage).toBe("function");
    expect(typeof b.capturePage).toBe("function");

    const hits: string[] = [];
    const customA = createInklingClients({
      baseUrl: "http://127.0.0.1:41930",
      useBinaryFormat: false,
      fetch: (async () => {
        hits.push("A");
        return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
      }) as unknown as typeof globalThis.fetch,
    });
    const customB = createInklingClients({
      baseUrl: "http://127.0.0.1:41930",
      useBinaryFormat: false,
      fetch: (async () => {
        hits.push("B");
        return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
      }) as unknown as typeof globalThis.fetch,
    });
    await customA.desktop.checkForUpdates({});
    await customB.desktop.checkForUpdates({});
    expect(hits).toEqual(["A", "B"]);
  });
});

describe("inkling-rpc transport URL and header injection hardening", () => {
  test("rejects non-http(s) base URLs and strips CRLF characters from authorization tokens", async () => {
    const { createInklingTransport, normalizeAuthToken, validateHttpBaseUrl } = await import(
      "./transport.ts"
    );

    expect(validateHttpBaseUrl("https://sync.getinkling.dev///")).toBe("https://sync.getinkling.dev");
    expect(validateHttpBaseUrl("http://127.0.0.1:41930/")).toBe("http://127.0.0.1:41930");

    for (const badBase of [
      "",
      "   ",
      "javascript:alert(1)",
      "file:///etc/passwd",
      "ftp://example.com",
      "ws://127.0.0.1:41930",
      "https://user:pass@example.com",
      "http://127.0.0.1:41930\r\nX-Injected: 1",
    ]) {
      expect(() => validateHttpBaseUrl(badBase)).toThrow(/http\(s\)/);
      expect(() => createInklingTransport({ baseUrl: badBase })).toThrow(/http\(s\)/);
    }

    expect(normalizeAuthToken("tok\r\nX-Evil: 1")).toBe("tokX-Evil: 1");
    expect(normalizeAuthToken("\r\n\t ")).toBeUndefined();

    const seenAuth: Array<string | null> = [];
    const clients = createInklingClients({
      baseUrl: "http://127.0.0.1:41930",
      token: "safe-token\r\nInjected",
      useBinaryFormat: false,
      fetch: (async (_input: string | URL | Request, init?: RequestInit) => {
        seenAuth.push(new Headers(init?.headers).get("authorization"));
        return new Response("{}", {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }) as unknown as typeof globalThis.fetch,
    });
    await clients.desktop.checkForUpdates({});
    const header = seenAuth[0] ?? "";
    expect(header).toBe("Bearer safe-tokenInjected");
    expect(header.includes("\r")).toBe(false);
    expect(header.includes("\n")).toBe(false);
  });
});
