import { expect, test } from "bun:test";
import { readEpubContents } from "./epub.ts";
import { container, opf, zip } from "./test-fixtures.ts";

const chapter = (body: string, extra = "") =>
  `<html><head><title>${"t".repeat(5_000)}</title><style>p{}</style></head><body><p>${body}</p>${extra}</body></html>`;
const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);

test("an EPUB 3 gives its metadata and the manifest's cover-image", () => {
  const book = zip({
    mimetype: "application/epub+zip",
    "META-INF/container.xml": container("OEBPS/content.opf"),
    "OEBPS/content.opf": opf(
      `<dc:title> The Quiet   Coast </dc:title>
       <dc:creator>Ines Halvorsen</dc:creator><dc:creator>Tomas Reyl</dc:creator>
       <dc:creator>Ines Halvorsen</dc:creator>
       <dc:identifier id="uid">urn:uuid:1234</dc:identifier>
       <dc:identifier>urn:isbn:0-306-40615-2</dc:identifier>
       <dc:description>&lt;p&gt;A novel &lt;b&gt;about&lt;/b&gt; a coast.&lt;/p&gt;</dc:description>`,
      `<item id="c" href="images/My%20Cover.png" media-type="image/png" properties="cover-image"/>
       <item id="other" href="images/cover-art.png" media-type="image/png"/>
       <item id="one" href="text/one.xhtml" media-type="application/xhtml+xml"/>
       <item id="two" href="text/two.xhtml" media-type="application/xhtml+xml"/>
       <item id="notes" href="text/notes.xhtml" media-type="application/xhtml+xml"/>`,
      `<spine><itemref idref="one"/><itemref idref="two"/><itemref idref="missing"/></spine>`,
    ),
    "OEBPS/images/My Cover.png": png,
    // Only the reading order's visible text counts: 3,600 + 1,800 characters is three pages.
    "OEBPS/text/one.xhtml": chapter("a".repeat(3_590), `<p class="x">&amp;</p>`),
    "OEBPS/text/two.xhtml": chapter("b".repeat(1_800)),
    "OEBPS/text/notes.xhtml": chapter("c".repeat(90_000)),
  });
  expect(readEpubContents(book)).toEqual({
    title: "The Quiet Coast",
    author: "Ines Halvorsen, Tomas Reyl",
    description: "A novel about a coast.",
    isbn: "9780306406157",
    pages: 3,
    cover: png,
  });
});

test("an EPUB 2 names its cover with a meta tag, in a stored archive", () => {
  const book = zip(
    {
      "META-INF/container.xml": container("content.opf"),
      "content.opf": opf(
        `<dc:title>Notes on Weather</dc:title><meta name="cover" content="img1"/>`,
        `<item id="img1" href="art/front.png" media-type="image/png"/>`,
      ),
      "art/front.png": png,
    },
    0,
  );
  const contents = readEpubContents(book);
  expect(contents.cover).toEqual(png);
  expect(contents.isbn).toBeNull();
});

test("an EPUB that only has a cover page takes the page's first picture", () => {
  const book = zip({
    "META-INF/container.xml": container("OPS/book.opf"),
    "OPS/book.opf": opf(
      "<dc:title>Paged</dc:title>",
      `<item id="p" href="text/cover.xhtml" media-type="application/xhtml+xml"/>`,
      `<guide><reference type="cover" href="text/cover.xhtml#top"/></guide>`,
    ),
    "OPS/text/cover.xhtml": `<html><body><img src="../img/front.png"/></body></html>`,
    "OPS/img/front.png": png,
  });
  expect(readEpubContents(book).cover).toEqual(png);
});

test("an EPUB with no cover still gives its metadata", () => {
  const book = zip({
    "META-INF/container.xml": container("a.opf"),
    "a.opf": opf(
      "<dc:title>Bare</dc:title>",
      `<item id="t" href="t.xhtml" media-type="application/xhtml+xml"/>`,
    ),
  });
  expect(readEpubContents(book)).toMatchObject({ title: "Bare", author: "", cover: null });
});

test.each([
  ["a file that is not a zip", Buffer.from("not a zip at all, just some text")],
  ["a zip with no package file", zip({ "readme.txt": "hi" })],
])("%s is refused", (_, bytes) => {
  expect(() => readEpubContents(bytes)).toThrow();
});

test.each([
  ["inflates", 8],
  ["is kept as it is", 0],
] as const)("a cover that %s past the cap is refused, whatever size it declares", (_, method) => {
  const bomb = Buffer.alloc(30 * 1024 * 1024);
  const book = zip(
    {
      "META-INF/container.xml": container("a.opf"),
      "a.opf": opf(
        "<dc:title>Bomb</dc:title>",
        `<item id="c" href="c.png" media-type="image/png" properties="cover-image"/>`,
      ),
      "c.png": bomb,
    },
    method,
  );
  // Lie about the uncompressed size in the central directory.
  const directory = book.lastIndexOf(Buffer.from("c.png")) - 46;
  book.writeUInt32LE(10, directory + 24);
  expect(() => readEpubContents(book)).toThrow();
});
