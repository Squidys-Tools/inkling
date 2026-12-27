import type { LibraryCard } from "inkling-library-core";
import { useRouterState } from "@tanstack/react-router";
import { createAtom, useSelector } from "@tanstack/react-store";
import { libraryClient } from "../library/connection.ts";
import { errorMessage } from "../library/errors.ts";

/** How many items one Shuffle steps through. */
const SHUFFLE_SIZE = 20;

type Session = {
  spaceId: string | null;
  /** Null while the sample loads. */
  cards: readonly LibraryCard[] | null;
  index: number;
  error: string | null;
};

// Module state, so opening an item and coming back resumes the session where it was.
const session = createAtom<Session | null>(null);
let runs = 0;

export async function startShuffle(spaceId: string | null) {
  const run = ++runs;
  session.set({ spaceId, cards: null, index: 0, error: null });
  try {
    const client = await libraryClient();
    const cards = await client.shuffle({ spaceId: spaceId ?? undefined, limit: SHUFFLE_SIZE });
    if (run === runs) session.set({ spaceId, cards, index: 0, error: null });
  } catch (error) {
    if (run === runs) session.set({ spaceId, cards: [], index: 0, error: errorMessage(error) });
  }
}

/** Moves to the next item, or to the closing card after the last. */
export function stepShuffle() {
  session.set((current) =>
    current?.cards && current.index < current.cards.length
      ? { ...current, index: current.index + 1 }
      : current,
  );
}

/** Moves back one item, so a step taken too fast loses nothing. */
export function stepShuffleBack() {
  session.set((current) =>
    current && current.index > 0 ? { ...current, index: current.index - 1 } : current,
  );
}

/** Forgets the session, so the next visit starts a new one. */
export function endShuffle() {
  runs++;
  session.set(null);
}

export const useShuffleSession = () => useSelector(session, (current) => current);

export const useShuffling = () =>
  useRouterState({ select: (state) => state.location.pathname === "/shuffle" });
