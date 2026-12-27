import { log } from "@inkling/rpc-electron/log";
import type { WindowState } from "@inkling/contracts/desktop";
import {
  nativeSize,
  type Region,
  type ScreenCaptureResult,
  type ScreenshotChoice,
  regionPixels,
} from "@inkling/contracts/screenshot";
import type { Action } from "@inkling/contracts/shortcuts";
import {
  BrowserWindow,
  desktopCapturer,
  type Display,
  ipcMain,
  type IpcMainEvent,
  type NativeImage,
  nativeTheme,
  screen,
  systemPreferences,
} from "electron";
import { channels } from "./channels.ts";
import { windowBackground } from "./chrome.ts";
import { offscreen } from "./offscreen.ts";
import { screenshotUrl } from "./protocol.ts";
import { captureSize, pairSources } from "./screen-frames.ts";

type Frame = { display: Display; image: NativeImage };
type Overlay = Frame & { window: BrowserWindow; png: Buffer };
type Session = {
  overlays: Overlay[];
  ready: Map<BrowserWindow, () => void>;
  /** A region names the overlay it was dragged on; the rest act on the display under the pointer. */
  choose: (choice: ScreenshotChoice, from?: Overlay) => void;
};
type Concealed = { window: BrowserWindow; how: "hidden" | "transparent" };

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** The controls a program can click while the overlay is up; the overlay's buttons carry them. */
const overlayControls = [
  { id: "screenshot-save", label: "Whole screen", enabled: true },
  { id: "screenshot-cancel", label: "Cancel", enabled: true },
];

function parseRegion(value: unknown): Region | null {
  if (typeof value !== "object" || value === null) return null;
  const { x, y, width, height } = value as Record<string, unknown>;
  const numbers = [x, y, width, height];
  if (!numbers.every((n) => typeof n === "number" && Number.isFinite(n))) return null;
  return { x: x as number, y: y as number, width: width as number, height: height as number };
}

function parseChoice(value: unknown): ScreenshotChoice | null {
  if (typeof value !== "object" || value === null) return null;
  const { kind, region } = value as Record<string, unknown>;
  if (kind === "screen" || kind === "cancel") return { kind };
  if (kind !== "region") return null;
  const parsed = parseRegion(region);
  return parsed ? { kind, region: parsed } : null;
}

/**
 * Add → Screen: takes inkling out of the picture, freezes every display, and lets the person
 * drag a region on an overlay over each one. Main crops the frame, so the page never sees
 * the pixels of a display it does not cover, and hands the PNG back to the window that asked.
 */
