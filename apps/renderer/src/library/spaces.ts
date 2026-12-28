import type { Space, SpaceColor, SpaceKind, SpaceQuery } from "inkling-library-core";
import { libraryClient } from "./connection.ts";
import { errorMessage } from "./errors.ts";
import { forgetSpaceCount } from "./spaceCounts.ts";
import { forgetSpaceThumbs } from "./spaceThumbs.ts";
import { kindName } from "./spaceNames.ts";
import { createAtom, useSelector } from "@tanstack/react-store";
import { notify, notifyError } from "../notifications/toasts.ts";

export const spaceColors: readonly SpaceColor[] = [
  "blue",
  "orange",
  "green",
  "pink",
  "purple",
  "yellow",
];

type SpacesState = {
  spaces: readonly Space[];
  byId: ReadonlyMap<string, Space>;
  loaded: boolean;
  error: string | null;
};

function indexById(spaces: readonly Space[]): ReadonlyMap<string, Space> {
  const byId = new Map<string, Space>();
  for (let i = 0; i < spaces.length; i++) {
    const space = spaces[i]!;
    byId.set(space.id, space);
  }
  return byId;
}

export const spacesStore = createAtom<SpacesState>({
  spaces: [],
  byId: new Map(),
  loaded: false,
  error: null,
});

const ordered = (spaces: readonly Space[]) => [...spaces].sort((a, b) => a.position - b.position);

/** The order after swapping a Space with its nearest neighbor of the same kind, or null at that end. */
export function swapWithNeighbor(spaces: readonly Space[], id: string, direction: -1 | 1) {
  const sorted = ordered(spaces);
  const index = sorted.findIndex((space) => space.id === id);
  if (index < 0) return null;
  // Piles and Trails sit in separate groups, so a Space only trades places within its own kind.
  const kin = sorted.filter((space) => space.kind === sorted[index]!.kind);
  const neighbor = kin[kin.findIndex((space) => space.id === id) + direction];
  if (!neighbor) return null;
  const position = sorted[index]!.position;
  return {
    neighborId: neighbor.id,
    spaces: ordered(
      sorted.map((space) =>
        space.id === id
          ? { ...space, position: neighbor.position }
          : space.id === neighbor.id
            ? { ...space, position }
            : space,
      ),
    ),
  };
}

const fail = (message: string) => spacesStore.set((state) => ({ ...state, error: message }));
export const dismissSpaceError = () => spacesStore.set((state) => ({ ...state, error: null }));

// Each reload takes a number, and only the newest answer is applied, so a
// slow reload cannot put back an order a later move already changed.
let reloads = 0;
export async function reloadSpaces() {
  const mine = ++reloads;
  try {
    const spaces = await (await libraryClient()).spaces({});
    if (mine === reloads) {
      const nextSpaces = ordered(spaces);
      spacesStore.set((state) => ({
        ...state,
        spaces: nextSpaces,
        byId: indexById(nextSpaces),
        loaded: true,
      }));
    }
  } catch (error) {
    if (mine === reloads) fail(errorMessage(error));
  }
}

async function attempt<T>(message: string, action: () => Promise<T>) {
  try {
    return await action();
  } catch (error) {
    fail(message);
    notifyError(message, errorMessage(error), "space-error");
    return null;
  }
}

export function createSpace(name: string, kind: SpaceKind, queryText: string) {
  const { spaces } = spacesStore.get();
  return attempt(`Couldn’t create this ${kindName(kind)}.`, async () => {
    const client = await libraryClient();
    // A Regular Space is filled by hand, so a search behind it does not become its query.
    const created = await client.createSpace({
      name: name.trim().slice(0, 80),
      kind,
      color: spaceColors[spaces.length % spaceColors.length],
      query: kind === "smart" && queryText.trim() ? { text: queryText.trim() } : {},
    });
    spacesStore.set((state) => {
      const nextSpaces = ordered([
        ...state.spaces.filter((space) => space.id !== created.id),
        created,
      ]);
      return {
        ...state,
        spaces: nextSpaces,
        byId: indexById(nextSpaces),
      };
    });
    notify(`${kindName(created.kind)} created`, {
      description: created.name,
      subject: { _tag: "Space", space: created },
    });
    return created;
  });
}

function replace(updated: Space) {
  spacesStore.set((state) => {
    const nextSpaces = state.spaces.map((space) => (space.id === updated.id ? updated : space));
    const byId = new Map(state.byId);
    byId.set(updated.id, updated);
    return {
      ...state,
      spaces: nextSpaces,
      byId,
    };
  });
}

export async function renameSpace(space: Space, name: string) {
  const trimmed = name.trim().slice(0, 80);
  if (!trimmed || trimmed === space.name) return true;
  const updated = await attempt(`Couldn’t rename this ${kindName(space.kind)}.`, async () =>
    (await libraryClient()).updateSpace({ id: space.id, name: trimmed }),
  );
  if (updated) {
    replace(updated);
    notify(`${kindName(updated.kind)} renamed`, {
      description: updated.name,
      subject: { _tag: "Space", space: updated },
    });
  }
  return updated !== null;
}

