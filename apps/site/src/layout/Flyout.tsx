import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "@inkling/ui/tokens.stylex";
import { type ReactNode, type RefObject, useLayoutEffect, useRef, useState } from "react";
import { media, site } from "../landing/site.stylex.ts";

const MORPH_MS = 260;

type Layer<G> = { group: G; leaving: boolean; side: number };

/**
 * One panel shared by every desktop menu. Moving from one trigger to the next keeps it open:
 * it slides and resizes to the new menu while the old contents leave the way you moved.
 */
export function Flyout<G extends string>({
  group,
  order,
  nav,
  render,
}: {
  group: G | null;
  order: readonly G[];
  nav: RefObject<HTMLElement | null>;
  render: (group: G) => ReactNode;
}) {
  const [layers, setLayers] = useState<Layer<G>[]>([]);
  const [box, setBox] = useState<{ x: number; width: number; height: number } | null>(null);
  const [morph, setMorph] = useState(false);
  const [shown, setShown] = useState<G | null>(null);
  const current = useRef<HTMLDivElement>(null);

  // Swap layers during render so the new menu and the panel's new size land in one frame.
  if (group !== shown) {
    const previous = shown;
    setShown(group);
    if (!group) {
      setLayers([]);
      setBox(null);
      setMorph(false);
    } else {
      const side = previous ? Math.sign(order.indexOf(group) - order.indexOf(previous)) : 0;
      setMorph(Boolean(previous));
      setLayers((old) => [
        ...old
          .filter((layer) => !layer.leaving && layer.group !== group)
          .map((layer) => ({ ...layer, leaving: true, side })),
        { group, leaving: false, side },
      ]);
    }
  }

  useLayoutEffect(() => {
    const inner = current.current;
    const bar = nav.current;
    if (!group || !inner || !bar) return;
    const trigger = bar.querySelector<HTMLElement>(`[data-flyout="${group}"]`);
    if (!trigger) return;
    const width = inner.offsetWidth;
    const centre = trigger.offsetLeft + trigger.offsetWidth / 2;
    setBox({ x: centre - width / 2, width, height: inner.offsetHeight });
  }, [group, nav]);

  useLayoutEffect(() => {
    if (!layers.some((layer) => layer.leaving)) return;
    const timer = window.setTimeout(
      () => setLayers((old) => old.filter((layer) => !layer.leaving)),
      MORPH_MS,
    );
    return () => window.clearTimeout(timer);
  }, [layers]);

  if (!layers.length) return null;
  return (
    <div
      {...stylex.props(
        s.panel,
        morph ? s.morph : s.enter,
        box ? s.box(box.x, box.width, box.height) : s.measuring,
      )}
    >
      {layers.map((layer) => (
        <div
          key={layer.group}
          ref={layer.leaving ? undefined : current}
          aria-hidden={layer.leaving || undefined}
          inert={layer.leaving}
          {...stylex.props(
            s.layer,
            layer.side !== 0 && (layer.leaving ? s.leave : s.arrive),
            layer.side !== 0 && ((layer.side > 0) === layer.leaving ? s.left : s.right),
          )}
        >
          {render(layer.group)}
        </div>
      ))}
    </div>
  );
}

const enter = stylex.keyframes({ from: { opacity: 0, transform: "translateY(-8px) scale(.98)" } });
const arrive = stylex.keyframes({
  from: { opacity: 0, transform: "translateX(var(--shift))" },
});
const leave = stylex.keyframes({
  to: { opacity: 0, transform: "translateX(var(--shift))" },
});

const s = stylex.create({
  panel: {
    position: "absolute",
    top: "calc(100% + 10px)",
    left: 0,
    overflow: "hidden",
    backgroundColor: c.sheet,
    backdropFilter: "blur(18px) saturate(1.4)",
    borderRadius: "22px",
    boxShadow: `inset 0 0 0 1px ${c.cream10}, 0 18px 40px -18px ${c.black72}`,
  },
  enter: {
    animationName: enter,
    animationDuration: { default: ".36s", [media.reduced]: "0s" },
    animationTimingFunction: site.ease,
  },
  morph: {
    transitionProperty: "translate, width, height",
    transitionDuration: { default: `${MORPH_MS}ms`, [media.reduced]: "0s" },
    transitionTimingFunction: site.ease,
  },
  measuring: { visibility: "hidden" },
  box: (x: number, width: number, height: number) => ({
    translate: `${x}px 0`,
    width: `${width}px`,
    height: `${height}px`,
  }),
  layer: { position: "absolute", top: 0, left: 0 },
  left: { "--shift": "-28px" },
  right: { "--shift": "28px" },
  arrive: {
    animationName: arrive,
    animationDuration: { default: `${MORPH_MS}ms`, [media.reduced]: "0s" },
    animationTimingFunction: site.ease,
  },
  leave: {
    pointerEvents: "none",
    animationName: leave,
    animationDuration: { default: `${Math.round(MORPH_MS * 0.7)}ms`, [media.reduced]: "0s" },
    animationTimingFunction: site.ease,
    animationFillMode: "forwards",
  },
});
