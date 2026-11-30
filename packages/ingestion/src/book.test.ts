import { expect, test } from "bun:test";
import { parseHTML } from "linkedom";
import { bookFromPage, bookLinkFromUrl, isCoverShape, normalizeIsbn } from "./book.ts";
import { ingestUrl } from "./url-ingestion.ts";

const lookupHost = async () => [{ address: "93.184.215.14" }];
const page = (head: string) => parseHTML(`<html><head>${head}</head><body></body></html>`).document;

test.each([
  ["978-0-306-40615-7", "9780306406157"],
  ["0306406152", "9780306406157"],
  ["urn:isbn:0-306-40615-2", "9780306406157"],
  ["ISBN-13: 978 0 306 40615 7", "9780306406157"],
  ["080442957X", "9780804429573"],
  [9780306406157, "9780306406157"],
  ["9780306406158", null],
  ["0306406153", null],
  ["B08XYZ1234", null],
  ["", null],
])("normalizeIsbn(%p) is %p", (input, expected) => {
  expect(normalizeIsbn(input)).toBe(expected);
});

test.each([
  ["https://www.goodreads.com/book/show/12345-the-quiet-coast", {}],
  ["https://www.goodreads.com/en/book/show/12345", {}],
  ["https://openlibrary.org/works/OL45804W/Fantastic_Mr_Fox", {}],
  ["https://openlibrary.org/isbn/0306406152", { isbn: "9780306406157" }],
  ["https://app.thestorygraph.com/books/0a1b2c3d", {}],
  ["https://bookshop.org/p/books/the-quiet-coast/123?ean=9780306406157", { isbn: "9780306406157" }],
  ["https://bookshop.org/a/1234/9780306406157", { isbn: "9780306406157" }],
  [
    "https://www.amazon.com/Quiet-Coast-Novel/dp/0306406152/ref=sr_1_1",
    { isbn: "9780306406157", title: "Quiet Coast Novel" },
  ],
  ["https://www.amazon.co.uk/gp/product/0306406152", { isbn: "9780306406157" }],
])("%s is a book link", (url, expected) => {
  expect(bookLinkFromUrl(url)).toEqual(expected);
});

test.each([
  "https://www.goodreads.com/author/show/1234",
  "https://www.goodreads.com/review/list/1",
  "https://openlibrary.org/authors/OL1A",
  "https://bookshop.org/lists/best-of",
  "https://www.amazon.com/Kindle-Edition/dp/B08XYZ1234",
  "https://www.amazon.com/Some-Kettle/dp/B000123456",
  "https://amazon.evil.example/dp/0306406152",
  "https://example.com/book/show/1",
])("%s is not a book link", (url) => {
  expect(bookLinkFromUrl(url)).toBeNull();
});

test("a schema.org Book gives the title, authors, ISBN and its cover ahead of og:image", () => {
  const document = page(`
    <meta property="og:image" content="https://cdn.example.com/og.jpg">
    <script type="application/ld+json">not json</script>
    <script type="application/ld+json">{"@context":"https://schema.org","@graph":[
      {"@type":"WebPage","name":"ignored"},
      {"@type":["Book","Product"],"name":" The Quiet Coast ","isbn":"0306406152",
       "image":{"url":"/covers/quiet.jpg"},"numberOfPages":"416",
       "author":[{"@type":"Person","name":"Ines Halvorsen"},{"name":"Tomas Reyl"},{"name":"Ines Halvorsen"}]}
    ]}</script>`);
  expect(bookFromPage(document, "https://www.goodreads.com/book/show/1", {})).toEqual({
    book: {
      isbn: "9780306406157",
      pages: 416,
      coverUrls: ["https://www.goodreads.com/covers/quiet.jpg", "https://cdn.example.com/og.jpg"],
    },
    title: "The Quiet Coast",
    author: "Ines Halvorsen, Tomas Reyl",
  });
});

test("a work's ISBN and page count can come from its editions", () => {
  const document = page(`<script type="application/ld+json">{"@type":"Book","name":"Work",
    "workExample":[{"@type":"Book","isbn":"bad","numberOfPages":0},
      {"@type":"Book","isbn":"978-0-306-40615-7","numberOfPages":288}]}</script>`);
  expect(bookFromPage(document, "https://example.com/w", null)?.book).toEqual({
    isbn: "9780306406157",
    pages: 288,
    coverUrls: [],
  });
});

