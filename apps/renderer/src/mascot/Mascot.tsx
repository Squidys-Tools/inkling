// Dispatcher between the shipped canvas mascot and the baked-film prototype.
// `VITE_MASCOT_BAKE=1` at build time picks the film; every other import stays the
// same. The canvas path is a lazy chunk, so a baked build never loads the engine.
import { lazy, Suspense } from "react";
import { BakedMascot } from "./film/BakedMascot.tsx";
import { BAKED_MASCOT } from "./film/seam.ts";
import type { MascotMood } from "./mood.ts";
import { useReducedMotion } from "./motion.ts";

const CanvasMascot = lazy(async () => ({ default: (await import("./MascotCanvas.tsx")).Mascot }));
const CanvasMascotEyes = lazy(async () => ({
  default: (await import("./MascotCanvas.tsx")).MascotEyes,
}));
const CanvasMascotStill = lazy(async () => ({
  default: (await import("./MascotCanvas.tsx")).MascotStill,
}));

const filmFor = (mood: MascotMood, reducedMotion: boolean) =>
  mood.face === "sad" ? "sad" : mood.busy ? "busy" : reducedMotion ? "still" : "calm";

/** The live mascot for the sidebar header. Decorative; every mood also shows elsewhere. */
export function Mascot({
  mood,
  size = 44,
  visible = true,
}: {
  mood: MascotMood;
  size?: number;
  visible?: boolean;
}) {
  const reducedMotion = useReducedMotion();
  if (BAKED_MASCOT)
    return (
      <BakedMascot
        film={filmFor(mood, reducedMotion)}
        size={size}
        still={reducedMotion}
        tone="bone"
        style={visible ? undefined : { visibility: "hidden" }}
      />
    );
  return (
    <Suspense
      fallback={<span aria-hidden="true" style={{ display: "block", width: size, height: size }} />}
    >
      <CanvasMascot mood={mood} size={size} visible={visible} />
    </Suspense>
  );
}

/** The live mascot at rest, as a picture: painted once, never moving. */
export function MascotStill({ size }: { size: number }) {
  if (BAKED_MASCOT) return <BakedMascot film="still" size={size} still tone="bone" />;
  return (
    <Suspense
      fallback={<span aria-hidden="true" style={{ display: "block", width: size, height: size }} />}
    >
      <CanvasMascotStill size={size} />
    </Suspense>
  );
}

/** The live mascot's eyes, for the search field while it has focus. */
export function MascotEyes({ size = 22, bobbing = false }: { size?: number; bobbing?: boolean }) {
  if (BAKED_MASCOT) return <BakedMascot film="eyes" size={size} bobbing={bobbing} tone="bone" />;
  return (
    <Suspense fallback={null}>
      <CanvasMascotEyes size={size} bobbing={bobbing} />
    </Suspense>
  );
}
