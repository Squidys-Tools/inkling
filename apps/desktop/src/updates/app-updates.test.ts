import { expect, mock, test } from "bun:test";
import { EventEmitter } from "node:events";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

let checkResult: {
  isUpdateAvailable?: boolean;
  updateInfo: { version: string; files?: { url: string; sha512: string }[] };
} | null = null;
let downloadFiles: string[] = [];
let installImplementation: () => boolean = () => false;
let quitAndInstallImplementation: () => void = () => {};

const autoUpdater = Object.assign(new EventEmitter(), {
  autoDownload: true,
  autoInstallOnAppQuit: true,
  allowDowngrade: true,
  allowPrerelease: false,
  channel: null as string | null,
  logger: null,
  checkForUpdates: async () => checkResult,
  downloadUpdate: async () => downloadFiles,
  install: () => installImplementation(),
  quitAndInstall: () => quitAndInstallImplementation(),
});

mock.module("electron", () => ({
  app: {
    getVersion: () => "0.1.0",
    isPackaged: true,
    relaunch: () => {},
    quit: () => {},
  },
}));
mock.module("electron-updater", () => ({
  default: { autoUpdater },
}));

const { appUpdates } = await import("./app-updates.ts");

test("the Windows installer owns the companion once an update handoff begins", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-windows-update-test-"));
  const resourcesPath = join(root, "resources");
  await mkdir(resourcesPath, { recursive: true });
  await writeFile(
    join(resourcesPath, "app-update.yml"),
    "provider: generic\nurl: https://updates.invalid/\n",
  );
  const installerFile = join(root, "inkling-0.1.1-win-x64.exe");
  const installerBytes = Buffer.from("test installer");
  await writeFile(installerFile, installerBytes);
  const sha512 = createHash("sha512").update(installerBytes).digest("base64");
  checkResult = {
    isUpdateAvailable: true,
    updateInfo: {
      version: "0.1.1",
      files: [
        {
          url: `https://updates.invalid/${encodeURIComponent("inkling-0.1.1-win-x64.exe")}`,
          sha512,
        },
      ],
    },
  };
  downloadFiles = [installerFile];
  let installerHandoffs = 0;
  quitAndInstallImplementation = () => {
    installerHandoffs += 1;
  };
  let stopped = 0;
  let restored = 0;
  try {
    const updates = appUpdates({
      libraryDirectory: join(root, "library"),
      onChange: () => {},
      platform: "win32",
      resourcesPath,
      companion: {
        stopBeforeInstall: async () => {
          stopped += 1;
        },
        restore: async () => {
          restored += 1;
        },
      },
    });
    await updates.check();
    await updates.download();
    await updates.install("0.1.1");
    expect(installerHandoffs).toBe(1);
    expect({ stopped, restored }).toEqual({ stopped: 0, restored: 0 });
  } finally {
    checkResult = null;
    downloadFiles = [];
    quitAndInstallImplementation = () => {};
    await rm(root, { recursive: true, force: true });
  }
});

test("a Windows handoff that throws before the installer starts leaves the companion running", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-windows-update-failure-test-"));
  const resourcesPath = join(root, "resources");
  await mkdir(resourcesPath, { recursive: true });
  await writeFile(
    join(resourcesPath, "app-update.yml"),
    "provider: generic\nurl: https://updates.invalid/\n",
  );
  const installerFile = join(root, "inkling-0.1.1-win-x64.exe");
  const installerBytes = Buffer.from("test installer");
  await writeFile(installerFile, installerBytes);
  const sha512 = createHash("sha512").update(installerBytes).digest("base64");
  checkResult = {
    isUpdateAvailable: true,
    updateInfo: {
      version: "0.1.1",
      files: [
        {
          url: `https://updates.invalid/${encodeURIComponent("inkling-0.1.1-win-x64.exe")}`,
          sha512,
        },
      ],
    },
  };
  downloadFiles = [installerFile];
  quitAndInstallImplementation = () => {
    throw new Error("spawn rejected");
  };
  let stopped = 0;
  let restored = 0;
  try {
    const updates = appUpdates({
      libraryDirectory: join(root, "library"),
      onChange: () => {},
      platform: "win32",
      resourcesPath,
      companion: {
        stopBeforeInstall: async () => {
          stopped += 1;
        },
        restore: async () => {
          restored += 1;
        },
      },
    });
    await updates.check();
    await updates.download();
    const state = await updates.install("0.1.1");
    expect(state.status).toBe("error");
    expect({ stopped, restored }).toEqual({ stopped: 0, restored: 0 });
  } finally {
    checkResult = null;
    downloadFiles = [];
    quitAndInstallImplementation = () => {};
    await rm(root, { recursive: true, force: true });
  }
});

test("an AppImage replacement updates the executable path used to restore the companion", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-app-updates-test-"));
  const previousImage = process.env.APPIMAGE;
  const resourcesPath = join(root, "resources");
  await mkdir(resourcesPath, { recursive: true });
  await writeFile(
    join(resourcesPath, "app-update.yml"),
    "provider: generic\nurl: https://updates.invalid/\n",
  );
  process.env.APPIMAGE = join(root, "inkling-0.1.0-linux-x86_64.AppImage");
  try {
    const updates = appUpdates({
      libraryDirectory: root,
      onChange: () => {},
      platform: "linux",
      resourcesPath,
      companion: {
        stopBeforeInstall: async () => {},
        restore: async () => {},
      },
    });
    await updates.check();
    const replacement = join(root, "inkling-0.1.1-linux-x86_64.AppImage");
    autoUpdater.emit("appimage-filename-updated", replacement);
    expect(process.env.APPIMAGE).toBe(replacement);
  } finally {
    if (previousImage === undefined) delete process.env.APPIMAGE;
    else process.env.APPIMAGE = previousImage;
    await rm(root, { recursive: true, force: true });
  }
});
