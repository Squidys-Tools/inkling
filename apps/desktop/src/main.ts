import type { ContextMenuItem, Platform } from "@inkling/contracts/desktop";
import { WORKER_ENVIRONMENT } from "@inkling/contracts/jobs";
import { launchStep, log } from "@inkling/rpc-electron/log";
import { isWebUrl } from "@inkling/ingestion/url";
import { app, BrowserWindow, ipcMain, Menu, nativeTheme, session } from "electron";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { channels } from "./channels.ts";
import {
  logEnvironment,
  logReport,
  processCreatedAt,
  showLogFolder,
  startAppLog,
  writeLog,
} from "./app-log.ts";
import { bindMaximizedState } from "./window-state.ts";
import { readThemeSource, themeSourceOf, windowBackground, windowChrome } from "./chrome.ts";
import { createAppLifecycle } from "./app-lifecycle.ts";
import {
  backgroundDisabledReason,
  createBackgroundSetting,
  retireCaptureCompanion,
} from "./background.ts";
import { outsideCaptures } from "./capture/outside-captures.ts";
import { libraryDirectory as resolveLibraryDirectory } from "./data-directory.ts";
import { classifyLaunchInvocation } from "./launch-intent.ts";
import { registerFrameReferer } from "./frame-referer.ts";
import { watchHealth } from "./health-log.ts";
import { mainLibraryClient } from "./library-client.ts";
import { setLoginEntry } from "./login-entry.ts";
import { installMenu } from "./menu.ts";
import { registerNativeHandlers } from "./native-handlers.ts";
import {
  offscreen,
  openExternal,
  openPath,
  showErrorBox,
  showWindow,
  stage,
  standIns,
  unfocused,
} from "./offscreen.ts";
import { createQuitDrain } from "./quit-drain.ts";
import { createQuittingHandoffRelay } from "./quitting-handoff.ts";
import { createServiceChoice, rustProgram, rustService } from "./rust-service.ts";
import { createScreenCapture } from "./screen-capture.ts";
import { isAgentCommand, isTerminalCommand } from "./agent/commands.ts";
import { agentProgram } from "./agent/program.ts";
import { agentSetup } from "./agent/setup.ts";
import { createServiceClient } from "./service-client.ts";
import { serviceArguments, serviceBuild, serviceProgram } from "./service/launch.ts";
import { appUrl, assetsDirectoryOf, handleAppScheme, registerAppScheme } from "./protocol.ts";

const bundleDirectory = dirname(fileURLToPath(import.meta.url));
const resourcesDirectory = app.isPackaged
  ? process.resourcesPath
  : resolve(bundleDirectory, "../../.artifacts/electron-resources");
const commandLine = process.argv.slice(app.isPackaged ? 1 : 2);
const firstWord = commandLine.findIndex((argument) => !argument.startsWith("-"));
// On macOS and Linux the app is its own terminal command. A Windows app has no terminal, so
// `resources/bin/inkling.cmd` starts the same programs there.
if (process.platform !== "win32" && isTerminalCommand(commandLine[firstWord])) {
  const words = commandLine.slice(firstWord);
  const { status } = isAgentCommand(words[0])
    ? spawnSync(agentProgram(resourcesDirectory), words, { stdio: "inherit" })
    : spawnSync(process.execPath, [join(bundleDirectory, "cli.mjs"), ...words], {
        stdio: "inherit",
        env: { ...process.env, ELECTRON_RUN_AS_NODE: "1", INKLING_LAUNCHED_AS: process.argv0 },
      });
  process.exit(status ?? 1);
}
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
let service: ReturnType<typeof createServiceClient>;
let background: ReturnType<typeof createBackgroundSetting>;
const serviceChoice = createServiceChoice({
  libraryDirectory,
  executable: rustService({ resourcesDirectory, appImage: process.env.APPIMAGE }),
  restart: restartService,
});
const initialInvocation = classifyLaunchInvocation(process.argv);
const lifecycle = createAppLifecycle({
  background: !initialInvocation.opensWindow,
  // A service that stays does the importing and the jobs itself, so the app only hands over.
  waitForInboxIdle: async () => {
    await background.ready;
    const peer = await service.service();
    if (!background.enabled()) await peer.call("inboxIdle");
  },
  waitForJobsIdle: async () => {
    if (!background.enabled()) await (await libraryClient.client()).waitForIdleJobs({});
  },
  quit: () => app.quit(),
  onError: (error) => log("error", "the background idle check failed", {}, error),
});
const screenCapture = createScreenCapture({
  preload: join(bundleDirectory, "screenshot-preload.cjs"),
});
const captures = outsideCaptures({
  library: libraryClient.client,
  service: () => service.service(),
  onUserVisibleIntent: () => lifecycle.userWindowRequested(),
  overlays: [screenCapture, standIns],
});
const quittingHandoffs = createQuittingHandoffRelay({
  baseArgv: process.argv.slice(1),
  relaunch: (args) =>
    app.relaunch(process.env.APPIMAGE ? { args, execPath: process.env.APPIMAGE } : { args }),
  onError: (error) => log("error", "the quitting handoff could not be relaunched", {}, error),
});
const backgroundQuitting = () => {
  const state = lifecycle.state();
  return state.mode === "background" && state.phase === "quitting";
};

