import type { LibraryCard } from "inkling-library-core";
import { afterEach, beforeEach, describe, expect, it, jest } from "bun:test";
import { instantSearchLimit } from "inkling-library-core/search";
import { createSearch, type SearchRequest } from "./searchQuery.ts";

const card = (id: string) => ({ id }) as LibraryCard;

/** A search whose library answers the test releases by hand, on a fake clock. */
function harness({
  text,
  instant,
}: {
  text?: (query: string) => Promise<LibraryCard[]>;
  instant?: (request: SearchRequest) => Promise<LibraryCard[]>;
} = {}) {
  const pending: { query: string; resolve: (cards: LibraryCard[]) => void }[] = [];
  const stored: LibraryCard[] = [];
  const search = createSearch({
    // The text-first and keystroke passes are off unless a test supplies them, so the semantic
    // answer decides.
    run: (request) =>
      request.instant
        ? (instant?.(request) ?? Promise.resolve([]))
        : request.semantic
          ? new Promise((resolve) => pending.push({ query: request.query, resolve }))
          : (text?.(request.query) ?? Promise.reject(new Error("text pass off"))),
    onCards: (cards) => void stored.push(...cards),
  });
  const firePause = () => jest.advanceTimersByTime(220);
  const answer = async (query: string, ids: string[]) => {
    const index = pending.findIndex((request) => request.query === query);
    pending.splice(index, 1)[0].resolve(ids.map(card));
    await settle();
  };
  return { search, firePause, answer, pending, stored };
}

const settle = async () => {
  for (let i = 0; i < 4; i += 1) await Promise.resolve();
};

/** Keystroke searches the test answers by hand, newest last. */
function keystrokes() {
  const sent: { request: SearchRequest; resolve: (cards: LibraryCard[]) => void }[] = [];
  const instant = (request: SearchRequest) =>
    new Promise<LibraryCard[]>((resolve) => sent.push({ request, resolve }));
  const reply = async (query: string, ids: string[]) => {
    sent.find(({ request }) => request.query === query)!.resolve(ids.map(card));
    await settle();
  };
  return { sent, instant, reply };
}

beforeEach(() => jest.useFakeTimers());
afterEach(() => jest.useRealTimers());

