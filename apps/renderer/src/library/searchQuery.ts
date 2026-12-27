import type { LibraryCard } from "inkling-library-core";
import { instantSearchLimit } from "inkling-library-core/search";
import { createAtom } from "@tanstack/react-store";

export type SearchState = {
  /** What the field holds, updated on every keystroke. */
  query: string;
  /** Result ids for the last query that ran, or null when nothing is searched. */
  results: readonly string[] | null;
  /** The query `results` answer. */
  ran: string;
  status: "idle" | "searching" | "ready" | "error";
  /** Whether the last search failed; the reason goes to the console, never the window. */
  failed: boolean;
};

/** The `search` RPC's input. */
export type SearchRequest = {
  query: string;
  limit: number;
  semantic: boolean;
  instant?: boolean;
};

const idle: SearchState = { query: "", results: null, ran: "", status: "idle", failed: false };
// One letter matches most of a library and narrows nothing; it waits for the pause.
const instantMinLength = 2;
const pause = 220;
const fullLimit = 200;

/**
 * Each keystroke asks for a screenful of text matches, which land as soon as they arrive. After
 * a pause in typing, or on Enter, the full search runs: text matches first, then the semantic
 * answer adds its new matches after them and never moves a row already shown. Only the newest
 * query's answers land, and an empty keystroke answer leaves the last results on screen.
 */
export function createSearch({
  run,
  onCards,
}: {
  run: (request: SearchRequest) => Promise<readonly LibraryCard[]>;
  onCards: (cards: readonly LibraryCard[]) => void;
}) {
  const store = createAtom<SearchState>(idle);
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Every keystroke and every full search takes a new number; an answer for an older one is dropped.
  let generation = 0;
  // Ids deleted or archived while the newest search was in flight; its answer was read before that.
  let removedSince = new Set<string>();
  // The cards on screen, in order, for `ran`.
  let onScreen: readonly LibraryCard[] = [];

  const show = (cards: readonly LibraryCard[], query: string, status: SearchState["status"]) => {
    onScreen = cards;
    onCards(cards);
    const ids = cards.map((card) => card.id);
    store.set((state) => ({ ...state, results: ids, ran: query, status, failed: false }));
  };

  function instant(query: string) {
    if ([...query].length < instantMinLength) return;
    const mine = generation;
    const removed = removedSince;
    run({ query, limit: instantSearchLimit, semantic: false, instant: true }).then(
      (cards) => {
        if (mine !== generation || !cards.length) return;
        show(
          cards.filter((card) => !removed.has(card.id)),
          query,
          "searching",
        );
      },
      // The full search after the pause still runs, and reports a failure itself.
      () => {},
    );
  }

  async function execute(again = false) {
    clearTimeout(timer);
    const query = store.get().query.trim();
    if (!query) return;
    const current = store.get();
    if (!again && current.ran === query && current.status === "ready") return;
    const mine = ++generation;
    const removed = new Set<string>();
    removedSince = removed;
    store.set({ ...current, status: "searching", failed: false });
    // This query's keystroke answer may be on screen already; its rows keep their places.
    let shown = !again && current.ran === query ? onScreen : [];
    const land = (cards: readonly LibraryCard[], status: SearchState["status"]) => {
      // The text matches already on screen keep their places; new matches join after them.
      const fresh = new Map(cards.map((card) => [card.id, card]));
      const before = new Set(shown.map((card) => card.id));
      shown = [
        ...shown.map((card) => fresh.get(card.id) ?? card),
        ...cards.filter((card) => !before.has(card.id)),
      ].filter((card) => !removed.has(card.id));
      show(shown, query, status);
    };
    const semantic = run({ query, limit: fullLimit, semantic: true });
    // Awaited below; this only keeps an early failure from being reported as unhandled.
    semantic.catch(() => {});
    try {
      const text = await run({ query, limit: fullLimit, semantic: false });
      if (mine !== generation) return;
      // An empty text answer would show no matches until the semantic matches land.
      if (text.length) land(text, "searching");
    } catch {
      // The semantic answer below still lands, or reports the failure.
    }
    try {
      const cards = await semantic;
      if (mine !== generation) return;
      land(cards, "ready");
    } catch (error) {
      if (mine !== generation) return;
      console.error("Search failed", error);
      store.set((state) =>
        shown.length ? { ...state, status: "ready" } : { ...state, status: "error", failed: true },
      );
    }
  }

  return {
    store,
    setQuery(query: string) {
      const typed = query.trim();
      // A space or another change that leaves the words alone searches nothing new.
      if (typed && typed === store.get().query.trim()) {
        store.set((state) => ({ ...state, query }));
        return;
      }
      clearTimeout(timer);
      generation += 1;
      removedSince = new Set();
      if (!typed) {
        onScreen = [];
        store.set({ ...idle, query });
        return;
      }
      store.set((state) => ({ ...state, query }));
      instant(typed);
      timer = setTimeout(() => void execute(), pause);
    },
    /** Enter: search now instead of after the pause. */
    submit: () => execute(),
    /** Searches the current query again, after a restore replaced what it ran against. */
    rerun: () => execute(true),
    clear() {
      clearTimeout(timer);
      generation += 1;
      onScreen = [];
      store.set(idle);
    },
    /** Takes deleted or archived items out of the results without searching again. */
    remove(ids: readonly string[]) {
      for (const id of ids) removedSince.add(id);
      const gone = new Set(ids);
      onScreen = onScreen.filter((card) => !gone.has(card.id));
      store.set((state) =>
        state.results?.some((id) => gone.has(id))
          ? { ...state, results: state.results.filter((id) => !gone.has(id)) }
          : state,
      );
    },
  };
}
