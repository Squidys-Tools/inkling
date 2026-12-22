import type { FailedCapture, WindowState } from "@inkling/contracts/desktop";
import {
  type Action,
  type GlobalCommand,
  type InputAction,
  isGlobalAction,
  isShortcutAction,
} from "@inkling/contracts/shortcuts";
import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  type IpcMainInvokeEvent,
  type WebContents,
} from "electron";
import { randomUUID } from "node:crypto";
import { join } from "node:path";
import { createScreenshotImporter } from "./screenshot-import.ts";
import { createSingleFlightDirectoryPicker } from "../native-dialog.ts";
import { channels } from "../channels.ts";
import type { LibraryClient } from "../library-client.ts";
import { downloadImage } from "./image-download.ts";
import { importInbox } from "./inbox.ts";
import { deepLinkInbox, saveCapture } from "./save.ts";
import { startCaptureServer, type WindowDriver } from "./server.ts";

/**
 * Types or presses keys in the page as real input, so the page cannot tell it from a person's.
 * Chromium drops input to an unfocused page, so this focuses it, which raises the window.
 */
function sendInput(contents: WebContents, action: InputAction) {
  if (!contents.isFocused()) contents.focus();
  if (action.command === "type") return void contents.insertText(action.text).catch(() => {});
  const modifiers: ("control" | "meta" | "shift" | "alt")[] = [];
  if (action.mod) modifiers.push(process.platform === "darwin" ? "meta" : "control");
  if (action.shift) modifiers.push("shift");
  if (action.alt) modifiers.push("alt");
  // Electron names arrow keys Left, Right, Up and Down; KeyboardEvent.key names them ArrowLeft.
  const keyCode = action.key.startsWith("Arrow") ? action.key.slice(5) : action.key;
  contents.sendInputEvent({ type: "keyDown", keyCode, modifiers });
  // A printable key types, and Enter submits a form, only through a char event; a chord types nothing.
  const char = keyCode === "Enter" ? "\r" : keyCode;
  if (char.length === 1 && !action.mod)
    contents.sendInputEvent({ type: "char", keyCode: char, modifiers });
  contents.sendInputEvent({ type: "keyUp", keyCode, modifiers });
}

/**
 * Captures that come from outside the app: `inkling://` links and the browser
 * extension's loopback receiver. Main saves them itself, so they work with no
 * window open and never open a page; windows see new cards as library changes.
 */