describe("search", () => {
  it("waits for a pause in typing and runs the full search once for the last query", () => {
    const { search, pending } = harness();
    search.setQuery("d");
    search.setQuery("de");
    search.setQuery("design");
    jest.advanceTimersByTime(219);
    expect(pending).toHaveLength(0);
    jest.advanceTimersByTime(1);
    expect(pending.map((request) => request.query)).toEqual(["design"]);
  });

  it("keeps the newest query's answer when an older one lands last", async () => {
    const { search, firePause, answer } = harness();
    search.setQuery("cat");
    firePause();
    search.setQuery("cats");
    firePause();
    await answer("cats", ["new"]);
    await answer("cat", ["old"]);
    expect(search.store.get()).toMatchObject({ results: ["new"], ran: "cats", status: "ready" });
  });

  it("drops a late answer once the field is cleared", async () => {
    const { search, firePause, answer } = harness();
    search.setQuery("cat");
    firePause();
    search.setQuery("");
    await answer("cat", ["late"]);
    expect(search.store.get()).toMatchObject({ results: null, status: "idle" });
  });

  it("runs at once on Enter and cancels the pending pause", async () => {
    const { search, firePause, answer, pending } = harness();
    search.setQuery("tea");
    void search.submit();
    expect(pending.map((request) => request.query)).toEqual(["tea"]);
    expect(jest.getTimerCount()).toBe(0);
    firePause();
    expect(pending).toHaveLength(1);
    await answer("tea", ["a"]);
    expect(search.store.get().results).toEqual(["a"]);
  });

  it("runs at once and drops the pause when a restart reruns the search", () => {
    const { search, pending } = harness();
    search.setQuery("tea");
    void search.rerun();
    expect(pending.map((request) => request.query)).toEqual(["tea"]);
    expect(jest.getTimerCount()).toBe(0);
  });

  it("takes removed items out of the results", async () => {
    const { search, firePause, answer } = harness();
    search.setQuery("tea");
    firePause();
    await answer("tea", ["a", "b"]);
    search.remove(["a"]);
    expect(search.store.get().results).toEqual(["b"]);
  });

  it("keeps an item removed while the search ran out of its late answer", async () => {
    const { search, firePause, answer, stored } = harness();
    search.setQuery("tea");
    firePause();
    search.remove(["a"]);
    await answer("tea", ["a", "b"]);
    expect(search.store.get().results).toEqual(["b"]);
    expect(stored.map((card) => card.id)).toEqual(["b"]);
  });

  it("shows text matches at once, then adds semantic matches after them without moving any", async () => {
    const { search, firePause, answer } = harness({
      text: async () => [card("title"), card("ocr")],
    });
    search.setQuery("corgi");
    firePause();
    await Promise.resolve();
    await Promise.resolve();
    expect(search.store.get()).toMatchObject({
      results: ["title", "ocr"],
      ran: "corgi",
      status: "searching",
    });
    await answer("corgi", ["meaning", "ocr", "title", "nearby"]);
    expect(search.store.get()).toMatchObject({
      results: ["title", "ocr", "meaning", "nearby"],
      status: "ready",
    });
  });

  it("shows no empty answer while only the semantic pass can find matches", async () => {
    const { search, firePause, answer } = harness({ text: async () => [] });
    search.setQuery("dog");
    firePause();
    await Promise.resolve();
    await Promise.resolve();
    expect(search.store.get()).toMatchObject({ results: null, status: "searching" });
    await answer("dog", ["corgi"]);
    expect(search.store.get()).toMatchObject({ results: ["corgi"], status: "ready" });
  });

  it("keeps the text matches when the semantic pass fails", async () => {
    const { search, firePause, pending } = harness({ text: async () => [card("lexical")] });
    search.setQuery("corgi");
    firePause();
    await Promise.resolve();
    pending.splice(0, 1)[0].resolve(Promise.reject(new Error("worker gone")) as never);
    for (let i = 0; i < 4; i += 1) await Promise.resolve();
    expect(search.store.get()).toMatchObject({
      results: ["lexical"],
      status: "ready",
      failed: false,
    });
  });

  it("reports a failed search without its raw message", async () => {
    const { search, firePause, pending } = harness();
    search.setQuery("corgi");
    firePause();
    pending.splice(0, 1)[0].resolve(Promise.reject(new Error("SQLITE_BUSY: locked")) as never);
    for (let i = 0; i < 4; i += 1) await Promise.resolve();
    const state = search.store.get();
    expect(state).toMatchObject({ status: "error", failed: true });
    expect(JSON.stringify(state)).not.toContain("SQLITE_BUSY");
  });

  it("drops an older query's text matches once a newer query runs", async () => {
    let release: (cards: LibraryCard[]) => void = () => {};
    const { search, firePause, answer } = harness({
      text: (query) =>
        query === "cat" ? new Promise((resolve) => (release = resolve)) : Promise.resolve([]),
    });
    search.setQuery("cat");
    firePause();
    search.setQuery("cats");
    firePause();
    await answer("cats", ["new"]);
    release([card("old")]);
    await answer("cat", ["old"]);
    expect(search.store.get()).toMatchObject({ results: ["new"], ran: "cats", status: "ready" });
  });
  it("asks for a screenful of text matches on each keystroke of two letters or more", () => {
    const { sent, instant } = keystrokes();
    const { search, pending } = harness({ instant });
    search.setQuery("m");
    search.setQuery("mo");
    search.setQuery("mo ");
    search.setQuery("moun");
    expect(sent.map(({ request }) => request)).toEqual([
      { query: "mo", limit: instantSearchLimit, semantic: false, instant: true },
      { query: "moun", limit: instantSearchLimit, semantic: false, instant: true },
    ]);
    expect(pending).toHaveLength(0);
  });

  it("shows each keystroke's matches and drops an older keystroke's late answer", async () => {
    const { instant, reply } = keystrokes();
    const { search } = harness({ instant });
    search.setQuery("mo");
    search.setQuery("moun");
    await reply("moun", ["mountain"]);
    expect(search.store.get()).toMatchObject({ results: ["mountain"], ran: "moun" });
    await reply("mo", ["moss", "mountain"]);
    expect(search.store.get()).toMatchObject({ results: ["mountain"], ran: "moun" });
  });

  it("drops a keystroke's answer that lands after the full search started", async () => {
    const { instant, reply } = keystrokes();
    const { search, firePause, answer } = harness({ instant });
    search.setQuery("moun");
    firePause();
    await answer("moun", ["full"]);
    await reply("moun", ["keystroke"]);
    expect(search.store.get()).toMatchObject({ results: ["full"], status: "ready" });
  });

  it("keeps the last matches on screen while a keystroke finds none", async () => {
    const { instant, reply } = keystrokes();
    const { search } = harness({ instant });
    search.setQuery("moun");
    await reply("moun", ["mountain"]);
    search.setQuery("mounx");
    await reply("mounx", []);
    expect(search.store.get()).toMatchObject({ results: ["mountain"], ran: "moun" });
  });

  it("keeps a keystroke's rows in place when the full search for its query lands", async () => {
    const { instant, reply } = keystrokes();
    const { search, firePause, answer } = harness({
      instant,
      text: async () => [card("b"), card("a"), card("c")],
    });
    search.setQuery("moun");
    await reply("moun", ["a", "b"]);
    firePause();
    await settle();
    expect(search.store.get().results).toEqual(["a", "b", "c"]);
    await answer("moun", ["meaning", "a"]);
    expect(search.store.get()).toMatchObject({
      results: ["a", "b", "c", "meaning"],
      status: "ready",
    });
  });
});
