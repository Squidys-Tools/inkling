import { expect, test } from "bun:test";
import { EventEmitter } from "node:events";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createUpdateController, createUpdatePreferences } from "./controller.ts";
import { updateDisabledReason } from "./install.ts";

async function fixture() {
  const root = await mkdtemp(join(tmpdir(), "inkling-update-test-"));
  const file = join(root, "update.deb");
  await writeFile(file, "verified test payload");
  let version = "0.1.1";
  let offered = true;
  let installs = 0;
  let checks = 0;
  let downloads = 0;
  const installModes: string[] = [];
  const updater = Object.assign(new EventEmitter(), {
    autoDownload: true,
    autoInstallOnAppQuit: true,
    allowDowngrade: true,
    allowPrerelease: true,
    channel: null as string | null,
    checkForUpdates: async () => {
      checks++;
      return {
        isUpdateAvailable: offered,
        updateInfo: {
          version,
          files: [
            {
              url: "update.deb",
              sha512: createHash("sha512").update("verified test payload").digest("base64"),
            },
          ],
        },
      };
    },
    downloadUpdate: async () => {
      downloads++;
      updater.emit("download-progress", { percent: 42 });
      return [file];
    },
  });
  const pushed: string[] = [];
  const stateListeners = new Set<(state: { status: string }) => void>();
  const options = {
    autoUpdater: updater,
    currentVersion: "0.1.0",
    preferences: createUpdatePreferences(join(root, "updates.json")),
    install: async (_file: string, _version: string, _sha512: string, mode: "restart" | "quit") => {
      installs++;
      installModes.push(mode);
    },
    onChange: (state: { status: string; progress: number | null }) => {
      pushed.push(state.progress === null ? state.status : `${state.status} ${state.progress}`);
      for (const listener of stateListeners) listener(state);
    },
  };
  const controller = createUpdateController(options);
  return {
    pushed,
    root,
    file,
    updater,
    options,
    controller,
    waitForStatus: async (status: string, source = controller) => {
      if ((await source.getState()).status === status) return;
      await new Promise<void>((resolve) => {
        const listener = (state: { status: string }) => {
          if (state.status !== status) return;
          stateListeners.delete(listener);
          resolve();
        };
        stateListeners.add(listener);
      });
    },
    setVersion: (v: string) => {
      version = v;
    },
    setOffered: (next: boolean) => {
      offered = next;
    },
    counts: () => ({ installs, checks, downloads }),
    installModes,
  };
}

