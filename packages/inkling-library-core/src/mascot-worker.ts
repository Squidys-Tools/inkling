/**
 * Off-main-thread mascot render bridge. Transfers an HTMLCanvasElement's
 * OffscreenCanvas into a dedicated Web Worker so 60fps physics & drawing never
 * touch the React main thread, and automatically pauses when hidden.
 */

export type MascotWorkerInbound =
  | { type: "init"; canvas: OffscreenCanvas; dpr: number }
  | {
      type: "pose";
      busy: boolean;
      searchFocused: boolean;
      query: string;
      captureFailed: boolean;
      reducedMotion: boolean;
    }
  | { type: "look"; yaw: number; pitch: number; mix: number }
  | { type: "visibility"; hidden: boolean }
  | { type: "dispose" };

export function supportsOffscreenCanvasWorker(): boolean {
  return (
    typeof Worker !== "undefined" &&
    typeof OffscreenCanvas !== "undefined" &&
    typeof HTMLCanvasElement !== "undefined" &&
    "transferControlToOffscreen" in HTMLCanvasElement.prototype
  );
}