export function createScreenCapture({ preload }: { preload: string }) {
  let session: Session | null = null;

  const overlayOf = (event: IpcMainEvent | Electron.IpcMainInvokeEvent) =>
    session?.overlays.find(
      (overlay) =>
        !overlay.window.isDestroyed() &&
        event.sender === overlay.window.webContents &&
        event.senderFrame === overlay.window.webContents.mainFrame,
    );
  ipcMain.handle(channels.screenshotFrame, (event) => overlayOf(event)?.png ?? null);
  ipcMain.on(channels.screenshotReady, (event) => {
    const overlay = overlayOf(event);
    if (overlay) session?.ready.get(overlay.window)?.();
  });
  ipcMain.on(channels.screenshotChoose, (event, choice: unknown) => {
    const parsed = parseChoice(choice);
    const overlay = overlayOf(event);
    if (overlay && parsed) session?.choose(parsed, overlay);
  });

  // Windows and macOS make a window fully transparent at once and leave it in front, so focus
  // returns to it without a show animation; Linux window managers may ignore opacity.
  async function conceal(windows: BrowserWindow[]) {
    const concealed: Concealed[] = [];
    for (const window of windows) {
      if (process.platform === "linux") {
        window.hide();
        concealed.push({ window, how: "hidden" });
      } else {
        window.setOpacity(0);
        concealed.push({ window, how: "transparent" });
      }
    }
    // No event says the compositor has drawn the next frame; a hide may also fade out.
    if (concealed.length) await wait(process.platform === "linux" ? 300 : 120);
    return concealed;
  }
  function reveal(concealed: Concealed[], focus: BrowserWindow) {
    for (const { window, how } of concealed) {
      if (window.isDestroyed()) continue;
      if (how === "hidden") window.showInactive();
      else window.setOpacity(1);
    }
    return () => {
      if (!focus.isDestroyed() && focus.isVisible()) focus.focus();
    };
  }

  async function frames(owner: BrowserWindow) {
    // The real screen shows whatever the person is doing, so inkling's own window stands in.
    if (offscreen)
      return [
        { display: screen.getPrimaryDisplay(), image: await owner.webContents.capturePage() },
      ];
    const displays = screen.getAllDisplays();
    const sources = await desktopCapturer.getSources({
      types: ["screen"],
      thumbnailSize: captureSize(displays),
    });
    return pairSources(displays, sources).flatMap(([display, source]) => {
      let image = source.thumbnail;
      if (image.isEmpty()) return [];
      const native = nativeSize(display.size, display.scaleFactor);
      const size = image.getSize();
      if (size.width > native.width || size.height > native.height)
        image = image.resize({ ...native, quality: "best" });
      return [{ display, image }];
    });
  }

  function openOverlay({ display, image }: Frame, current: Session) {
    const { x, y, width, height } = display.bounds;
    const window = new BrowserWindow({
      x,
      y,
      width,
      height,
      show: false,
      frame: false,
      resizable: false,
      movable: false,
      minimizable: false,
      maximizable: false,
      fullscreenable: false,
      skipTaskbar: true,
      hasShadow: false,
      roundedCorners: false,
      enableLargerThanScreen: true,
      alwaysOnTop: true,
      backgroundColor: windowBackground(nativeTheme.shouldUseDarkColors),
      title: "Take a screenshot",
      webPreferences: {
        preload,
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        spellcheck: false,
        offscreen,
      },
    });
    // Windows may size a new window by the DPI of the display it opened on: set the bounds again.
    window.setBounds(display.bounds);
    // Above the menu bar, the Dock and the taskbar.
    window.setAlwaysOnTop(true, "screen-saver");
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    window.webContents.on("render-process-gone", () => current.choose({ kind: "cancel" }));
    window.on("closed", () => current.choose({ kind: "cancel" }));
    const overlay = { window, display, image, png: image.toPNG() };
    const ready = new Promise<void>((resolve) => current.ready.set(window, resolve));
    void window.loadURL(screenshotUrl);
    current.overlays.push(overlay);
    return ready;
  }

  function underPointer<F extends Frame>(frames: F[]) {
    const { id } = screen.getDisplayNearestPoint(screen.getCursorScreenPoint());
    return frames.find((frame) => frame.display.id === id) ?? frames[0];
  }

  function crop(frames: (Frame & { png?: Buffer })[], choice: ScreenshotChoice, from?: Overlay) {
    if (choice.kind === "cancel") return null;
    // A region never falls back to the whole display: one that covers nothing saves nothing.
    if (choice.kind === "region") {
      if (!from || from.window.isDestroyed()) return null;
      // The frame fills the overlay, so the overlay's own size maps CSS pixels to the frame's.
      const [width, height] = from.window.getContentSize();
      const pixels = regionPixels(choice.region, { width, height }, from.image.getSize());
      return pixels ? from.image.crop(pixels).toPNG() : null;
    }
    const frame = underPointer(frames);
    return frame ? (frame.png ?? frame.image.toPNG()) : null;
  }

  // macOS asks for screen recording the first time a frame is taken; until it is granted,
  // frames show only the wallpaper.
  const allowed = () =>
    process.platform !== "darwin" || systemPreferences.getMediaAccessStatus("screen") === "granted";
  const refused = () => {
    if (process.platform !== "darwin") return false;
    const status = systemPreferences.getMediaAccessStatus("screen");
    return status === "denied" || status === "restricted";
  };

  async function capture(owner: BrowserWindow): Promise<ScreenCaptureResult> {
    if (session) return { status: "canceled" };
    if (refused()) return { status: "needs-permission" };
    const chosen = Promise.withResolvers<{ choice: ScreenshotChoice; from?: Overlay }>();
    let decided = false;
    const current: Session = {
      overlays: [],
      ready: new Map(),
      choose: (choice, from) => {
        if (decided) return;
        decided = true;
        chosen.resolve({ choice, from });
      },
    };
    session = current;
    const concealed = await conceal(
      BrowserWindow.getAllWindows().filter((window) => window.isVisible() && !window.isMinimized()),
    );
    let result: ScreenCaptureResult = { status: "canceled" };
    try {
      const taken = await frames(owner);
      if (!allowed()) return (result = { status: "needs-permission" });
      if (taken.length === 0) return (result = { status: "unavailable" });
      // A program may have settled it already, while the frames were taken.
      if (!decided) {
        const ready = taken.map((frame) => openOverlay(frame, current));
        await Promise.race([Promise.all(ready), wait(3_000)]);
        if (!offscreen) {
          for (const { window } of current.overlays) if (!window.isDestroyed()) window.show();
          underPointer(current.overlays)?.window.focus();
        }
      }
      const { choice, from } = await chosen.promise;
      const png = crop(current.overlays.length ? current.overlays : taken, choice, from);
      if (png) result = { status: "captured", png: new Uint8Array(png) };
    } catch (error) {
      log("warn", "the screen could not be captured", {}, error);
      result = { status: "unavailable" };
    } finally {
      decided = true;
      session = null;
      // inkling comes back under the overlays, so the desktop does not flash between them.
      const refocus = reveal(concealed, owner);
      for (const { window } of current.overlays) if (!window.isDestroyed()) window.destroy();
      refocus();
    }
    return result;
  }

  return {
    capture,
    /** Settles an open overlay for a program: `screenshot-save` takes the screen under the pointer. */
    run(action: Action) {
      if (!session || action.command !== "click") return false;
      if (action.control === "screenshot-save") session.choose({ kind: "screen" });
      else if (action.control === "screenshot-cancel") session.choose({ kind: "cancel" });
      else return false;
      return true;
    },
    /** While the overlay is up, the window state a program reads names it and its controls. */
    describe(state: WindowState | null): WindowState | null {
      if (!session || !state) return state;
      return {
        ...state,
        dialogs: [...state.dialogs, "Take a screenshot"],
        controls: [...state.controls, ...overlayControls],
      };
    },
    stop: () => session?.choose({ kind: "cancel" }),
  };
}
