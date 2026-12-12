import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useSyncExternalStore } from "react";
import { browserMotion, type MotionEnvironment, useReducedMotion } from "../motion.ts";
import type { MascotMood } from "../mood.ts";
import { eyesCrop, MeshPlayer, type MeshPose } from "./player.ts";
import { drawMesh, drawMeshEyes, type Ink } from "./render.ts";
import { meshPoseFor } from "./data.ts";
import { ALWAYS_ALIVE } from "./enabled.ts";
import type { Frame } from "./geometry";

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

type Dirty = { left: number; top: number; right: number; bottom: number } | null;
type Paint = (ctx: CanvasRenderingContext2D, frame: Frame, previous: Dirty) => Dirty | void;

function useMeshCanvas(
  player: MeshPlayer,
  width: number,
  height: number,
  visible: boolean,
  paint: Paint,
  { live = false }: { live?: boolean } = {},
) {
  const ratio = useSyncExternalStore(
    subscribePixelRatio,
    () => window.devicePixelRatio,
    () => 1,
  );
  return (canvas: HTMLCanvasElement | null) => {
    if (!canvas || !visible) return;
    // The backing store is capped: past 2x the eye cannot tell, and the welcome
    // canvas at 860px pays for every extra pixel twice (bitmap plus GPU copy).
    const pixelWidth = Math.round(width * Math.min(ratio, 2));
    const pixelHeight = Math.round(height * Math.min(ratio, 2));
    if (canvas.width !== pixelWidth) canvas.width = pixelWidth;
    if (canvas.height !== pixelHeight) canvas.height = pixelHeight;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let previous: Dirty = null;
    const attachment = player.attach(
      (frame) => {
        const next = paint(ctx, frame, previous);
        if (next !== undefined) previous = next;
      },
      { live },
    );
    const observer = new IntersectionObserver(([entry]) => {
      if (entry) attachment.setVisible(entry.isIntersecting);
    });
    observer.observe(canvas);
    return () => {
      observer.disconnect();
      attachment.detach();
    };
  };
}

const figurePaint: Ink = {
  ink: mascotColor.body,
  paper: null,
  notification: mascotColor.notification,
};
const portraitPaint: Ink = {
  ink: mascotColor.portraitInk,
  paper: mascotColor.portraitPaper,
  notification: mascotColor.notification,
};

const liveMesh = new MeshPlayer(
  browserMotion,
  { anim: "drift", face: "neutre" },
  {
    fps: 30,
    alive: ALWAYS_ALIVE,
  },
);

export function MeshMascot({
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
    () => liveMesh.setPose(meshPoseFor({ busy, face }, reducedMotion)),
    [busy, face, reducedMotion],
  );
  const ref = useMeshCanvas(liveMesh, size, size, visible, (ctx, frame, previous) =>
    drawMesh(ctx, frame, figurePaint, previous),
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      onPointerEnter={() => liveMesh.wake()}
      onPointerMove={() => liveMesh.wake()}
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

export function MeshStill({ size }: { size: number }) {
  const ref = useMeshCanvas(stillPlayer, size, size, true, (ctx, frame) =>
    drawMesh(ctx, frame, figurePaint, null),
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

const stillMotion: MotionEnvironment = { ...browserMotion, reducedMotion: () => true };
const stillPlayer = new MeshPlayer(stillMotion, { anim: "drift", face: "neutre" }, { fps: 30 });

const eyesPaint = (ctx: CanvasRenderingContext2D, frame: Frame) =>
  drawMeshEyes(ctx, frame, mascotColor.body, eyesCrop(frame));

export function MeshEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  const height = (size * 80) / 78;
  const ref = useMeshCanvas(liveMesh, size, height, true, eyesPaint, { live: true });
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, height), bobbing && styles.bob)}
    />
  );
}

export function MeshPortrait({
  size,
  expression,
  look,
  speed = 1,
}: {
  size: number;
  expression: string;
  look: { yaw: number; pitch: number };
  speed?: number;
}) {
  const ref = useMeshCanvas(portraitPlayer, size, size, true, (ctx, frame, previous) =>
    drawMesh(ctx, frame, portraitPaint, previous),
  );
  useEffect(() => {
    portraitPlayer.setPose({ anim: "welcome", face: expression as MeshPose["face"] });
  }, [expression]);
  useEffect(() => portraitPlayer.setSpeed(speed), [speed]);
  useEffect(
    () => portraitPlayer.setLook({ yaw: look.yaw, pitch: look.pitch, mix: 1, wander: 0.35 }),
    [look.yaw, look.pitch],
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

const portraitPlayer = new MeshPlayer(
  browserMotion,
  { anim: "welcome", face: "neutre" },
  { fps: 20 },
);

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
