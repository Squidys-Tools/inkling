import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { drawFigure } from "../../../renderer/src/mascot/draw.ts";
import {
  browserMotion,
  type MotionEnvironment,
  useReducedMotion,
} from "../../../renderer/src/mascot/motion.ts";
import { MascotPlayer, type MascotPose } from "../../../renderer/src/mascot/player.ts";
import { useMascotCanvas } from "../../../renderer/src/mascot/useMascotCanvas.ts";
import { LiveBlotMesh } from "./LiveBlotMesh.tsx";
import { MESH_ENABLED } from "../../../renderer/src/mascot/mesh/enabled.ts";

/** The mesh anim behind a shipped state and face, for the prototype renderer. */
function meshPose({ state, expression }: MascotPose) {
  if (state === "notify" || state === "idle" || state === "wink")
    return { anim: state, face: expression };
  return { anim: expression === "neutre" ? "drift" : "welcome", face: expression };
}

export const pose = {
  calm: { state: "inkling-drift", expression: "neutre" },
  busy: { state: "notify", expression: "attentif" },
  attentive: { state: "inkling-drift-faced", expression: "attentif" },
  curious: { state: "inkling-drift-faced", expression: "curieux" },
  sad: { state: "inkling-drift-faced", expression: "triste" },
  wink: { state: "inkling-drift-faced", expression: "heureux" },
} satisfies Record<string, MascotPose>;

type Face = MascotPose["expression"];

// Only the drift states move on their own; the app's other states hold a pose, and
// plain `inkling-drift` ignores the expression. So a blot always drifts, and wears
// its face through `inkling-drift-faced`, whose neutral face sits rounder than the
// sidebar's.
const drifting = (expression: Face): MascotPose =>
  expression === "neutre"
    ? { state: "inkling-drift", expression }
    : { state: "inkling-drift-faced", expression };

// `notify` holds still too, so a busy blot drifts and borrows the blue dot, and the
// notch around it, from one frame of it.
const notify = new MascotPlayer(browserMotion, { state: "notify", expression: "neutre" }).current;
const withDot = (frame: typeof notify) => ({ ...frame, notif: notify.notif, notch: notify.notch });

const tones = {
  bone: { ink: mascotColor.body, paper: null, notification: mascotColor.notification },
  ink: {
    ink: mascotColor.siteInk,
    paper: mascotColor.siteEye,
    notification: mascotColor.notification,
  },
  cream: {
    ink: mascotColor.siteCream,
    paper: mascotColor.siteInk,
    notification: mascotColor.notification,
  },
};

// The face a blot pulls while the pointer is over it; any other face turns excited.
const play: Partial<Record<Face, Face>> = {
  attentif: "surpris",
  mefiant: "surpris",
  excite: "surpris",
  confus: "surpris",
  blase: "surpris",
  somnolent: "surpris",
};
const HOVER_SPEED = 1.6;

// Idle drift is slow, so a blot paints every other display frame: it looks the
// same and halves the work of a canvas that never rests while it is on screen.
const frames = new Map<number, number>();
let issued = 0;
const everyOtherFrame: MotionEnvironment = {
  ...browserMotion,
  requestFrame: (callback) => {
    const id = ++issued;
    let skip = true;
    const step = (ms: number) => {
      if (skip) {
        skip = false;
        frames.set(id, requestAnimationFrame(step));
        return;
      }
      frames.delete(id);
      callback(ms);
    };
    frames.set(id, requestAnimationFrame(step));
    return id;
  },
  cancelFrame: (id) => {
    cancelAnimationFrame(frames.get(id) ?? 0);
    frames.delete(id);
  },
};

const unit = (n: number) => Math.max(-1, Math.min(1, n));
const phoneQuery = "(max-width: 599px)";
const subscribe = (listener: () => void) => {
  const media = window.matchMedia(phoneQuery);
  media.addEventListener("change", listener);
  return () => media.removeEventListener("change", listener);
};

/**
 * The app's mascot on a canvas. It keeps drifting as the app's idle mascot does, without
 * resting, while it is on screen, and turns excited and hops while the pointer is over it.
 */
export function LiveBlot(props: {
  pose: MascotPose;
  size: number;
  fluid?: string;
  phoneSize?: number;
  follow?: boolean;
  tone?: keyof typeof tones;
  shadow?: boolean;
  style?: stylex.StyleXStyles;
}) {
  if (MESH_ENABLED) return <LiveBlotMesh {...props} pose={meshPose(props.pose)} />;
  return <CanvasBlot {...props} />;
}

function CanvasBlot({
  pose: { state, expression },
  size,
  fluid,
  phoneSize,
  follow = false,
  tone = "bone",
  style,
}: {
  pose: MascotPose;
  /** CSS pixels, or the largest size when `fluid` sets the box. */
  size: number;
  fluid?: string;
  phoneSize?: number;
  follow?: boolean;
  tone?: keyof typeof tones;
  style?: stylex.StyleXStyles;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const reduced = useReducedMotion();
  const [hovered, setHovered] = useState(false);
  const [player] = useState(() => new MascotPlayer(everyOtherFrame, drifting(expression)));
  const phone = useSyncExternalStore(
    subscribe,
    () => window.matchMedia(phoneQuery).matches,
    () => false,
  );
  const side = phone ? (phoneSize ?? size) : size;
  const excited = hovered && !reduced;
  useEffect(() => {
    player.setPose(drifting(excited ? (play[expression] ?? "excite") : expression));
    player.setSpeed(excited ? HOVER_SPEED : 1);
  }, [player, expression, excited]);
  useEffect(() => {
    if (!follow) return;
    const move = (e: PointerEvent) => {
      if (browserMotion.reducedMotion()) return;
      const r = box.current?.getBoundingClientRect();
      if (!r || r.bottom < 0 || r.top > window.innerHeight) return;
      player.setLook({
        yaw: unit((e.clientX - r.left - r.width / 2) / 520) * 30,
        pitch: -unit((e.clientY - r.top - r.height / 2) / 420) * 24,
        mix: 1,
        wander: 0.35,
      });
    };
    window.addEventListener("pointermove", move, { passive: true });
    return () => window.removeEventListener("pointermove", move);
  }, [follow, player]);
  const paint = tones[tone];
  const busy = state === "notify";
  const ref = useMascotCanvas(
    player,
    side,
    side,
    true,
    (ctx, layer, frame) => drawFigure(ctx, layer, busy ? withDot(frame) : frame, paint),
    { live: true },
  );
  return (
    <span
      ref={box}
      onPointerEnter={(e) => e.pointerType !== "touch" && setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      {...stylex.props(
        styles.box,
        fluid ? styles.fluid(fluid) : styles.size(size, phoneSize ?? size),
        style,
      )}
    >
      <canvas
        ref={ref}
        aria-hidden="true"
        {...stylex.props(styles.canvas, excited && styles.hop)}
      />
    </span>
  );
}

const styles = stylex.create({
  box: { display: "block", flexShrink: 0 },
  size: (size: number, phone: number) => ({
    width: { default: size, "@media (max-width: 599px)": phone },
    height: { default: size, "@media (max-width: 599px)": phone },
  }),
  fluid: (size: string) => ({ width: size, height: size }),
  canvas: {
    display: "block",
    width: "100%",
    height: "100%",
    transitionProperty: "transform",
    transitionDuration: { default: "0.32s", "@media (prefers-reduced-motion: reduce)": "0s" },
    transitionTimingFunction: "cubic-bezier(0.34, 1.56, 0.64, 1)",
  },
  hop: { transform: "translateY(-5%) scale(1.05)" },
});
