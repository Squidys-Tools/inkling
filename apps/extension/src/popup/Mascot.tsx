import * as stylex from "@stylexjs/stylex";
import { drawFigure, FIGURE } from "inkling-ui/mascot/draw";
import { type MascotMood, poseFor } from "inkling-ui/mascot/mood";
import { browserMotion, useReducedMotion } from "inkling-ui/mascot/motion";
import { MascotPlayer } from "inkling-ui/mascot/player";
import { useMascotCanvas } from "inkling-ui/mascot/useMascotCanvas";
import { mascotColor } from "inkling-ui/tokens.stylex";
import { useEffect, useState } from "react";

// The popup is always dark.
const paint = { ink: mascotColor.body, paper: null, notification: mascotColor.notification };

/** The live mascot beside the popup's heading. Decorative: the heading says the same. */
export function Mascot({ mood, size }: { mood: MascotMood; size: number }) {
  const reducedMotion = useReducedMotion();
  // Built on first render, once the WebAssembly it draws with has loaded.
  const [player] = useState(
    () => new MascotPlayer(browserMotion, { state: "inkling-drift", expression: "neutre" }),
  );
  const { busy, face } = mood;
  useEffect(
    () => player.setPose(poseFor({ busy, face }, reducedMotion)),
    [busy, face, player, reducedMotion],
  );
  const ref = useMascotCanvas(
    player,
    size,
    size,
    true,
    (ctx, frame) => drawFigure(ctx, frame, paint),
    { skipStill: FIGURE },
  );
  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      // At rest the figure holds still; a pointer over it wakes it up.
      onPointerEnter={() => player.wake()}
      onPointerMove={() => player.wake()}
      {...stylex.props(styles.canvas, styles.size(size))}
    />
  );
}

const styles = stylex.create({
  canvas: { display: "block", flexShrink: 0 },
  size: (size: number) => ({ width: size, height: size }),
});
