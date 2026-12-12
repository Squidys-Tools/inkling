import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { browserMotion, type MotionEnvironment, useReducedMotion } from "../motion.ts";
import type { MascotMood } from "../mood.ts";
import { eyesCrop, MeshPlayer, type MeshPose } from "./player.ts";
import { drawMesh, drawMeshEyes, type Ink } from "./render.ts";
import { meshPoseFor } from "./data.ts";
import { ALWAYS_ALIVE, MESH_WORKER } from "./enabled.ts";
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
  {
    live = false,
    fps,
    gate,
    minMove,
  }: { live?: boolean; fps?: number; gate?: "body" | "eyes"; minMove?: number } = {},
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
      { live, fps, gate, minMove },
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

export function MeshMascot(props: { mood: MascotMood; size?: number; visible?: boolean }) {
  return MESH_WORKER ? <WorkerMascot {...props} /> : <MainMascot {...props} />;
}

/** The experiment: the same figure, posed here and drawn on a transferred canvas in a worker. */
function WorkerMascot({
  mood,
  size = 44,
  visible = true,
}: {
  mood: MascotMood;
  size?: number;
  visible?: boolean;
}) {
  const reducedMotion = useReducedMotion();
  const worker = useRef<Worker | null>(null);
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null);
  useEffect(() => {
    if (!canvas) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size * ratio);
    canvas.height = Math.round(size * ratio);
    const instance = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    const offscreen = canvas.transferControlToOffscreen();
    instance.postMessage(
      {
        type: "init",
        canvas: offscreen,
        pose: meshPoseFor(mood, reducedMotion),
        reducedMotion,
        ink: figurePaint,
      },
      [offscreen],
    );
    instance.onmessage = (message) => {
      (globalThis as unknown as { __wk?: unknown }).__wk = message.data;
    };
    instance.onerror = (error) => {
      (globalThis as unknown as { __wk?: unknown }).__wk = {
        error: String(error.message ?? error),
      };
    };
    worker.current = instance;
    return () => {
      instance.terminate();
      worker.current = null;
    };
    // The canvas element is fixed for the life of the component.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canvas]);
  useEffect(() => {
    worker.current?.postMessage({ type: "mood", mood, reducedMotion });
  }, [mood, reducedMotion]);
  // The worker has no IntersectionObserver of its own: it stops when the canvas
  // leaves the viewport or the page is hidden, exactly as the main path does.
  useEffect(() => {
    if (!canvas) return;
    const post = () => {
      const onScreen = !document.hidden && canvas.getBoundingClientRect().bottom > 0;
      worker.current?.postMessage({ type: "visible", visible: visible && onScreen });
    };
    const observer = new IntersectionObserver(([entry]) => {
      worker.current?.postMessage({
        type: "visible",
        visible: visible && (entry?.isIntersecting ?? false) && !document.hidden,
      });
    });
    observer.observe(canvas);
    document.addEventListener("visibilitychange", post);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", post);
    };
  }, [canvas, visible]);
  return (
    <canvas
      ref={setCanvas}
      aria-hidden="true"
      onPointerEnter={() => worker.current?.postMessage({ type: "wake" })}
      onPointerMove={() => worker.current?.postMessage({ type: "wake" })}
      {...stylex.props(styles.canvas, styles.size(size, size))}
    />
  );
}

function MainMascot({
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

const EYES_FPS = 10;
const EYES_MIN_MOVE = 1;

const eyesPaint = (ctx: CanvasRenderingContext2D, frame: Frame) =>
  drawMeshEyes(ctx, frame, mascotColor.body, eyesCrop(frame));

export function MeshEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  const height = (size * 80) / 78;
  // The eyes are 22 px of slow gaze: they repaint on their own slower budget
  // and skip a frame the gaze barely moved, so the search field does not pay
  // 30 commits a second for a figure nobody can see move that fast.
  const ref = useMeshCanvas(liveMesh, size, height, true, eyesPaint, {
    live: true,
    fps: EYES_FPS,
    gate: "eyes",
    minMove: EYES_MIN_MOVE,
  });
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