let mainWindow: BrowserWindow | undefined;
// The tray's Quit, which ends the service with the app.
let quitRequested = false;

function cannotOpen(reason: string) {
  log("error", "the library cannot open", {}, reason);
  if (lifecycle.state().mode === "foreground") {
    showErrorBox("inkling can't open your library", reason);
  } else {
    app.quit();
  }
}

/** Stops the service and starts the one now chosen. */
async function restartService() {
  await service.stop();
  service.resume();
  await service.service();
}

/** The TypeScript service takes over from a Rust one that cannot run this library. */
function serviceCannotOpen(reason: string) {
  if (!serviceChoice.executable()) return cannotOpen(reason);
  log("error", "the Rust library service was given up", {}, reason);
  serviceChoice.giveUp();
  void restartService().catch(() => {});
}

/** The service for this library, in this build of inkling. */
function createService() {
  const bundled = (...names: string[]) => names.map((name) => join(bundleDirectory, name));
  const version = app.getVersion();
  // Read once: a rebuild under a running development app must not set it replacing services.
  const build = serviceBuild(version, bundled("service.mjs", "worker.mjs"));
  let rustBuild: string | undefined;
  const chosenBuild = () => {
    const rust = serviceChoice.executable();
    if (!rust) return build;
    const files = [
      rust,
      ...bundled("library-worker.mjs", "migrate.mjs", "../page-reader/page-reader.js"),
    ];
    return (rustBuild ??= serviceBuild(version, files));
  };
  const appExecutable = process.env.APPIMAGE ?? process.execPath;
  // How the service opens inkling again, to ask the user something.
  const reopen = [
    ...(app.isPackaged ? [] : [app.getAppPath()]),
    `--user-data-dir=${libraryDirectory}`,
    ...(offscreen ? ["--offscreen"] : []),
    ...(unfocused ? ["--unfocused"] : []),
  ];
  return createServiceClient({
    libraryDirectory,
    build: chosenBuild,
    program: () => {
      const rust = serviceChoice.executable();
      if (rust)
        return rustProgram({
          executable: rust,
          libraryDirectory,
          build: chosenBuild(),
          appVersion: version,
          bundleDirectory,
          picturesDirectory: app.getPath("pictures"),
          appCommand: [appExecutable, ...reopen],
          resourcesDirectory: app.isPackaged ? process.resourcesPath : undefined,
          node: process.execPath,
        });
      const { executable, args } = serviceProgram({
        execPath: process.execPath,
        appImage: process.env.APPIMAGE,
        bundleDirectory,
      });
      return {
        executable,
        args: [
          ...args,
          ...serviceArguments({
            libraryDirectory,
            version,
            build,
            launch: {
              appExecutable,
              appArguments: reopen,
              picturesDirectory: app.getPath("pictures"),
              packaged: app.isPackaged,
            },
          }),
        ],
      };
    },
    environment: () => ({ ...process.env, ...logEnvironment(), ...WORKER_ENVIRONMENT }),
    handlers: {
      ...captures.calls,
      log: ({ source, record }) => writeLog(source, record),
      cannotOpen: serviceCannotOpen,
      quit: () => {
        quitRequested = true;
        setImmediate(() => app.quit());
      },
    },
    onConnected: (peer) => {
      void background.ready
        .then(() => peer.call("setKeepRunning", background.enabled()))
        .catch((error) => log("error", "the service did not take the setting", {}, error));
    },
    onCannotOpen: serviceCannotOpen,
  });
}

function createBackground() {
  let status: string | undefined;
  return createBackgroundSetting({
    libraryDirectory,
    disabledReason: backgroundDisabledReason({
      isPackaged: app.isPackaged,
      portable: app.isPackaged && process.env.INKLING_PORTABLE === "1",
    }),
    setLoginEntry: (enabled) =>
      setLoginEntry({
        platform,
        enabled,
        command: {
          executable: process.env.APPIMAGE ?? app.getPath("exe"),
          arguments: ["--background", `--user-data-dir=${libraryDirectory}`],
        },
        homeDirectory: app.getPath("home"),
        xdgConfigHome: process.env.XDG_CONFIG_HOME,
        setWindowsLoginItem: (settings) => app.setLoginItemSettings(settings),
      }),
    onMigrated: () => retireCaptureCompanion(libraryDirectory),
    onChange: (state) => {
      if (state.status !== status) log("info", "keep running after quit", { status: state.status });
      status = state.status;
      void service
        .service()
        .then((peer) => peer.call("setKeepRunning", background.enabled()))
        .catch((error) => log("error", "the service did not take the setting", {}, error));
      for (const window of BrowserWindow.getAllWindows())
        if (!window.isDestroyed()) window.webContents.send(channels.backgroundChanged, state);
    },
  });
}

/** Leaves the service running if the user asked for that, and otherwise ends it. */
async function leaveService() {
  await background.ready;
  // An update installing on quit has already stopped it.
  if (service.closing()) return;
  if (quitRequested || !background.enabled()) return service.stop();
  await service
    .service()
    .then((peer) => peer.call("setKeepRunning", true))
    .catch((error) => log("error", "the service did not take the setting", {}, error));
  await service.detach();
}

