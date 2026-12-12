type Frame = (ms: number) => void;

const frames = new Set<Frame>();
let handle = 0;
// Bun's test runner has no display loop; the fallbacks keep the clock callable.
const request =
  globalThis.requestAnimationFrame ??
  ((callback: Frame) => setTimeout(() => callback(performance.now()), 16) as unknown as number);
const cancel = globalThis.cancelAnimationFrame ?? ((id: number) => clearTimeout(id));

function tick(ms: number) {
  // Snapshot first: a callback that schedules the next frame adds itself back
  // during this pass, and a live Set would then run it again, forever.
  for (const frame of Array.from(frames)) frame(ms);
  handle = frames.size > 0 ? request(tick) : 0;
}

/**
 * The renderer's one animation frame loop. Every loop that repaints on display
 * frames (card effects, the mascot) subscribes here, so a window with both
 * running advances one clock and one callback instead of one per component.
 * The loop stops as soon as the last subscriber leaves.
 */
export function onFrame(frame: Frame) {
  frames.add(frame);
  if (handle === 0) handle = request(tick);
  return () => {
    frames.delete(frame);
    if (frames.size === 0 && handle !== 0) {
      cancel(handle);
      handle = 0;
    }
  };
}
