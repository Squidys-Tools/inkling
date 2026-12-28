import { describe, expect, test } from "bun:test";
import {
  isWebUrl,
  normalizeHttpUrl,
  parseHttpUrl,
  tryParseHttpUrl,
  urlKey,
} from "./url.ts";

describe("web/url", () => {
  test("rejects javascript:, data:, file:, empty strings, and dot-only hosts", () => {
    for (const invalid of [
      "",
      "   ",
      "javascript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "file:///etc/passwd",
      "https://.",
      "http://..",
      "not a url",
    ]) {
      expect(isWebUrl(invalid)).toBe(false);
      expect(tryParseHttpUrl(invalid, { allowPrivateNetwork: true })).toBeNull();
      expect(normalizeHttpUrl(invalid)).toBeNull();
      expect(urlKey(invalid)).toBeNull();
    }
  });

  test("accepts valid http/https URLs and strips trailing dots cleanly", () => {
    expect(isWebUrl("https://example.com/path")).toBe(true);
    expect(isWebUrl("http://example.com./article")).toBe(true);
    expect(parseHttpUrl("https://example.com./docs").hostname).toBe("example.com.");
    expect(urlKey("https://EXAMPLE.COM./docs/?utm_source=x&b=2&a=1#frag")).toBe(
      "example.com/docs?a=1&b=2",
    );
    expect(urlKey("https://example.com.:8443/path/")).toBe("example.com:8443/path");
    expect(normalizeHttpUrl("https://example.com/page#section")).toBe(
      "https://example.com/page",
    );
  });

  test("blocks private hostnames even with trailing dots unless explicitly allowed", () => {
    expect(tryParseHttpUrl("http://localhost./api")).toBeNull();
    expect(tryParseHttpUrl("http://printer.local./status")).toBeNull();
    expect(tryParseHttpUrl("http://127.0.0.1:41930/")).toBeNull();
    expect(
      tryParseHttpUrl("http://localhost./api", { allowPrivateNetwork: true })?.hostname,
    ).toBe("localhost.");
  });
});

describe("web/url canonicalization helpers", () => {
  test("urlKey strips tracking params, sorts remaining params, and normalizes trailing dots/slashes", () => {
    expect(
      urlKey("https://Example.COM.:443/docs///?b=2&utm_source=x&fbclid=1&a=1#frag"),
    ).toBe("example.com/docs?a=1&b=2");
    expect(urlKey("https://example.com.:8443/path/?UTM_MEDIUM=email")).toBe(
      "example.com:8443/path",
    );
    expect(urlKey("https://example.com/")).toBe("example.com");
  });

  test("normalizes whitespace and deduplicates non-empty strings in order", async () => {
    const { normalizeText, uniqueStrings } = await import("./url.ts");
    expect(normalizeText("  hello \n\t  world  ")).toBe("hello world");
    expect(normalizeText(null)).toBe("");
    expect(uniqueStrings(["", "a", "b", "a", "", "c", "b"])).toEqual(["a", "b", "c"]);
  });
});

describe("web/url protocol-relative and obfuscated scheme hardening", () => {
  test("rejects protocol-relative URLs, control characters, and obfuscated javascript/data schemes", () => {
    const base = "https://example.com/posts/1";
    for (const malicious of [
      "//evil.example/payload",
      "\\\\evil.example/payload",
      "/\\evil.example/payload",
      "java\tscript:alert(1)",
      "java\nscript:alert(1)",
      "  JaVaScRiPt:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "vbscript:msgbox(1)",
      "file:///etc/passwd",
      "https://example.com/foo\r\nbar",
      "https://user:pass@example.com/secret",
    ]) {
      expect(normalizeHttpUrl(malicious, base)).toBeNull();
      expect(isWebUrl(malicious)).toBe(false);
      expect(tryParseHttpUrl(malicious, { allowPrivateNetwork: true })).toBeNull();
    }
  });
});