const windowSize = { width: 1280, height: 800 };

function createWindow() {
  const openedAt = Date.now();
  const took = () => ({ took: Date.now() - openedAt });
  const { options } = windowChrome(platform);
  const window = new BrowserWindow({
    title: "inkling",
    icon: applicationIcon,
    ...windowSize,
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
      offscreen,
    },
  });
  if (platform !== "darwin") bindMaximizedState(window);
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (isWebUrl(url)) void openExternal(url);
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
      if (offscreen || window.isDestroyed() || window.isVisible()) return;
      launchStep("window shown by the fallback timer", took());
      showWindow(window);
    }, 3000);
  });
  window.webContents.once("dom-ready", () => launchStep("page loaded", took()));
  window.once("show", () => launchStep("window shown", took()));
  window.on("closed", () => {
    if (mainWindow === window) mainWindow = undefined;
    // Remote access keeps a hidden window, so "window-all-closed" never fires while it is on.
    if (platform !== "darwin") app.quit();
  });
  mainWindow = window;
  if (offscreen) stage(window, windowSize);
  void window.loadURL(appUrl);
}

function showMainWindow() {
  if (!mainWindow) return createWindow();
  if (offscreen || unfocused) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.focus();
}

const windowOf = (event: Electron.IpcMainInvokeEvent) =>
  BrowserWindow.fromWebContents(event.sender);

function registerIpc() {
  ipcMain.on(channels.libraryConnect, (event) => service.attach(event.sender));
  ipcMain.handle(channels.appVersion, () => app.getVersion());
  ipcMain.handle(channels.windowMinimize, (event) => {
    if (!offscreen) windowOf(event)?.minimize();
  });
  ipcMain.handle(channels.windowIsMaximized, (event) => windowOf(event)?.isMaximized() ?? false);
  ipcMain.handle(channels.windowToggleMaximize, (event) => {
    const window = windowOf(event);
    // Either would show the window.
    if (offscreen) return;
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
    if (window && !offscreen && !window.isVisible()) showWindow(window);
    captures.windowReady(event.sender);
  });
  ipcMain.once(channels.windowCardsShown, () => launchStep("first cards shown"));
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
    const error = await openPath(libraryDirectory);
    if (error) throw new Error(error);
  });
  ipcMain.handle(channels.diagnosticsReport, logReport);
  ipcMain.handle(channels.diagnosticsShowFolder, showLogFolder);
  ipcMain.handle(channels.openExternal, (_event, url: string) => {
    if (!isWebUrl(url)) throw new Error("Only web links open in the browser.");
    return openExternal(url);
  });
}

const createdAt = processCreatedAt();
if (!app.requestSingleInstanceLock({ createdAt })) {
  app.quit();
} else {
  startAppLog({
    libraryDirectory,
    createdAt,
    pageUrl: appUrl,
    background: !initialInvocation.opensWindow,
  });
  background = createBackground();
  service = createService();
  app.on("second-instance", (_event, argv, _directory, sent) => {
    const opened = Number((sent as { createdAt?: unknown } | null)?.createdAt);
    log("info", "opened again while running", { took: opened ? Date.now() - opened : undefined });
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
    watchHealth();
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
    service.attachMain(libraryClient.onPort);
    service.start();
    registerIpc();
    const native = registerNativeHandlers({
      libraryDirectory,
      library: libraryClient.client,
      mainWindow: () => mainWindow,
      screenCapture,
      background,
      agentSetup: () =>
        agentSetup({ resourcesDirectory, appImage: process.env.APPIMAGE, libraryDirectory }),
      serviceChoice,
      service: {
        stopBeforeInstall: () => service.stop(),
        restore: async () => {
          service.resume();
          await service.service();
        },
      },
    });
    captures.start();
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
        // Close admission first and drain private exports. An opted-in update stops the
        // service itself, so storage is closed before the app is replaced.
        await native.stop();
        await native.installUpdatesOnQuit();
        await leaveService();
      },
      () => {
        quittingHandoffs.schedule();
        app.quit();
      },
      (error) => {
        log("error", "inkling could not close cleanly", {}, error);
        if (lifecycle.state().mode === "foreground") {
          native.cancelUpdatesQuit();
          showErrorBox(
            "inkling could not close",
            "Cleanup could not finish. Please try quitting again.",
          );
        }
      },
      () =>
        lifecycle.state().mode === "background"
          ? {
              retries: 1,
              retryDelayMillis: 1_000,
              attemptTimeoutMillis: 30_000,
              exhausted: (exhaustion) => {
                log("error", "exiting before background cleanup finished", {}, exhaustion);
                // Cleanup may never have reached the storage processes; a hard exit must
                // not leave them invisible and still holding the library.
                service.kill();
                app.exit(1);
              },
            }
          : undefined,
    );
    app.once("before-quit", () => log("info", "inkling is closing"));
    app.on("before-quit", (event) => {
      native.beginUpdatesQuit();
      drain(event);
    });
  });
}
