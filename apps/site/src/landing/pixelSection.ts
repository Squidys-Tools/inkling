import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import * as stylex from "@stylexjs/stylex";
import {
  computePixelThresholds,
  initPixelsWasm,
  rasterizePixelDissolve,
} from "inkling-wasm/pixels";

const styles = stylex.create({
  wave: {
    position: "absolute",
    bottom: "-1px",
    left: 0,
    width: "100%",
    height: "var(--wave-height)",
    pointerEvents: "none",
    zIndex: 4,
    imageRendering: "pixelated",
  },
});

const mounted = new WeakSet<HTMLElement>();

/** Parses a browser-computed CSS color string (`rgb(...)`, `rgba(...)`, or `#rrggbb`) into RGBA bytes. */
function parseComputedColor(cssColor: string): [number, number, number, number] {
  const nums = cssColor.match(/[\d.]+/g);
  if (nums && nums.length >= 3) {
    const r = Math.max(0, Math.min(255, Math.round(Number(nums[0]))));
    const g = Math.max(0, Math.min(255, Math.round(Number(nums[1]))));
    const b = Math.max(0, Math.min(255, Math.round(Number(nums[2]))));
    const aRaw = nums[3] !== undefined ? Number(nums[3]) : 1;
    const a = Math.max(0, Math.min(255, Math.round(aRaw <= 1 ? aRaw * 255 : aRaw)));
    return [r, g, b, a];
  }
  const hex = cssColor.trim().match(/^#([0-9a-f]{6})$/i);
  if (hex) {
    const n = Number.parseInt(hex[1]!, 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 255];
  }
  return [11, 10, 9, 255];
}

export function pixelBlock(host: HTMLElement) {
  if (
    mounted.has(host) ||
    !host.nextElementSibling ||
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  )
    return () => {};
  gsap.registerPlugin(ScrollTrigger);
  const config = host.dataset;
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  if (!ctx) return () => {};
  mounted.add(host);
  const prior = host.style.position;
  if (getComputedStyle(host).position === "static") host.style.position = "relative";
  canvas.setAttribute("aria-hidden", "true");
  canvas.setAttribute("data-st-03-pixels", "");
  canvas.className = stylex.props(styles.wave).className ?? "";
  canvas.style.setProperty("--wave-height", config.stHeight || "64vh");
  canvas.style.color =
    config.stFillColor || getComputedStyle(host.nextElementSibling).backgroundColor;
  host.append(canvas);
  const phase = { amount: 0 };
  let thresholds: Float32Array<ArrayBufferLike> = new Float32Array(0);
  let imageData: ImageData | null = null;
  let fillRgba: [number, number, number, number] = [11, 10, 9, 255];
  let disposed = false;
  let observer: ResizeObserver | null = null;
  let tween: gsap.core.Tween | null = null;

  function draw() {
    if (!ctx || !imageData || thresholds.length === 0) return;
    rasterizePixelDissolve(thresholds, phase.amount, fillRgba, imageData.data);
    ctx.putImageData(imageData, 0, 0);
  }

  function resize() {
    if (!ctx) return;
    const small = matchMedia("(max-width:768px)").matches;
    const count = Number(small && config.stMobileResolution) || Number(config.st03) || 20;
    const height = Math.max(
      1,
      Math.ceil((count * canvas.clientHeight) / Math.max(1, canvas.clientWidth)),
    );
    canvas.width = count;
    canvas.height = height;
    fillRgba = parseComputedColor(getComputedStyle(canvas).color);
    imageData = ctx.createImageData(count, height);
    const noise = Number(config.stSpread) || 5;
    thresholds = computePixelThresholds(count, height, noise, 89);
    draw();
  }

  void initPixelsWasm().then(() => {
    if (disposed) return;
    resize();
    observer = new ResizeObserver(resize);
    observer.observe(canvas);
    tween = gsap.to(phase, {
      amount: 1,
      ease: "none",
      onUpdate: draw,
      scrollTrigger: {
        trigger: host,
        start: config.stStart || "bottom 120%",
        end: () => `+=${canvas.clientHeight}`,
        scrub: 1,
      },
    });
  });

  return () => {
    disposed = true;
    observer?.disconnect();
    tween?.scrollTrigger?.kill();
    tween?.kill();
    canvas.remove();
    host.style.position = prior;
    mounted.delete(host);
  };
}

export function pixelSection(scope: ParentNode = document): () => void {
  const dispose = Array.from(scope.querySelectorAll<HTMLElement>("[data-st-03]"), pixelBlock);
  return () => dispose.forEach((fn) => fn());
}
