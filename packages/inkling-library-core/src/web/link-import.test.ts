import { describe, expect, test } from "bun:test";
import { parseLinkImport } from "./link-import.ts";

describe("web/link-import", () => {
  test("skips invalid URLs and non-web schemes cleanly in bookmarks HTML", () => {
    const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1>
      <DL><p>
        <DT><A HREF="https://getinkling.dev/docs">Inkling Docs</A>
        <DT><A HREF="javascript:alert(1)">XSS</A>
        <DT><A HREF="file:///etc/passwd">Local File</A>
        <DT><A HREF="data:text/plain;base64,SGVsbG8=">Data URI</A>
        <DT><A HREF="mailto:test@example.com">Mail</A>
        <DT><A HREF="chrome://settings">Chrome Settings</A>
        <DT><A HREF="https://user:secret@example.com/private">Creds</A>
        <DT><A HREF="ftp://files.example.com/archive.zip">FTP</A>
        <DT><A HREF="not a valid url">Malformed</A>
      </DL><p>`;
    const result = parseLinkImport(html, "bookmarks.html");
    expect(result).not.toBeNull();
    expect(result?.source).toBe("bookmarks");
    expect(result?.links.map((l) => l.url)).toEqual(["https://getinkling.dev/docs"]);
    expect(result?.skipped).toBe(8);
  });

  test("skips invalid and non-web schemes cleanly in CSV and plain URL lists", () => {
    const csv = [
      "url,title",
      "https://example.com/a,Article A",
      "javascript:void(0),Bad",
      "vbscript:msgbox(1),Bad2",
      "about:blank,Blank",
      "http://example.org/b,Article B",
    ].join("\n");
    const parsedCsv = parseLinkImport(csv, "links.csv");
    expect(parsedCsv?.source).toBe("csv");
    expect(parsedCsv?.links.map((l) => l.url)).toEqual([
      "https://example.com/a",
      "http://example.org/b",
    ]);
    expect(parsedCsv?.skipped).toBe(3);

    const urlList = [
      "# comment",
      "https://example.com/one",
      "https://example.com/two",
      "javascript:alert(1)",
      "file:///tmp/secret.txt",
    ].join("\n");
    const parsedList = parseLinkImport(urlList, "urls.txt");
    expect(parsedList?.source).toBe("urls");
    expect(parsedList?.links.map((l) => l.url)).toEqual([
      "https://example.com/one",
      "https://example.com/two",
    ]);
    expect(parsedList?.skipped).toBe(2);
  });
});

describe("web/link-import single-pass URL list parsing", () => {
  test("ignores blank lines and # comments, strips fragments, and deduplicates tracking URLs", () => {
    const text = [
      "",
      "   # Saved reading list",
      "   ",
      "https://example.com/article?b=2&a=1&utm_source=feed#section",
      "https://example.com/article?a=1&b=2",
      "example.org/bare-host",
      "not a url",
      "",
    ].join("\r\n");

    const parsed = parseLinkImport(text, "links.txt");
    expect(parsed).not.toBeNull();
    expect(parsed?.source).toBe("urls");
    expect(parsed?.links.map((l) => l.url)).toEqual([
      "https://example.com/article?b=2&a=1&utm_source=feed",
      "https://example.org/bare-host",
    ]);
    expect(parsed?.skipped).toBe(2);
  });
});

describe("web/link-import batch caps and strict scheme rejection", () => {
  test("caps batch size, honors explicit link limits, and rejects protocol-relative or non-http(s) schemes", async () => {
    const { capLinkImportBatch, MAX_IMPORT_BATCH_SIZE } = await import("./link-import.ts");
    const items = Array.from({ length: MAX_IMPORT_BATCH_SIZE + 50 }, (_, i) => i);
    expect(capLinkImportBatch(items)).toHaveLength(MAX_IMPORT_BATCH_SIZE);
    expect(capLinkImportBatch(items, 10)).toHaveLength(10);

    const list = [
      "https://example.com/1",
      "https://example.com/2",
      "https://example.com/3",
      "https://example.com/4",
      "//evil.example/protocol-relative",
      "blob:https://example.com/123",
      "javascript:alert(1)",
    ].join("\n");
    const parsed = parseLinkImport(list, "urls.txt", 2);
    expect(parsed?.links.map((l) => l.url)).toEqual([
      "https://example.com/1",
      "https://example.com/2",
    ]);
    expect(parsed?.skipped).toBe(5);
  });
});
