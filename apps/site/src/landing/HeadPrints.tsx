import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { useLayoutEffect, useRef } from "react";
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import { PRINTS, type Print } from "./keepsakes.ts";
import { original } from "../media.ts";

// One fixed copy, since the flip swaps `src`. The print deck above already loads each original,
// so these reuse its copies rather than fetching smaller ones of the same prints.
const printSrc = (file: string) => original(`things/${file}`);

export function HeadPrints({ print, open }: { print: Print; open: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const latest = useRef(print);
  useLayoutEffect(() => {
    latest.current = print;
  }, [print]);
  useLayoutEffect(() => {
    const node = host.current;
    const copy = node?.parentElement;
    const hero = copy?.parentElement;
    if (!node || !copy || !hero) return;
    const screen = gsap.matchMedia();
    screen.add("(min-width: 960px) and (prefers-reduced-motion: no-preference)", () => {
      const images = Array.from(node.querySelectorAll("img"));
      const drift = images.map((image, index) => {
        const frame = image.parentElement;
        const card = frame?.parentElement;
        gsap.fromTo(
          card ?? image,
          {
            opacity: 0,
            x: index ? "5vw" : "-5vw",
            y: index ? "9vw" : "10vw",
            z: index ? 140 : 150,
            rotationX: 58,
            rotationZ: index ? 14 : -16,
            transformPerspective: 1200,
          },
          {
            opacity: 1,
            x: 0,
            y: 0,
            z: 0,
            rotationX: 0,
            rotationZ: 0,
            delay: 0.96 + 0.06 * index,
            ease: "elastic.out(0.5,0.75)",
            duration: 0.95,
          },
        );
        return gsap
          .timeline({ repeat: -1, yoyo: true, delay: 1.53 + index * 0.24 })
          .to(frame ?? image, {
            duration: index ? 2.6 : 3.1,
            rotation: index ? 1.2 : -1.4,
            y: index ? "1.15vw" : "1.4vw",
            ease: "sine.inOut",
          });
      });
      const visible = new IntersectionObserver((entries) => {
        for (const loop of drift) loop.paused(!entries[0]?.isIntersecting);
      });
      visible.observe(copy);
      gsap.to(node, {
        scrollTrigger: { trigger: hero, scrub: true, start: "top top", end: "+=62%" },
        scale: 0.76,
        y: "18vh",
        opacity: 0,
        ease: "power1.in",
      });
      let phase = 0;
      const flips = images.map(() => gsap.timeline({ paused: true }));
      function cycle() {
        phase = (phase + 1) % 3;
        const next = [
          [3, 2],
          [-1, 7],
          [4, 5],
        ][phase];
        images.forEach((image, i) => {
          const item = PRINTS[next[i]] ?? latest.current;
          const path = printSrc(item.file);
          const angle = i ? 90 : -90;
          flips[i]
            .clear()
            .to(image, { rotationX: angle, duration: 0.5, delay: i * 0.05, ease: "power3.in" })
            .call(() => {
              image.src = path;
            })
            .set(image, { rotationX: -angle })
            .to(image, { rotationX: 0, duration: 0.5, ease: "power3.out" })
            .restart();
        });
      }
      const events = new AbortController();
      copy
        .querySelector("[data-ring], h1 em")
        ?.addEventListener("pointerenter", cycle, { signal: events.signal });
      hero
        .querySelector('[aria-controls="blot-pictures"], [data-hero-peek]')
        ?.addEventListener("click", cycle, { signal: events.signal });
      return () => {
        events.abort();
        visible.disconnect();
        for (const flip of flips) flip.kill();
        gsap.set(images, { clearProps: "transform" });
      };
    });
    return () => screen.revert();
  }, []);
  return (
    <div ref={host} {...stylex.props(styles.sky)} aria-hidden="true">
      {[PRINTS[3], PRINTS[2]].map((item, i) => (
        <div
          key={item.id}
          data-sky-print=""
          {...stylex.props(styles.print, i ? styles.right : styles.left)}
        >
          <span {...stylex.props(styles.bob, i === 1 && open && styles.hide)}>
            <img
              {...stylex.props(styles.image)}
              src={printSrc(item.file)}
              alt=""
              // Wide screens only: a lazy picture inside a hidden box never loads on a phone.
              loading="lazy"
            />
          </span>
        </div>
      ))}
    </div>
  );
}

gsap.registerPlugin(ScrollTrigger);

const styles = stylex.create({
  sky: {
    display: {
      default: "none",
      "@media (min-width: 960px) and (prefers-reduced-motion: no-preference)": "block",
    },
    pointerEvents: "none",
    position: "absolute",
    inset: 0,
    zIndex: -1,
  },
  print: {
    position: "absolute",
    width: "min(11.8vw, 182px)",
    aspectRatio: "1.46",
    opacity: 0,
    perspective: "1200px",
    transformStyle: "preserve-3d",
  },
  left: { top: "30%", right: "min(84%, calc(50% + 457px))", rotate: "-10deg" },
  right: { top: "51%", left: "min(84%, calc(50% + 457px))", rotate: "8deg" },
  bob: {
    display: "block",
    width: "100%",
    height: "100%",
    transformStyle: "preserve-3d",
    transition: "opacity .35s",
  },
  hide: { opacity: { default: 1, "@media (min-width: 1200px)": 0 } },
  image: {
    boxSizing: "border-box",
    display: "block",
    width: "100%",
    height: "100%",
    objectFit: "cover",
    borderWidth: "5px",
    borderStyle: "solid",
    borderColor: paintColor.cream,
    borderRadius: "11px",
    boxShadow: `0 20px 46px -12px ${paintColor.dusk46}`,
    backfaceVisibility: "hidden",
  },
});
