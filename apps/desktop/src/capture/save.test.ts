import { expect, test } from "bun:test";
import { LibraryError, UNSUPPORTED_IMAGE_ERROR } from "@inkling/contracts";
import type { FailedCapture } from "@inkling/contracts/desktop";
import { downloadImage } from "@inkling/ingestion/image-download";
import { deepLinkInbox, saveCapture } from "./save.ts";

const link = (query: Record<string, string>) =>
  `inkling://capture?${new URLSearchParams(query).toString()}`;

test("links save in arrival order, an image that will not download keeps its page, and a failure does not stop the rest", async () => {
  const calls: unknown[] = [];
  const failures: FailedCapture[] = [];
  const opened: string[] = [];
  const library = {
    captureUrl: async (input: { sourceUrl: string }) => {
      calls.push(["captureUrl", input]);
      if (input.sourceUrl === "https://read-only.example/")
        throw new Error("The library is read-only.");
      // The library already had this page: the window opens it instead.
      if (input.sourceUrl === "https://example.com/after") return { id: "kept", existing: true };
      return { id: "page", existing: false };
    },
    createNote: async (input: unknown) => {
      calls.push(["createNote", input]);
      return { id: "note" };
    },
    createQuote: async (input: unknown) => {
      calls.push(["createQuote", input]);
      return { id: "quote" };
    },
    saveFile: async (input: unknown) => {
      calls.push(["saveFile", input]);
      return { id: "image" };
    },
  };
  const receive = deepLinkInbox({
    library: async () => library,
    downloadImage: async () => {
      throw new Error("HTTP 403");
    },
    onFailure: (failure) => failures.push(failure),
    onExisting: (id) => opened.push(id),
  });

  receive(link({ url: "https://example.com/essay", title: "Essay", selection: "Keep this" }));
  receive(link({ url: "https://example.com/post", image: "https://cdn.example.com/a.jpg" }));
  receive("inkling://open?url=https%3A%2F%2Fexample.com%2F");
  receive(link({ url: "https://read-only.example/" }));
  await receive(link({ url: "https://example.com/after", title: "After" }));

  expect(calls).toEqual([
    [
      "createQuote",
      {
        body: "Keep this",
        attribution: "Essay",
        sourceUrl: "https://example.com/essay",
        metadata: { captureSource: "browser extension" },
      },
    ],
    ["captureUrl", { sourceUrl: "https://example.com/post", captureSource: "browser extension" }],
    [
      "captureUrl",
      {
        sourceUrl: "https://read-only.example/",
        title: undefined,
        captureSource: "browser extension",
      },
    ],
    [
      "captureUrl",
      {
        sourceUrl: "https://example.com/after",
        title: "After",
        captureSource: "browser extension",
      },
    ],
  ]);
  expect(failures).toEqual([
    { url: "https://read-only.example/", message: "The library is read-only." },
  ]);
  expect(opened).toEqual(["kept"]);
});

test("an image save failure propagates instead of falling back to its page", async () => {
  const calls: string[] = [];
  const library = {
    captureUrl: async () => {
      calls.push("captureUrl");
      return { id: "page", existing: false };
    },
    createNote: async () => ({ id: "note", existing: false }),
    createQuote: async () => ({ id: "quote", existing: false }),
    saveFile: async () => {
      calls.push("saveFile");
      throw new Error("database is locked");
    },
  };

  await expect(
    saveCapture(
      {
        kind: "image",
        pageUrl: "https://example.com/post",
        imageUrl: "https://cdn.example.com/image.png",
        alt: "",
      },
      library,
      async () => ({
        fileName: "image.png",
        mimeType: "image/png",
        bytes: Buffer.from([1]),
      }),
    ),
  ).rejects.toThrow("database is locked");
  expect(calls).toEqual(["saveFile"]);
});

test("a save failure that proves bytes are not an image falls back to its page", async () => {
  const calls: unknown[] = [];
  const library = {
    captureUrl: async (input: unknown) => {
      calls.push(["captureUrl", input]);
      return { id: "page", existing: false };
    },
    createNote: async () => ({ id: "note", existing: false }),
    createQuote: async () => ({ id: "quote", existing: false }),
    saveFile: async () => {
      calls.push(["saveFile"]);
      throw new LibraryError({
        message: "Input buffer contains unsupported image format",
        code: UNSUPPORTED_IMAGE_ERROR,
      });
    },
  };

  const saved = await saveCapture(
    {
      kind: "image",
      pageUrl: "https://example.com/post",
      imageUrl: "https://cdn.example.com/image.png",
      alt: "",
    },
    library,
    async () => ({
      fileName: "image.png",
      mimeType: "image/png",
      bytes: new TextEncoder().encode("not really an image"),
    }),
  );

  expect(saved).toMatchObject({ id: "page" });
  expect(calls).toEqual([
    ["saveFile"],
    ["captureUrl", { sourceUrl: "https://example.com/post", captureSource: "browser extension" }],
  ]);
});

