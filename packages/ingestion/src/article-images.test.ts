import { expect, test } from "bun:test";
import {
  downloadArticleImage,
  MAX_ARTICLE_IMAGE_BYTES,
  MAX_ARTICLE_IMAGES,
  missingArticleImages,
} from "./article-images.ts";
import { cleanCapturedHtml } from "./captured-html.ts";

const jpeg = Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 0, 0x10]);
const avif = Uint8Array.from([0, 0, 0, 0x1c, ...new TextEncoder().encode("ftypavif"), 0, 0]);
const publicHost = async () => [{ address: "93.184.215.14" }];
const pageUrl = "https://example.com/notes/tides";

test("a page's pictures are its lead image, then each inline image once, in reading order", async () => {
  const html = cleanCapturedHtml(
    '<p>Tides</p><img src="/a.jpg?w=1&amp;h=2"><img alt="a > b" src="https://cdn.example.com/b.png">' +
      '<img src="data:image/png;base64,AA"><img src="javascript:alert(1)"><img data-src="/lazy.jpg">' +
      '<picture><source srcset="/c.webp"><img src="/a.jpg?w=1&h=2"></picture><img src="https://lead.example.com/hero.jpg">',
    pageUrl,
  );
  const metadata = {
    sourceUrl: pageUrl,
    html,
    imageUrls: ["not a url", "https://lead.example.com/hero.jpg"],
  };
  expect(await missingArticleImages(metadata)).toEqual([
    "https://lead.example.com/hero.jpg",
    "https://example.com/a.jpg?w=1&h=2",
    "https://cdn.example.com/b.png",
  ]);
  // A stored copy is not asked for again, so a retry downloads only the rest.
  const local = { "https://example.com/a.jpg?w=1&h=2": "assets/items/i/img-1.jpg" };
  expect(await missingArticleImages({ ...metadata, localImages: local })).toEqual([
    "https://lead.example.com/hero.jpg",
    "https://cdn.example.com/b.png",
  ]);
});

test("an article asks for at most its cap of pictures, and none without html or images", async () => {
  const html = Array.from({ length: 40 }, (_, index) => `<img src="/p${index}.jpg">`).join("");
  expect(await missingArticleImages({ sourceUrl: pageUrl, html })).toHaveLength(MAX_ARTICLE_IMAGES);
  expect(await missingArticleImages({ sourceUrl: pageUrl, html: "", imageUrls: [] })).toEqual([]);
  expect(await missingArticleImages({})).toEqual([]);
});

test("page pictures come only from public hosts, only as images, and only up to the size cap", async () => {
  const requested: string[] = [];
  const fetch = (async (input: string | URL | Request) => {
    const url = input instanceof Request ? input.url : String(input);
    requested.push(url);
    if (url.includes("/moved"))
      return new Response(null, { status: 302, headers: { location: "http://127.0.0.1/x.jpg" } });
    if (url.includes("/gone")) return new Response(null, { status: 404 });
    if (url.includes("/page"))
      return new Response("<html>", { headers: { "content-type": "text/html" } });
    if (url.includes("/lies"))
      return new Response("<svg onload=alert(1)>", { headers: { "content-type": "image/jpeg" } });
    if (url.includes("/huge"))
      return new Response(new Uint8Array(MAX_ARTICLE_IMAGE_BYTES + 1), {
        headers: { "content-type": "image/jpeg" },
      });
    if (url.includes("/modern"))
      return new Response(avif, { headers: { "content-type": "image/avif" } });
    return new Response(jpeg, { headers: { "content-type": "image/jpeg" } });
  }) as typeof globalThis.fetch;
  const download = (url: string) => downloadArticleImage(url, { fetch, lookupHost: publicHost });

  expect(await download("https://cdn.example.com/a.jpg")).toEqual(jpeg);
  expect(await download("https://cdn.example.com/modern")).toEqual(avif);
  expect(await download("https://cdn.example.com/gone")).toBeNull();
  expect(await download("https://cdn.example.com/page")).toBeNull();
  expect(await download("https://cdn.example.com/lies")).toBeNull();
  await expect(download("https://cdn.example.com/huge")).rejects.toMatchObject({ permanent: true });
  await expect(download("https://cdn.example.com/moved")).rejects.toMatchObject({
    permanent: true,
  });
  await expect(download("http://localhost/x.jpg")).rejects.toMatchObject({ permanent: true });
  await expect(download("file:///etc/passwd")).rejects.toMatchObject({ permanent: true });
  await expect(
    downloadArticleImage("https://intranet.example.com/x.jpg", {
      fetch,
      lookupHost: async () => [{ address: "10.0.0.5" }],
    }),
  ).rejects.toMatchObject({ permanent: true });
  expect(requested.some((url) => /127\.0\.0\.1|localhost|intranet/u.test(url))).toBe(false);
});
