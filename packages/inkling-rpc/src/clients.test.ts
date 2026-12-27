import { describe, expect, test } from "bun:test";
import {
  createExtensionCaptureClient,
  createInklingClients,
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
});