export function outsideCaptures({
  libraryDirectory,
  library,
  onUserVisibleIntent = () => {},
  panel = () => undefined,
  runGlobal = () => {},
  overlay,
}: {
  libraryDirectory: string;
  library: () => Promise<LibraryClient>;
  onUserVisibleIntent?: () => void;
  /** A panel on screen over the library window, such as quick capture, takes input and state. */
  panel?: () => WebContents | undefined;
  /** Runs a command main owns, such as opening quick capture, which needs no window. */
  runGlobal?: (command: GlobalCommand) => void;
  /** The screenshot overlay, which takes its own controls while it is up. */
  overlay?: {
    run: (action: Action) => boolean;
    describe: (state: WindowState | null) => WindowState | null;
  };
}) {
  // A failure with no window to show it waits for the next window that is ready.
  const readyWindows = new Set<WebContents>();
  const pendingFailures: FailedCapture[] = [];
  let pendingOpen: string | null = null;
  // A capture the library already had opens that item instead, now or in the next ready window.
  const liveWindows = () => [...readyWindows].filter((contents) => !contents.isDestroyed());
  const openExisting = (itemId: string) => {
    const live = liveWindows();
    if (live.length === 0) pendingOpen = itemId;
    for (const contents of live) contents.send(channels.openItem, itemId);
  };
  // Node's fetch, not net.fetch: it returns a redirect unfollowed, so each hop is checked first.
  const download = (url: string) => downloadImage(url, fetch);
  const reportFailure = (failure: FailedCapture) => {
    const live = liveWindows();
    if (live.length === 0) pendingFailures.push(failure);
    for (const contents of live) contents.send(channels.captures, [failure]);
  };
  const receive = deepLinkInbox({
    library,
    downloadImage: download,
    onFailure: reportFailure,
    onExisting: openExisting,
  });
  let importingInbox = false;
  let importInboxAgain = false;
  let inboxImport = Promise.resolve();
  let inboxRetry: NodeJS.Timeout | undefined;
  const inboxIdleWaiters: (() => void)[] = [];
  const inboxIdle = () => !importingInbox && inboxRetry === undefined;
  const reportInboxIdle = () => {
    if (!inboxIdle()) return;
    for (const resolve of inboxIdleWaiters.splice(0)) resolve();
  };
  const queueInboxImport = () => {
    if (inboxRetry) {
      clearTimeout(inboxRetry);
      inboxRetry = undefined;
    }
    if (importingInbox) {
      // A file can finish its atomic rename after the current scan has listed the inbox.
      importInboxAgain = true;
      return inboxImport;
    }
    importingInbox = true;
    inboxImport = (async () => {
      try {
        let retained = 0;
        do {
          importInboxAgain = false;
          retained = (
            await importInbox({
              libraryDirectory,
              save: (capture, source) =>
                library().then((client) => saveCapture(capture, client, download, source)),
              onFailure: reportFailure,
              onExisting: openExisting,
            })
          ).retained;
        } while (importInboxAgain);
        if (retained > 0) {
          inboxRetry = setTimeout(() => {
            inboxRetry = undefined;
            void queueInboxImport();
          }, 10_000);
          inboxRetry.unref();
        }
      } catch (error) {
        console.error("inkling: the capture inbox could not be imported", error);
      } finally {
        importingInbox = false;
        reportInboxIdle();
      }
    })();
    return inboxImport;
  };
  const stateReplies = new Map<
    string,
    { resolve: (state: WindowState | null) => void; timer: NodeJS.Timeout }
  >();
  const driver: WindowDriver = {
    run(action) {
      if (isGlobalAction(action)) {
        runGlobal(action.command);
        return true;
      }
      if (overlay?.run(action)) return true;
      // Shortcut commands belong to the library window; the rest go to what has the keyboard.
      const contents = (!isShortcutAction(action) && panel()) || liveWindows()[0];
      if (!contents) return false;
      if (isShortcutAction(action)) contents.send(channels.command, action.command);
      else if (action.command === "type" || action.command === "press") sendInput(contents, action);
      else contents.send(channels.action, action);
      return true;
    },
    state() {
      const contents = panel() ?? liveWindows()[0];
      if (!contents) return Promise.resolve(null);
      const id = randomUUID();
      const { promise, resolve } = Promise.withResolvers<WindowState | null>();
      // A page that is reloading never answers; the request must not hang the receiver.
      const timer = setTimeout(() => stateReplies.delete(id) && resolve(null), 5_000);
      stateReplies.set(id, { resolve, timer });
      contents.send(channels.windowStateRequest, id);
      return overlay ? promise.then(overlay.describe) : promise;
    },
    async screenshot() {
      const contents = panel() ?? liveWindows()[0];
      if (!contents) return null;
      const image = await contents.capturePage();
      return image.isEmpty() ? null : image.toPNG();
    },
  };
  let server: Awaited<ReturnType<typeof startCaptureServer>> | undefined;
  let serverStarting: Promise<void> | undefined;
  let stopping = false;
  let screenshots: ReturnType<typeof createScreenshotImporter> | undefined;
  const trustedScreenshot = (event: IpcMainInvokeEvent) => {
    if (!readyWindows.has(event.sender) || event.senderFrame !== event.sender.mainFrame)
      throw new Error("Only the library window can configure auto-import.");
    const window = BrowserWindow.fromWebContents(event.sender);
    if (!window || window.isDestroyed()) throw new Error("No library window.");
    return window;
  };
  // The request arrives while the user is in the browser, so the app comes forward to ask.
  const approvePairing = async (signal: AbortSignal) => {
    onUserVisibleIntent();
    app.focus({ steal: true });
    const options = {
      type: "question" as const,
      message: "Connect the browser extension?",
      detail:
        "A browser extension asked to save to this library. Connect it only if you just pressed Connect in the inkling extension.",
      buttons: ["Connect", "Cancel"],
      defaultId: 1,
      cancelId: 1,
      signal,
    };
    const parent = BrowserWindow.getAllWindows().find((window) => window.isVisible());
    const { response } = await (parent
      ? dialog.showMessageBox(parent, options)
      : dialog.showMessageBox(options));
    return response === 0;
  };
  const runningServer = () => {
    if (!server) throw new Error("The browser extension receiver is not running.");
    return server;
  };

  return {
    openExisting,
    /** Resolves when no inbox scan or retained-file retry is still active. */
    whenInboxIdle: () =>
      inboxIdle()
        ? Promise.resolve()
        : new Promise<void>((resolve) => {
            inboxIdleWaiters.push(resolve);
          }),
    /** Takes capture links and `--import-inbox` among launch or second-instance arguments. */
    receive(argv: readonly string[]) {
      for (const argument of argv) {
        if (argument.startsWith("inkling:")) void receive(argument);
        else if (argument === "--import-inbox") void queueInboxImport();
      }
    },
    windowReady(contents: WebContents) {
      if (!readyWindows.has(contents)) {
        readyWindows.add(contents);
        contents.once("destroyed", () => readyWindows.delete(contents));
      }
      if (pendingFailures.length > 0) contents.send(channels.captures, pendingFailures.splice(0));
      if (pendingOpen) contents.send(channels.openItem, pendingOpen);
      pendingOpen = null;
    },
    async start() {
      // An unpackaged build must not take `inkling://` from the installed app, and a portable one
      // registers nothing outside its own folder.
      if (app.isPackaged && process.env.INKLING_PORTABLE !== "1")
        app.setAsDefaultProtocolClient("inkling");
      ipcMain.on(channels.windowStateReply, (event, id: unknown, state: WindowState | null) => {
        const known = readyWindows.has(event.sender) || event.sender === panel();
        if (!known || typeof id !== "string") return;
        const pending = stateReplies.get(id);
        if (!pending) return;
        stateReplies.delete(id);
        clearTimeout(pending.timer);
        pending.resolve(state);
      });
      ipcMain.handle(
        channels.captureReceiver,
        () => server?.status() ?? { running: false, port: null },
      );
      ipcMain.handle(channels.captureRegenerateToken, async () => {
        await runningServer().regeneratePairingToken();
      });
      ipcMain.handle(
        channels.captureTestReceiver,
        async () => (await server?.answersHealthCheck()) ?? false,
      );
      const importer = createScreenshotImporter({
        preferencesPath: join(libraryDirectory, "screenshot-import.json"),
        defaultDirectory: join(app.getPath("pictures"), "Screenshots"),
        save: async (input) => (await library()).saveScreenshot(input),
      });
      screenshots = importer;
      const choose = createSingleFlightDirectoryPicker<BrowserWindow>((parent, options) =>
        dialog.showOpenDialog(parent, options),
      );
      ipcMain.handle(channels.screenshotState, (event) => {
        trustedScreenshot(event);
        return importer.getState();
      });
      ipcMain.handle(channels.screenshotSetEnabled, (event, enabled: unknown) => {
        trustedScreenshot(event);
        if (typeof enabled !== "boolean") throw new Error("Enabled must be true or false.");
        return importer.configure({ enabled });
      });
      ipcMain.handle(channels.screenshotAddDirectory, async (event) => {
        const window = trustedScreenshot(event);
        const directory = await choose(window, "Add a folder to auto-import from");
        trustedScreenshot(event);
        return directory ? importer.configure({ add: directory }) : importer.getState();
      });
      ipcMain.handle(channels.screenshotRemoveDirectory, async (event, directory: unknown) => {
        trustedScreenshot(event);
        // Only a folder already on the list can be named; the renderer never adds by path.
        const listed = (await importer.getState()).folders.some(
          (folder) => folder.directory === directory,
        );
        if (typeof directory !== "string" || !listed)
          throw new Error("That folder is not on the auto-import list.");
        return importer.configure({ remove: directory });
      });
      void queueInboxImport();
      serverStarting = (async () => {
        try {
          const started = await startCaptureServer({
            libraryDirectory,
            save: async (capture) => {
              const saved = await saveCapture(capture, await library(), download);
              if (saved.existing) openExisting(saved.id);
              return saved;
            },
            driver,
            approvePairing,
          });
          if (stopping) await started.close();
          else server = started;
        } catch (error) {
          console.error("inkling: the browser extension receiver did not start", error);
        }
      })();
      await serverStarting;
    },
    stop: async () => {
      stopping = true;
      if (inboxRetry) {
        clearTimeout(inboxRetry);
        inboxRetry = undefined;
        reportInboxIdle();
      }
      await serverStarting;
      await screenshots?.close();
      await server?.close();
    },
  };
}