test("an image download checks every redirect hop, the content type and the size before saving", async () => {
  const requested: string[] = [];
  const respond = (responses: Record<string, () => Response>) => async (url: string) => {
    requested.push(url);
    return responses[url]();
  };
  // Bodies record their cancellation, since an unread one holds its connection open.
  const cancelled: string[] = [];
  const body = (name: string) =>
    new ReadableStream({
      pull: (controller) => controller.enqueue(new Uint8Array(1)),
      cancel: () => {
        cancelled.push(name);
      },
    });
  const redirect = (location: string) => () =>
    new Response(body(`redirect to ${location}`), { status: 302, headers: { location } });
  const lookup = async (hostname: string) => [
    { address: hostname.endsWith("nip.io") ? "127.0.0.1" : "93.184.215.14" },
  ];
  const image =
    (body: BodyInit, headers: Record<string, string> = {}) =>
    () =>
      new Response(body, { headers: { "content-type": "image/png", ...headers } });

  const saved = await downloadImage(
    "https://example.com/a",
    respond({
      "https://example.com/a": redirect("/photos/cat.png?size=large"),
      "https://example.com/photos/cat.png?size=large": image(new Uint8Array([1, 2, 3])),
    }),
    lookup,
  );
  expect(saved).toEqual({
    fileName: "cat.png",
    mimeType: "image/png",
    bytes: Buffer.from([1, 2, 3]),
  });

  requested.length = 0;
  await expect(
    downloadImage(
      "https://example.com/b",
      respond({ "https://example.com/b": redirect("http://192.168.1.1/admin.png") }),
      lookup,
    ),
  ).rejects.toThrow("public address");
  expect(requested).toEqual(["https://example.com/b"]);

  const oversized = new ReadableStream({
    pull(controller) {
      controller.enqueue(new Uint8Array(8 * 1024 * 1024));
    },
  });
  await expect(
    downloadImage(
      "https://example.com/c",
      respond({ "https://example.com/c": image(oversized, { "content-length": "10" }) }),
      lookup,
    ),
  ).rejects.toThrow("larger than 50 MB");
  await expect(
    downloadImage(
      "https://example.com/d",
      respond({
        "https://example.com/d": () =>
          new Response(body("html page"), { headers: { "content-type": "text/html" } }),
      }),
      lookup,
    ),
  ).rejects.toThrow("not point to an image");

  // regression: a public-looking name that resolves to this machine reached it.
  requested.length = 0;
  await expect(
    downloadImage(
      "https://example.com/e",
      respond({ "https://example.com/e": redirect("https://127.0.0.1.nip.io/admin.png") }),
      lookup,
    ),
  ).rejects.toThrow("Private network");
  expect(requested).toEqual(["https://example.com/e"]);
  // regression: redirect and refused bodies were left unread and open.
  expect(cancelled).toEqual([
    "redirect to /photos/cat.png?size=large",
    "redirect to http://192.168.1.1/admin.png",
    "html page",
    "redirect to https://127.0.0.1.nip.io/admin.png",
  ]);
});

test("a supplied capture source labels url, quote, note, and image fallback captures", async () => {
  const calls: unknown[] = [];
  const library = {
    captureUrl: async (input: unknown) => {
      calls.push(["captureUrl", input]);
      return { id: "page", existing: false };
    },
    createNote: async (input: unknown) => {
      calls.push(["createNote", input]);
      return { id: "note", existing: false };
    },
    createQuote: async (input: unknown) => {
      calls.push(["createQuote", input]);
      return { id: "quote", existing: false };
    },
    saveFile: async () => ({ id: "image", existing: false }),
  };
  const source = "companion quick save";
  const download = async () => {
    throw new Error("HTTP 403");
  };

  await saveCapture({ kind: "url", url: "https://example.com/page" }, library, download, source);
  await saveCapture(
    {
      kind: "quote",
      url: "https://example.com/page",
      selection: "selected words",
      attribution: "Example",
    },
    library,
    download,
    source,
  );
  await saveCapture({ kind: "note", text: "note text" }, library, download, source);
  await saveCapture(
    {
      kind: "image",
      pageUrl: "https://example.com/page",
      imageUrl: "https://cdn.example.com/image.png",
      alt: "",
    },
    library,
    download,
    source,
  );

  expect(calls).toEqual([
    [
      "captureUrl",
      { sourceUrl: "https://example.com/page", title: undefined, captureSource: source },
    ],
    [
      "createQuote",
      {
        body: "selected words",
        attribution: "Example",
        sourceUrl: "https://example.com/page",
        metadata: { captureSource: source },
      },
    ],
    ["createNote", { body: "note text", metadata: { captureSource: source } }],
    ["captureUrl", { sourceUrl: "https://example.com/page", captureSource: source }],
  ]);
});

test("a note capture saves its exact text through the library", async () => {
  const calls: unknown[] = [];
  const library = {
    captureUrl: async () => ({ id: "page" }),
    createNote: async (input: unknown) => {
      calls.push(input);
      return { id: "note", existing: false };
    },
    createQuote: async () => ({ id: "quote" }),
    saveFile: async () => ({ id: "file" }),
  };

  const saved = await saveCapture(
    { kind: "note", text: "  keep this exactly  " },
    library,
    async () => {
      throw new Error("not an image");
    },
  );

  expect(saved).toEqual({ id: "note", existing: false });
  expect(calls).toEqual([
    { body: "  keep this exactly  ", metadata: { captureSource: "browser extension" } },
  ]);
});
