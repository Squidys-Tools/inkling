import * as stylex from "@stylexjs/stylex";
import { useEffect, useRef, useState } from "react";
import { media, site } from "./site.stylex.ts";

// True once the element has scrolled into view; it stays true.
export function useReveal<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const watch = new IntersectionObserver(
      ([entry]) => {
        if (!entry?.isIntersecting) return;
        setShown(true);
        watch.disconnect();
      },
      { rootMargin: "0px 0px -8% 0px" },
    );
    watch.observe(element);
    return () => watch.disconnect();
  }, []);
  return [ref, shown] as const;
}

export const reveal = stylex.create({
  hidden: {
    opacity: { default: 0, [media.reduced]: 1 },
    transform: { default: "translateY(34px)", [media.reduced]: "none" },
    transitionProperty: "opacity, transform",
    transitionDuration: "0.8s, 0.9s",
    transitionTimingFunction: site.ease,
  },
  shown: { opacity: 1, transform: "none" },
  delay: (seconds: number) => ({ transitionDelay: `${seconds}s` }),
});

// Writes --p on the element: 0 as its top enters the screen, 1 once it has travelled `span` of a screen.
export function useScrollProgress<T extends HTMLElement>(span = 0.75) {
  const ref = useRef<T>(null);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      const element = ref.current;
      if (!element) return;
      const top = element.getBoundingClientRect().top;
      const progress = Math.min(
        1,
        Math.max(0, (window.innerHeight - top) / (window.innerHeight * span)),
      );
      element.style.setProperty("--p", progress.toFixed(4));
    };
    const queue = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(update);
    };
    update();
    window.addEventListener("scroll", queue, { passive: true });
    window.addEventListener("resize", queue);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", queue);
      window.removeEventListener("resize", queue);
    };
  }, [span]);
  return ref;
}
