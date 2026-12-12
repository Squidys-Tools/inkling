import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useSyncExternalStore } from "react";
import type { MascotMood } from "../mood.ts";
import { poseFor } from "../mood.ts";
import { useReducedMotion } from "../motion.ts";
import { EYE_CROP } from "./evaluate.ts";
import { FieldSurface } from "./surface.ts";

/** One surface per canvas element, kept across StrictMode's remount. */
const surfaces = new WeakMap<HTMLCanvasElement, FieldSurface>();

// A resolution query matches one ratio only, so each change re-arms it for the new one.
function subscribePixelRatio(listener: () => void) {
  let query: MediaQueryList | undefined;
  const onChange = () => {
    watch();
    listener();
  };
  const watch = () => {
    query?.removeEventListener("change", onChange);
    query = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    query.addEventListener("change", onChange);
  };
  watch();
  return () => query?.removeEventListener("change", onChange);
}

function usePixelRatio() {
  return useSyncExternalStore(
    subscribePixelRatio,
    () => window.devicePixelRatio,
    () => 1,
  );
}

/**
 * Binds a canvas to a surface: size, on-screen state and teardown. A canvas that
 * has been handed to a worker cannot be taken back, so a remount reuses the
 * surface the element already has.
 */
export function useFieldSurface(
  create: (canvas: HTMLCanvasElement) => FieldSurface,
  width: number,
  height: number,
  visible: boolean,
) {
  const surface = useRef<FieldSurface | null>(null);
  const onScreen = useRef(true);
  const opened = useRef(false);
  const ratio = usePixelRatio();

  useEffect(() => {
    surface.current?.setVisible(visible && onScreen.current);
  }, [visible]);

  useEffect(() => {
    surface.current?.setSize(Math.round(width * ratio), Math.round(height * ratio));
  }, [width, height, ratio]);

  const bind = (canvas: HTMLCanvasElement | null) => {
    if (!canvas) return;
    const current = (surface.current ??= create(canvas));
    current.setSize(Math.round(width * ratio), Math.round(height * ratio));
    // Only the first attach may show it: React re-invokes an inline ref on every
    // render, and re-asserting "visible" there would restart a figure the
    // IntersectionObserver had already stopped.
    if (opened.current) return;
    current.setVisible(visible && onScreen.current);
    opened.current = true;
    const observer = new IntersectionObserver(([entry]) => {
      onScreen.current = entry?.isIntersecting ?? true;
      current.setVisible(visible && onScreen.current);
    });
    observer.observe(canvas);
  };
  return { bind, surface };
}

export function surfaceFor(
  canvas: HTMLCanvasElement,
  options: {
    eyesOnly?: boolean;
    live?: boolean;
    ink: string;
    pose: { state: string; expression: string };
  },
) {
  const existing = surfaces.get(canvas);
  if (existing) return existing;
  const surface = new FieldSurface(canvas, options, options.pose);
  surfaces.set(canvas, surface);
  return surface;
}

/** The live mascot for the sidebar header, drawn by the ink field. */
export function FieldMascot({
  mood,
  size = 44,
  visible = true,
}: {
  mood: MascotMood;
  size?: number;
  visible?: boolean;
}) {
  const reducedMotion = useReducedMotion();
  const pose = poseFor({ busy: mood.busy, face: mood.face }, reducedMotion);
  const { bind, surface } = useFieldSurface(
    (canvas) =>
      surfaceFor(canvas, {
        ink: mascotColor.body,
        pose: { state: pose.state, expression: pose.expression },
      }),
    size,
    size,
    visible,
  );
  useEffect(() => {
    surface.current?.setPose({ state: pose.state, expression: pose.expression });
    surface.current?.wake();
  }, [pose.state, pose.expression, surface]);
  return (
    <canvas
      ref={bind}
      aria-hidden="true"
      onPointerEnter={() => surface.current?.wake()}
      onPointerMove={() => surface.current?.wake()}
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

/** The search field's eyes, drawn by the ink field. */
export function FieldEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  const height = (size * EYE_CROP.halfH) / EYE_CROP.halfW;
  const { bind } = useFieldSurface(
    (canvas) =>
      surfaceFor(canvas, {
        ink: mascotColor.body,
        eyesOnly: true,
        live: true,
        pose: { state: "inkling-drift", expression: "drift" },
      }),
    size,
    height,
    true,
  );
  return (
    <canvas
      ref={bind}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, height), bobbing && styles.bob)}
    />
  );
}

/** The mascot at rest, painted once, for the settings panel. */
export function FieldStill({ size }: { size: number }) {
  const { bind } = useFieldSurface(
    (canvas) =>
      surfaceFor(canvas, {
        ink: mascotColor.body,
        pose: { state: "inkling-drift", expression: "drift" },
      }),
    size,
    size,
    true,
  );
  return (
    <canvas
      ref={bind}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

/** The big welcome portrait: drifts, blinks and holds a look through any face. */
export function FieldPortrait({
  size,
  expression,
  look,
}: {
  size: number;
  expression: string;
  look: { yaw: number; pitch: number };
  /** kept for call sites that pass it; the field's speed is its state data */
  speed?: number;
}) {
  const { bind, surface } = useFieldSurface(
    (canvas) =>
      surfaceFor(canvas, {
        ink: mascotColor.portraitInk,
        pose: { state: "inkling-drift-faced", expression },
      }),
    size,
    size,
    true,
  );
  useEffect(() => {
    surface.current?.setPose({ state: "inkling-drift-faced", expression });
    surface.current?.wake();
  }, [expression, surface]);
  const { yaw, pitch } = look;
  useEffect(() => {
    surface.current?.setLook({ yaw, pitch, mix: 1, wander: 0.35 });
  }, [yaw, pitch, surface]);
  return (
    <canvas
      ref={bind}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, size))}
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
