import type {
  CaptureCompanionChange,
  Platform,
  UpdateChannel,
  UpdateState,
} from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import {
  app,
  BrowserWindow,
  clipboard,
  ClipboardItem,
  desktopCapturer,
  dialog,
  type IpcMainInvokeEvent,
  ipcMain,
  session,
  shell,
} from "electron";
import { isAbsolute, join } from "node:path";
import { channels } from "./channels.ts";
import { companionCommand, companionDisabledReason, createCaptureCompanion } from "./companion.ts";
import { setCompanionLoginEntry } from "./companion-login.ts";
import { prepareAppImageCompanionCommand } from "./companion-linux.ts";
import { createDisplayCaptureHandler } from "./display-capture.ts";
import { resolveLibraryAsset } from "./library-asset.ts";
import type { LibraryClient } from "./library-client.ts";
import { createSingleFlightDirectoryPicker } from "./native-dialog.ts";
import { assetsDirectoryOf } from "./protocol.ts";
import { createRemoteAccess } from "./remote-access.ts";
import { appUpdates } from "./updates/app-updates.ts";

// The page is untrusted, so every argument it sends is checked before use.
function text(value: unknown) {
  if (typeof value !== "string" || value.length > 500) throw new Error("Invalid request.");
  return value;
}
function updateChannel(value: unknown): UpdateChannel {
  if (value !== "latest" && value !== "nightly") throw new Error("Unknown update channel.");
  return value;
}
function booleanValue(value: unknown) {
  if (typeof value !== "boolean") throw new Error("Invalid request.");
  return value;
}
function companionChange(value: unknown): CaptureCompanionChange {
  if (typeof value !== "object" || value === null) throw new Error("Invalid request.");
  const change: CaptureCompanionChange = {};
  if ("enabled" in value) {
    if (typeof value.enabled !== "boolean") throw new Error("Invalid request.");
    change.enabled = value.enabled;
  }
  if ("wake" in value) {
    if (value.wake !== "wake" && value.wake !== "defer") throw new Error("Invalid request.");
    change.wake = value.wake;
  }
  if (change.enabled === undefined && change.wake === undefined)
    throw new Error("Invalid request.");
  return change;
}
const windowOf = (event: IpcMainInvokeEvent) => BrowserWindow.fromWebContents(event.sender);
const desktopPlatform = (): Platform => {
  if (process.platform === "darwin" || process.platform === "linux" || process.platform === "win32")
    return process.platform;
  throw new Error("This platform has no capture companion login entry.");
};

