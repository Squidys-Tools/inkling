import type { ScreenshotOverlayBridge } from "@inkling/contracts/screenshot";
import { contextBridge, ipcRenderer } from "electron";
import { channels } from "./channels.ts";

// The screenshot overlay's page sees only its own frozen display and three calls.
const bridge: ScreenshotOverlayBridge = {
  frame: () => ipcRenderer.invoke(channels.screenshotFrame),
  ready: () => ipcRenderer.send(channels.screenshotReady),
  choose: (choice) => ipcRenderer.send(channels.screenshotChoose, choice),
};

contextBridge.exposeInMainWorld("inklingScreenshot", Object.freeze(bridge));