export async function recolorSpace(space: Space, color: SpaceColor) {
  if (color === space.color) return;
  replace({ ...space, color });
  const updated = await attempt(`Couldn’t change this ${kindName(space.kind)}’s color.`, async () =>
    (await libraryClient()).updateSpace({ id: space.id, color }),
  );
  if (updated) replace(updated);
  else replace(space);
}

/**
 * The query a Smart Space's edited search saves, or null when there is nothing to save. Clearing
 * the search keeps the saved one: an empty Smart Space would only repeat Everything. The stored
 * item kind, which no control sets, is kept.
 */
export function editedSpaceQuery(space: Space, text: string): SpaceQuery | null {
  const trimmed = text.trim();
  if (space.kind !== "smart" || !trimmed || trimmed === (space.query.text ?? "").trim())
    return null;
  return { ...space.query, text: trimmed };
}

/** Saves a Smart Space's edited search; true when there was nothing to save or it saved. */
export async function changeSpaceSearch(space: Space, text: string) {
  const query = editedSpaceQuery(space, text);
  if (!query) return true;
  const updated = await attempt("Couldn’t change this Trail’s search.", async () =>
    (await libraryClient()).updateSpace({ id: space.id, query }),
  );
  if (updated) replace(updated);
  return updated !== null;
}

export async function moveSpace(space: Space, direction: -1 | 1) {
  const swap = swapWithNeighbor(spacesStore.get().spaces, space.id, direction);
  if (!swap) return;
  // Shown at once, so quick repeated moves chain off the order on screen.
  spacesStore.set((state) => ({ ...state, spaces: swap.spaces, byId: indexById(swap.spaces) }));
  const mine = ++reloads;
  try {
    const confirmed = await (
      await libraryClient()
    ).swapSpaces({
      firstId: space.id,
      secondId: swap.neighborId,
    });
    if (mine === reloads) {
      const nextSpaces = ordered(confirmed);
      spacesStore.set((state) => ({
        ...state,
        spaces: nextSpaces,
        byId: indexById(nextSpaces),
      }));
    }
  } catch {
    fail(`Couldn’t move this ${kindName(space.kind)}.`);
    void reloadSpaces();
  }
}

/** Deletes the Space only; its items stay in the library. */
export async function deleteSpace(space: Space) {
  const done = await attempt(`Couldn’t delete this ${kindName(space.kind)}.`, async () => {
    await (await libraryClient()).deleteSpace({ id: space.id });
    return true;
  });
  if (!done) return false;
  spacesStore.set((state) => {
    const byId = new Map(state.byId);
    byId.delete(space.id);
    return {
      ...state,
      spaces: state.spaces.filter((candidate) => candidate.id !== space.id),
      byId,
    };
  });
  let restored = false;
  notify(`${kindName(space.kind)} deleted`, {
    id: `space-deleted:${space.id}`,
    description: `${space.name}. Its items are still in your library.`,
    subject: { _tag: "Space", space },
    action: {
      label: "Undo",
      run: async () => {
        const spaces = await (await libraryClient()).restoreSpace({ id: space.id });
        restored = true;
        ++reloads;
        const nextSpaces = ordered(spaces);
        spacesStore.set((state) => ({
          ...state,
          spaces: nextSpaces,
          byId: indexById(nextSpaces),
        }));
      },
    },
    // Kept until Undo is no longer offered, so a restored Space shows its cover and count again.
    onClose: () => {
      if (restored) return;
      forgetSpaceCount(space.id);
      forgetSpaceThumbs(space.id);
    },
  });
  return true;
}

export async function setInSpace(spaceId: string, itemId: string, filed: boolean) {
  return await attempt(
    filed ? "Couldn’t add this to the Pile." : "Couldn’t take this out of the Pile.",
    async () => {
      const client = await libraryClient();
      if (filed) await client.addToSpace({ spaceId, itemId });
      else await client.removeFromSpace({ spaceId, itemId });
      const space = spaceById(spaceId);
      const name = space?.name ?? "the Pile";
      notify(filed ? `Added to ${name}` : `Removed from ${name}`, {
        subject: space && { _tag: "Space", space },
      });
      return true;
    },
  );
}

/** O(1) lookup for a Space by id, backed by the store's index map. */
export const spaceById = (id: string) => spacesStore.get().byId.get(id);

export const useSpaces = () => useSelector(spacesStore, (state) => state.spaces);
export const useSpace = (id: string | null) =>
  useSelector(spacesStore, (state) => (id ? state.byId.get(id) : undefined));
export const useSpaceError = () => useSelector(spacesStore, (state) => state.error);
