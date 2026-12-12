import { describe, expect, test } from "bun:test";
import { createFrameClock } from "./frameClock.ts";
import { frameRequests } from "../mascot/motion.ts";

/** A display loop the test advances by hand, so a hang fails an assertion instead of a test run. */
function manualClock() {
  let queued: (() => void) | null = null;
  let nextHandle = 0;
  const clock = createFrameClock(
    (callback) => {
      queued = () => callback(0);
      return ++nextHandle;
    },
    () => {
      queued = null;
    },
  );
  return {
    clock,
    /** Runs one display frame. Returns false when nothing is scheduled. */
    step() {
      const run = queued;
      queued = null;
      if (!run) return false;
      run();
      return true;
    },
    get scheduled() {
      return queued !== null;
    },
  };
}

describe("the shared frame clock", () => {
  test("a subscriber that resubscribes itself runs once per frame, not forever", () => {
    const frames = manualClock();
    let runs = 0;
    let leave = () => {};
    const subscribe = () => {
      leave = frames.clock.onFrame(() => {
        runs++;
        leave();
        if (runs < 5) subscribe();
      });
    };
    subscribe();
    for (let i = 0; i < 5; i++) expect(frames.step()).toBe(true);
    expect(runs).toBe(5);
    // The last subscriber left during its own frame, so the loop has stopped.
    expect(frames.clock.size).toBe(0);
    expect(frames.scheduled).toBe(false);
    expect(frames.step()).toBe(false);
  });

  test("one-shot requests free their slot whether they fire or are cancelled", () => {
    const frames = manualClock();
    const requests = frameRequests(frames.clock);
    let fired = 0;
    for (let i = 0; i < 20; i++) requests.cancelFrame(requests.requestFrame(() => fired++));
    expect(frames.clock.size).toBe(0);
    expect(frames.step()).toBe(false);

    // A callback that requests the next frame every time keeps exactly one slot.
    const run = () => {
      fired++;
      if (fired < 4) requests.requestFrame(run);
    };
    requests.requestFrame(run);
    for (let i = 0; i < 4; i++) {
      expect(frames.clock.size).toBe(1);
      expect(frames.step()).toBe(true);
    }
    expect(fired).toBe(4);
    expect(frames.clock.size).toBe(0);
    expect(frames.scheduled).toBe(false);
  });
});
