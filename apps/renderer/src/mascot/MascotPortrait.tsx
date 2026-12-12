// Dispatcher for the welcome portrait: the baked welcome film, or the shipped
// canvas portrait as a lazy chunk. Same props either way.
import { lazy, Suspense } from "react";
import { BakedMascot } from "./film/BakedMascot.tsx";
import { BAKED_MASCOT } from "./film/seam.ts";
import type { BotExpression } from "./bot/expressions";

const CanvasPortrait = lazy(async () => ({
  default: (await import("./MascotPortraitCanvas.tsx")).MascotPortrait,
}));

export function MascotPortrait({
  size,
  expression,
  look,
  speed = 1,
}: {
  size: number;
  expression: BotExpression["id"];
  look: { yaw: number; pitch: number };
  speed?: number;
}) {
  // The baked tour carries its own face beats and held look; `expression` and
  // `look` are what the canvas path needs, and are ignored here.
  void expression;
  void look;
  void speed;
  if (BAKED_MASCOT) return <BakedMascot film="welcome" size={size} />;
  return (
    <Suspense
      fallback={<span aria-hidden="true" style={{ display: "block", width: size, height: size }} />}
    >
      <CanvasPortrait size={size} expression={expression} look={look} speed={speed} />
    </Suspense>
  );
}
