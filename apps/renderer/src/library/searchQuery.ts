import type { LibraryCard } from "@inkling/contracts";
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

const idle: SearchState = { query: "", results: null, ran: "", status: "idle", failed: false };

/**
 * Runs after a pause in typing or on Enter, never per keystroke. Text matches show at once; the
 * semantic answer adds its new matches after them and never moves a row already shown. Only the
 * newest query's answers land.
 */
export function createSearch({
  run,
  onCards,
}: {
  run: (query: string, semantic: boolean) => Promise<readonly LibraryCard[]>;
  onCards: (cards: readonly LibraryCard[]) => void;
}) {
  const store = createAtom<SearchState>(idle);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  // Ids deleted or archived while the newest search was in flight; its answer was read before that.
  let removedSince = new Set<string>();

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
    let shown: readonly LibraryCard[] = [];
    const land = (cards: readonly LibraryCard[], status: SearchState["status"]) => {
      // The text matches already on screen keep their places; new matches join after them.
      const fresh = new Map(cards.map((card) => [card.id, card]));
      const before = new Set(shown.map((card) => card.id));
      shown = [
        ...shown.map((card) => fresh.get(card.id) ?? card),
        ...cards.filter((card) => !before.has(card.id)),
      ].filter((card) => !removed.has(card.id));
      onCards(shown);
      const ids = shown.map((card) => card.id);
      store.set((state) => ({ ...state, results: ids, ran: query, status }));
    };
    const semantic = run(query, true);
    // Awaited below; this only keeps an early failure from being reported as unhandled.
    semantic.catch(() => {});
    try {
      const text = await run(query, false);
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
      clearTimeout(timer);
      if (!query.trim()) {
        generation += 1;
        store.set({ ...idle, query });
        return;
      }
      store.set((state) => ({ ...state, query }));
      timer = setTimeout(() => void execute(), 220);
    },
    /** Enter: search now instead of after the pause. */
    submit: () => execute(),
    /** Searches the current query again, after a restore replaced what it ran against. */
    rerun: () => execute(true),
    clear() {
      clearTimeout(timer);
      generation += 1;
      store.set(idle);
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
