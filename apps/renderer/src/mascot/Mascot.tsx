import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useState } from "react";
import { drawEyes, drawFigure, EYES_VIEW } from "./draw.ts";
import { type MascotMood, poseFor } from "./mood.ts";
import { browserMotion, type MotionEnvironment, useReducedMotion } from "./motion.ts";
import { MascotPlayer } from "./player.ts";
import { useMascotCanvas } from "./useMascotCanvas.ts";
import { FieldEyes, FieldMascot, FieldStill } from "./field/FieldMascot.tsx";
import { fieldMascotUsable } from "./field/seam.ts";

// One engine for the sidebar figure and the search field's eyes, so the two
// show the same moment and the mascot keeps its clock as it moves between them.
const live = new MascotPlayer(browserMotion, { state: "inkling-drift", expression: "neutre" });
const paint = { ink: mascotColor.body, paper: null, notification: mascotColor.notification };

/**
 * The live mascot for the sidebar header. Decorative: every mood also shows
 * elsewhere. Pass `visible={false}` while the sidebar is closed: a frame sliding
 * over it still counts as on screen to an IntersectionObserver.
 */
export function Mascot(props: { mood: MascotMood; size?: number; visible?: boolean }) {
  // SEAM: the prototype's ink field behind a flag; the legacy canvas engine is
  // the default path and stays byte-for-byte what shipped.
  if (fieldMascotUsable()) return <FieldMascot {...props} />;
  return <CanvasMascot {...props} />;
}

function CanvasMascot({
  mood,
  size = 44,
  visible = true,
}: {
  mood: MascotMood;
  size?: number;
  visible?: boolean;
}) {
  const reducedMotion = useReducedMotion();
  const { busy, face } = mood;
  useEffect(
    () => live.setPose(poseFor({ busy, face }, reducedMotion)),
    [busy, face, reducedMotion],
  );
  const ref = useMascotCanvas(live, size, size, visible, (ctx, layer, frame) =>
    drawFigure(ctx, layer, frame, paint),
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
  if (fieldMascotUsable()) return <FieldStill size={size} />;
  return <CanvasMascotStill size={size} />;
}

function CanvasMascotStill({ size }: { size: number }) {
  const [player] = useState(
    () => new MascotPlayer(stillMotion, { state: "inkling-drift", expression: "neutre" }),
  );
  const ref = useMascotCanvas(player, size, size, true, (ctx, layer, frame) =>
    drawFigure(ctx, layer, frame, paint),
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
  if (fieldMascotUsable()) return <FieldEyes size={size} bobbing={bobbing} />;
  return <CanvasMascotEyes size={size} bobbing={bobbing} />;
}

function CanvasMascotEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  const height = (size * EYES_VIEW.height) / EYES_VIEW.width;
  // The eyes show only while search has focus: the user is interacting, so
  // they keep moving for as long as they are on screen.
  const ref = useMascotCanvas(
    live,
    size,
    height,
    true,
    (ctx, _layer, frame) => drawEyes(ctx, frame, mascotColor.body),
    { live: true },
  );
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
