import { expect, test } from "bun:test";
import {
  matchesSearchFilters,
  normalizeSite,
  parseSearchDate,
  parseSearchQuery,
  searchDateRange,
  searchWithFilters,
  setSearchToken,
} from "./search-query.ts";

const filters = (query: string) => parseSearchQuery(query).filters;

test("type: takes every kind and its friendly aliases, in any case", () => {
  const kinds = (query: string) => filters(query).kinds;
  expect(kinds("type:image")).toEqual(["Image"]);
  expect(kinds("type:Images type:PHOTO")).toEqual(["Image"]);
  expect(kinds("TYPE:pdf")).toEqual(["PDF"]);
  expect(kinds("kind:notes")).toEqual(["Note"]);
  expect(kinds("type:screenshot type:tweet")).toEqual(["Screenshot", "Post"]);
  for (const [word, kind] of [
    ["article", "Article"],
    ["quote", "Quote"],
    ["video", "Video"],
    ["post", "Post"],
    ["book", "Book"],
    ["file", "File"],
  ] as const)
    expect(kinds(`type:${word}`)).toEqual([kind]);
});

test("tokens and words mix in any order, and the words are what text search reads", () => {
  expect(parseSearchQuery("type:image kyoto")).toMatchObject({
    text: "kyoto",
    filters: { kinds: ["Image"], sites: [], dates: [] },
  });
  expect(parseSearchQuery("red site:www.example.com  temple date:today")).toMatchObject({
    text: "red temple",
    filters: { kinds: [], sites: ["example.com"], dates: [{ span: "day", back: 0 }] },
  });
});

test("a token that does not parse, and any quoted run, stays a word", () => {
  expect(parseSearchQuery("type:spreadsheet")).toMatchObject({ text: "type:spreadsheet" });
  expect(parseSearchQuery("site:")).toMatchObject({ text: "site:" });
  expect(parseSearchQuery("date:someday tea")).toMatchObject({ text: "date:someday tea" });
  expect(parseSearchQuery("https://example.com")).toMatchObject({ text: "https://example.com" });
  expect(parseSearchQuery('"type:note" ideas')).toMatchObject({
    text: '"type:note" ideas',
    filters: { kinds: [] },
  });
  expect(parseSearchQuery('"the hundred year" language').text).toBe('"the hundred year" language');
});

test("dates: a quoted or hyphenated date: phrase, and a bare this/last week, month or year", () => {
  expect(filters('date:"last week"').dates).toEqual([{ span: "week", back: 1 }]);
  expect(filters("date:this-month").dates).toEqual([{ span: "month", back: 0 }]);
  expect(filters("date:yesterday").dates).toEqual([{ span: "day", back: 1 }]);
  expect(parseSearchQuery("tea Last Week")).toMatchObject({
    text: "tea",
    filters: { dates: [{ span: "week", back: 1 }] },
  });
  // People search for these words, so only date: makes them dates.
  expect(parseSearchQuery("today march")).toMatchObject({ text: "today march" });
  expect(parseSearchDate("March")).toEqual({ month: 3 });
  expect(parseSearchDate("sep")).toEqual({ month: 9 });
  expect(parseSearchDate("march 2025")).toEqual({ month: 3, year: 2025 });
  expect(parseSearchDate("2025-03")).toEqual({ month: 3, year: 2025 });
  expect(parseSearchDate("2024")).toEqual({ year: 2024 });
  expect(parseSearchDate("this day")).toBeNull();
  expect(parseSearchDate("2025-13")).toBeNull();
  expect(parseSearchDate("marc")).toBeNull();
});