test("explicit verified download and install are separate, persist channels and detect a non-applied install", async () => {
  const f = await fixture();
  try {
    await expect(f.controller.installUpdate("0.1.1")).rejects.toThrow("Download");
    expect(await f.controller.checkForUpdates()).toEqual({ version: "0.1.1" });
    expect(f.updater.autoDownload).toBe(false);
    expect(f.updater.autoInstallOnAppQuit).toBe(false);
    expect((await f.controller.downloadUpdate("0.1.1")).status).toBe("downloaded");
    expect(f.counts().installs).toBe(0);
    expect((await f.controller.installUpdate("0.1.1")).status).toBe("installing");
    expect(f.counts().installs).toBe(1);
    expect(f.installModes).toEqual(["restart"]);
    expect(f.pushed).toEqual([
      "checking",
      "available",
      "checking",
      "downloading 0",
      "downloading 42",
      "downloaded 100",
      "installing 100",
    ]);
    await expect(f.controller.installUpdate("0.1.1")).rejects.toThrow("already running");
    await expect(f.controller.setChannel("nightly")).rejects.toThrow("already running");
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
    await reopened.setChannel("nightly");
    expect((await createUpdateController(f.options).getState()).channel).toBe("nightly");
    expect(f.updater.allowDowngrade).toBe(false);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("automatic updates stay off by default, download only after opt-in, and never install mid-session", async () => {
  const f = await fixture();
  try {
    expect((await f.controller.getState()).automaticUpdates).toBe(false);
    expect(await f.controller.checkForUpdates()).toEqual({ version: "0.1.1" });
    expect(f.counts().downloads).toBe(0);

    expect((await f.controller.setAutomaticUpdates(true)).automaticUpdates).toBe(true);
    await f.waitForStatus("downloaded");
    expect(f.counts()).toMatchObject({ downloads: 1, installs: 0 });
    expect((await f.options.preferences.read()).automaticUpdates).toBe(true);

    const reopened = createUpdateController(f.options);
    expect((await reopened.getState()).automaticUpdates).toBe(true);
    await f.controller.checkForUpdates();
    expect(f.counts().downloads).toBe(1);

    await f.controller.setAutomaticUpdates(false);
    expect((await f.options.preferences.read()).automaticUpdates).toBeUndefined();
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("an opted-in check downloads on its own and installation waits for quit", async () => {
  const f = await fixture();
  try {
    await f.controller.setAutomaticUpdates(true);
    expect(await f.controller.checkForUpdates()).toEqual({ version: "0.1.1" });
    await f.waitForStatus("downloaded");
    expect(f.counts()).toMatchObject({ downloads: 1, installs: 0 });
    await new Promise((resolve) => setTimeout(resolve));

    f.controller.beginQuit();
    expect((await f.controller.installUpdateOnQuit()).status).toBe("installing");
    expect(f.counts().installs).toBe(1);
    expect(f.installModes).toEqual(["quit"]);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("quit installation does not run without opt-in or without a verified download", async () => {
  const f = await fixture();
  try {
    expect((await f.controller.installUpdateOnQuit()).status).toBe("idle");
    await f.controller.checkForUpdates();
    await f.controller.downloadUpdate("0.1.1");
    f.controller.beginQuit();
    expect((await f.controller.installUpdateOnQuit()).status).toBe("downloaded");
    expect(f.counts().installs).toBe(0);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a successful check that withdraws a downloaded update prevents its quit installation", async () => {
  const f = await fixture();
  try {
    await f.controller.setAutomaticUpdates(true);
    await f.controller.checkForUpdates();
    await f.waitForStatus("downloaded");

    f.setOffered(false);
    expect(await f.controller.checkForUpdates()).toBeNull();
    expect(await f.controller.getState()).toMatchObject({
      status: "up-to-date",
      availableVersion: null,
      downloadedVersion: null,
    });
    f.controller.beginQuit();
    expect((await f.controller.installUpdateOnQuit()).status).toBe("up-to-date");
    expect(f.counts().installs).toBe(0);
    await expect(f.controller.installUpdate("0.1.1")).rejects.toThrow("Download");
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("quit installation skips an in-flight check instead of waiting for it", async () => {
  const f = await fixture();
  try {
    await f.controller.checkForUpdates();
    await f.controller.downloadUpdate("0.1.1");
    await f.controller.setAutomaticUpdates(true);

    let enteredCheck!: () => void;
    let releaseCheck!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredCheck = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseCheck = resolve;
    });
    const normalCheck = f.updater.checkForUpdates;
    f.updater.checkForUpdates = async () => {
      enteredCheck();
      await gate;
      return normalCheck();
    };
    const checking = f.controller.checkForUpdates();
    await entered;
    f.controller.beginQuit();
    expect((await f.controller.installUpdateOnQuit()).status).toBe("checking");
    expect(f.counts().installs).toBe(0);

    releaseCheck();
    expect(await checking).toEqual({ version: "0.1.1" });
    expect(f.counts().installs).toBe(0);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
}, 500);

test("a quit that begins during an opted-in check suppresses its automatic download and never installs it", async () => {
  const f = await fixture();
  try {
    await f.controller.setAutomaticUpdates(true);
    let enteredCheck!: () => void;
    let releaseCheck!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredCheck = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseCheck = resolve;
    });
    const normalCheck = f.updater.checkForUpdates;
    f.updater.checkForUpdates = async () => {
      enteredCheck();
      await gate;
      return normalCheck();
    };
    const checking = f.controller.checkForUpdates();
    await entered;

    f.controller.beginQuit();
    releaseCheck();
    expect(await checking).toEqual({ version: "0.1.1" });
    await new Promise((resolve) => setTimeout(resolve));

    expect((await f.controller.installUpdateOnQuit()).status).toBe("available");
    expect(f.counts()).toMatchObject({ downloads: 0, installs: 0 });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
}, 500);

test("a quit that begins during an automatic download does not install it when shutdown finishes", async () => {
  const f = await fixture();
  try {
    let enteredDownload!: () => void;
    let releaseDownload!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredDownload = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseDownload = resolve;
    });
    const normalDownload = f.updater.downloadUpdate;
    f.updater.downloadUpdate = async () => {
      enteredDownload();
      await gate;
      return normalDownload();
    };
    await f.controller.setAutomaticUpdates(true);
    void f.controller.checkForUpdates();
    await entered;

    f.controller.beginQuit();
    releaseDownload();
    await f.waitForStatus("downloaded");

    expect((await f.controller.installUpdateOnQuit()).status).toBe("downloaded");
    expect(f.counts()).toMatchObject({ downloads: 1, installs: 0 });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
}, 500);

test("an abandoned quit releases the automatic-update latch", async () => {
  const f = await fixture();
  try {
    await f.controller.setAutomaticUpdates(true);
    f.controller.beginQuit();
    f.controller.cancelQuit();

    await f.controller.checkForUpdates();
    await f.waitForStatus("downloaded");
    expect(f.counts()).toMatchObject({ downloads: 1, installs: 0 });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a failed quit installation keeps its install marker for the next launch", async () => {
  const f = await fixture();
  try {
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        throw new Error("PolicyKit canceled");
      },
    });
    await failing.checkForUpdates();
    await failing.downloadUpdate("0.1.1");
    await failing.setAutomaticUpdates(true);
    failing.beginQuit();
    expect((await failing.installUpdateOnQuit()).errorContext).toBe("install");
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
    await reopened.checkForUpdates();
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a quit installation that fails before the installer starts keeps its marker", async () => {
  const f = await fixture();
  try {
    let quitInstalls = 0;
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        quitInstalls++;
      },
    });
    await failing.checkForUpdates();
    await failing.downloadUpdate("0.1.1");
    await failing.setAutomaticUpdates(true);
    await writeFile(f.file, "tampered");

    failing.beginQuit();
    expect(await failing.installUpdateOnQuit()).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: "0.1.1",
    });
    expect(quitInstalls).toBe(0);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("an automatic recovery freshness check does not republish the offer", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });

    expect(await reopened.checkForUpdates()).toEqual({ version: "0.1.1" });
    await f.waitForStatus("downloaded", reopened);

    expect(f.pushed).toEqual([
      "checking",
      "available",
      "checking",
      "downloading 0",
      "downloading 42",
      "downloaded 100",
    ]);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("canceling or failing an automatic recovery keeps the failed-install target", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    let enteredDownload!: () => void;
    let releaseDownload!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredDownload = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseDownload = resolve;
    });
    const normalDownload = f.updater.downloadUpdate;
    f.updater.downloadUpdate = async () => {
      enteredDownload();
      await gate;
      return normalDownload();
    };
    const reopened = createUpdateController(f.options);
    expect(await reopened.checkForUpdates()).toEqual({ version: "0.1.1" });
    await entered;

    await reopened.cancelDownload();
    releaseDownload();
    await f.waitForStatus("cancelled", reopened);
    expect(await reopened.getState()).toMatchObject({
      status: "cancelled",
      availableVersion: "0.1.1",
      installFailureTarget: "0.1.1",
    });

    f.updater.downloadUpdate = async () => {
      throw new Error("offline");
    };
    expect((await reopened.downloadUpdate("0.1.1")).errorContext).toBe("download");
    expect(await reopened.getState()).toMatchObject({
      status: "error",
      errorContext: "download",
      installFailureTarget: "0.1.1",
    });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a first-time manual rejection before the installer handoff does not create recovery state", async () => {
  const f = await fixture();
  try {
    let installAttempts = 0;
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        installAttempts++;
      },
    });
    await failing.checkForUpdates();
    await failing.downloadUpdate("0.1.1");
    await writeFile(f.file, "tampered");

    expect(await failing.installUpdate("0.1.1")).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: null,
    });
    expect(installAttempts).toBe(0);
    expect((await f.options.preferences.read()).install).toBeUndefined();
    const reopened = createUpdateController(f.options);
    expect((await reopened.getState()).installFailureTarget).toBeNull();
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a first-time installer rejection after the handoff keeps its marker", async () => {
  const f = await fixture();
  try {
    let installAttempts = 0;
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        installAttempts++;
        throw new Error("restart canceled");
      },
    });
    await failing.checkForUpdates();
    await failing.downloadUpdate("0.1.1");

    expect(await failing.installUpdate("0.1.1")).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: "0.1.1",
    });
    expect(installAttempts).toBe(1);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a failed manual retry preserves quit-install recovery state", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    let installAttempts = 0;
    const failing = createUpdateController({
      ...f.options,
      install: async (
        _file: string,
        _version: string,
        _sha512: string,
        mode: "restart" | "quit",
      ) => {
        installAttempts++;
        expect(mode).toBe("restart");
        throw new Error("restart canceled");
      },
    });
    expect(await failing.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
    expect(await failing.checkForUpdates()).toEqual({ version: "0.1.1" });
    await f.waitForStatus("downloaded", failing);
    expect((await failing.getState()).downloadedVersion).toBe("0.1.1");

    expect(await failing.installUpdate("0.1.1")).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.1.1",
      installFailureTarget: "0.1.1",
    });
    expect(installAttempts).toBe(1);
    expect(await f.options.preferences.read()).toEqual({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({
      installFailureTarget: "0.1.1",
      downloadedVersion: null,
    });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a manual restart that reaches the installer moves recovery ownership to its target", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    f.setVersion("0.1.2");
    let enteredInstall!: () => void;
    let releaseInstall!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredInstall = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseInstall = resolve;
    });
    const failing = createUpdateController({
      ...f.options,
      install: async (
        _file: string,
        version: string,
        _sha512: string,
        mode: "restart" | "quit",
      ) => {
        expect(version).toBe("0.1.2");
        expect(mode).toBe("restart");
        enteredInstall();
        await gate;
      },
    });
    expect(await failing.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
    expect(await failing.checkForUpdates()).toEqual({ version: "0.1.2" });
    await f.waitForStatus("downloaded", failing);
    expect((await failing.getState()).downloadedVersion).toBe("0.1.2");

    const installing = failing.installUpdate("0.1.2");
    await entered;
    f.updater.emit("error", new Error("installer failed"));
    releaseInstall();
    expect(await installing).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.1.2",
      installFailureTarget: "0.1.2",
    });
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.2",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.2" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a manual failure before the installer handoff keeps the prior recovery target", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    f.setVersion("0.1.2");
    const recovered = createUpdateController(f.options);
    expect(await recovered.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
    expect(await recovered.checkForUpdates()).toEqual({ version: "0.1.2" });
    await f.waitForStatus("downloaded", recovered);
    expect((await recovered.getState()).downloadedVersion).toBe("0.1.2");
    await writeFile(f.file, "tampered");

    expect(await recovered.installUpdate("0.1.2")).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.1.2",
      installFailureTarget: "0.1.1",
    });
    expect(f.counts().installs).toBe(0);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a quit failure before the installer handoff keeps a prior recovery target", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    f.setVersion("0.1.2");
    const recovered = createUpdateController(f.options);
    expect(await recovered.checkForUpdates()).toEqual({ version: "0.1.2" });
    await f.waitForStatus("downloaded", recovered);
    await writeFile(f.file, "tampered");

    recovered.beginQuit();
    expect(await recovered.installUpdateOnQuit()).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.1.2",
      installFailureTarget: "0.1.1",
    });
    expect(f.counts().installs).toBe(0);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a quit install that reaches the installer moves recovery ownership to its target", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      install: { from: "0.1.0", target: "0.1.1" },
    });
    f.setVersion("0.1.2");
    let installAttempts = 0;
    const failing = createUpdateController({
      ...f.options,
      install: async (
        _file: string,
        version: string,
        _sha512: string,
        mode: "restart" | "quit",
      ) => {
        installAttempts++;
        expect(version).toBe("0.1.2");
        expect(mode).toBe("quit");
        throw new Error("installer refused");
      },
    });
    expect(await failing.checkForUpdates()).toEqual({ version: "0.1.2" });
    expect(await failing.downloadUpdate("0.1.2")).toMatchObject({ status: "downloaded" });
    await failing.setAutomaticUpdates(true);

    failing.beginQuit();
    expect(await failing.installUpdateOnQuit()).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.1.2",
      installFailureTarget: "0.1.2",
    });
    expect(installAttempts).toBe(1);
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.2",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.2" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a first-time installer error after the installer starts keeps its marker", async () => {
  const f = await fixture();
  try {
    let enteredInstall!: () => void;
    let releaseInstall!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredInstall = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseInstall = resolve;
    });
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        enteredInstall();
        await gate;
      },
    });
    await failing.checkForUpdates();
    await failing.downloadUpdate("0.1.1");

    const installing = failing.installUpdate("0.1.1");
    await entered;
    f.updater.emit("error", new Error("installer failed"));
    releaseInstall();
    expect(await installing).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: "0.1.1",
    });
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("an installer error after a manual retry starts keeps recovery state", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      automaticUpdates: true,
      install: { from: "0.1.0", target: "0.1.1" },
    });
    let enteredInstall!: () => void;
    let releaseInstall!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredInstall = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseInstall = resolve;
    });
    const failing = createUpdateController({
      ...f.options,
      install: async () => {
        enteredInstall();
        await gate;
      },
    });
    expect(await failing.checkForUpdates()).toEqual({ version: "0.1.1" });
    await f.waitForStatus("downloaded", failing);

    const installing = failing.installUpdate("0.1.1");
    await entered;
    f.updater.emit("error", new Error("installer failed"));
    expect(await failing.getState()).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: "0.1.1",
    });
    releaseInstall();
    expect(await installing).toMatchObject({
      status: "error",
      errorContext: "install",
      installFailureTarget: "0.1.1",
    });
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    const reopened = createUpdateController(f.options);
    expect(await reopened.getState()).toMatchObject({ installFailureTarget: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a successful update consumes its install marker before a later manual upgrade", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      install: { from: "0.1.0", target: "0.1.1" },
    });
    const updated = createUpdateController({ ...f.options, currentVersion: "0.1.1" });
    expect((await updated.getState()).installFailureTarget).toBeNull();
    expect((await f.options.preferences.read()).install).toBeUndefined();
    await f.options.preferences.write({
      channel: "latest",
      install: { from: "0.1.0", target: "0.1.1" },
    });
    const later = createUpdateController({ ...f.options, currentVersion: "0.1.2" });
    expect((await later.getState()).installFailureTarget).toBeNull();
    expect((await f.options.preferences.read()).install).toBeUndefined();
    expect(f.counts()).toEqual({ installs: 0, checks: 0, downloads: 0 });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("local Nightly consumes an applied marker without overwriting the installed channel", async () => {
  const f = await fixture();
  try {
    await f.options.preferences.write({
      channel: "latest",
      install: { from: "0.1.0", target: "0.1.1" },
    });
    const local = createUpdateController({
      ...f.options,
      currentVersion: "0.1.1",
      localBuild: true,
    });
    expect((await local.getState()).channel).toBe("nightly");
    expect((await local.getState()).message).toBeNull();
    expect(await f.options.preferences.read()).toEqual({ channel: "latest" });
    const installed = createUpdateController({ ...f.options, currentVersion: "0.1.2" });
    expect((await installed.getState()).channel).toBe("latest");
    expect((await installed.getState()).message).toBeNull();
    expect(f.counts()).toEqual({ installs: 0, checks: 0, downloads: 0 });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("rejects lower/equal versions, wrong prerelease trains and a stale or modified download", async () => {
  const f = await fixture();
  try {
    for (const version of ["0.0.9", "0.1.0", "0.2.0-nightly.20261028.1", "bad"]) {
      f.setVersion(version);
      expect(await f.controller.checkForUpdates()).toBeNull();
    }
    await f.controller.setChannel("nightly");
    for (const version of ["0.2.0", "0.2.0-beta.1", "0.1.0-nightly.1", "0.2.0-nightly.evil"]) {
      f.setVersion(version);
      expect(await f.controller.checkForUpdates()).toBeNull();
    }
    f.setVersion("0.2.0-nightly.20261028.1");
    expect(await f.controller.checkForUpdates()).not.toBeNull();
    f.setVersion("0.2.0-nightly.20261028.2");
    expect((await f.controller.downloadUpdate("0.2.0-nightly.20261028.1")).status).toBe(
      "available",
    );
    await f.controller.downloadUpdate("0.2.0-nightly.20261028.2");
    await writeFile(f.file, "tampered");
    expect((await f.controller.installUpdate("0.2.0-nightly.20261028.2")).errorContext).toBe(
      "install",
    );
    expect(f.counts().installs).toBe(0);
    expect((await f.controller.downloadUpdate("0.2.0-nightly.20261028.2")).errorContext).toBe(
      "download",
    );
    expect((await f.controller.getState()).downloadedVersion).toBeNull();
    await f.controller.setChannel("latest");
    await expect(f.controller.installUpdate("0.2.0-nightly.20261028.2")).rejects.toThrow(
      "Download",
    );
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("single-flight excludes channel changes and duplicate clicks; cancellation and install failure recover", async () => {
  const f = await fixture();
  try {
    let finish!: (value: string[]) => void;
    let started!: () => void;
    const signal = new Promise<void>((resolve) => {
      started = resolve;
    });
    f.updater.downloadUpdate = () =>
      new Promise((resolve) => {
        finish = resolve;
        started();
      });
    await f.controller.checkForUpdates();
    const pending = f.controller.downloadUpdate("0.1.1");
    await signal;
    await expect(f.controller.setChannel("nightly")).rejects.toThrow("already running");
    await expect(f.controller.downloadUpdate("0.1.1")).rejects.toThrow("already running");
    await f.controller.cancelDownload();
    finish([f.file]);
    expect((await pending).status).toBe("cancelled");
    let refreshEntered!: () => void;
    let releaseRefresh!: () => void;
    const entered = new Promise<void>((resolve) => {
      refreshEntered = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseRefresh = resolve;
    });
    let downloads = 0;
    const normalCheck = f.updater.checkForUpdates;
    f.updater.checkForUpdates = async () => {
      refreshEntered();
      await gate;
      return normalCheck();
    };
    f.updater.downloadUpdate = async () => {
      downloads++;
      return [f.file];
    };
    const refreshing = f.controller.downloadUpdate("0.1.1");
    await entered;
    await f.controller.cancelDownload();
    releaseRefresh();
    expect((await refreshing).status).toBe("cancelled");
    expect(downloads).toBe(0);
    f.updater.checkForUpdates = normalCheck;
    const failed = createUpdateController({
      ...f.options,
      install: async () => {
        throw new Error("PolicyKit canceled");
      },
    });
    await failed.checkForUpdates();
    await failed.downloadUpdate("0.1.1");
    expect((await failed.installUpdate("0.1.1")).errorContext).toBe("install");
    expect((await f.options.preferences.read()).install).toEqual({
      from: "0.1.0",
      target: "0.1.1",
    });
    expect((await failed.setChannel("nightly")).status).toBe("idle");
    let preferenceWrites = 0;
    const wedgingPreferences = createUpdatePreferences(join(f.root, "wedging-updates.json"));
    const wedging = createUpdateController({
      ...f.options,
      preferences: {
        ...wedgingPreferences,
        write: async (value: object) => {
          preferenceWrites++;
          if (preferenceWrites > 1) throw new Error("read-only volume");
          await wedgingPreferences.write(value);
        },
      },
      install: async () => {
        throw new Error("PolicyKit canceled");
      },
    });
    await wedging.checkForUpdates();
    await wedging.downloadUpdate("0.1.1");
    expect((await wedging.installUpdate("0.1.1")).errorContext).toBe("install");
    expect((await wedging.getState()).status).toBe("error");
    expect(await wedging.checkForUpdates()).toEqual({ version: "0.1.1" });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a failed refresh keeps a verified download installable", async () => {
  const f = await fixture();
  try {
    const normalCheck = f.updater.checkForUpdates;
    let failChecks = false;
    f.updater.checkForUpdates = async () => {
      if (failChecks) throw new Error("offline");
      return normalCheck();
    };
    await f.controller.checkForUpdates();
    expect((await f.controller.downloadUpdate("0.1.1")).status).toBe("downloaded");

    failChecks = true;
    expect((await f.controller.downloadUpdate("0.1.1")).downloadedVersion).toBe("0.1.1");
    expect((await f.controller.installUpdate("0.1.1")).status).toBe("installing");
    expect(f.counts().installs).toBe(1);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("canceling a refresh before replacement keeps its verified download installable", async () => {
  const f = await fixture();
  try {
    const normalCheck = f.updater.checkForUpdates;
    let checks = 0;
    let enteredRefresh!: () => void;
    let releaseRefresh!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredRefresh = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseRefresh = resolve;
    });
    f.updater.checkForUpdates = async () => {
      checks++;
      if (checks === 3) {
        enteredRefresh();
        await gate;
      }
      return normalCheck();
    };
    await f.controller.checkForUpdates();
    expect((await f.controller.downloadUpdate("0.1.1")).status).toBe("downloaded");

    const refreshing = f.controller.downloadUpdate("0.1.1");
    await entered;
    await f.controller.cancelDownload();
    releaseRefresh();
    expect(await refreshing).toMatchObject({ status: "cancelled", downloadedVersion: "0.1.1" });
    expect((await f.controller.installUpdate("0.1.1")).status).toBe("installing");
    expect(f.counts().installs).toBe(1);
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("canceling a refresh after replacement starts does not resurrect the old download", async () => {
  const f = await fixture();
  try {
    const normalDownload = f.updater.downloadUpdate;
    let downloads = 0;
    let enteredReplacement!: () => void;
    let releaseReplacement!: () => void;
    const entered = new Promise<void>((resolve) => {
      enteredReplacement = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      releaseReplacement = resolve;
    });
    f.updater.downloadUpdate = async () => {
      downloads++;
      if (downloads === 2) {
        enteredReplacement();
        await gate;
      }
      return normalDownload();
    };
    await f.controller.checkForUpdates();
    expect((await f.controller.downloadUpdate("0.1.1")).status).toBe("downloaded");

    const refreshing = f.controller.downloadUpdate("0.1.1");
    await entered;
    await f.controller.cancelDownload();
    releaseReplacement();
    expect(await refreshing).toMatchObject({ status: "cancelled", downloadedVersion: null });
    await expect(f.controller.installUpdate("0.1.1")).rejects.toThrow("Download");
    expect(await f.controller.checkForUpdates()).toEqual({ version: "0.1.1" });
    expect(await f.controller.getState()).toMatchObject({
      status: "available",
      downloadedVersion: null,
    });
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test.each([
  ["null", "null", {}],
  ["an array", '["nightly"]', {}],
  ["a wrong field type", '{"channel":"nightly","install":{"from":1,"target":"0.2.0"}}', {}],
  ["invalid JSON", '{"channel":', {}],
  ["an unknown channel", '{"channel":"beta"}', {}],
  ["a wrong automatic-updates type", '{"automaticUpdates":"yes"}', {}],
  [
    "valid preferences",
    '{"channel":"nightly","automaticUpdates":true,"extra":true}',
    { channel: "nightly" as const, automaticUpdates: true },
  ],
])(
  "updates.json holding %s keeps updates on and reads only valid preferences",
  async (_, json, read) => {
    const f = await fixture();
    try {
      await writeFile(join(f.root, "updates.json"), json);
      expect(await f.options.preferences.read()).toEqual(read);
      const controller = createUpdateController(f.options);
      expect(await controller.getState()).toMatchObject({ status: "idle", message: null });
    } finally {
      await rm(f.root, { recursive: true, force: true });
    }
  },
);

test("an unreadable updates.json turns updates off with a permissions message", async () => {
  const f = await fixture();
  try {
    await mkdir(join(f.root, "updates.json"));
    const controller = createUpdateController(f.options);
    expect(await controller.getState()).toMatchObject({ status: "disabled" });
    expect((await controller.getState()).message).toContain("file permissions");
  } finally {
    await rm(f.root, { recursive: true, force: true });
  }
});

test("release runtime support is explicit for NSIS/AppImage/deb and excludes macOS and unpacked builds", () => {
  const options = { isPackaged: true, hasFeed: true, platform: "linux" as const };
  expect(updateDisabledReason({ ...options, platform: "win32" })).toBeNull();
  expect(updateDisabledReason({ ...options, packageType: "deb" })).toBeNull();
  expect(updateDisabledReason({ ...options, appImage: "/tmp/a.AppImage" })).toBeNull();
  expect(updateDisabledReason(options)).not.toBeNull();
  expect(updateDisabledReason({ ...options, platform: "darwin" })).toBe(
    "Install new macOS versions by downloading them from the inkling releases page.",
  );
  expect(updateDisabledReason({ ...options, packageType: "deb", hasFeed: false })).not.toBeNull();
  expect(updateDisabledReason({ ...options, platform: "win32", isPackaged: false })).not.toBeNull();
});
