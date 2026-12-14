import * as stylex from "@stylexjs/stylex";
import { downloadColor, mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { MeshPlayer, type MeshPose } from "../../../renderer/src/mascot/mesh/player.ts";
import { drawMesh, type Ink } from "../../../renderer/src/mascot/mesh/render.ts";
import type { Frame } from "../../../renderer/src/mascot/mesh/geometry.ts";
import { browserMotion, useReducedMotion } from "../../../renderer/src/mascot/motion.ts";

// The face a blot pulls while the pointer is over it; any other face turns excited.
const play: Partial<Record<MeshPose["face"], MeshPose["face"]>> = {
  attentif: "surpris",
  mefiant: "surpris",
  excite: "surpris",
  curieux: "surpris",
  blase: "surpris",
  somnolent: "surpris",
};

const inks: Record<"bone" | "ink" | "cream", Ink> = {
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
const unit = (n: number) => Math.max(-1, Math.min(1, n));
const phoneQuery = "(max-width: 599px)";
const subscribe = (listener: () => void) => {
  const media = window.matchMedia(phoneQuery);
  media.addEventListener("change", listener);
  return () => media.removeEventListener("change", listener);
};

function sizeCanvas(canvas: HTMLCanvasElement, css: number) {
  const ratio = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(css * ratio);
  canvas.height = Math.round(css * ratio);
  canvas.style.width = `${css}px`;
  canvas.style.height = `${css}px`;
}

/**
 * The prototype hero blot. `shadow` paints a blurred copy of the first frame
 * into a separate still canvas behind the figure, so the drop-shadow the
 * shipped page applies as a CSS filter (re-rastered every animated frame) is
 * paid once instead.
 */
export function LiveBlotMesh({
  pose: { anim, face },
  size,
  fluid,
  phoneSize,
  follow = false,
  shadow = false,
  tone = "bone",
  style,
}: {
  pose: MeshPose;
  size: number;
  fluid?: string;
  phoneSize?: number;
  follow?: boolean;
  shadow?: boolean;
  tone?: "bone" | "ink" | "cream";
  style?: stylex.StyleXStyles;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const paint = inks[tone];
  // The site's blots never rest: they drift for as long as they are on screen.
  const [player] = useState(
    () => new MeshPlayer(browserMotion, { anim, face }, { fps: follow ? 30 : 20, alive: true }),
  );
  const [hovered, setHovered] = useState(false);
  const reduced = useReducedMotion();
  const phone = useSyncExternalStore(
    subscribe,
    () => window.matchMedia(phoneQuery).matches,
    () => false,
  );
  const side = phone ? (phoneSize ?? size) : size;
  const shadowCanvas = useRef<HTMLCanvasElement>(null);
  const shadowed = useRef(false);

  const excited = hovered && !reduced;
  useEffect(() => {
    if (excited) {
      player.setPose({ anim: "site-hover", face: play[face] ?? "excite" });
      player.setSpeed(1.6);
      return;
    }
    player.setSpeed(1);
    player.setPose({ anim, face });
  }, [player, anim, face, excited]);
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

  useEffect(() => {
    if (!shadow || shadowed.current) return;
    const canvas = shadowCanvas.current;
    if (!canvas) return;
    sizeCanvas(canvas, side);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.save();
    const ratio = canvas.width / 316;
    ctx.setTransform(ratio, 0, 0, ratio, canvas.width / 2, canvas.height / 2);
    ctx.shadowColor = downloadColor.blotShadow;
    ctx.shadowBlur = 24 * ratio;
    ctx.shadowOffsetY = 12 * ratio;
    shadowPath(ctx, player.current);
    ctx.fillStyle = mascotColor.body;
    ctx.fill();
    // The blur is all this canvas is for: erase the body so the figure's eye
    // holes show the page through them, as they do on the canvas path.
    ctx.shadowColor = "transparent";
    ctx.shadowBlur = 0;
    ctx.shadowOffsetY = 0;
    ctx.globalCompositeOperation = "destination-out";
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.restore();
    shadowed.current = true;
  }, [shadow, side, player]);

  const ref = (canvas: HTMLCanvasElement | null) => {
    if (!canvas) return;
    sizeCanvas(canvas, side);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    let previous: ReturnType<typeof drawMesh> | null = null;
    const attachment = player.attach((frame) => {
      previous = drawMesh(ctx, frame, paint, previous);
    });
    const observer = new IntersectionObserver(([entry]) => {
      if (entry) attachment.setVisible(entry.isIntersecting);
    });
    observer.observe(canvas);
    return () => {
      observer.disconnect();
      attachment.detach();
    };
  };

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
      {shadow && (
        <canvas
          ref={shadowCanvas}
          aria-hidden="true"
          {...stylex.props(styles.canvas, styles.shadow)}
        />
      )}
      <canvas ref={ref} aria-hidden="true" {...stylex.props(styles.canvas)} />
    </span>
  );
}

/** The frame's body outline, for the shadow canvas behind the download sheet. */
function shadowPath(ctx: CanvasRenderingContext2D, frame: Frame) {
  const points = frame.parts[0]!;
  const count = frame.partLengths[0] ?? 48;
  ctx.beginPath();
  const p = (i: number) => {
    const k = ((i % count) + count) % count;
    return [points[2 * k]!, points[2 * k + 1]!] as const;
  };
  const t = 1 / 6;
  ctx.moveTo(...p(0));
  for (let i = 0; i < count; i++) {
    const [ax, ay] = p(i - 1);
    const [bx, by] = p(i);
    const [cx, cy] = p(i + 1);
    const [dx, dy] = p(i + 2);
    ctx.bezierCurveTo(
      bx + (cx - ax) * t,
      by + (cy - ay) * t,
      cx - (dx - bx) * t,
      cy - (dy - by) * t,
      cx,
      cy,
    );
  }
  ctx.closePath();
}

const styles = stylex.create({
  box: { display: "inline-block", position: "relative" },
  size: (width: number, phone: number) => ({
    width: { default: width, "@media (max-width: 599px)": phone },
    height: { default: width, "@media (max-width: 599px)": phone },
  }),
  fluid: (size: string) => ({ width: size, height: size }),
  canvas: { display: "block", width: "100%", height: "100%", position: "relative", zIndex: 1 },
  shadow: { position: "absolute", inset: 0, zIndex: 0 },
});
