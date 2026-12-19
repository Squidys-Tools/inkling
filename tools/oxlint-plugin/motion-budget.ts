// Every way the app can draw frame after frame, by file. inkling/motion-budget fails a file whose
// count of frame requests, timers, card-loop runs or endless animations differs from its entry here,
// so a new loop cannot land without a reviewer reading why it may run.

// AGENTS.md rule 2: the only things allowed to repaint continuously. Change it only with that rule.
export const repaintAllowance = {
  mascot: "the mascot",
  indexingRing: "the sidebar's ring while an upgrade builds the search index",
  newCard:
    "the card of a newly captured item while its first jobs run, within the caps in cardFx.ts",
  downloadBar: "the sidebar's download bar while a download runs",
  toastCountdown: "a toast's countdown line while its timer runs",
} as const;

type Counts = {
  /** `requestAnimationFrame` calls. */
  frames?: number;
  /** `setInterval` calls. */
  intervals?: number;
  /** Runs on cardFx.ts's shared frame loop: `animate` and `animateUncapped`. */
  cardLoop?: number;
  /** Endless CSS animations, and Web Animations with `iterations: Infinity`. */
  endless?: number;
};

type Entry = Counts &
  (
    | { repaints: keyof typeof repaintAllowance; why: string }
    // Frame requests that end on their own: say what ends them.
    | { ends: string }
    // Repaints outside rule 2 that a maintainer has yet to rule on.
    | { unresolved: string }
  );

export const motionBudget: Record<string, Entry> = {
  "apps/renderer/src/cards/cardFx.ts": {
    frames: 2,
    repaints: "newCard",
    why: "The shared loop behind `animate`, which caps canvases at eight and draws once under reduced motion.",
  },
  "apps/renderer/src/cards/CardState.tsx": {
    cardLoop: 2,
    endless: 1,
    repaints: "newCard",
    why: "The ring and reveal canvases, and the beam, which takes a beamSlot and stops under reduced motion.",
  },
  "apps/renderer/src/shell/IndexingRing.tsx": {
    cardLoop: 1,
    repaints: "indexingRing",
    why: "Draws the card ring at sidebar size on the capped loop; still under reduced motion.",
  },
  "apps/renderer/src/shell/GooLiquid.tsx": {
    cardLoop: 1,
    repaints: "downloadBar",
    why: "Mounted only while a download runs; redraws per progress step under reduced motion.",
  },
  "apps/renderer/src/mascot/motion.ts": {
    frames: 1,
    repaints: "mascot",
    why: "The mascot player's frame clock; under reduced motion it sways instead of drifting.",
  },
  "apps/renderer/src/mascot/Mascot.tsx": {
    endless: 1,
    repaints: "mascot",
    why: "The mascot's bob, off under reduced motion.",
  },
  "apps/renderer/src/onboarding/WelcomeMascot.tsx": {
    intervals: 1,
    repaints: "mascot",
    why: "Steps the welcome mascot through its faces; not started under reduced motion.",
  },
  "apps/renderer/src/onboarding/GridReveal.tsx": {
    frames: 2,
    ends: "Once the picture has loaded and its split has settled.",
  },
  "apps/renderer/src/onboarding/ReadsPictures.tsx": {
    frames: 2,
    endless: 1,
    ends: "The scan stops once every line has resolved; the caret unmounts when typing ends.",
  },
  "apps/renderer/src/onboarding/MemoryMatch.tsx": {
    endless: 1,
    ends: "The caret unmounts when typing ends.",
  },
  "apps/renderer/src/item/useOpenMotion.ts": {
    frames: 1,
    ends: "One frame, so the cards under the item view have rects before the flight home.",
  },
  "apps/renderer/src/libraryView/SearchBar.tsx": {
    frames: 1,
    ends: "One frame, to focus the field after navigating home.",
  },
  "apps/renderer/src/onboarding/KeptFloating.tsx": {
    frames: 2,
    unresolved:
      "Welcome screen two orbits its cards for as long as the screen shows (not under reduced motion). Rule 2 does not list it.",
  },
};
