import type { LibraryCard } from "@inkling/contracts";
import { parseSearchQuery } from "@inkling/ingestion/search-query";
import { errorMessage } from "./errors.ts";
import { createAtom } from "@tanstack/react-store";

export type SearchState = {
  /** What the field holds, updated on every keystroke. */
  query: string;
  /** Result ids for the last query that ran, or null when nothing is searched. */
  results: readonly string[] | null;
  /** The query `results` answer. */
  ran: string;
  /** The Space a search runs inside, the one on screen; null searches everything. */
  scope: string | null;
  /** The scope `results` answer. */
  ranScope: string | null;
  status: "idle" | "searching" | "ready" | "error";
  error: string | null;
};

const idle = {
  query: "",
  results: null,
  ran: "",
  ranScope: null,
  status: "idle",
  error: null,
} satisfies Omit<SearchState, "scope">;

/**
 * Search runs in the library process after a pause in typing or on Enter,
 * never per keystroke. Text matches show at once; the semantic answer, which
 * waits on the query's embedding, replaces them when it lands. Only the newest
 * query's answers land: an older search that finishes late is dropped.
 */
export function createSearch({
  run,
  onCards,
}: {
  run: (query: string, semantic: boolean, scope: string | null) => Promise<readonly LibraryCard[]>;
  onCards: (cards: readonly LibraryCard[]) => void;
}) {
  const store = createAtom<SearchState>({ ...idle, scope: null });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  // Ids deleted or archived while the newest search was in flight; its answer was read before that.
  let removedSince = new Set<string>();

  async function execute(again = false) {
    clearTimeout(timer);
    const query = store.get().query.trim();
    if (!query) return;
    const current = store.get();
    const { scope } = current;
    if (!again && current.ran === query && current.ranScope === scope && current.status === "ready")
      return;
    const mine = ++generation;
    const removed = new Set<string>();
    removedSince = removed;
    store.set({ ...current, status: "searching", error: null });
    const land = (cards: readonly LibraryCard[], status: SearchState["status"]) => {
      const kept = cards.filter((card) => !removed.has(card.id));
      onCards(kept);
      store.set((state) => ({
        ...state,
        results: kept.map((card) => card.id),
        ran: query,
        ranScope: scope,
        status,
      }));
    };
    const fail = (error: unknown) =>
      store.set((state) => ({ ...state, status: "error", error: errorMessage(error) }));
    // Tokens alone ("type:note") leave no words to embed, so the text answer is the whole answer.
    if (!parseSearchQuery(query).text) {
      try {
        const cards = await run(query, false, scope);
        if (mine === generation) land(cards, "ready");
      } catch (error) {
        if (mine === generation) fail(error);
      }
      return;
    }
    const semantic = run(query, true, scope);
    // Awaited below; this only keeps an early failure from being reported as unhandled.
    semantic.catch(() => {});
    let shown = false;
    try {
      const text = await run(query, false, scope);
      if (mine !== generation) return;
      // An empty text answer would show "Nothing surfaced" until the semantic matches land.
      if (text.length) {
        land(text, "searching");
        shown = true;
      }
    } catch {
      // The semantic answer below still lands, or reports the failure.
    }
    try {
      const cards = await semantic;
      if (mine !== generation) return;
      land(cards, "ready");
    } catch (error) {
      if (mine !== generation) return;
      if (shown) store.set((state) => ({ ...state, status: "ready" }));
      else fail(error);
    }
  }

  return {
    store,
    setQuery(query: string) {
      clearTimeout(timer);
      if (!query.trim()) {
        generation += 1;
        store.set((state) => ({ ...idle, query, scope: state.scope }));
        return;
      }
      store.set((state) => ({ ...state, query }));
      timer = setTimeout(() => void execute(), 220);
    },
    /** Enter: search now instead of after the pause. */
    submit: () => execute(),
    /** Searches the current query again, after a restore replaced what it ran against. */
    rerun: () => execute(true),
    /** Clears the query; the scope stays with the view on screen. */
    clear() {
      clearTimeout(timer);
      generation += 1;
      store.set((state) => ({ ...idle, scope: state.scope }));
    },
    /** Follows the view on screen: a Space's id, or null. A query searches the new scope at once. */
    setScope(scope: string | null) {
      if (store.get().scope === scope) return;
      store.set((state) => ({ ...state, scope }));
      void execute();
    },
    /** Takes deleted or archived items out of the results without searching again. */
    remove(ids: readonly string[]) {
      for (const id of ids) removedSince.add(id);
      const gone = new Set(ids);
      store.set((state) =>
        state.results?.some((id) => gone.has(id))
          ? { ...state, results: state.results.filter((id) => !gone.has(id)) }
          : state,
      );
    },
  };
}
