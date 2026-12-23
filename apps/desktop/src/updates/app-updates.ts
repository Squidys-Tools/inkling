import type { UpdateChannel, UpdateState } from "@inkling/contracts/desktop";
import { app } from "electron";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { createUpdateController } from "./controller.ts";
import { installDebianUpdate, updateDisabledReason } from "./install.ts";
import { installWithCompanionStopped } from "./install-with-companion.ts";
import { createWindowsSwap } from "./windows-swap.ts";

type QuitInstaller = {
  install: (isSilent: boolean, isForceRunAfter: boolean) => boolean;
};

const hasQuitInstaller = (updater: unknown): updater is QuitInstaller =>
  typeof updater === "object" &&
  updater !== null &&
  "install" in updater &&
  typeof updater.install === "function";

/**
 * The `updates.*` bridge calls. electron-updater and the update controller (with
 * builder-util-runtime and semver) load on the first one, off the launch path, which
 * the sidebar makes once per launch with a check. Downloads stay user-started
 * unless the automatic-updates preference is on; installation then waits for quit.
 */
export function appUpdates({
  libraryDirectory,
  onChange,
  companion,
  platform = process.platform,
  resourcesPath = process.resourcesPath,
  windowsSwap = platform === "win32" ? createWindowsSwap({ resourcesPath }) : undefined,
}: {
  libraryDirectory: string;
  onChange: (state: UpdateState) => void;
  companion: {
    stopBeforeInstall: () => Promise<void>;
    restore: () => Promise<void>;
  };
  platform?: NodeJS.Platform;
  resourcesPath?: string;
  windowsSwap?: ReturnType<typeof createWindowsSwap>;
}) {
  let controller: Promise<ReturnType<typeof createUpdateController>> | undefined;
  let instance: ReturnType<typeof createUpdateController> | undefined;
  let quitting = false;
  const open = async () => {
    const [{ autoUpdater }, { createUpdateController, createUpdatePreferences }] =
      await Promise.all([
        import("electron-updater").then((module) => module.default),
        import("./controller.ts"),
      ]);
    autoUpdater.on("appimage-filename-updated", (path) => {
      // The old versioned filename has been unlinked; later companion launches need this one.
      process.env.APPIMAGE = path;
    });
    const packageTypePath = join(resourcesPath, "package-type");
    const packageType = existsSync(packageTypePath)
      ? readFileSync(packageTypePath, "utf8").trim()
      : undefined;
    const created = createUpdateController({
      autoUpdater,
      currentVersion: app.getVersion(),
      localBuild: !app.isPackaged,
      disabledReason: updateDisabledReason({
        isPackaged: app.isPackaged,
        hasFeed: existsSync(join(resourcesPath, "app-update.yml")),
        platform,
        appImage: process.env.APPIMAGE,
        packageType,
      }),
      preferences: createUpdatePreferences(join(libraryDirectory, "updates.json")),
      onChange,
      onDownloaded: windowsSwap?.prepare,
      install: async (file, version, sha512, mode) => {
        if (platform === "win32") {
          if (await windowsSwap?.handOver(file, mode)) {
            if (mode === "restart") app.quit();
            return;
          }
          // The installer closes and restores the companion itself. Never stop it here:
          // until the installer process starts, the running companion is still owned by the user session.
          if (mode === "quit") {
            // The app is already quitting; electron-updater must not call app.quit again itself.
            if (!hasQuitInstaller(autoUpdater) || !autoUpdater.install(true, false))
              throw new Error("The downloaded update could not be installed.");
          } else {
            // Silent, so updates never flash the installer's progress window.
            autoUpdater.quitAndInstall(true, true);
          }
          return;
        }
        await installWithCompanionStopped({
          stopCompanion: companion.stopBeforeInstall,
          restoreCompanion: companion.restore,
          install: async () => {
            if (platform === "linux" && packageType === "deb") {
              await installDebianUpdate(file, version, sha512);
              if (mode === "restart") {
                app.relaunch();
                app.quit();
              } else {
                await companion.restore();
              }
            } else if (mode === "quit") {
              // The app is already quitting; electron-updater must not call app.quit again itself.
              if (!hasQuitInstaller(autoUpdater) || !autoUpdater.install(true, false))
                throw new Error("The downloaded update could not be installed.");
              // Linux has no installer script to restart the companion after a quit install.
              if (platform === "linux") await companion.restore();
            } else {
              // Silent, so updates never flash the installer's progress window.
              autoUpdater.quitAndInstall(true, true);
            }
          },
        });
      },
    });
    if (quitting) created.beginQuit();
    instance = created;
    return created;
  };
  const updates = () => (controller ??= open());

  return {
    state: async () => (await updates()).getState(),
    check: async () => {
      const current = await updates();
      await current.checkForUpdates();
      return current.getState();
    },
    // Download acts on the version the window was shown, and install on the one the user
    // confirmed; the controller refuses either if the feed moved on since.
    download: async () => {
      const current = await updates();
      const { availableVersion } = await current.getState();
      if (!availableVersion) throw new Error("Check for updates before downloading one.");
      return current.downloadUpdate(availableVersion);
    },
    install: async (version: string) => (await updates()).installUpdate(version),
    cancel: async () => (await updates()).cancelDownload(),
    setChannel: async (channel: UpdateChannel) => (await updates()).setChannel(channel),
    setAutomaticUpdates: async (automaticUpdates: boolean) =>
      (await updates()).setAutomaticUpdates(automaticUpdates),
    beginQuit: () => {
      quitting = true;
      instance?.beginQuit();
    },
    cancelQuit: () => {
      quitting = false;
      instance?.cancelQuit();
    },
    installOnQuit: async () => {
      if (!controller) return;
      try {
        await (await controller).installUpdateOnQuit();
      } catch {
        // Quit must still finish; a persisted install record reports a failed install next launch.
      }
    },
  };
}
