import type { FailedCapture, WindowState } from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import type { Peer } from "@inkling/rpc-electron/peer";
import {
  type Action,
  type InputAction,
  isDesktopAction,
  isShortcutAction,
  parseAction,
} from "@inkling/contracts/shortcuts";
import {
  app,
  BrowserWindow,
  ipcMain,
  type IpcMainInvokeEvent,
  nativeImage,
  type WebContents,
} from "electron";
import { randomUUID } from "node:crypto";
import { channels } from "../channels.ts";
import type { LibraryClient } from "../library-client.ts";
import {
  askOverWindow,
  directoryPicker,
  lendClipboard,
  offscreen,
  painted,
  unfocused,
} from "../offscreen.ts";
import type { AppCalls, Handlers, ServiceCalls } from "../service/protocol.ts";
import { downloadImage } from "@inkling/ingestion/image-download";
import { deepLinkInbox } from "./save.ts";

/**
 * Types or presses keys in the page as real input, so the page cannot tell it from a person's.
 * Chromium drops input to an unfocused page, so this focuses it, which raises the window. A page
 * run for a program always counts as focused.
 */
async function sendInput(contents: WebContents, action: InputAction) {
  if (!offscreen && !unfocused && !contents.isFocused()) contents.focus();
  if (action.command === "type") return contents.insertText(action.text);
  if (offscreen && action.mod && action.key.toLowerCase() === "v") await lendClipboard(contents);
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

/** What the service asks of the app about windows; main answers the rest. */
type WindowCalls = Omit<AppCalls, "log" | "cannotOpen" | "quit">;

/**
 * The app's part in captures that come from outside it. `inkling://` links arrive at
 * the app, which saves them itself. The service takes in the rest and asks here for
 * what needs a window: showing a card, asking the user, driving the page.
 */
export function outsideCaptures({
  library,
  service,
  onUserVisibleIntent = () => {},
  overlays = [],
}: {
  library: () => Promise<LibraryClient>;
  service: () => Promise<Peer<ServiceCalls>>;
  onUserVisibleIntent?: () => void;
  /** What stands over the page and takes its own actions: the screenshot overlay and the stand-ins. */
  overlays?: {
    run: (action: Action) => boolean;
    describe: (state: WindowState | null) => WindowState | null;
  }[];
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
  const showFailures = (failures: FailedCapture[]) => {
    const live = liveWindows();
    if (live.length === 0) pendingFailures.push(...failures);
    for (const contents of live) contents.send(channels.captures, failures);
  };
  // Node's fetch, not net.fetch: it returns a redirect unfollowed, so each hop is checked first.
  const download = (url: string) => downloadImage(url, fetch);
  const receive = deepLinkInbox({
    library,
    downloadImage: download,
    onFailure: (failure) => {
      // Its `url` is what the user saved, so only the reason goes to the log.
      log("warn", "a capture from outside the app failed", {}, failure.message);
      showFailures([failure]);
    },
    onExisting: openExisting,
  });
  const askService = <Name extends keyof ServiceCalls>(
    name: Name,
    ...input: Parameters<ServiceCalls[Name]>
  ) => service().then((peer) => peer.call(name, ...input));

  const stateReplies = new Map<
    string,
    { resolve: (state: WindowState | null) => void; timer: NodeJS.Timeout }
  >();
  // The request arrives while the user is in the browser, so the app comes forward to ask.
  let pairing: AbortController | undefined;
  // Typed text takes longer to land than a key, so each waits for the one before it.
  let inputs = Promise.resolve();
  const calls: Handlers<WindowCalls> = {
    runAction(given) {
      const action = parseAction(given);
      if (!action) return null;
      if (overlays.some((overlay) => overlay.run(action))) return true;
      const contents = liveWindows()[0];
      if (!contents) return false;
      if (isShortcutAction(action)) contents.send(channels.command, action.command);
      else if (action.command === "type" || action.command === "press")
        inputs = inputs.then(() => sendInput(contents, action)).catch(() => {});
      else if (isDesktopAction(action)) return false;
      else contents.send(channels.action, action);
      return true;
    },
    windowState() {
      const contents = liveWindows()[0];
      if (!contents) return null;
      const id = randomUUID();
      const { promise, resolve } = Promise.withResolvers<WindowState | null>();
      // A page that is reloading never answers; the request must not hang the receiver.
      const timer = setTimeout(() => stateReplies.delete(id) && resolve(null), 5_000);
      stateReplies.set(id, { resolve, timer });
      contents.send(channels.windowStateRequest, id);
      return promise.then((state) =>
        overlays.reduce((described, overlay) => overlay.describe(described), state),
      );
    },
    async windowScreenshot() {
      const contents = liveWindows()[0];
      if (!contents) return null;
      if (offscreen && !painted.has(contents)) {
        contents.invalidate();
        return null;
      }
      const image = await contents.capturePage();
      return image.isEmpty() ? null : image.toPNG().toString("base64");
    },
    async approvePairing() {
      onUserVisibleIntent();
      pairing = new AbortController();
      const approved = await askOverWindow(
        {
          message: "Connect the browser extension?",
          detail:
            "A browser extension asked to save to this library. Connect it only if you just pressed Connect in the inkling extension.",
          confirm: "Connect",
        },
        pairing.signal,
      );
      log("info", "the browser extension asked to connect", { approved });
      return approved;
    },
    cancelPairing: () => pairing?.abort(),
    // The worker cannot reach nativeImage, so Windows and macOS posters come through here.
    async shellThumbnail({ path, edge }) {
      try {
        const image = await nativeImage.createThumbnailFromPath(path, {
          width: edge,
          height: edge,
        });
        return image.isEmpty() ? null : image.toPNG().toString("base64");
      } catch {
        return null;
      }
    },
    captureFailed: showFailures,
    openItem: openExisting,
  };

  const trustedScreenshot = (event: IpcMainInvokeEvent) => {
    if (!readyWindows.has(event.sender) || event.senderFrame !== event.sender.mainFrame)
      throw new Error("Only the library window can configure auto-import.");
    const window = BrowserWindow.fromWebContents(event.sender);
    if (!window || window.isDestroyed()) throw new Error("No library window.");
    return window;
  };

  return {
    calls,
    /** Takes capture links and `--import-inbox` among launch or second-instance arguments. */
    receive(argv: readonly string[]) {
      for (const argument of argv) {
        if (argument.startsWith("inkling:")) void receive(argument);
        else if (argument === "--import-inbox")
          void askService("importInbox").catch((error) =>
            log("error", "the capture inbox could not be imported", {}, error),
          );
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
    start() {
      // An unpackaged build must not take `inkling://` from the installed app.
      if (app.isPackaged) app.setAsDefaultProtocolClient("inkling");
      ipcMain.on(channels.windowStateReply, (event, id: unknown, state: WindowState | null) => {
        if (!readyWindows.has(event.sender) || typeof id !== "string") return;
        const pending = stateReplies.get(id);
        if (!pending) return;
        stateReplies.delete(id);
        clearTimeout(pending.timer);
        pending.resolve(state);
      });
      ipcMain.handle(channels.captureReceiver, () => askService("captureReceiver"));
      ipcMain.handle(channels.captureRegenerateToken, () => askService("regeneratePairingToken"));
      ipcMain.handle(channels.captureTestReceiver, () => askService("testReceiver"));
      const choose = directoryPicker();
      ipcMain.handle(channels.screenshotState, (event) => {
        trustedScreenshot(event);
        return askService("screenshotState");
      });
      ipcMain.handle(channels.screenshotSetEnabled, (event, enabled: unknown) => {
        trustedScreenshot(event);
        if (typeof enabled !== "boolean") throw new Error("Enabled must be true or false.");
        return askService("configureScreenshots", { enabled });
      });
      ipcMain.handle(channels.screenshotAddDirectory, async (event) => {
        const window = trustedScreenshot(event);
        const directory = await choose(window, "Add a folder to auto-import from");
        trustedScreenshot(event);
        return directory
          ? askService("configureScreenshots", { add: directory })
          : askService("screenshotState");
      });
      ipcMain.handle(channels.screenshotRemoveDirectory, async (event, directory: unknown) => {
        trustedScreenshot(event);
        // Only a folder already on the list can be named; the renderer never adds by path.
        const listed = (await askService("screenshotState")).folders.some(
          (folder) => folder.directory === directory,
        );
        if (typeof directory !== "string" || !listed)
          throw new Error("That folder is not on the auto-import list.");
        return askService("configureScreenshots", { remove: directory });
      });
    },
  };
}
