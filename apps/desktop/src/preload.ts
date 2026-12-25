import type { DesktopBridge, Platform, WindowState } from "@inkling/contracts/desktop";
import { libraryPortMessage } from "@inkling/contracts/desktop";
import { contextBridge, type IpcRendererEvent, ipcRenderer } from "electron";
import { channels } from "./channels.ts";
import { windowChrome } from "./chrome.ts";

// The page is untrusted: expose named calls only, never a generic invoke or send.
const invoke = (channel: string, ...args: unknown[]) => ipcRenderer.invoke(channel, ...args);
const subscribe = <T>(channel: string, listener: (value: T) => void) => {
  const handler = (_event: IpcRendererEvent, value: T) => listener(value);
  ipcRenderer.on(channel, handler);
  return () => void ipcRenderer.removeListener(channel, handler);
};

// contextBridge cannot carry a MessagePort, so the port goes to the page as a
// window message, addressed to this page's own origin only.
ipcRenderer.on(channels.libraryPort, (event) => {
  window.postMessage(libraryPortMessage, window.location.origin, event.ports);
});

let windowState: (() => WindowState) | null = null;
ipcRenderer.on(channels.windowStateRequest, (_event, id: string) => {
  let state: WindowState | null = null;
  try {
    state = windowState?.() ?? null;
  } catch {}
  ipcRenderer.send(channels.windowStateReply, id, state);
});

const platform = process.platform as Platform;

const bridge: DesktopBridge = {
  platform,
  chrome: windowChrome(platform).chrome,
  appVersion: () => invoke(channels.appVersion),
  connectLibrary: () => ipcRenderer.send(channels.libraryConnect),
  window: {
    minimize: () => invoke(channels.windowMinimize),
    toggleMaximize: () => invoke(channels.windowToggleMaximize),
    isMaximized: () => invoke(channels.windowIsMaximized),
    onMaximized: (listener) => subscribe(channels.windowMaximized, listener),
    close: () => invoke(channels.windowClose),
    ready: () => invoke(channels.windowReady),
    cardsShown: () => ipcRenderer.send(channels.windowCardsShown),
    setTheme: (theme) => invoke(channels.windowTheme, theme),
  },
  onCommand: (listener) => subscribe(channels.command, listener),
  onAction: (listener) => subscribe(channels.action, listener),
  answerWindowState: (provider) => {
    windowState = provider;
    return () => {
      if (windowState === provider) windowState = null;
    };
  },
  onCaptures: (listener) => subscribe(channels.captures, listener),
  onOpenItem: (listener) => subscribe(channels.openItem, listener),
  showContextMenu: (items) => invoke(channels.contextMenu, items),
  chooseDirectory: (title) => invoke(channels.chooseDirectory, title),
  showItemInFolder: (itemId) => invoke(channels.showItemInFolder, itemId),
  copyItemImage: (itemId) => invoke(channels.copyItemImage, itemId),
  startItemDrag: (itemId) => invoke(channels.startItemDrag, itemId),
  showLibraryFolder: () => invoke(channels.showLibraryFolder),
  captureScreen: () => invoke(channels.captureScreen),
  openExternal: (url) => invoke(channels.openExternal, url),
  updates: {
    state: () => invoke(channels.updateState),
    check: () => invoke(channels.updateCheck),
    download: () => invoke(channels.updateDownload),
    install: (version) => invoke(channels.updateInstall, version),
    cancel: () => invoke(channels.updateCancel),
    setChannel: (channel) => invoke(channels.updateSetChannel, channel),
    setAutomaticUpdates: (automaticUpdates) =>
      invoke(channels.updateSetAutomaticUpdates, automaticUpdates),
    onState: (listener) => subscribe(channels.updateChanged, listener),
  },
  screenshots: {
    state: () => invoke(channels.screenshotState),
    setEnabled: (enabled) => invoke(channels.screenshotSetEnabled, enabled),
    addDirectory: () => invoke(channels.screenshotAddDirectory),
    removeDirectory: (directory) => invoke(channels.screenshotRemoveDirectory, directory),
  },
  remoteAccess: {
    state: () => invoke(channels.remoteState),
    set: (change) => invoke(channels.remoteSet, change),
    onState: (listener) => subscribe(channels.remoteChanged, listener),
  },
  diagnostics: {
    report: () => invoke(channels.diagnosticsReport),
    showFolder: () => invoke(channels.diagnosticsShowFolder),
  },
  capture: {
    receiver: () => invoke(channels.captureReceiver),
    regeneratePairingToken: () => invoke(channels.captureRegenerateToken),
    testReceiver: () => invoke(channels.captureTestReceiver),
  },
  agents: {
    setup: () => invoke(channels.agentSetup),
    connected: () => invoke(channels.agentConnected),
    set: (app, connected) => invoke(channels.agentSet, app, connected),
  },
  background: {
    state: () => invoke(channels.backgroundState),
    set: (enabled) => invoke(channels.backgroundSet, enabled),
    onState: (listener) => subscribe(channels.backgroundChanged, listener),
  },
  rustService: {
    state: () => invoke(channels.rustServiceState),
    set: (enabled) => invoke(channels.rustServiceSet, enabled),
  },
};

contextBridge.exposeInMainWorld("inkling", Object.freeze(bridge));
