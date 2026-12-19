import type { Platform, WindowState } from "@inkling/contracts/desktop";
import type { QuickCaptureBridge } from "@inkling/contracts/quick-capture";
import { contextBridge, type IpcRendererEvent, ipcRenderer } from "electron";
import { channels } from "./channels.ts";

// The quick capture panel's own bridge: it can save the clipboard main read, and nothing else.
const subscribe = <T>(channel: string, listener: (value: T) => void) => {
  const handler = (_event: IpcRendererEvent, value: T) => listener(value);
  ipcRenderer.on(channel, handler);
  return () => void ipcRenderer.removeListener(channel, handler);
};

let windowState: (() => WindowState) | null = null;
ipcRenderer.on(channels.windowStateRequest, (_event, id: string) => {
  let state: WindowState | null = null;
  try {
    state = windowState?.() ?? null;
  } catch {}
  ipcRenderer.send(channels.windowStateReply, id, state);
});

const bridge: QuickCaptureBridge = {
  platform: process.platform as Platform,
  onOpen: (listener) => subscribe(channels.quickCaptureOpen, listener),
  shown: (height) => ipcRenderer.send(channels.quickCaptureShown, height),
  save: (note) => ipcRenderer.invoke(channels.quickCaptureSave, note),
  dismiss: () => ipcRenderer.send(channels.quickCaptureDismiss),
  onAction: (listener) => subscribe(channels.action, listener),
  answerWindowState: (provider) => {
    windowState = provider;
    return () => {
      if (windowState === provider) windowState = null;
    };
  },
};

contextBridge.exposeInMainWorld("inklingQuickCapture", Object.freeze(bridge));
