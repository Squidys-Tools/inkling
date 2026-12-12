import { useSyncExternalStore } from "react";
import { onFrame } from "../shell/frameClock.ts";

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

// Frames go through the renderer's one animation loop, shared with the card
// effects, so two loops never run a callback each on the same display frame.
const frameHandles = new Map<number, () => void>();
let nextFrameHandle = 0;

export const browserMotion: MotionEnvironment = {
  reducedMotion: () => reducedMotionQuery().matches,
  hidden: () => document.hidden,
  requestFrame: (callback) => {
    const handle = ++nextFrameHandle;
    let leave: (() => void) | null = null;
    leave = onFrame((ms) => {
      leave?.();
      frameHandles.delete(handle);
      callback(ms);
    });
    frameHandles.set(handle, () => leave?.());
    return handle;
  },
  cancelFrame: (handle) => {
    frameHandles.get(handle)?.();
    frameHandles.delete(handle);
  },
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
