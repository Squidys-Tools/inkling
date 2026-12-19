import { expect, test } from "bun:test";
import {
  importedTime,
  MAX_IMPORT_LINKS,
  parseCsv,
  parseLinkImport,
  recogniseLinkExport,
} from "./link-import.ts";

const netscape = `<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- This is an automatically generated file. -->
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks</H1>
<DL><p>
    <DT><H3 ADD_DATE="1700000000" PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3>
    <DL><p>
        <DT><A HREF="https://example.com/a" ADD_DATE="1700000100">Fish &amp; Chips &#8212; a &quot;guide&quot; &#x1F41F;</A>
        <DT><H3>Recipes</H3>
        <DL><p>
            <DT><H3>Dinner</H3>
            <DL><p>
                <DT><A HREF="https://example.com/b?utm_source=x" ADD_DATE="1700000200" TAGS="quick,weeknight">Stew</A>
                <DD>My grandmother&#39;s favourite
            </DL><p>
            <DT><A HREF="javascript:alert(1)">Bookmarklet</A>
            <DT><A HREF="place:sort=8">Recent tags</A>
            <DT><A HREF="https://user:secret@example.com/private">With credentials</A>
        </DL><p>
        <DT><A HREF="https://example.com/c">After the folder</A>
    </DL><p>
    <DT><H3>Reading</H3>
    <DL><p>
        <DT><A HREF="https://example.com/b" TAGS="Quick,stew">Stew again</A>
    </DL><p>
</DL><p>
`;

test("bookmark HTML keeps titles, dates and nested folders, and refuses non-web links", () => {
  const parsed = parseLinkImport(netscape, "bookmarks.html");
  expect(parsed?.source).toBe("bookmarks");
  expect(parsed?.links).toEqual([
    {
      url: "https://example.com/a",
      title: 'Fish & Chips — a "guide" 🐟',
      savedAt: 1_700_000_100_000,
      tags: [],
      folder: [],
    },
    {
      url: "https://example.com/b?utm_source=x",
      title: "Stew",
      savedAt: 1_700_000_200_000,
      // The repeat in Reading adds its new tag; the link keeps its first folder.
      tags: ["quick", "weeknight", "stew"],
      folder: ["Recipes", "Dinner"],
      note: "My grandmother's favourite",
    },
    { url: "https://example.com/c", title: "After the folder", tags: [], folder: [] },
  ]);
  // javascript:, place: and the credentialed link, and the repeat of Stew.
  expect(parsed?.skipped).toBe(4);
});

test("unclosed and stray bookmark tags never lose the folder stack below the root", () => {
  const parsed = parseLinkImport(
    `<!DOCTYPE NETSCAPE-Bookmark-file-1></DL></DL><DL><DT><H3>Open</H3><DL><DT><A HREF="https://example.com/x">X`,
  );
  expect(parsed?.links).toEqual([
    { url: "https://example.com/x", title: "X", tags: [], folder: ["Open"] },
  ]);
});

test("Pocket's older HTML export reads its tags and time_added", () => {
  const html = `<!DOCTYPE html><html><head><title>Pocket Export</title></head><body>
    <h1>Unread</h1><ul>
    <li><a href="https://example.org/one" time_added="1600000000" tags="cooking,later">One</a></li>
    </ul><h1>Read Archive</h1><ul>
    <li><a href="https://example.org/two" time_added="1600000001" tags="">https://example.org/two</a></li>
    </ul></body></html>`;
  expect(recogniseLinkExport(html)).toBe("pocket");
  expect(parseLinkImport(html)?.links).toEqual([
    {
      url: "https://example.org/one",
      title: "One",
      savedAt: 1_600_000_000_000,
      tags: ["cooking", "later"],
      folder: [],
    },
    // A title that is only the address is left for the page's own.
    { url: "https://example.org/two", savedAt: 1_600_000_001_000, tags: [], folder: [] },
  ]);
});

test("Pocket CSV splits tags on bars and keeps quoted commas and line breaks", () => {
  const csv = `\ufefftitle,url,time_added,tags,status\r
"Soup, the ""best"" kind",https://example.com/soup,1700000000,cooking|winter,unread\r
"Line
break",https://example.com/break,1700000001,,archive\r
,javascript:void(0),1700000002,,unread\r
`;
  expect(recogniseLinkExport(csv)).toBe("pocket");
  const parsed = parseLinkImport(csv, "part_000000.csv");
  expect(parsed).toEqual({
    source: "pocket",
    links: [
      {
        url: "https://example.com/soup",
        title: 'Soup, the "best" kind',
        savedAt: 1_700_000_000_000,
        tags: ["cooking", "winter"],
        folder: [],
      },
      {
        url: "https://example.com/break",
        title: "Line break",
        savedAt: 1_700_000_001_000,
        tags: [],
        folder: [],
      },
    ],
    skipped: 1,
  });
});

