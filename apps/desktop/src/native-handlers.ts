import {
  type AgentSetup,
  aiApps,
  type UpdateChannel,
  type UpdateState,
} from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { type AiAppHost, connectAiApp, connectedAiApps, disconnectAiApp } from "./agent/ai-apps.ts";
import {
  app,
  BrowserWindow,
  clipboard,
  ClipboardItem,
  type IpcMainInvokeEvent,
  ipcMain,
} from "electron";
import { join } from "node:path";
import { channels } from "./channels.ts";
import type { createBackgroundSetting } from "./background.ts";
import type { createServiceChoice } from "./rust-service.ts";
import { resolveLibraryAsset } from "./library-asset.ts";
import type { LibraryClient } from "./library-client.ts";
import {
  directoryPicker,
  keepCopy,
  offscreen,
  opened,
  openExternal,
  showItemInFolder,
} from "./offscreen.ts";
import { assetsDirectoryOf } from "./protocol.ts";
import { createRemoteAccess } from "./remote-access.ts";
import type { createScreenCapture } from "./screen-capture.ts";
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
const windowOf = (event: IpcMainInvokeEvent) => BrowserWindow.fromWebContents(event.sender);
/** Folder picker, show in folder, updates and screenshots: the bridge calls that need the OS. */
export function registerNativeHandlers({
  libraryDirectory,
  library,
  mainWindow,
  screenCapture,
  background,
  serviceChoice,
  service,
  agentSetup,
}: {
  libraryDirectory: string;
  library: () => Promise<LibraryClient>;
  mainWindow: () => BrowserWindow | undefined;
  screenCapture: ReturnType<typeof createScreenCapture>;
  background: ReturnType<typeof createBackgroundSetting>;
  serviceChoice: ReturnType<typeof createServiceChoice>;
  /** Stops the library service for an installer, and starts it again if that fails. */
  service: { stopBeforeInstall: () => Promise<void>; restore: () => Promise<void> };
  agentSetup: () => AgentSetup;
}) {
  const chooseDirectory = directoryPicker();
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
    showItemInFolder(file);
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
    if (offscreen) keepCopy(`image/png, ${png.byteLength} bytes`);
    else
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

  let updateStatus: UpdateState["status"] | undefined;
  const updates = appUpdates({
    libraryDirectory,
    service,
    onChange: (state) => {
      // Progress changes the state many times a second; its status changes a few times.
      if (state.status !== updateStatus) {
        // An error's own reason is logged where it happens, in updates/controller.ts.
        log("info", "update", {
          status: state.status,
          version: state.availableVersion ?? undefined,
          step: state.errorContext ?? undefined,
        });
      }
      updateStatus = state.status;
      remote.channelChanged(state.channel);
      for (const window of BrowserWindow.getAllWindows())
        window.webContents.send(channels.updateChanged, state);
    },
  });
  ipcMain.handle(channels.agentSetup, () => agentSetup());
  const aiAppHost = (): AiAppHost => {
    const host: AiAppHost = {
      platform: process.platform,
      home: app.getPath("home"),
      appData: app.getPath("appData"),
      env: process.env,
      hasLinkHandler: (url) => app.getApplicationNameForProtocol(url) !== "",
      openLink: openExternal,
      run: async (file, args) => {
        await promisify(execFile)(file, args, { timeout: 30_000, windowsHide: true });
      },
      copy: (command) => clipboard.writeText(command),
    };
    // The other AI apps' settings are the person's own, so an offscreen run gets empty folders.
    const home = join(libraryDirectory, "home");
    const run = async (file: string, args: string[]) => void opened.push([file, ...args].join(" "));
    return offscreen ? { ...host, home, appData: home, env: {}, run, copy: keepCopy } : host;
  };
  ipcMain.handle(channels.agentConnected, () => connectedAiApps(aiAppHost()));
  ipcMain.handle(channels.agentSet, (_event, id: unknown, connected: unknown) => {
    const name = aiApps.find((known) => known === id);
    if (!name) throw new Error("That AI app is not one inkling knows.");
    return booleanValue(connected)
      ? connectAiApp(name, agentSetup(), aiAppHost())
      : disconnectAiApp(name, aiAppHost());
  });
  ipcMain.handle(channels.backgroundState, () => background.state());
  ipcMain.handle(channels.backgroundSet, (_event, enabled: unknown) =>
    background.set(booleanValue(enabled)),
  );
  ipcMain.handle(channels.rustServiceState, () => serviceChoice.state());
  ipcMain.handle(channels.rustServiceSet, (_event, enabled: unknown) =>
    serviceChoice.set(booleanValue(enabled)),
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

  ipcMain.handle(channels.captureScreen, (event) => {
    const window = mainWindow();
    if (
      !window ||
      window.isDestroyed() ||
      event.sender !== window.webContents ||
      event.senderFrame !== window.webContents.mainFrame
    )
      throw new Error("Only the library window can take a screenshot.");
    return screenCapture.capture(window);
  });
  return {
    stop: async () => {
      sharingClosed = true;
      screenCapture.stop();
      await remote.stop();
      await (await transfers)?.close();
    },
    beginUpdatesQuit: updates.beginQuit,
    cancelUpdatesQuit: updates.cancelQuit,
    installUpdatesOnQuit: updates.installOnQuit,
  };
}
