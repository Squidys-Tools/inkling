import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "inkling-ui/tokens.stylex";
import { useEffect, useState } from "react";
import { useScheme } from "../settings/theme.ts";
import { drawEyes, drawFigure, EYES, EYES_VIEW, FIGURE } from "./draw.ts";
import { type MascotMood, poseFor } from "./mood.ts";
import { browserMotion, type MotionEnvironment, useReducedMotion } from "./motion.ts";
import { MascotPlayer } from "./player.ts";
import { useMascotCanvas } from "./useMascotCanvas.ts";

// One engine for the sidebar figure and the search field's eyes, so the two
// show the same moment and the mascot keeps its clock as it moves between them.
// Initialized lazily on first render so WASM init in main.tsx completes first.
let liveInstance: MascotPlayer | null = null;
function getLive(): MascotPlayer {
  liveInstance ??= new MascotPlayer(browserMotion, {
    state: "inkling-drift",
    expression: "neutre",
  });
  return liveInstance;
}
const paints = {
  dark: { ink: mascotColor.body, paper: null, notification: mascotColor.notification },
  light: { ink: mascotColor.bodyLight, paper: null, notification: mascotColor.notification },
};

/**
 * The live mascot for the sidebar header. Decorative: every mood also shows
 * elsewhere. Pass `visible={false}` while the sidebar is closed: a frame sliding
 * over it still counts as on screen to an IntersectionObserver.
 */
export function Mascot({
  mood,
  size = 44,
  visible = true,
}: {
  mood: MascotMood;
  size?: number;
  visible?: boolean;
}) {
  const reducedMotion = useReducedMotion();
  const paint = paints[useScheme()];
  const { busy, face } = mood;
  const live = getLive();
  useEffect(
    () => live.setPose(poseFor({ busy, face }, reducedMotion)),
    [busy, face, live, reducedMotion],
  );
  const ref = useMascotCanvas(
    live,
    size,
    size,
    visible,
    (ctx, frame) => drawFigure(ctx, frame, paint),
    { skipStill: FIGURE },
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      // At rest the figure holds still; a pointer over it wakes it up.
      onPointerEnter={() => live.wake()}
      onPointerMove={() => live.wake()}
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

// Reduced motion stops the clock, so a still figure paints once and runs no frame loop.
const stillMotion: MotionEnvironment = { ...browserMotion, reducedMotion: () => true };

/** The mascot at rest, as a picture: its own engine, painted once, never moving. */
export function MascotStill({ size }: { size: number }) {
  const paint = paints[useScheme()];
  const [player] = useState(
    () => new MascotPlayer(stillMotion, { state: "inkling-drift", expression: "neutre" }),
  );
  const ref = useMascotCanvas(player, size, size, true, (ctx, frame) =>
    drawFigure(ctx, frame, paint),
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

/** The live mascot's eyes, for the search field while it has focus. `bobbing` while the user types. */
export function MascotEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  const height = (size * EYES_VIEW.height) / EYES_VIEW.width;
  const { ink } = paints[useScheme()];
  const live = getLive();
  // The eyes show only while search has focus: the user is interacting, so
  // they keep moving for as long as they are on screen.
  const ref = useMascotCanvas(live, size, height, true, (ctx, frame) => drawEyes(ctx, frame, ink), {
    live: true,
    // Every paint here redraws the top bar over the grid, so only visible steps get one.
    skipStill: EYES,
  });
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, height), bobbing && styles.bob)}
    />
  );
}

const bob = stylex.keyframes({
  "0%, 100%": { transform: "translateY(0)" },
  "50%": { transform: "translateY(-1.5px)" },
});

const styles = stylex.create({
  canvas: { display: "block", flexShrink: 0 },
  size: (width: number, height: number) => ({ width, height }),
  bob: {
    animationName: { default: bob, "@media (prefers-reduced-motion: reduce)": "none" },
    animationDuration: "0.9s",
    animationTimingFunction: "ease-in-out",
    animationIterationCount: "infinite",
  },
});
