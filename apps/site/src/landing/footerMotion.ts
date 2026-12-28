import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import Lenis from "lenis";

export function footerMotion(root: HTMLElement) {
  const page = root.querySelector<HTMLElement>("[data-footer-page]");
  const foot = root.querySelector<HTMLElement>("footer[data-footer]");
  const row = foot?.querySelector<HTMLElement>("[data-marquee-track]");
  const frame = foot?.querySelector<HTMLElement>("[data-footer-frame]");
  const phrase = row?.firstElementChild;
  if (!page || !foot || !row || !frame || !phrase) return;
  gsap.registerPlugin(ScrollTrigger);
  const smooth = new Lenis({ autoRaf: true });
  smooth.on("scroll", () => ScrollTrigger.update());
  const pieces = foot.querySelectorAll<HTMLElement>("[data-depth]");
  const labels = row.querySelectorAll<HTMLElement>("[data-marquee-word]");
  let open = false;
  const reveal = (next: boolean) => {
    if (open === next) return;
    open = next;
    gsap.to(labels, {
      yPercent: next ? 0 : 110,
      overwrite: true,
      duration: next ? 1.3 : 0.6,
      ease: next ? "power4.out" : "power4.in",
      stagger: next ? (i: number) => 0.06 * (i % 4) : 0,
    });
  };
  gsap.set(labels, { yPercent: 110 });
  let travel = 0,
    shrink = 0;
  let fits = false;
  const place = ({ progress }: ScrollTrigger) => {
    if (fits) {
      page.style.scale = "";
      page.style.borderEndStartRadius = page.style.borderEndEndRadius = "";
      for (const layer of pieces) layer.style.translate = "";
      reveal(true);
      return;
    }
    page.style.scale = String(1 - progress * shrink);
    page.style.borderEndStartRadius = page.style.borderEndEndRadius = `${progress * 32}px`;
    for (const layer of pieces)
      layer.style.translate = `0 ${(progress - 1) * travel * Number(layer.dataset.depth)}px`;
    reveal(progress >= 0.3);
  };
  const scene = ScrollTrigger.create({
    trigger: foot,
    start: "top bottom",
    end: () => `+=${Math.min(innerHeight * 0.9, foot.clientHeight)}`,
    onUpdate: place,
    onRefresh: (self) => {
      fits = page.clientHeight < innerHeight * 0.95;
      travel = foot.clientHeight * 0.3;
      shrink =
        (2 * parseFloat(getComputedStyle(frame).paddingInlineStart)) /
        Math.max(1, page.clientWidth);
      place(self);
    },
  });
  // Integrate scroll distance rather than sampling velocity from a trigger after it has stopped.
  let previous = scrollY,
    impulse = 0,
    cycle = 0,
    speed = 1,
    length = phrase.getBoundingClientRect().width;
  const advance = (_clock: number, ms: number) => {
    const dt = Math.min(ms, 100) / 1000;
    const blend = 1 - Math.exp(-5 * dt);
    const delta = scrollY - previous;
    previous = scrollY;
    impulse += delta * 0.4;
    speed += blend * (row.matches(":hover") ? 0.15 - speed : 1 - speed);
    if (length > 0) {
      cycle = (cycle + (dt * speed) / 20 + (impulse * blend) / length + 1) % 1;
      row.style.translate = `${-cycle * length}px`;
    }
    impulse *= 1 - blend;
  };
  gsap.ticker.add(advance);
  const observer = new ResizeObserver(() => {
    length = phrase.getBoundingClientRect().width;
    scene.refresh();
  });
  for (const el of [page, foot, phrase]) observer.observe(el);
  return () => {
    observer.disconnect();
    scene.kill();
    smooth.destroy();
    gsap.ticker.remove(advance);
    gsap.killTweensOf(labels);
    gsap.set(labels, { clearProps: "transform" });
    page.style.scale = "";
    page.style.borderEndStartRadius = page.style.borderEndEndRadius = "";
    row.style.translate = "";
    for (const layer of pieces) layer.style.translate = "";
  };
}
