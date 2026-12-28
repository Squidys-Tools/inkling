import { describe, expect, test } from "bun:test";
import { sanitizeLinkHref } from "./linkHref.ts";

describe("LinkPopover sanitizeLinkHref", () => {
  test("accepts clean http/https URLs and normalizes them", () => {
    expect(sanitizeLinkHref("  https://getinkling.dev/docs  ")).toBe("https://getinkling.dev/docs");
    expect(sanitizeLinkHref("http://example.com/path")).toBe("http://example.com/path");
  });

  test("strips unsafe schemes, protocol-relative URLs, credentials, and control characters", () => {
    for (const unsafe of [
      "",
      "   ",
      "javascript:alert(1)",
      "JaVaScRiPt:alert(1)",
      "java\tscript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "vbscript:msgbox(1)",
      "file:///etc/passwd",
      "//evil.example/phish",
      "https://user:pass@example.com/private",
    ]) {
      expect(sanitizeLinkHref(unsafe)).toBeNull();
    }
  });
});
