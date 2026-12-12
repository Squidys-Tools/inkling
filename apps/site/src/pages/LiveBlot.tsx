import * as stylex from "@stylexjs/stylex";
import { BakedMascot } from "../../../renderer/src/mascot/film/BakedMascot.tsx";
import { BAKED_MASCOT } from "../../../renderer/src/mascot/film/seam.ts";
import { mascotColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { drawFigure } from "../../../renderer/src/mascot/draw.ts";
import { browserMotion } from "../../../renderer/src/mascot/motion.ts";
import { MascotPlayer, type MascotPose } from "../../../renderer/src/mascot/player.ts";
import { useMascotCanvas } from "../../../renderer/src/mascot/useMascotCanvas.ts";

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

/** Pose to baked film. Site mood buttons and the hero share one film per mood. */
const FILM_FOR_POSE: Record<string, string> = {
  "inkling-drift|neutre": "hero",
  "notify|neutre": "busy",
  "inkling-drift|attentif": "attentive",
  "inkling-drift|curieux": "curious",
  "idle|triste": "sad-hd",
  "wink|neutre": "wink",
};

export function LiveBlot(props: {
  pose: MascotPose;
  size: number;
  phoneSize?: number;
  follow?: boolean;
  style?: stylex.StyleXStyles;
}) {
  if (!BAKED_MASCOT) return <CanvasBlot {...props} />;
  const side = props.phoneSize ?? props.size;
  const film = FILM_FOR_POSE[`${props.pose.state}|${props.pose.expression}`] ?? "hero";
  return (
    <span
      {...stylex.props(
        styles.box,
        styles.size(props.size, props.phoneSize ?? props.size),
        props.style,
      )}
    >
      <BakedMascot
        film={film}
        size={side}
        follow={props.follow}
        style={{ width: "100%", height: "100%" }}
      />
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
