import type { SpaceKind } from "inkling-library-core";
import { createAtom, useSelector } from "@tanstack/react-store";
import { setSidebarOpen } from "../libraryView/viewState.ts";

type SpaceDraft = {
  open: boolean;
  name: string;
  kind: SpaceKind;
  /** The search a Smart Space saves. Kept while the draft is Regular, so switching back restores it. */
  query: string;
};

const closed: SpaceDraft = { open: false, name: "", kind: "regular", query: "" };

/**
 * The new-Space form in the sidebar. The + beside Piles opens it Regular and the + beside Trails
 * opens it Smart; "Save as Trail" opens it Smart with the pinned search.
 */
export const spaceDraft = createAtom<SpaceDraft>(closed);

export const useSpaceDraft = () => useSelector(spaceDraft);

export function openSpaceDraft(query = "", kind?: SpaceKind) {
  setSidebarOpen(true);
  spaceDraft.set({
    open: true,
    name: "",
    kind: kind ?? (query.trim() ? "smart" : "regular"),
    query,
  });
}

export const updateSpaceDraft = (patch: Partial<SpaceDraft>) =>
  spaceDraft.set((draft) => ({ ...draft, ...patch }));
export const closeSpaceDraft = () => spaceDraft.set(closed);

let creating = false;

/** Creates the drafted Space once, however often Enter or Create is pressed while it saves. */
export async function createDraftedSpace<Created>(
  create: (name: string, kind: SpaceKind, query: string) => Promise<Created | null>,
) {
  const draft = spaceDraft.get();
  if (creating || !draft.name.trim()) return null;
  creating = true;
  try {
    const created = await create(draft.name, draft.kind, draft.query);
    // The draft may have changed while the Space was being made; only close the one that asked.
    if (created && spaceDraft.get() === draft) closeSpaceDraft();
    return created;
  } finally {
    creating = false;
  }
}
