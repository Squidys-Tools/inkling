// Holds the pages and PDFs that the Rust service reads itself to what the TypeScript service's
// worker reads from the same bytes. Needs the Rust binary, as `services.ts` says.

import { Database } from "bun:sqlite";
import { ingestUrl } from "@inkling/ingestion";
import { createTesseractOcr } from "@inkling/jobs/ocr";
import { extractPdfTextByPages } from "@inkling/jobs/pdf";
import { fixture } from "@inkling/jobs/test-fixtures";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { mkdirSync } from "node:fs";
import { mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import {
  binary,
  clearAway,
  open,
  serveTypeScript,
  sites,
  standIn,
  startRustIn,
  step,
  work,
} from "./services.ts";

const textModels = join(
  dirname(fileURLToPath(import.meta.resolve("@tesseract.js-data/eng"))),
  "4.0.0_best_int",
);
const html = { "content-type": "text/html; charset=utf-8" };
const paragraph =
  "The tide went out before dawn, and what it left on the sand was worth the walk: glass, rope, a crate of oranges, and one shoe. ";
const article = (head: string, body: string) =>
  `<!doctype html><html lang="en"><head>${head}</head><body><nav><a href="/">Home</a></nav>
  <main><article>${body}</article></main><footer>© 2026</footer></body></html>`;

Object.assign(sites, {
  "https://site.example/story": {
    headers: { ...html, "content-encoding": "gzip" },
    body: gzipSync(
      article(
        `<title>Low tide — The Shore</title><link rel="canonical" href="/stories/low-tide">
        <meta property="og:title" content="Low tide"><meta name="description" content="What was left.">
        <meta property="og:image" content="/pictures/tide.jpg">
        <meta property="article:published_time" content="2026-03-04T05:06:07Z">
        <script type="application/ld+json">{"@type":"NewsArticle","author":{"name":"Ines Halvorsen"},
        "image":{"url":"https://site.example/ld.png","width":1200,"height":800}}</script>`,
        `<h1>Low tide</h1><p class="byline">By <a rel="author" href="/ines">Ines Halvorsen</a></p>
        <p>${paragraph.repeat(4)}<a href="more?q=a b&amp;é=ü#top">More</a> <a href="//other.example/x">there</a></p>
        <h2 id="glass">Glass<a href="#glass">#</a></h2>
        <figure><img src="pictures/a.png" srcset="pictures/a.png 1x, pictures/b.png 2x" width="640" height="480"
        alt="Green glass"><figcaption>Green &amp; worn</figcaption></figure>
        <ul><li>${paragraph}</li><li>é日本語😀</li></ul><pre><code class="language-js">let a = 1 &lt; 2;</code></pre>
        <table><tr><th>Day</th><td>Monday</td></tr></table>
        <math><mi>x</mi><mo>=</mo><mn>1</mn></math><sup><a href="#fn1">1</a></sup>
        <iframe src="https://www.youtube.com/embed/dQw4w9WgXcQ?start=3" title="A film"></iframe>
        <iframe src="https://bad.example/embed"></iframe><script>alert(1)</script>
        <p onclick="alert(2)" style="width: 12.3456789px">${paragraph.repeat(6)}</p>
        <a href="javascript:alert(3)">Do not</a><p id="fn1">${paragraph}</p>`,
      ),
    ),
  },
  "https://site.example/moved": { status: 301, headers: { location: "/plain?a=1#b" }, body: "" },
  "https://site.example/plain?a=1": {
    headers: { "content-type": "text/plain" },
    body: Buffer.from("\ufeffOnly text, with \xff in it.", "latin1"),
  },
  "https://site.example/broken": {
    headers: { "content-type": "" },
    body: `<title>Left open<div><p>One<p>Two<b><i>${paragraph.repeat(8)}</b></i><table><p>in`,
  },
  "https://site.example/deep": {
    headers: html,
    body: article("<title>Deep</title>", `${"<div>".repeat(600)}<p>${paragraph.repeat(9)}</p>`),
  },
  "https://site.example/empty": { headers: html, body: "" },
  "https://site.example/files/A%20paper.pdf": {
    headers: { "content-type": "application/pdf" },
    body: "%PDF",
  },
  "https://site.example/gone": { status: 404, headers: html, body: "Gone" },
  "https://site.example/inside": {
    status: 302,
    headers: { location: "http://127.0.0.1/admin" },
    body: "",
  },
  "https://books.example/book": {
    headers: html,
    body: article(
      `<title>The Quiet Coast</title><meta property="og:type" content="book">
      <script type="application/ld+json">{"@context":"https://schema.org","@type":"Book",
      "name":"The Quiet Coast","isbn":"978-0-306-40615-7","numberOfPages":320,
      "author":{"@type":"Person","name":"Tomas Reyl"},"image":"https://books.example/cover.jpg"}</script>`,
      `<h1>The Quiet Coast</h1><p>${paragraph.repeat(3)}</p>`,
    ),
  },
  "https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ":
    {
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ title: "A film", author_name: "Someone", thumbnail_url: "/t.jpg" }),
    },
  "https://publish.x.com/oembed?url=https%3A%2F%2Fx.com%2Fexample%2Fstatus%2F20&omit_script=1&dnt=1&maxwidth=550&theme=light":
    {
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        url: "https://x.com/example/status/20",
        author_name: "Example",
        author_url: "https://x.com/example",
        html: `<blockquote class="twitter-tweet"><p lang="en" dir="ltr">just setting up <a href="https://t.co/a">a link</a></p>&mdash; Example (@example) <a href="https://x.com/example/status/20?ref_src=twsrc">March 21, 2026</a></blockquote>`,
      }),
    },
  "https://x.com/example/status/20": { headers: html, body: "<title>X</title>" },
  "https://x.com/i/status/20": { status: 404, headers: html, body: "" },
} satisfies typeof sites);

