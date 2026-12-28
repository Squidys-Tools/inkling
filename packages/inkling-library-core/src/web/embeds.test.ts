import { describe, expect, test } from "bun:test";
import { embedCandidate, isTrustedEmbedHost } from "./embeds.ts";

describe("web/embeds", () => {
  const pageUrl = "https://example.com/post";

  test("accepts allowlisted provider iframe URLs and normalizes them to safe frame origins", () => {
    expect(isTrustedEmbedHost("www.youtube.com")).toBe(true);
    expect(isTrustedEmbedHost("player.vimeo.com")).toBe(true);
    expect(isTrustedEmbedHost("youtube.com.evil.com")).toBe(false);
    expect(isTrustedEmbedHost("evil.youtube.com")).toBe(false);

    expect(
      embedCandidate("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "iframe", pageUrl),
    ).toMatchObject({
      kind: "iframe",
      provider: "youtube",
      embedUrl: "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
    });

    expect(
      embedCandidate("https://player.vimeo.com/video/12345678", "iframe", pageUrl),
    ).toMatchObject({
      kind: "iframe",
      provider: "vimeo",
      embedUrl: "https://player.vimeo.com/video/12345678",
    });

    expect(
      embedCandidate(
        "https://w.soundcloud.com/player/?url=https%3A//api.soundcloud.com/tracks/12345",
        "iframe",
        pageUrl,
      ),
    ).toMatchObject({
      kind: "iframe",
      provider: "soundcloud",
    });
  });

  test("rejects untrusted iframe hosts, lookalike domains, non-default ports, and invalid embed params", () => {
    for (const untrusted of [
      "https://evil.example/embed/video",
      "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
      "https://evil.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
      "https://www.youtube.com:8443/watch?v=dQw4w9WgXcQ",
      "https://youtube.com./watch?v=dQw4w9WgXcQ",
      "http://127.0.0.1:8080/embed",
      "http://localhost/embed",
      "javascript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "https://w.soundcloud.com/player/?url=https%3A//evil.example/track",
      "https://w.soundcloud.com/player/",
      "https://player.twitch.tv/evil/path?channel=demo",
      "https://www.loom.com/share/bad!id",
    ]) {
      expect(embedCandidate(untrusted, "iframe", pageUrl)).toBeNull();
    }
  });
});
