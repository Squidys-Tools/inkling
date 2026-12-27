import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import * as stylex from "@stylexjs/stylex";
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
  let thresholds: number[] = [];
  function draw() {
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    thresholds.forEach((value, i) => {
      if (value < phase.amount) ctx.fillRect(i % canvas.width, Math.floor(i / canvas.width), 1, 1);
    });
  }
  function resize() {
    if (!ctx) return;
    const small = matchMedia("(max-width:768px)").matches;
    const count = Number(small && config.stMobileResolution) || Number(config.st03) || 20;
    canvas.width = count;
    canvas.height = Math.max(
      1,
      Math.ceil((count * canvas.clientHeight) / Math.max(1, canvas.clientWidth)),
    );
    ctx.fillStyle = getComputedStyle(canvas).color;
    const noise = Number(config.stSpread) || 5;
    let seed = 89;
    thresholds = Array.from({ length: count * canvas.height }, (_, i) => {
      seed = (seed * 16807) % 2147483647;
      return (
        (canvas.height - 1 - Math.floor(i / count) + (noise * seed) / 2147483647) /
        (canvas.height - 1 + noise)
      );
    });
    draw();
  }
  resize();
  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  const tween = gsap.to(phase, {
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
  return () => {
    observer.disconnect();
    tween.scrollTrigger?.kill();
    tween.kill();
    canvas.remove();
    host.style.position = prior;
    mounted.delete(host);
  };
}
export function pixelSection(scope: ParentNode = document): () => void {
  const dispose = Array.from(scope.querySelectorAll<HTMLElement>("[data-st-03]"), pixelBlock);
  return () => dispose.forEach((fn) => fn());
}
