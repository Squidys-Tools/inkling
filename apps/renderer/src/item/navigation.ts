import { useRouter } from "@tanstack/react-router";
import { useRef } from "react";
import { createCloseIntent } from "./closeIntent.ts";
import { stepQuietly } from "./itemFlight.ts";

// Each item opened from another item's Similar section is a history step of its own,
// so Back walks through them. Close skips them all: this counts, per history
// entry, how many such steps lie between it and the library. After a reload
// the count is gone, and Close steps back once.
const similarSteps = new Map<string, number>();

export function useItemNavigation() {
  const router = useRouter();
  const closeIntent = useRef(createCloseIntent());
  const current = () => {
    const { __TSR_key: key, __TSR_index: index } = router.state.location.state;
    return { index, steps: (key && similarSteps.get(key)) || 0 };
  };
  return {
    /** Back to the library entry the first item opened from, where the grid kept its scroll. */
    close: () => {
      const location = router.state.location;
      // Fence the intent before history.go: the route stays mounted during its exit flight.
      const key = location.state.__TSR_key ?? `${location.pathname}:${location.state.__TSR_index}`;
      if (!closeIntent.current(key)) return;
      const { index, steps } = current();
      if (index > steps) router.history.go(-(steps + 1));
      else void router.navigate({ to: "/" });
    },
    openSimilar: (id: string) => {
      const { steps } = current();
      void router.navigate({ to: "/item/$id", params: { id } }).then(() => {
        const key = router.state.location.state.__TSR_key;
        if (key) similarSteps.set(key, steps + 1);
      });
    },
    /**
     * To a neighbour in the grid, in place of this item: Back and Close still go where they
     * went from here, so stepping through a hundred items is not a hundred steps back.
     */
    step: (id: string) => {
      const { steps } = current();
      stepQuietly(id);
      void router.navigate({ to: "/item/$id", params: { id }, replace: true }).then(() => {
        const key = router.state.location.state.__TSR_key;
        if (key && steps > 0) similarSteps.set(key, steps);
      });
    },
  };
}

/** Steps back to the page under this one, or to `fallback` when the app opened here. */
export function useStepBack() {
  const router = useRouter();
  return (fallback: () => void) => {
    if (router.state.location.state.__TSR_index > 0) router.history.back();
    else fallback();
  };
}

// Reader and note pages opened from their item's page. Details steps back to that
// page from these instead of stacking a second copy of it on the history.
const openedFromItem = new Set<string>();

export function useReaderNavigation() {
  const router = useRouter();
  return {
    openFromItem: (id: string, to: "/item/$id/read" | "/item/$id/write" = "/item/$id/read") =>
      void router.navigate({ to, params: { id } }).then(() => {
        const key = router.state.location.state.__TSR_key;
        if (key) openedFromItem.add(key);
      }),
    showDetails: (id: string) => {
      const key = router.state.location.state.__TSR_key;
      if (key && openedFromItem.has(key)) router.history.back();
      else void router.navigate({ to: "/item/$id", params: { id }, replace: true });
    },
  };
}
