import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState } from "react";
import paths from "./blot-paths.json";

export type Mood = "idle" | "wink" | "wide" | "sleepy";

// The app's ink blot. Its eyes follow the pointer and it blinks on its own.
export function Blot({
  size = 120,
  tone = "ink",
  mood = "idle",
  follow = true,
  blink: blinks = true,
  style,
}: {
  size?: number | string;
  tone?: "ink" | "bone" | "cream";
  mood?: Mood;
  follow?: boolean;
  blink?: boolean;
  style?: stylex.StyleXStyles;
}) {
  const root = useRef<SVGSVGElement>(null);
  const eyes = useRef<SVGGElement>(null);
  const [blink, setBlink] = useState(false);

  useEffect(() => {
    if (!follow) return;
    let frame = 0;
    const move = (event: PointerEvent) => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const box = root.current?.getBoundingClientRect();
        if (!box) return;
        const dx = event.clientX - (box.left + box.width / 2);
        const dy = event.clientY - (box.top + box.height / 2);
        const far = Math.hypot(dx, dy) || 1;
        const pull = Math.min(1, far / 380);
        eyes.current?.setAttribute(
          "transform",
          `translate(${(dx / far) * 15 * pull} ${(dy / far) * 11 * pull})`,
        );
      });
    };
    window.addEventListener("pointermove", move, { passive: true });
    return () => {
      window.removeEventListener("pointermove", move);
      cancelAnimationFrame(frame);
    };
  }, [follow]);

  useEffect(() => {
    if (!blinks || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let wait = 0;
    let open = 0;
    const next = () => {
      wait = window.setTimeout(
        () => {
          setBlink(true);
          open = window.setTimeout(() => {
            setBlink(false);
            next();
          }, 140);
        },
        2200 + Math.random() * 3800,
      );
    };
    next();
    return () => {
      clearTimeout(wait);
      clearTimeout(open);
    };
  }, [blinks]);

  const shape = (index: number) => {
    if (blink || mood === "sleepy" || (mood === "wink" && index === 1)) return "scaleY(0.14)";
    return mood === "wide" ? "scale(1.22)" : "none";
  };

  return (
    <svg
      ref={root}
      viewBox={paths.viewBox}
      aria-hidden="true"
      {...stylex.props(styles.blot, styles.size(size), style)}
    >
      <path d={paths.body} {...stylex.props(bodies[tone])} />
      <g ref={eyes}>
        {paths.eyes.map((eye, index) => (
          <g key={eye.transform} {...stylex.props(styles.eye, styles.shape(shape(index)))}>
            <path d={eye.d} transform={eye.transform} {...stylex.props(eyesOf[tone])} />
          </g>
        ))}
      </g>
    </svg>
  );
}

const styles = stylex.create({
  blot: { display: "block", overflow: "visible" },
  size: (size: number | string) => ({ width: size, height: size }),
  bodyInk: { fill: paintColor.ink },
  bodyBone: { fill: paintColor.blot },
  bodyCream: { fill: paintColor.cream },
  eyeInk: { fill: paintColor.blotEye },
  eyeBone: { fill: paintColor.ink },
  eye: {
    transformBox: "fill-box",
    transformOrigin: "center",
    transitionProperty: "transform",
    transitionDuration: "0.13s",
    transitionTimingFunction: "ease",
  },
  shape: (transform: string) => ({ transform }),
});

const bodies = { ink: styles.bodyInk, bone: styles.bodyBone, cream: styles.bodyCream };
const eyesOf = { ink: styles.eyeInk, bone: styles.eyeBone, cream: styles.eyeBone };
