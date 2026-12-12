import { useEffect, useRef, useState } from "react";
import { useReducedMotion } from "../motion.ts";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { baked } from "./atlas.ts";

// One @keyframes for every strip: the distance is always one full element height.
const KEYFRAMES = `@keyframes ink-film-play{from{transform:translate3d(0,0,0)}to{transform:translate3d(0,-100%,0)}}@keyframes ink-film-bob{0%,100%{transform:translateY(0)}50%{transform:translateY(-1.5px)}}`;
let injected = false;
function ensureKeyframes() {
  if (injected || typeof document === "undefined") return;
  injected = true;
  const style = document.createElement("style");
  style.textContent = KEYFRAMES;
  document.head.append(style);
}

const VIEWBOX = 316;

export interface BakedMascotProps {
  /** Film id from the catalog (`calm`, `busy`, `sad`, `welcome`, …). */
  film: string;
  /** Side length in CSS pixels. */
  size: number;
  /** Honour reduced motion by showing one painted frame. */
  still?: boolean;
  /** Follow the pointer with the eyes (loads the engine lazily). */
  follow?: boolean;
  /** `ink` for paper surfaces, `bone` for the app's dark sidebar. */
  tone?: "ink" | "bone";
  /** The search field's eyes bob while the user types. */
  bobbing?: boolean;
  style?: Record<string, string | number>;
}

/**
 * Plays a baked film. A sprite strip is animated by a CSS `steps()` transform,
 * so the steady state costs no main-thread frames; a large surface plays an
 * alpha video instead. Pointer gaze is a lazily loaded eye-window patch, shown
 * only while the pointer moves, so the idle path stays compositor-only.
 */
export function BakedMascot({
  film,
  size,
  still = false,
  follow = false,
  tone = "ink",
  bobbing = false,
  style,
}: BakedMascotProps) {
  const toneId = tone === "bone" && baked(`${film}-light`) ? `${film}-light` : film;
  const asset = baked(toneId)!;
  const reduced = useReducedMotion();
  const box = useRef<HTMLSpanElement>(null);
  const img = useRef<HTMLImageElement | null>(null);
  const video = useRef<HTMLVideoElement | null>(null);
  const eyeCanvas = useRef<HTMLCanvasElement | null>(null);
  const [visible, setVisible] = useState(true);
  const [paused, setPaused] = useState(false);

  useEffect(ensureKeyframes, []);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const observer = new IntersectionObserver(([entry]) =>
      setVisible(entry?.isIntersecting ?? true),
    );
    observer.observe(el);
    const onVisibility = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  const playing = visible && !paused && !reduced && !still;

  // Video surfaces: autoplay is a DOM call rather than a frame loop.
  useEffect(() => {
    const el = video.current;
    if (!el) return;
    if (playing) void el.play().catch(() => {});
    else el.pause();
    if (!playing && (reduced || still)) el.currentTime = 0;
  }, [playing, reduced, still]);

  // Pointer gaze, loaded on first move so the idle bundle never sees the engine.
  useEffect(() => {
    if (!follow || reduced || still) return;
    let patch: import("./followPatch.ts").Patch | null = null;
    let idle = 0;
    let live = false;
    let look = { yaw: 0, pitch: 0 };
    let frameTime = 0;
    const apply = () => {
      if (!patch) return;
      patch.draw(look, frameTime);
    };
    const onMove = async (event: PointerEvent) => {
      const host = box.current;
      if (!host) return;
      const rect = host.getBoundingClientRect();
      if (rect.bottom < 0 || rect.top > window.innerHeight) return;
      const dx = (event.clientX - rect.left - rect.width / 2) / 520;
      const dy = (event.clientY - rect.top - rect.height / 2) / 420;
      look = {
        yaw: Math.max(-1, Math.min(1, dx)) * 30,
        pitch: -Math.max(-1, Math.min(1, dy)) * 24,
      };
      if (!patch) {
        const { createPatch, eyeWindow } = await import("./followPatch.ts");
        const canvas = eyeCanvas.current;
        if (!canvas) return;
        patch = createPatch(
          canvas,
          film,
          size,
          tone === "bone" ? mascotColor.body : mascotColor.portraitInk,
        );
        const unit = size / VIEWBOX;
        const view = eyeWindow(film);
        Object.assign(canvas.style, {
          left: `${(view.x + VIEWBOX / 2) * unit}px`,
          top: `${(view.y + VIEWBOX / 2) * unit}px`,
          width: `${view.width * unit}px`,
          height: `${view.height * unit}px`,
        });
      }
      if (!live) {
        live = true;
        setPaused(true);
      }
      frameTime = currentTime();
      apply();
      clearTimeout(idle);
      idle = window.setTimeout(() => {
        live = false;
        patch?.clear();
        setPaused(false);
      }, 900);
    };
    const currentTime = () => {
      if (asset.kind === "video") return video.current?.currentTime ?? 0;
      const el = img.current;
      if (!el) return 0;
      const matrix = getComputedStyle(el).transform;
      const offset = matrix === "none" ? 0 : Number(matrix.split(",")[5] ?? 0);
      const index = Math.round(Math.abs(offset) / size) % asset.frames;
      return index / asset.fps;
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => {
      window.removeEventListener("pointermove", onMove);
      clearTimeout(idle);
    };
  }, [follow, reduced, still, asset, film, size, tone]);

  const filter = undefined;
  const width = size;
  const height =
    asset.width && asset.height ? Math.round((size * asset.height) / asset.width) : size;

  return (
    <span
      ref={box}
      aria-hidden="true"
      data-mascot="film"
      style={{
        display: "block",
        position: "relative",
        overflow: "hidden",
        width,
        height,
        contain: "strict",
        // Its own compositing group, so animating the strip never re-runs the
        // search pill's backdrop blur behind it.
        isolation: "isolate",
        transform: "translateZ(0)",
        ...style,
      }}
    >
      {asset.kind === "sprite" ? (
        <img
          ref={img}
          src={asset.url}
          alt=""
          draggable={false}
          style={{
            display: "block",
            position: "absolute",
            top: 0,
            left: 0,
            width,
            height: asset.frames * height,
            filter,
            animation: playing
              ? `ink-film-play ${asset.seconds}s steps(${asset.frames}, end) infinite`
              : "none",
            willChange: playing ? "transform" : undefined,
          }}
        />
      ) : (
        <video
          ref={video}
          src={asset.url}
          muted
          loop
          playsInline
          autoPlay={playing}
          style={{
            display: "block",
            position: "absolute",
            inset: 0,
            width: width,
            height: height,
            filter,
          }}
        />
      )}
      {bobbing && playing ? (
        <span
          aria-hidden="true"
          style={{
            position: "absolute",
            inset: 0,
            animation: "ink-film-bob 0.9s ease-in-out infinite",
          }}
        />
      ) : null}
      {follow ? (
        <canvas
          ref={eyeCanvas}
          aria-hidden="true"
          style={{ position: "absolute", pointerEvents: "none", transition: "opacity 120ms" }}
        />
      ) : null}
    </span>
  );
}