test("date ranges follow local calendar days, Monday weeks and the latest month by name", () => {
  // Wednesday 16 December 2026, mid-afternoon.
  const now = new Date(2026, 11, 16, 15, 30).getTime();
  const range = (query: string) => {
    const { from, to } = searchDateRange(parseSearchDate(query)!, now);
    return [new Date(from), new Date(to)];
  };
  expect(range("today")).toEqual([new Date(2026, 11, 16), new Date(2026, 11, 17)]);
  expect(range("yesterday")).toEqual([new Date(2026, 11, 15), new Date(2026, 11, 16)]);
  expect(range("this week")).toEqual([new Date(2026, 11, 14), new Date(2026, 11, 21)]);
  expect(range("last week")).toEqual([new Date(2026, 11, 7), new Date(2026, 11, 14)]);
  expect(range("this month")).toEqual([new Date(2026, 11, 1), new Date(2027, 0, 1)]);
  expect(range("last month")).toEqual([new Date(2026, 10, 1), new Date(2026, 11, 1)]);
  expect(range("march")).toEqual([new Date(2026, 2, 1), new Date(2026, 3, 1)]);
  expect(range("last year")).toEqual([new Date(2025, 0, 1), new Date(2026, 0, 1)]);
  // A Sunday still belongs to the week that began the Monday before.
  const sunday = new Date(2026, 11, 20, 9).getTime();
  expect(searchDateRange({ span: "week", back: 0 }, sunday).from).toBe(
    new Date(2026, 11, 14).getTime(),
  );
  // In January, December means last year's.
  const january = new Date(2027, 0, 5).getTime();
  expect(searchDateRange({ month: 12 }, january).from).toBe(new Date(2026, 11, 1).getTime());
});

test("site: keeps only a domain, and matches its subdomains", () => {
  expect(normalizeSite("https://www.Example.com:8080/a?b")).toBe("example.com");
  expect(normalizeSite("not a site")).toBeNull();
  expect(normalizeSite("a..b")).toBeNull();
  const item = (sourceUrl: string | null) => ({
    kind: "Article" as const,
    sourceUrl,
    sourceLabel: null,
    createdAt: 0,
  });
  const on = (sourceUrl: string | null, query: string) =>
    matchesSearchFilters(item(sourceUrl), filters(query), 0);
  expect(on("https://blog.example.com/post", "site:example.com")).toBe(true);
  expect(on("https://www.example.com/", "site:example.com")).toBe(true);
  expect(on("https://notexample.com/", "site:example.com")).toBe(false);
  expect(on("https://m.youtube.com/watch?v=1", "site:youtube")).toBe(true);
  expect(on("file:///C:/notes/example.com.txt", "site:example.com")).toBe(false);
  expect(on(null, "site:example.com")).toBe(false);
  expect(on("https://a.com/", "site:b.com site:a.com")).toBe(true);
});

test("screenshots are images, and type:image keeps them", () => {
  const screenshot = {
    kind: "Image" as const,
    sourceUrl: null,
    sourceLabel: "Screenshots",
    createdAt: 0,
  };
  const photo = { ...screenshot, sourceLabel: null };
  expect(matchesSearchFilters(screenshot, filters("type:screenshot"), 0)).toBe(true);
  expect(matchesSearchFilters(photo, filters("type:screenshot"), 0)).toBe(false);
  expect(matchesSearchFilters(screenshot, filters("type:image"), 0)).toBe(true);
  expect(matchesSearchFilters(photo, filters("type:note type:image"), 0)).toBe(true);
  expect(matchesSearchFilters(photo, filters("type:note"), 0)).toBe(false);
});

test("a chip replaces its field's token and keeps the rest of the query", () => {
  expect(setSearchToken("", "kind", "type:note")).toBe("type:note ");
  expect(setSearchToken("type:note ", "kind", "type:image")).toBe("type:image ");
  expect(setSearchToken("type:note ", "date", "date:today")).toBe("type:note date:today ");
  expect(setSearchToken("type:note date:today ", "kind", null)).toBe("date:today ");
  expect(setSearchToken("type:note", "kind", null)).toBe("");
  expect(setSearchToken("kyoto this week", "date", null)).toBe("kyoto");
  expect(setSearchToken("kyoto", "kind", "type:image")).toBe("type:image kyoto");
});

test("a program's explicit filters join the query's own, and an unknown one is refused", () => {
  expect(searchWithFilters("kyoto", { kind: "photos", date: "last month" })).toMatchObject({
    text: "kyoto",
    filters: { kinds: ["Image"], dates: [{ span: "month", back: 1 }] },
  });
  expect(searchWithFilters("type:note", { site: "https://example.com/x" })).toMatchObject({
    filters: { kinds: ["Note"], sites: ["example.com"] },
  });
  expect(searchWithFilters("", { kind: "spreadsheet" })).toBeNull();
  expect(searchWithFilters("", { date: "someday" })).toBeNull();
  expect(searchWithFilters("", { site: "not a site" })).toBeNull();
});