const saved = [
  "https://site.example/story",
  "https://site.example/moved",
  "https://site.example/broken",
  "https://site.example/deep",
  "https://site.example/empty",
  "https://site.example/files/A%20paper.pdf",
  "https://site.example/gone",
  "https://site.example/inside",
  "https://books.example/book",
  "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
  "https://x.com/example/status/20",
];

/**
 * A page's markup without what two parsers may write differently and nothing shows: the order of
 * attributes, a body that was left out, and what a formula or some code also says of itself.
 */
const markup = (html: string) =>
  html
    .replace(/<\/?t?body>/gu, "")
    .replace(/<([a-z]\w*)((?: [\w-]+(?:="[^"]*")?)+)>/gu, (_, tag: string, held: string) => {
      const attributes = held
        .match(/[\w-]+(?:="[^"]*")?/gu)!
        .map((one) => one.replaceAll("&amp;", "&"));
      const unseen = /^(?:class="language-|data-|(?:display|xmlns)=)/u;
      return `<${[tag, ...attributes.filter((one) => !unseen.test(one)).sort()].join(" ")}>`;
    });

/** The same sites, for the TypeScript reader. */
const fetchSite = (async (asked: string | URL | Request) => {
  const site = sites[(asked instanceof Request ? asked.url : String(asked)).split("#")[0]!];
  if (!site) return new Response(null, { status: 404 });
  const { "content-encoding": encoding, ...headers } = site.headers;
  const body = encoding ? Bun.gunzipSync(site.body as Buffer<ArrayBuffer>) : site.body;
  return new Response(body as BodyInit, { status: site.status ?? 200, headers });
}) as typeof fetch;

describe.skipIf(!binary)("the Rust service's readers", () => {
  let root = "";
  let rust: ChildProcess;
  const ending: (() => Promise<unknown>)[] = [];

  beforeAll(async () => {
    root = await mkdtemp(join(tmpdir(), "inkling-pages-"));
    for (const name of ["typescript", "rust"]) mkdirSync(join(root, name));
    ending.push(await step("TypeScript", serveTypeScript(join(root, "typescript"))));
    rust = startRustIn(join(root, "rust"), "--text-model", join(textModels, "eng.traineddata.gz"));
  }, 60_000);

  afterAll(async () => {
    for (const end of ending.reverse()) await end();
    if (rust.exitCode === null) {
      const gone = new Promise((exited) => rust.once("exit", exited));
      rust.kill();
      await gone;
    }
    await clearAway(root);
  });

  test("every kind of page is read alike", async () => {
    const lookupHost = async () => [{ address: "93.184.215.14", family: 4 }];
    const read = async (name: string) => {
      const directory = join(root, name);
      const { client, close } = await step(name, open(directory));
      const worker = await (name === "rust"
        ? standIn(directory, {}, ["--run-model"])
        : work(directory, {
            extractUrl: (url) => ingestUrl(url, { fetch: fetchSite, lookupHost }),
          }));
      const ids: string[] = [];
      for (const sourceUrl of saved) ids.push((await client.captureUrl({ sourceUrl })).id);
      const db = new Database(join(directory, "library.sqlite3"), { readonly: true });
      const job = db.prepare(
        "SELECT status, error_message FROM jobs WHERE item_id = ? AND kind = 'enrich_url'",
      );
      const item = db.prepare("SELECT * FROM items WHERE id = ?");
      await client.waitForIdleJobs({});
      const found = ids.map((id) => {
        const row = item.get(id) as { metadata: string } & Record<string, unknown>;
        const { created_at: _created, updated_at: _updated, ...rest } = row;
        // rust-library.test.ts holds the colors to each other.
        const { palette: _palette, ...metadata } = JSON.parse(row.metadata) as {
          palette?: unknown;
        };
        const words = JSON.stringify({ ...rest, metadata, job: job.get(id) }).replaceAll(id, "id");
        return JSON.parse(words, (key, value) => (key === "html" ? markup(value) : value)) as {
          title: string;
          body: string;
          job: { status: string };
        };
      });
      db.close();
      await worker.stop();
      await close();
      return found;
    };
    const [expected, answered] = await Promise.all([read("typescript"), read("rust")]);
    for (const [at, url] of saved.entries())
      expect({ url, ...answered[at] }).toEqual({ url, ...expected[at]! });
    const failed = saved.filter((_, at) => answered[at]!.job.status === "failed");
    expect(failed).toEqual(["https://site.example/gone", "https://site.example/inside"]);
    expect(answered[0]!.title).toBe("Low tide");
    expect(JSON.stringify(answered[0])).not.toContain("alert(");
  }, 90_000);

  test("PDFs and the text in pictures are read alike", async () => {
    const names = ["native-text", "scanned", "images-captions", "multicolumn", "tables"];
    const files: Record<string, Buffer> = Object.fromEntries(
      names.map((name) => [`${name}.pdf`, fixture(`pdf-${name}-01.pdf`)]),
    );
    files["torn.pdf"] = Buffer.from("%PDF-1.7 and nothing more");
    files["columns.png"] = fixture("image-columns-01.png");
    const isPicture = (file: string) => file === "scanned.pdf" || file === "columns.png";
    const seen: Record<string, Record<string, Set<string>>> = { typescript: {}, rust: {} };
    const read = async (name: string) => {
      const directory = join(root, name);
      const { client, close } = await step(name, open(directory));
      const ocr = createTesseractOcr({ cacheDirectory: join(root, "tesseract") });
      const worker = await (name === "rust"
        ? standIn(directory, {}, ["--run-model"])
        : work(directory, {
            ocr,
            extractPdf: (bytes, options) => extractPdfTextByPages(bytes, options),
          }));
      const db = new Database(join(directory, "library.sqlite3"), { readonly: true });
      const found: Record<string, unknown> = {};
      for (const [file, bytes] of Object.entries(files)) {
        const { id } = await client.saveFile({ fileName: file, bytes });
        const jobs = () =>
          db
            .query("SELECT kind, status, error_message FROM jobs WHERE item_id = ? ORDER BY kind")
            .all(id) as { kind: string; status: string; error_message: string | null }[];
        // An item's other jobs wait while its failed one does.
        const failed = () => jobs().filter(({ error_message }) => error_message);
        const isDone = () =>
          failed().length > 0 || jobs().every(({ status }) => status === "completed");
        while (!isDone()) await new Promise((retry) => setTimeout(retry, 20));
        const item = db
          .query("SELECT ocr_text, thumbnail_path FROM items WHERE id = ?")
          .get(id) as {
          ocr_text: string;
          thumbnail_path: string | null;
        };
        if (isPicture(file)) seen[name]![file] = new Set(item.ocr_text.match(/[\p{L}\p{N}]{3,}/gu));
        found[file] = {
          // The two may see a gap between columns where the other does not.
          text: isPicture(file) ? "" : item.ocr_text.replace(/\s/gu, ""),
          hasCard: item.thumbnail_path !== null,
          failed: failed().map(({ kind }) => kind),
        };
      }
      db.close();
      await worker.stop();
      await ocr.close();
      await close();
      return found;
    };
    const [expected, answered] = await Promise.all([read("typescript"), read("rust")]);
    expect(answered).toEqual(expected);
    expect(answered["scanned.pdf"]).toMatchObject({ hasCard: true, failed: [] });
    // Each processor adds the engine's numbers up a little differently, and a letter may come of it.
    for (const file of ["scanned.pdf", "columns.png"]) {
      const [theirs, ours] = [seen["typescript"]![file]!, seen["rust"]![file]!];
      expect(theirs.size, file).toBeGreaterThan(40);
      expect(
        [...theirs].filter((word) => ours.has(word)).length / theirs.size,
        file,
      ).toBeGreaterThan(0.95);
    }
    expect(answered["torn.pdf"]).toMatchObject({ text: "", hasCard: false });
  }, 60_000);
});
