// The whole mascot, authored here as films. Every surface plays one of these;
// there is no other source of motion. A new state is a film; a new expression is
// a row in `faces.ts`; a new extreme is a few keyframes.

import type { Film } from "./timeline";
import { track } from "./timeline";

const key = (
  t: number,
  value: number | string,
  ease: Parameters<typeof track>[1][number]["ease"] = "easeInOut",
) => ({ t, value, ease });

export const FILMS: Film[] = [
  {
    // The sidebar's calm figure: the drink stirs, one turn every 24 s; here a
    // seamless 4 s slice with the engine's own blink calendar baked in.
    id: "calm",
    duration: 4,
    loop: true,
    state: "inkling-drift",
    expression: "neutre",
    tracks: [track("squash", [key(0, 0), key(2, 0.012), key(4, 0)])],
  },
  {
    // Jobs running. The old figure froze on a static dot between two 4 s bursts;
    // the dot now breathes cheaply because the whole loop is baked.
    id: "busy",
    duration: 2.6,
    loop: true,
    state: "notify",
    expression: "neutre",
    tracks: [
      track("squash", [key(0, 0), key(1.3, 0.028), key(2.6, 0)]),
      track("lean", [key(0, 0.12), key(1.3, -0.12), key(2.6, 0.12)]),
    ],
  },
  {
    // Capture failed. Sadness used to be eyes only; now the body itself gives
    // way under the same keyframes, which the old star-shaped body could not do.
    id: "sad",
    duration: 4.4,
    loop: true,
    state: "idle",
    expression: "triste",
    tracks: [
      track("sag", [key(0, 0.34), key(1.2, 0.46), key(2.6, 0.4), key(4.4, 0.34)]),
      track("overhang", [key(0, 0.22), key(2.6, 0.34), key(4.4, 0.22)]),
      track("drip", [key(0, 0.06), key(2.2, 0.12), key(4.4, 0.06)]),
    ],
  },
  {
    // Reduced motion: one painted frame, chosen from this film so the still is
    // the same figure every other surface shows.
    id: "still",
    duration: 6,
    loop: true,
    state: "inkling-sway",
    expression: "neutre",
    tracks: [],
  },
  {
    // Welcome tour: one drift, four faces, the same 6.2 s beat the app used.
    id: "welcome",
    duration: 24.8,
    loop: true,
    state: "inkling-drift-faced",
    expression: "neutre",
    look: { yaw: 15, pitch: 24 },
    tracks: [
      track("expression", [
        key(0, "neutre", "hold"),
        key(6.2, "curieux", "hold"),
        key(12.4, "heureux", "hold"),
        key(18.6, "attentif", "hold"),
        key(24.8, "neutre", "hold"),
      ]),
    ],
  },
  {
    // Site hero. Pointer look is not baked: the runtime pauses on the frame it
    // is showing and draws the live eyes over it (see `BakedMascot`).
    id: "hero",
    duration: 8,
    loop: true,
    state: "inkling-drift",
    expression: "neutre",
    tracks: [track("squash", [key(0, 0), key(4, 0.016), key(8, 0)])],
  },
  {
    // The site's 92-340 px mood blots. One line each, no engine work.
    id: "attentive",
    duration: 8,
    loop: true,
    state: "inkling-drift",
    expression: "attentif",
    tracks: [track("squash", [key(0, 0), key(4, 0.016), key(8, 0)])],
  },
  {
    id: "curious",
    duration: 8,
    loop: true,
    state: "inkling-drift",
    expression: "curieux",
    tracks: [track("squash", [key(0, 0), key(4, 0.016), key(8, 0)])],
  },
  {
    id: "wink",
    duration: 8,
    loop: true,
    state: "wink",
    expression: "neutre",
    tracks: [],
  },
  {
    // The two extremes. Both are only keyframes.
    id: "explosion",
    duration: 3.4,
    loop: true,
    state: "inkling-drift",
    expression: "neutre",
    tracks: [
      track("expression", [
        key(0, "neutre", "hold"),
        key(0.5, "surpris", "hold"),
        key(1.9, "heureux", "hold"),
        key(2.6, "neutre", "hold"),
        key(3.4, "neutre", "hold"),
      ]),
      track("burst", [
        key(0, 0, "easeIn"),
        key(0.5, 1, "easeOut"),
        key(0.9, 1, "easeInOut"),
        key(1.9, 0, "easeOutBack"),
        key(3.4, 0),
      ]),
      track("scatter", [
        key(0, 0),
        key(0.42, 0.9, "easeOut"),
        key(1.1, 0.8, "easeIn"),
        key(1.9, 0),
        key(3.4, 0),
      ]),
      track("spin", [key(0, 0), key(0.6, 1, "easeOut"), key(1.4, 0.6, "easeIn"), key(1.9, 0)]),
    ],
  },
  {
    id: "droopy",
    duration: 4.6,
    loop: true,
    state: "idle",
    expression: "triste",
    tracks: [
      track("sag", [
        key(0, 0.1),
        key(1.6, 0.92, "easeOut"),
        key(3.2, 0.86),
        key(4.6, 0.1, "easeIn"),
      ]),
      track("drip", [key(0, 0), key(1.8, 1, "easeOut"), key(3.4, 0.9), key(4.6, 0)]),
      track("overhang", [key(0, 0), key(1.6, 1, "easeOut"), key(3.2, 0.95), key(4.6, 0)]),
      track("lean", [key(0, 0), key(1.6, 0.22), key(3.2, 0.18), key(4.6, 0)]),
    ],
  },
  {
    // NEW STATE (authored as a film, no engine change): the ink tide — a slow
    // lean-and-swell with the appraising face, i.e. a state whose whole motion
    // and expression come from this file.
    id: "tide",
    duration: 7.4,
    loop: true,
    state: "inkling-drift-faced",
    expression: "appraising",
    look: { yaw: 15, pitch: 24 },
    tracks: [
      track("lean", [key(0, -0.28), key(3.7, 0.28), key(7.4, -0.28)]),
      track("squash", [key(0, 0), key(1.85, 0.03), key(3.7, 0), key(5.55, 0.03), key(7.4, 0)]),
      track("overhang", [key(0, 0.06), key(3.7, -0.04), key(7.4, 0.06)]),
    ],
  },
];

export const FILM_BY_ID = new Map(FILMS.map((film) => [film.id, film]));

/** The five product states, plus both extremes and the new state, in selector order. */
export const FILM_ORDER = [
  "calm",
  "busy",
  "sad",
  "still",
  "welcome",
  "hero",
  "explosion",
  "droopy",
  "tide",
] as const;
