import type { Platform, QuickCaptureShortcut } from "@inkling/contracts/desktop";
import { quickCaptureNoteLimit, type QuickCaptureResult } from "@inkling/contracts/quick-capture";
import { accelerator, globalBindingsFor } from "@inkling/contracts/shortcuts";
import {
  BrowserWindow,
  clipboard,
  globalShortcut,
  type IpcMainEvent,
  type IpcMainInvokeEvent,
  ipcMain,
  nativeImage,
  nativeTheme,
  screen,
} from "electron";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import { channels } from "./channels.ts";
import { windowBackground } from "./chrome.ts";
import type { LibraryClient } from "./library-client.ts";
import {
  type QuickCaptureSnapshot,
  saveQuickCapture,
  snapshotClipboard,
} from "./quick-capture-save.ts";

const width = 560;
const thumbnailHeight = 96;

async function readPng() {
  if (!(await clipboard.has("image/png"))) return null;
  const item = (await clipboard.read()).find((entry) => entry.types.includes("image/png"));
  const blob = await item?.getType("image/png");
  return blob instanceof Blob ? new Uint8Array(await blob.arrayBuffer()) : null;
}

async function readClipboard() {
  const text = await clipboard.readText().catch(() => "");
  // Text wins over a picture, so a picture is read only when there is no text.
  const png = text.trim() ? null : await readPng().catch(() => null);
  return snapshotClipboard(
    text,
    png && {
      png: () => png,
      // Twice the size the panel draws it at, for high-density screens.
      thumbnail: () =>
        nativeImage
          .createFromBuffer(Buffer.from(png))
          .resize({ height: thumbnailHeight })
          .toDataURL(),
    },
  );
}

const readEnabled = (text: string) => {
  try {
    return (JSON.parse(text) as { enabled?: unknown }).enabled !== false;
  } catch {
    return true;
  }
};

/**
 * The global shortcut and the small panel it opens over whatever app is in front. Main reads the
 * clipboard and saves it through the library itself, like the browser extension's captures,
 * so the library window shows the new card from the library's changes.
 */
