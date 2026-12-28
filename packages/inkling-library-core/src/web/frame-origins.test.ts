import { describe, expect, test } from "bun:test";
import {
  FRAME_ORIGINS,
  isAllowedFrameOrigin,
  isAllowedFrameUrl,
  xPostFrameUrl,
} from "./frame-origins.ts";

describe("web/frame-origins", () => {
  test("accepts exact allowlisted HTTPS embed origins only", () => {
    for (const origin of Object.values(FRAME_ORIGINS)) {
      expect(isAllowedFrameOrigin(origin)).toBe(true);
      expect(isAllowedFrameUrl(`${origin}/embed/test`)).toBe(true);
    }
    expect(xPostFrameUrl("1234567890", "dark")).toBe(
      "https://platform.twitter.com/embed/Tweet.html?id=1234567890&dnt=true&theme=dark",
    );
  });

  test("blocks prefix-bypass hostnames, userinfo spoofing, non-HTTPS schemes, and ports", () => {
    for (const malicious of [
      "https://www.youtube-nocookie.com.evil.example/embed/abc",
      "https://www.youtube-nocookie.com@evil.example/embed/abc",
      "https://user:pass@www.youtube-nocookie.com/embed/abc",
      "http://www.youtube-nocookie.com/embed/abc",
      "https://www.youtube-nocookie.com:8443/embed/abc",
      "https://evil.youtube-nocookie.com/embed/abc",
      "//www.youtube-nocookie.com/embed/abc",
      "javascript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "",
    ]) {
      expect(isAllowedFrameUrl(malicious)).toBe(false);
    }
    expect(isAllowedFrameOrigin("https://www.youtube-nocookie.com.evil.example")).toBe(false);
  });
});
