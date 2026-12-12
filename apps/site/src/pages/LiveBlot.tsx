import * as stylex from "@stylexjs/stylex";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { drawFigure } from "../../../renderer/src/mascot/draw.ts";
import { browserMotion } from "../../../renderer/src/mascot/motion.ts";
import { MascotPlayer, type MascotPose } from "../../../renderer/src/mascot/player.ts";
import { useMascotCanvas } from "../../../renderer/src/mascot/useMascotCanvas.ts";
import { surfaceFor, useFieldSurface } from "../../../renderer/src/mascot/field/FieldMascot.tsx";
import { fieldMascotUsable } from "../../../renderer/src/mascot/field/seam.ts";

export const pose = {
  calm: { state: "inkling-drift", expression: "neutre" },
  busy: { state: "notify", expression: "neutre" },
  attentive: { state: "inkling-drift", expression: "attentif" },
  curious: { state: "inkling-drift", expression: "curieux" },
  sad: { state: "idle", expression: "triste" },
  wink: { state: "wink", expression: "neutre" },
} satisfies Record<string, MascotPose>;

const ink = { ink: mascotColor.body, paper: null, notification: mascotColor.notification };
const unit = (n: number) => Math.max(-1, Math.min(1, n));
const phoneQuery = "(max-width: 599px)";
const subscribe = (listener: () => void) => {
  const media = window.matchMedia(phoneQuery);
  media.addEventListener("change", listener);
  return () => media.removeEventListener("change", listener);
};

export function LiveBlot(props: {
  pose: MascotPose;
  size: number;
  phoneSize?: number;
  follow?: boolean;
  style?: stylex.StyleXStyles;
}) {
  // SEAM: the prototype's ink field renders in the worker behind a flag.
  if (fieldMascotUsable()) return <FieldBlot {...props} />;
  return <CanvasBlot {...props} />;
}

/** The same blot, drawn by the ink field. Pointer following still drives the gaze. */
function FieldBlot({
  pose: { state, expression },
  size,
  phoneSize,
  follow = false,
  style,
}: {
  pose: MascotPose;
  size: number;
  phoneSize?: number;
  follow?: boolean;
  style?: stylex.StyleXStyles;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const phone = useSyncExternalStore(
    subscribe,
    () => window.matchMedia(phoneQuery).matches,
    () => false,
  );
  const side = phone ? (phoneSize ?? size) : size;
  const { bind, surface } = useFieldSurface(
    (canvas) =>
      surfaceFor(canvas, {
        ink: mascotColor.body,
        live: follow,
        pose: { state, expression },
      }),
    side,
    side,
    true,
  );
  useEffect(() => {
    surface.current?.setPose({ state, expression });
  }, [state, expression, surface]);
  useEffect(() => {
    if (!follow) return;
    const move = (e: PointerEvent) => {
      if (browserMotion.reducedMotion()) return;
      const r = box.current?.getBoundingClientRect();
      if (!r || r.bottom < 0 || r.top > window.innerHeight) return;
      surface.current?.setLook({
        yaw: unit((e.clientX - r.left - r.width / 2) / 520) * 30,
        pitch: -unit((e.clientY - r.top - r.height / 2) / 420) * 24,
        mix: 1,
        wander: 0.35,
      });
    };
    window.addEventListener("pointermove", move, { passive: true });
    return () => window.removeEventListener("pointermove", move);
  }, [follow, surface]);
  return (
    <span ref={box} {...stylex.props(styles.box, styles.size(size, phoneSize ?? size), style)}>
      <canvas ref={bind} aria-hidden="true" {...stylex.props(styles.canvas)} />
    </span>
  );
}

function CanvasBlot({
  pose: { state, expression },
  size,
  phoneSize,
  follow = false,
  style,
}: {
  pose: MascotPose;
  size: number;
  phoneSize?: number;
  follow?: boolean;
  style?: stylex.StyleXStyles;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const [player] = useState(() => new MascotPlayer(browserMotion, { state, expression }));
  const phone = useSyncExternalStore(
    subscribe,
    () => window.matchMedia(phoneQuery).matches,
    () => false,
  );
  const side = phone ? (phoneSize ?? size) : size;
  useEffect(() => player.setPose({ state, expression }), [player, state, expression]);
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
  const ref = useMascotCanvas(
    player,
    side,
    side,
    true,
    (ctx, layer, frame) => drawFigure(ctx, layer, frame, ink),
    { live: follow },
  );
  return (
    <span ref={box} {...stylex.props(styles.box, styles.size(size, phoneSize ?? size), style)}>
      <canvas ref={ref} aria-hidden="true" {...stylex.props(styles.canvas)} />
    </span>
  );
}

const styles = stylex.create({
  box: { display: "block", flexShrink: 0 },
  size: (size: number, phone: number) => ({
    width: { default: size, "@media (max-width: 599px)": phone },
    height: { default: size, "@media (max-width: 599px)": phone },
  }),
  canvas: { display: "block", width: "100%", height: "100%" },
});
