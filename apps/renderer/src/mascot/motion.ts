import { useSyncExternalStore } from "react";
import { clock, type FrameClock } from "../shell/frameClock.ts";

/** What a mascot player needs from the page: whether to move, and a frame clock. */
export type MotionEnvironment = {
  reducedMotion: () => boolean;
  hidden: () => boolean;
  requestFrame: (callback: (ms: number) => void) => number;
  cancelFrame: (handle: number) => void;
  /** Calls `listener` when reduced motion or page visibility changes. */
  subscribe: (listener: () => void) => () => void;
};

// Created on first use: the marketing site also renders these modules on the server.
let query: MediaQueryList | undefined;
const reducedMotionQuery = () => (query ??= window.matchMedia("(prefers-reduced-motion: reduce)"));

/**
 * One-shot frames over a shared clock. Each wrapper leaves the clock before it
 * invokes its callback and forgets its handle, so a callback that requests the
 * next frame re-subscribes exactly once — the shape that used to grow the
 * subscriber set every frame and hang the app.
 */
export function frameRequests(frames: Pick<FrameClock, "onFrame">) {
  const pending = new Map<number, () => void>();
  let next = 0;
  return {
    requestFrame: (callback: (ms: number) => void) => {
      const handle = ++next;
      let leave: (() => void) | null = null;
      leave = frames.onFrame((ms) => {
        leave?.();
        pending.delete(handle);
        callback(ms);
      });
      pending.set(handle, () => leave?.());
      return handle;
    },
    cancelFrame: (handle: number) => {
      pending.get(handle)?.();
      pending.delete(handle);
    },
  };
}

// Frames go through the renderer's one animation loop, shared with the card
// effects, so two loops never run a callback each on the same display frame.
const requests = frameRequests(clock);

export const browserMotion: MotionEnvironment = {
  reducedMotion: () => reducedMotionQuery().matches,
  hidden: () => document.hidden,
  ...requests,
  subscribe: (listener) => {
    reducedMotionQuery().addEventListener("change", listener);
    document.addEventListener("visibilitychange", listener);
    return () => {
      reducedMotionQuery().removeEventListener("change", listener);
      document.removeEventListener("visibilitychange", listener);
    };
  },
};

const subscribeReducedMotion = (listener: () => void) => {
  reducedMotionQuery().addEventListener("change", listener);
  return () => reducedMotionQuery().removeEventListener("change", listener);
};

export function useReducedMotion() {
  return useSyncExternalStore(
    subscribeReducedMotion,
    () => reducedMotionQuery().matches,
    () => false,
  );
}