export function createQuickCapture({
  platform,
  preload,
  url,
  preferencesPath,
  library,
  isLibraryWindow,
  onExisting,
}: {
  platform: Platform;
  preload: string;
  url: string;
  preferencesPath: string;
  library: () => Promise<LibraryClient>;
  /** Only the library window's Settings may turn the shortcut on or off. */
  isLibraryWindow: (event: IpcMainInvokeEvent) => boolean;
  onExisting: (itemId: string) => void;
}) {
  const keys = accelerator(globalBindingsFor("quickCapture", platform)[0]!);
  let state: QuickCaptureShortcut = { enabled: true, status: "off" };
  let registered = false;
  let started = false;
  let stopped = false;
  let panel: BrowserWindow | undefined;
  let loaded: Promise<void> = Promise.resolve();
  let snapshot: QuickCaptureSnapshot = { kind: "empty" };
  let drawn: ((height: number | null) => void) | undefined;

  const live = () => (panel && !panel.isDestroyed() ? panel : undefined);
  const fromPanel = (event: IpcMainEvent | IpcMainInvokeEvent) => {
    const window = live();
    return Boolean(window && event.sender === window.webContents);
  };
  let hiding = false;
  const hide = () => {
    const window = live();
    if (!window?.isVisible() || hiding) return;
    hiding = true;
    // Windows leaves a hidden window in the foreground, so keys would go nowhere; minimizing
    // first hands the foreground back to the app the panel opened over.
    if (platform === "win32") window.minimize();
    window.hide();
    hiding = false;
  };

  function createPanel() {
    const window = new BrowserWindow({
      title: "Quick capture",
      width,
      height: 120,
      show: false,
      frame: false,
      resizable: false,
      minimizable: false,
      maximizable: false,
      fullscreenable: false,
      skipTaskbar: true,
      alwaysOnTop: true,
      // An NSPanel takes the keyboard without bringing inkling's other windows forward.
      ...(platform === "darwin" && { type: "panel" }),
      backgroundColor: windowBackground(nativeTheme.shouldUseDarkColors),
      webPreferences: {
        preload,
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        spellcheck: true,
        // The panel draws the next clip while hidden, so it opens on it and not the last one.
        backgroundThrottling: false,
      },
    });
    window.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    window.webContents.on("will-navigate", (event) => event.preventDefault());
    // Like the system's own launchers, the panel leaves when the person goes elsewhere.
    window.on("blur", hide);
    window.on("closed", () => {
      if (panel === window) panel = undefined;
    });
    loaded = window.loadURL(url).catch((error: unknown) => {
      console.error("inkling: the quick capture panel did not load", error);
    });
    panel = window;
    return window;
  }

  let opening: Promise<void> | undefined;
  // A second press while the panel is still opening must not read the clipboard twice.
  const open = () =>
    (opening ??= show().finally(() => {
      opening = undefined;
    }));

  async function show() {
    if (stopped) return;
    const window = live() ?? createPanel();
    if (window.isVisible()) {
      window.focus();
      return;
    }
    const { snapshot: next, clip } = await readClipboard();
    snapshot = next;
    await loaded;
    if (window.isDestroyed()) return;
    const { promise, resolve } = Promise.withResolvers<number | null>();
    drawn = resolve;
    // A page that never answers must not leave the shortcut doing nothing.
    const timer = setTimeout(() => resolve(null), 500);
    window.webContents.send(channels.quickCaptureOpen, clip);
    const height = await promise;
    clearTimeout(timer);
    drawn = undefined;
    if (window.isDestroyed()) return;
    // On the display the pointer is on, centred, a third of the way down like a launcher.
    const area = screen.getDisplayNearestPoint(screen.getCursorScreenPoint()).workArea;
    const panelHeight = height ?? window.getBounds().height;
    window.setBounds({
      x: Math.round(area.x + (area.width - width) / 2),
      y: Math.round(area.y + (area.height - panelHeight) / 3),
      width,
      height: panelHeight,
    });
    if (window.isMinimized()) window.restore();
    window.show();
    window.focus();
  }

  const toggle = () => {
    if (live()?.isFocused()) hide();
    else void open();
  };

  function applyShortcut() {
    if (state.enabled && !registered) {
      try {
        registered = globalShortcut.register(keys, toggle);
      } catch (error) {
        console.error("inkling: the quick capture shortcut could not be registered", error);
      }
      if (!registered)
        console.warn(`inkling: ${keys} belongs to another app; quick capture is off`);
    } else if (!state.enabled && registered) {
      globalShortcut.unregister(keys);
      registered = false;
    }
    state = {
      enabled: state.enabled,
      status: !state.enabled ? "off" : registered ? "on" : "taken",
    };
    return state;
  }

  ipcMain.on(channels.quickCaptureShown, (event, height: unknown) => {
    if (!fromPanel(event)) return;
    drawn?.(typeof height === "number" && height >= 48 && height <= 480 ? Math.ceil(height) : null);
  });
  ipcMain.on(channels.quickCaptureDismiss, (event) => {
    if (fromPanel(event)) hide();
  });
  ipcMain.handle(
    channels.quickCaptureSave,
    async (event, note: unknown): Promise<QuickCaptureResult> => {
      if (!fromPanel(event)) throw new Error("Only the quick capture panel can save.");
      if (typeof note !== "string" || note.length > quickCaptureNoteLimit)
        throw new Error("Invalid request.");
      try {
        const saved = await saveQuickCapture(snapshot, note, await library());
        if (!saved.existing) return { status: "saved" };
        onExisting(saved.id);
        return { status: "existing" };
      } catch (error) {
        const message = error instanceof Error ? error.message : "The capture could not be saved.";
        return { status: "failed", message };
      }
    },
  );
  ipcMain.handle(channels.quickCaptureState, () => state);
  ipcMain.handle(channels.quickCaptureSetEnabled, async (event, enabled: unknown) => {
    if (!isLibraryWindow(event)) throw new Error("Only the library window can change this.");
    if (typeof enabled !== "boolean") throw new Error("Enabled must be true or false.");
    state = { ...state, enabled };
    await mkdir(dirname(preferencesPath), { recursive: true });
    const temporary = `${preferencesPath}.tmp`;
    await writeFile(temporary, JSON.stringify({ enabled }) + "\n", { mode: 0o600 });
    await rename(temporary, preferencesPath);
    return applyShortcut();
  });

  return {
    /** Registers the shortcut unless Settings turned it off. Another app holding it is not an error. */
    async start() {
      if (started) return;
      started = true;
      const enabled = await readFile(preferencesPath, "utf8").then(readEnabled, () => true);
      if (stopped) return;
      state = { ...state, enabled };
      applyShortcut();
    },
    open,
    /** The panel while it is on screen: programs drive it then instead of the library window. */
    contents: () => {
      const window = live();
      return window?.isVisible() ? window.webContents : undefined;
    },
    stop() {
      stopped = true;
      if (registered) globalShortcut.unregister(keys);
      registered = false;
      live()?.destroy();
    },
  };
}
