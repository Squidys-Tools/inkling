import { pageColor } from "@inkling/ui/tokens.stylex";
import { SplitText } from "gsap/SplitText";
import { gsap } from "gsap";
import { useEffect, type RefObject } from "react";
import { pixelSection } from "../landing/pixelSection.ts";

function reveal(line: HTMLElement) {
  const split = SplitText.create(line, { type: "words,chars", tag: "span" });
  const animations = split.chars.map((letter, i) =>
    letter.animate(
      [
        { opacity: 0.1 },
        { opacity: 0.1, color: pageColor.wave, offset: 0.12 },
        { opacity: 1, color: pageColor.wave, offset: 0.3 },
        { opacity: 1, color: getComputedStyle(letter).color },
      ],
      {
        duration: 700,
        delay: 1000 * (Number(line.dataset.delay ?? 0) + i * Number(line.dataset.stagger ?? 0.03)),
        fill: "backwards",
      },
    ),
  );
  return () => {
    for (const animation of animations) animation.cancel();
    split.revert();
  };
}
export function useTextReveal(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    gsap.registerPlugin(SplitText);
    const preference = gsap.matchMedia();
    preference.add("(prefers-reduced-motion: no-preference)", () => {
      const cleanup = [pixelSection(root)];
      const observer = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting && entry.target instanceof HTMLElement) {
              observer.unobserve(entry.target);
              cleanup.push(reveal(entry.target));
            }
          }
        },
        { rootMargin: "0px 0px -15%" },
      );
      for (const line of root.querySelectorAll<HTMLElement>("[data-reveal-03]")) {
        if (line.hasAttribute("data-scroll")) observer.observe(line);
        else cleanup.push(reveal(line));
      }
      return () => {
        observer.disconnect();
        for (const undo of cleanup) undo();
      };
    });
    return () => preference.revert();
  }, [ref]);
}
