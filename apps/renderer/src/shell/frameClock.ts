type Frame = (ms: number) => void;

export interface FrameClock {
  /** Subscribes to display frames; the returned function unsubscribes. */
  onFrame(frame: Frame): () => void;
  /** Subscribers still attached. Tests assert it returns to zero; nothing else reads it. */
  readonly size: number;
}

type Schedule = (callback: Frame) => number;
type Unschedule = (handle: number) => void;

/**
 * A display-frame loop over one scheduler. Snapshotting the set and unsubscribing
 * before invoking are what keep it from hanging: a callback that resubscribes
 * itself would otherwise be run again in the same pass, forever (`Set maximum
 * size exceeded`), and a wrapper that outlives its subscriber grows every frame.
 */
export function createFrameClock(request: Schedule, cancel: Unschedule): FrameClock {
  const frames = new Set<Frame>();
  let handle = 0;

  const tick = (ms: number) => {
    for (const frame of Array.from(frames)) frame(ms);
    handle = frames.size > 0 ? request(tick) : 0;
  };

  return {
    onFrame(frame) {
      frames.add(frame);
      if (handle === 0) handle = request(tick);
      return () => {
        frames.delete(frame);
        if (frames.size === 0 && handle !== 0) {
          cancel(handle);
          handle = 0;
        }
      };
    },
    get size() {
      return frames.size;
    },
  };
}

// Bun's test runner has no display loop; the fallbacks keep the clock callable.
const request =
  globalThis.requestAnimationFrame ??
  ((callback: Frame) => setTimeout(() => callback(performance.now()), 16) as unknown as number);
const cancel = globalThis.cancelAnimationFrame ?? ((id: number) => clearTimeout(id));

export const clock = createFrameClock(request, cancel);

/**
 * The renderer's one animation frame loop. Every loop that repaints on display
 * frames (card effects, the mascot) subscribes here, so a window with both
 * running advances one clock and one callback instead of one per component.
 * The loop stops as soon as the last subscriber leaves.
 */
export function onFrame(frame: Frame) {
  return clock.onFrame(frame);
}