test("Open Graph book pages are books; other pages on unknown sites are not", () => {
  const book = page(`<meta property="og:type" content="books.book">
    <meta property="books:isbn" content="9780306406157">
    <meta property="og:image" content="https://example.com/c.jpg">`);
  expect(bookFromPage(book, "https://example.com/b", null)).toEqual({
    book: { isbn: "9780306406157", coverUrls: ["https://example.com/c.jpg"] },
    title: undefined,
    author: undefined,
  });
  const article = page(`<meta property="og:type" content="article">
    <script type="application/ld+json">{"@type":"Article","headline":"Not a book"}</script>`);
  expect(bookFromPage(article, "https://example.com/a", null)).toBeNull();
});

test("a known book link with no book markup keeps the link's ISBN", () => {
  expect(
    bookFromPage(page(""), "https://openlibrary.org/isbn/0306406152", { isbn: "9780306406157" }),
  ).toEqual({
    book: { isbn: "9780306406157", coverUrls: [] },
    title: undefined,
    author: undefined,
  });
});

test.each([
  [200, 300, true],
  [100, 120, true],
  [300, 300, false],
  [1200, 630, false],
  [null, 300, false],
])("a %p x %p picture is a cover: %p", (width, height, expected) => {
  expect(isCoverShape(width, height)).toBe(expected);
});

test("a book shop that refuses the download still gives a book card by the link's ISBN", async () => {
  const fetch = (async () =>
    new Response("<html>Robot check</html>", {
      status: 503,
      headers: { "content-type": "text/html" },
    })) as unknown as typeof globalThis.fetch;
  const article = await ingestUrl("https://www.amazon.com/Quiet-Coast-Novel/dp/0306406152", {
    fetch,
    lookupHost,
    timeoutMs: 2_000,
  });
  expect(article.title).toBe("Quiet Coast Novel");
  expect(article.book).toEqual({ isbn: "9780306406157", coverUrls: [] });
});

test("a refused download of an ordinary link still fails", async () => {
  const fetch = (async () =>
    new Response("nope", {
      status: 503,
      headers: { "content-type": "text/html" },
    })) as unknown as typeof globalThis.fetch;
  await expect(
    ingestUrl("https://www.goodreads.com/book/show/1", { fetch, lookupHost, timeoutMs: 2_000 }),
  ).rejects.toThrow();
});

const serving = (html: string) =>
  (async () =>
    new Response(html, { headers: { "content-type": "text/html" } })) as unknown as typeof fetch;

test("a bot check in place of a book page keeps the bare link, not the check's title or text", async () => {
  const article = await ingestUrl("https://openlibrary.org/isbn/0306406152", {
    fetch: serving(`<html><head><title>Human Verification | Open Library</title></head>
      <body><p>Please confirm you are a human to continue reading this page.</p></body></html>`),
    lookupHost,
  });
  expect(article).toMatchObject({
    title: "openlibrary.org",
    description: "",
    text: "",
    book: { isbn: "9780306406157", coverUrls: [] },
  });
});

test("a shop page's byline is not taken for the book's author", async () => {
  const article = await ingestUrl("https://www.amazon.com/Quiet-Coast-Novel/dp/0306406152", {
    fetch: serving(`<html><head><title>Amazon.com</title><meta name="author" content="Someone Else">
      </head><body><p class="byline">By Someone Else</p><p>Customers also bought.</p></body></html>`),
    lookupHost,
  });
  expect(article.title).toBe("Quiet Coast Novel");
  expect(article.author).toBe("");
});

test("a book page becomes a book article with its cover candidates", async () => {
  const html = `<html><head><title>The Quiet Coast by Ines Halvorsen | Goodreads</title>
    <meta property="og:image" content="https://images.example.com/cover.jpg">
    <script type="application/ld+json">{"@type":"Book","name":"The Quiet Coast","isbn":"9780306406157",
      "author":{"@type":"Person","name":"Ines Halvorsen"}}</script></head>
    <body><p>A novel about a coast.</p></body></html>`;
  const fetch = (async () =>
    new Response(html, {
      headers: { "content-type": "text/html" },
    })) as unknown as typeof globalThis.fetch;
  const article = await ingestUrl("https://www.goodreads.com/book/show/1", { fetch, lookupHost });
  expect(article.title).toBe("The Quiet Coast");
  expect(article.author).toBe("Ines Halvorsen");
  expect(article.book).toEqual({
    isbn: "9780306406157",
    coverUrls: ["https://images.example.com/cover.jpg"],
  });
});
