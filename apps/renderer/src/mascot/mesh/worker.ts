/**
 * The sidebar mascot's frame loop, off the main thread: the canvas is
 * transferred here and the player draws it from this worker's own timer, so a
 * repaint never joins the window's main-thread frame.
 */
import type { MascotMood } from "../mood.ts";
import type { MotionEnvironment } from "../motion.ts";
import { meshPoseFor } from "./data.ts";
import { MeshPlayer, type MeshPose } from "./player.ts";
import { drawMesh, type Ink } from "./render.ts";

type Message =
  | { type: "init"; canvas: OffscreenCanvas; pose: MeshPose; reducedMotion: boolean; ink: Ink }
  | { type: "mood"; mood: MascotMood; reducedMotion: boolean }
  | { type: "visible"; visible: boolean }
  | { type: "wake" };

let player: MeshPlayer | null = null;
let attachment: ReturnType<MeshPlayer["attach"]> | null = null;
let reducedMotion = false;

// A worker has no display loop; a ~60 Hz timer lets the player keep its own 30 fps budget.
const env: MotionEnvironment = {
  reducedMotion: () => reducedMotion,
  hidden: () => false,
  requestFrame: (callback) =>
    setTimeout(() => callback(performance.now()), 16) as unknown as number,
  cancelFrame: (handle) => clearTimeout(handle),
  subscribe: () => () => {},
};

self.onmessage = (event: MessageEvent<Message>) => {
  const message = event.data;
  if (message.type === "init") {
    reducedMotion = message.reducedMotion;
    const paint = message.ink;
    const ctx = message.canvas.getContext("2d");
    if (!ctx) return;
    let previous: ReturnType<typeof drawMesh> | null = null;
    player = new MeshPlayer(env, message.pose, { fps: 30 });
    attachment = player.attach((frame) => {
      previous = drawMesh(ctx, frame, paint, previous);
    });
    attachment.setVisible(true);
    return;
  }
  if (!player) return;
  if (message.type === "mood") {
    reducedMotion = message.reducedMotion;
    player.setPose(meshPoseFor(message.mood, reducedMotion));
  } else if (message.type === "visible") {
    attachment?.setVisible(message.visible);
  } else {
    player.wake();
  }
};
