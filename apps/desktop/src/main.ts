import type { ContextMenuItem, Platform } from "@inkling/contracts/desktop";
import { isWebUrl } from "@inkling/ingestion/url";
import { app, BrowserWindow, dialog, ipcMain, Menu, nativeTheme, session, shell } from "electron";
import { readFileSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { channels } from "./channels.ts";
import { bindMaximizedState } from "./window-state.ts";
import { readThemeSource, themeSourceOf, windowBackground, windowChrome } from "./chrome.ts";
import { createAppLifecycle } from "./app-lifecycle.ts";
import { outsideCaptures } from "./capture/outside-captures.ts";
import { libraryDirectory as resolveLibraryDirectory } from "./data-directory.ts";
import { classifyLaunchInvocation } from "./launch-intent.ts";
import { launchStep } from "@inkling/contracts/launch-timing";
import { registerFrameReferer } from "./frame-referer.ts";
import { mainLibraryClient } from "./library-client.ts";
import { installMenu } from "./menu.ts";
import { registerNativeHandlers } from "./native-handlers.ts";
import { startProcesses } from "./processes.ts";
import { createQuitDrain } from "./quit-drain.ts";
import { createQuittingHandoffRelay } from "./quitting-handoff.ts";
import {
  appUrl,
  assetsDirectoryOf,
  handleAppScheme,
  quickCaptureUrl,
  registerAppScheme,
} from "./protocol.ts";
import { createQuickCapture } from "./quick-capture.ts";
import { createScreenCapture } from "./screen-capture.ts";

const bundleDirectory = dirname(fileURLToPath(import.meta.url));
app.setName("inkling");
// Windows falls back to the exe icon on the taskbar for an unregistered AUMID;
// unpackaged dev windows must inherit electron.exe's AUMID so the window icon shows.
if (process.platform === "win32" && app.isPackaged) app.setAppUserModelId("com.inkling.library");
if (process.platform === "linux") app.setDesktopName("inkling");
const applicationIconFile = process.platform === "win32" ? "icon.ico" : "icon.png";
const applicationIcon = app.isPackaged
  ? join(process.resourcesPath, applicationIconFile)
  : resolve(bundleDirectory, `../../build/${applicationIconFile}`);
const platform = process.platform as Platform;
const libraryDirectory = resolveLibraryDirectory({
  executablePath: app.getPath("exe"),
  appDataDirectory: app.getPath("appData"),
  portable: app.isPackaged && process.env.INKLING_PORTABLE === "1",
  overrideDirectory: app.commandLine.getSwitchValue("user-data-dir") || undefined,
});
app.setPath("userData", libraryDirectory);
// The renderer keeps the Appearance theme in its own storage, which main cannot read before
// the window opens, so it also sends each choice here for the next launch's first frame.
const themeFile = join(libraryDirectory, "appearance.json");
const storedTheme = (() => {
  try {
    return readThemeSource(readFileSync(themeFile, "utf8"));
  } catch {
    return readThemeSource(null);
  }
})();
registerAppScheme();
if (platform === "linux") app.commandLine.appendSwitch("enable-features", "WebRTCPipeWireCapturer");
const libraryClient = mainLibraryClient();
let captures: ReturnType<typeof outsideCaptures>;
let quickCapture: ReturnType<typeof createQuickCapture> | undefined;
const initialInvocation = classifyLaunchInvocation(process.argv);
const lifecycle = createAppLifecycle({
  background: !initialInvocation.opensWindow,
  waitForInboxIdle: () => captures.whenInboxIdle(),
  waitForJobsIdle: async () => (await libraryClient.client()).waitForIdleJobs({}),
  quit: () => app.quit(),
  onError: (error) => console.error("inkling: the background idle check failed", error),
});
const screenCapture = createScreenCapture({
  preload: join(bundleDirectory, "screenshot-preload.cjs"),
});
captures = outsideCaptures({
  libraryDirectory,
  library: libraryClient.client,
  onUserVisibleIntent: () => lifecycle.userWindowRequested(),
  panel: () => quickCapture?.contents(),
  runGlobal: (command) => {
    if (command === "quickCapture") void quickCapture?.open();
  },
  overlay: screenCapture,
});
const quittingHandoffs = createQuittingHandoffRelay({
  baseArgv: process.argv.slice(1),
  relaunch: (args) =>
    app.relaunch(process.env.APPIMAGE ? { args, execPath: process.env.APPIMAGE } : { args }),
  onError: (error) => console.error("inkling: the quitting handoff could not be relaunched", error),
});
const backgroundQuitting = () => {
  const state = lifecycle.state();
  return state.mode === "background" && state.phase === "quitting";
};

let mainWindow: BrowserWindow | undefined;
let library: ReturnType<typeof startProcesses> | undefined;

function createWindow() {
  const { options } = windowChrome(platform);
  const window = new BrowserWindow({
    title: "inkling",
    icon: applicationIcon,
    width: 1280,
    height: 800,
    minWidth: 360,
    minHeight: 400,
    ...options,
    backgroundColor: windowBackground(nativeTheme.shouldUseDarkColors),
    show: false,
    webPreferences: {
      preload: join(bundleDirectory, "preload.cjs"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      spellcheck: true,
    },
  });
  if (platform !== "darwin") bindMaximizedState(window);
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (isWebUrl(url)) void shell.openExternal(url);
    return { action: "deny" };
  });
  window.webContents.on("will-navigate", (event, target) => {
    // Only the app page itself: a stray link in saved HTML must not move the
    // window to another same-origin path, where the preload would load again.
    if (target.split("#")[0] !== appUrl) event.preventDefault();
  });
  // The renderer calls `ready` once its first real frame has painted. The
  // timer only covers a renderer that never does: the window must appear.
  window.once("ready-to-show", () => {
    setTimeout(() => {
      if (window.isDestroyed() || window.isVisible()) return;
      launchStep("window shown by the fallback timer");
      window.show();
    }, 3000);
  });
  window.on("closed", () => {
    if (mainWindow === window) mainWindow = undefined;
    // Remote access keeps a hidden window, so "window-all-closed" never fires while it is on.
    if (platform !== "darwin") app.quit();
  });
  void window.loadURL(appUrl);
  mainWindow = window;
  // Only while inkling has a window: a background inbox import quits as soon as it is done.
  void quickCapture?.start();
}