test("Raindrop CSV keeps its nested folder, comma tags, ISO date and the user's note", () => {
  const csv = `id,title,note,excerpt,url,folder,tags,created,cover,highlights,favorite
1,Ink,"remember this, later",An excerpt,https://example.net/ink,Design / Type,"serif, print",2021-03-04T05:06:07.000Z,,Highlight: wet ink,false
2,Unsorted one,,,https://example.net/u,Unsorted,,2021-03-04T05:06:08.000Z,,,false`;
  expect(recogniseLinkExport(csv)).toBe("raindrop");
  expect(parseLinkImport(csv)?.links).toEqual([
    {
      url: "https://example.net/ink",
      title: "Ink",
      savedAt: Date.UTC(2021, 2, 4, 5, 6, 7),
      tags: ["serif", "print"],
      folder: ["Design", "Type"],
      note: "remember this, later\n\nHighlight: wet ink",
    },
    {
      url: "https://example.net/u",
      title: "Unsorted one",
      savedAt: Date.UTC(2021, 2, 4, 5, 6, 8),
      tags: [],
      folder: [],
    },
  ]);
});

test("a plain list of URLs takes bare hosts and comments, and prose is not a list", () => {
  const list = "# saved links\nhttps://example.com/1\n\nexample.org/2\nftp://example.com/no\n";
  expect(parseLinkImport(list, "links.txt")).toEqual({
    source: "urls",
    links: [
      { url: "https://example.com/1", tags: [], folder: [] },
      { url: "https://example.org/2", tags: [], folder: [] },
    ],
    skipped: 0,
  });
  // A list is only ever imported when picked, never recognised on drop.
  expect(recogniseLinkExport(list)).toBeNull();
  expect(
    parseLinkImport("Dear diary,\nI read https://example.com today.\nIt was good.\nThe end."),
  ).toBeNull();
  expect(parseLinkImport("")).toBeNull();
  expect(parseLinkImport("\u0000\u0001garbage<<<>>>")).toBeNull();
});

test("a malformed export keeps every row it can read", () => {
  const csv =
    'title,url,time_added,tags\n"unterminated,https://example.com/a,1,\nok,https://example.com/b,nope,a|b';
  // The unterminated quote swallows the rest, as a spreadsheet would read it: nothing crashes.
  expect(parseLinkImport(csv)?.source).toBe("pocket");
  const truncated = `<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><DT><A HREF="https://example.com/a" ADD_DATE="nope`;
  expect(parseLinkImport(truncated)?.links).toEqual([]);
});

test("a huge export stops at the link limit and reads in linear time", () => {
  const rows = Array.from(
    { length: MAX_IMPORT_LINKS + 10 },
    (_, i) => `<DT><A HREF="https://example.com/${i}" ADD_DATE="1700000000">Link ${i}</A>`,
  );
  const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p>${rows.join("\n")}</DL>`;
  const started = performance.now();
  const parsed = parseLinkImport(html);
  expect(performance.now() - started).toBeLessThan(5_000);
  expect(parsed?.links).toHaveLength(MAX_IMPORT_LINKS);
  expect(parsed?.skipped).toBe(10);
});

test("saved times read seconds, milliseconds, microseconds and ISO, and refuse the absurd", () => {
  const now = Date.UTC(2026, 0, 1);
  expect(importedTime("1700000000", now)).toBe(1_700_000_000_000);
  expect(importedTime("1700000000123", now)).toBe(1_700_000_000_123);
  expect(importedTime("1700000000123456", now)).toBe(1_700_000_000_123);
  expect(importedTime("2021-03-04T05:06:07Z", now)).toBe(Date.UTC(2021, 2, 4, 5, 6, 7));
  expect(importedTime("0", now)).toBeUndefined();
  expect(importedTime("99999999999", now)).toBeUndefined();
  expect(importedTime("not a date", now)).toBeUndefined();
});

test("CSV fields keep quotes inside unquoted text and end at the row limit", () => {
  expect(parseCsv('a,b"c,"d\n""e"\n')).toEqual([["a", 'b"c', 'd\n"e']]);
  expect(parseCsv("1\n2\n3\n", 2)).toEqual([["1"], ["2"]]);
});