/** Folder picker, show in folder, updates and screenshots: the bridge calls that need the OS. */
export function registerNativeHandlers({
  libraryDirectory,
  library,
  mainWindow,
}: {
  libraryDirectory: string;
  library: () => Promise<LibraryClient>;
  mainWindow: () => BrowserWindow | undefined;
}) {
  const chooseDirectory = createSingleFlightDirectoryPicker<BrowserWindow>((parent, options) =>
    dialog.showOpenDialog(parent, options),
  );
  ipcMain.handle(channels.chooseDirectory, (event, title: unknown) =>
    chooseDirectory(windowOf(event), text(title)),
  );
  ipcMain.handle(channels.showItemInFolder, async (_event, itemId: unknown) => {
    const item = await (await library()).item({ id: text(itemId) });
    if (!item?.localAssetPath) return;
    const file = await resolveLibraryAsset(
      assetsDirectoryOf(libraryDirectory),
      item.localAssetPath,
    );
    if (!file) throw new Error("This item's file is missing from the library folder.");
    shell.showItemInFolder(file);
  });

  let transfers:
    | Promise<ReturnType<typeof import("./item-transfer.ts").createItemTransfer>>
    | undefined;
  let sharingClosed = false;
  const transfer = () =>
    (transfers ??= import("./item-transfer.ts").then(({ createItemTransfer }) =>
      createItemTransfer({
        assetsDirectory: assetsDirectoryOf(libraryDirectory),
        temporaryDirectory: app.getPath("temp"),
        item: async (id) => (await library()).item({ id }),
      }),
    ));
  const trustedTransfer = (event: IpcMainInvokeEvent) => {
    const window = mainWindow();
    if (
      sharingClosed ||
      !window ||
      window.isDestroyed() ||
      event.sender !== window.webContents ||
      event.senderFrame !== window.webContents.mainFrame
    )
      throw new Error("Only the library window can share an item.");
    return window;
  };
  ipcMain.handle(channels.copyItemImage, async (event, id: unknown) => {
    trustedTransfer(event);
    const { png, scaled } = await (await transfer()).image(text(id));
    trustedTransfer(event);
    await clipboard.write([
      new ClipboardItem({ "image/png": new Blob([new Uint8Array(png)], { type: "image/png" }) }),
    ]);
    return { scaled };
  });
  ipcMain.handle(channels.startItemDrag, async (event, id: unknown) => {
    trustedTransfer(event);
    const itemId = text(id);
    const file = await (await transfer()).file(itemId);
    // Never decode an imported thumbnail in main: even its dimensions are untrusted.
    const icon = await app.getFileIcon(file, { size: "normal" });
    trustedTransfer(event).webContents.startDrag({ file, icon });
  });

  const companionExecutable = join(
    process.resourcesPath,
    "companion",
    process.platform === "win32" ? "inkling-companion.exe" : "inkling-companion",
  );
  let companionStatus: string | undefined;
  const companion = createCaptureCompanion({
    libraryDirectory,
    disabledReason: companionDisabledReason({
      isPackaged: app.isPackaged,
      portable: app.isPackaged && process.env.INKLING_PORTABLE === "1",
      platform: process.platform,
    }),
    command: (wake) =>
      companionCommand({
        companionExecutable,
        libraryDirectory,
        inklingExecutable: process.env.APPIMAGE ?? app.getPath("exe"),
        wake,
      }),
    prepareCommand: (command) =>
      process.platform === "linux" && process.env.APPIMAGE
        ? prepareAppImageCompanionCommand({
            command,
            cacheDirectory: join(
              process.env.XDG_CACHE_HOME && isAbsolute(process.env.XDG_CACHE_HOME)
                ? process.env.XDG_CACHE_HOME
                : join(app.getPath("home"), ".cache"),
              "inkling",
            ),
          })
        : Promise.resolve(command),
    login: {
      set: (enabled, command) =>
        setCompanionLoginEntry({
          platform: desktopPlatform(),
          enabled,
          command,
          homeDirectory: app.getPath("home"),
          xdgConfigHome: process.env.XDG_CONFIG_HOME,
          setWindowsLoginItem: (settings) => app.setLoginItemSettings(settings),
        }),
    },
    onChange: (state) => {
      if (state.status === "error")
        log("warn", "the capture companion has a problem", {}, state.message ?? "");
      else if (state.status !== companionStatus)
        log("info", "the capture companion", { status: state.status });
      companionStatus = state.status;
      for (const window of BrowserWindow.getAllWindows())
        if (!window.isDestroyed()) window.webContents.send(channels.companionChanged, state);
    },
  });
  let updateStatus: UpdateState["status"] | undefined;
  const updates = appUpdates({
    libraryDirectory,
    companion: {
      stopBeforeInstall: companion.suspendForUpdate,
      restore: async () => {
        try {
          await companion.resumeAfterUpdate();
        } catch (error) {
          log("error", "the capture companion could not be restored", {}, error);
        }
      },
    },
    onChange: (state) => {
      // Progress changes the state many times a second; its status changes a few times.
      if (state.status !== updateStatus) {
        const fields = {
          status: state.status,
          version: state.availableVersion ?? undefined,
          step: state.errorContext ?? undefined,
        };
        if (state.status === "error") log("warn", "update", fields, state.message ?? "");
        else log("info", "update", fields);
      }
      updateStatus = state.status;
      remote.channelChanged(state.channel);
      for (const window of BrowserWindow.getAllWindows())
        window.webContents.send(channels.updateChanged, state);
    },
  });
  ipcMain.handle(channels.companionState, () => companion.state());
  ipcMain.handle(channels.companionSet, (_event, change: unknown) =>
    companion.set(companionChange(change)),
  );
  let remoteStatus: string | undefined;
  const remote = createRemoteAccess({
    preferencesPath: join(libraryDirectory, "remote-access.json"),
    library,
    updateChannel: async () => (await updates.state()).channel,
    onChange: (state) => {
      if (state.status === "error")
        log("warn", "reaching the library from anywhere failed", {}, state.message ?? "");
      else if (state.status !== remoteStatus)
        log("info", "reaching the library from anywhere", { status: state.status });
      remoteStatus = state.status;
      const window = mainWindow();
      if (window && !window.isDestroyed()) window.webContents.send(channels.remoteChanged, state);
    },
  });
  ipcMain.handle(channels.remoteState, () => remote.state());
  ipcMain.handle(channels.remoteSet, (_event, change: unknown) => {
    const { enabled, signalingUrl } = (change ?? {}) as Record<string, unknown>;
    if (typeof enabled !== "boolean" || (signalingUrl !== null && typeof signalingUrl !== "string"))
      throw new Error("Invalid request.");
    return remote.set({ enabled, signalingUrl: signalingUrl === null ? null : text(signalingUrl) });
  });
  ipcMain.handle(channels.updateState, () => updates.state());
  ipcMain.handle(channels.updateCheck, () => updates.check());
  ipcMain.handle(channels.updateDownload, () => updates.download());
  ipcMain.handle(channels.updateInstall, (_event, version: unknown) => {
    if (typeof version !== "string") throw new Error("Unknown update version.");
    return updates.install(version);
  });
  ipcMain.handle(channels.updateCancel, () => updates.cancel());
  ipcMain.handle(channels.updateSetChannel, (_event, channel: unknown) =>
    updates.setChannel(updateChannel(channel)),
  );
  ipcMain.handle(channels.updateSetAutomaticUpdates, (_event, automaticUpdates: unknown) =>
    updates.setAutomaticUpdates(booleanValue(automaticUpdates)),
  );

  session.defaultSession.setDisplayMediaRequestHandler(
    createDisplayCaptureHandler({
      isMainFrame: (frame) => {
        const window = mainWindow();
        return Boolean(window && !window.isDestroyed() && frame === window.webContents.mainFrame);
      },
      getSources: () =>
        desktopCapturer.getSources({ types: ["screen"], thumbnailSize: { width: 0, height: 0 } }),
      usesPortal: Boolean(
        process.env.WAYLAND_DISPLAY || process.env.XDG_SESSION_TYPE === "wayland",
      ),
      chooseSource: async (names) => {
        const window = mainWindow();
        if (!names.length || !window || window.isDestroyed()) return -1;
        const { response } = await dialog.showMessageBox(window, {
          type: "question",
          title: "Capture a screenshot",
          message: "Choose a screen to save to your library",
          buttons: ["Cancel", ...names],
          defaultId: 0,
          cancelId: 0,
        });
        return response - 1;
      },
    }),
    // macOS 15 and later show their own picker and never call the handler.
    { useSystemPicker: process.platform === "darwin" },
  );
  return {
    startCompanion: companion.start,
    stop: async () => {
      sharingClosed = true;
      await companion.close();
      await remote.stop();
      await (await transfers)?.close();
    },
    beginUpdatesQuit: updates.beginQuit,
    cancelUpdatesQuit: updates.cancelQuit,
    installUpdatesOnQuit: updates.installOnQuit,
  };
}