function showMainWindow() {
  if (!mainWindow) return createWindow();
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.focus();
}

const windowOf = (event: Electron.IpcMainInvokeEvent) =>
  BrowserWindow.fromWebContents(event.sender);

function registerIpc() {
  ipcMain.on(channels.libraryConnect, (event) => library?.attach(event.sender));
  ipcMain.handle(channels.appVersion, () => app.getVersion());
  ipcMain.handle(channels.windowMinimize, (event) => windowOf(event)?.minimize());
  ipcMain.handle(channels.windowIsMaximized, (event) => windowOf(event)?.isMaximized() ?? false);
  ipcMain.handle(channels.windowToggleMaximize, (event) => {
    const window = windowOf(event);
    if (window?.isMaximized()) window.unmaximize();
    else window?.maximize();
  });
  ipcMain.handle(channels.windowClose, (event) => windowOf(event)?.close());
  ipcMain.handle(channels.windowTheme, async (_event, theme: unknown) => {
    const source = themeSourceOf(theme);
    if (source === nativeTheme.themeSource) return;
    nativeTheme.themeSource = source;
    await writeFile(themeFile, JSON.stringify({ theme: source }) + "\n").catch((error: unknown) =>
      console.error("inkling: the theme could not be saved for the next launch", error),
    );
  });
  ipcMain.handle(channels.windowReady, (event) => {
    const window = windowOf(event);
    if (window && !window.isVisible()) {
      launchStep("window shown");
      window.show();
    }
    captures.windowReady(event.sender);
  });
  ipcMain.handle(
    channels.contextMenu,
    (event, items: ContextMenuItem[]) =>
      new Promise<string | null>((resolve) => {
        let chosen: string | null = null;
        const menu = Menu.buildFromTemplate(
          items.map((item) =>
            item.type === "separator"
              ? { type: "separator" as const }
              : {
                  label: item.label,
                  enabled: item.enabled ?? true,
                  click: () => {
                    chosen = item.id;
                  },
                },
          ),
        );
        // `callback` runs after the click handler, also when the menu is dismissed.
        menu.popup({
          window: windowOf(event) ?? undefined,
          callback: () => resolve(chosen),
        });
      }),
  );
  ipcMain.handle(channels.showLibraryFolder, async () => {
    const error = await shell.openPath(libraryDirectory);
    if (error) throw new Error(error);
  });
  ipcMain.handle(channels.openExternal, (_event, url: string) => {
    if (!isWebUrl(url)) throw new Error("Only web links open in the browser.");
    return shell.openExternal(url);
  });
}

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on("second-instance", (_event, argv) => {
    if (backgroundQuitting()) {
      quittingHandoffs.recordArgv(argv);
      return;
    }
    const invocation = classifyLaunchInvocation(argv);
    if (invocation.importInbox) lifecycle.inboxImportRequested();
    if (invocation.opensWindow) {
      lifecycle.userWindowRequested();
      showMainWindow();
    }
    captures.receive(argv);
  });
  // macOS sends links here, also at launch before `ready`, and keeps running with no window.
  app.on("open-url", (event, url) => {
    event.preventDefault();
    if (backgroundQuitting()) {
      quittingHandoffs.recordOpenUrl(url);
      return;
    }
    lifecycle.userWindowRequested();
    captures.receive([url]);
    if (app.isReady()) showMainWindow();
  });

  void app.whenReady().then(() => {
    launchStep("Electron ready");
    installMenu((command) => mainWindow?.webContents.send(channels.command, command));
    nativeTheme.themeSource = storedTheme;
    // Resizing uncovers the window's own ground for a frame, so it follows the theme too.
    nativeTheme.on("updated", () =>
      mainWindow?.setBackgroundColor(windowBackground(nativeTheme.shouldUseDarkColors)),
    );
    if (platform === "darwin") app.dock?.setIcon(applicationIcon);
    const rendererDirectory = join(bundleDirectory, "..", "renderer");
    handleAppScheme({ rendererDirectory, assetsDirectory: assetsDirectoryOf(libraryDirectory) });
    registerFrameReferer(session.defaultSession.webRequest);
    library = startProcesses({
      bundleDirectory,
      libraryDirectory,
      rendererDirectory,
      onCannotOpen: (reason) => {
        if (lifecycle.state().mode === "foreground") {
          dialog.showErrorBox("inkling can't open your library", reason);
        } else {
          console.error("inkling can't open your library", reason);
          app.quit();
        }
      },
    });
    library.attachMain(libraryClient.onPort);
    registerIpc();
    quickCapture = createQuickCapture({
      platform,
      preload: join(bundleDirectory, "quick-capture-preload.cjs"),
      url: quickCaptureUrl,
      preferencesPath: join(libraryDirectory, "quick-capture.json"),
      library: libraryClient.client,
      isLibraryWindow: (event) => event.sender === mainWindow?.webContents,
      onExisting: (itemId) => captures.openExisting(itemId),
    });
    const native = registerNativeHandlers({
      libraryDirectory,
      library: libraryClient.client,
      mainWindow: () => mainWindow,
      screenCapture,
    });
    void captures
      .start()
      // The capture server creates the pairing token the companion authenticates with.
      .then(() => native.startCompanion())
      .catch((error) => console.error("inkling: capture startup did not finish", error));
    captures.receive(process.argv);
    if (lifecycle.state().mode !== "background") createWindow();
    void lifecycle.start();

    // macOS keeps the app running with no window; the Dock icon brings one back.
    app.on("activate", () => {
      if (backgroundQuitting()) {
        quittingHandoffs.recordActivate();
        return;
      }
      lifecycle.userWindowRequested();
      showMainWindow();
    });
    app.on("window-all-closed", () => {
      if (process.platform !== "darwin" && lifecycle.state().mode !== "background") app.quit();
    });
    const drain = createQuitDrain(
      async () => {
        // Close admission first, then drain private exports and captures before storage;
        // only once storage is idle may an opted-in update replace the app.
        quickCapture?.stop();
        await native.stop();
        await captures.stop();
        await library?.stop();
        await native.installUpdatesOnQuit();
      },
      () => {
        quittingHandoffs.schedule();
        app.quit();
      },
      (error) => {
        if (lifecycle.state().mode === "foreground") {
          native.cancelUpdatesQuit();
          dialog.showErrorBox(
            "inkling could not close",
            "Cleanup could not finish. Please try quitting again.",
          );
        } else {
          console.error("inkling could not close cleanly", error);
        }
      },
      () =>
        lifecycle.state().mode === "background"
          ? {
              retries: 1,
              retryDelayMillis: 1_000,
              attemptTimeoutMillis: 30_000,
              exhausted: (exhaustion) => {
                console.error(
                  "inkling is exiting after background cleanup could not finish",
                  exhaustion,
                );
                // Cleanup may never have reached the storage processes; a hard exit must
                // not leave them invisible and still holding the library.
                library?.kill();
                app.exit(1);
              },
            }
          : undefined,
    );
    app.on("before-quit", (event) => {
      native.beginUpdatesQuit();
      drain(event);
    });
  });
}
