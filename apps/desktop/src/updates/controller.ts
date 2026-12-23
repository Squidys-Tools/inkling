import type { UpdateChannel, UpdateErrorContext, UpdateState } from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import { CancellationToken } from "builder-util-runtime";
import { Option, Schema } from "effect";
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { basename, dirname } from "node:path";
import { gt, gte, prerelease, valid } from "semver";

type UpdateInfo = { version: string; files?: ReadonlyArray<{ url: string; sha512: string }> };
type InstallRecord = { from: string; target: string };
type InstallMode = "restart" | "quit";
type InstallAttempt =
  | {
      phase: "before-handoff";
      prior: InstallRecord | undefined;
      target: InstallRecord;
    }
  | { phase: "handoff-invoked"; target: InstallRecord };
type UpdaterLike = {
  autoDownload: boolean;
  autoInstallOnAppQuit: boolean;
  allowDowngrade: boolean;
  allowPrerelease: boolean;
  channel: string | null;
  checkForUpdates(): Promise<{ isUpdateAvailable?: boolean; updateInfo: UpdateInfo } | null>;
  downloadUpdate(token?: CancellationToken): Promise<string[]>;
  on(event: "download-progress", listener: (progress: { percent: number }) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
};

async function updateFileHash(path: string) {
  const hash = createHash("sha512");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("base64");
}

const UpdatePreferences = Schema.Struct({
  channel: Schema.optionalKey(Schema.Literals(["latest", "nightly"])),
  automaticUpdates: Schema.optionalKey(Schema.Boolean),
  install: Schema.optionalKey(Schema.Struct({ from: Schema.String, target: Schema.String })),
});
const decodeUpdatePreferences = Schema.decodeUnknownOption(
  Schema.fromJsonString(UpdatePreferences),
);

const isMissing = (error: unknown) =>
  error instanceof Error && (error as NodeJS.ErrnoException).code === "ENOENT";

const sameInstallRecord = (left: InstallRecord | undefined, right: InstallRecord) =>
  left?.from === right.from && left.target === right.target;

const failedInstallRecord = (attempt: InstallAttempt, mode: InstallMode) => {
  if (attempt.phase === "handoff-invoked") return attempt.target;
  if (attempt.prior) return attempt.prior;
  // Quitting hides the failure, so a first-time quit attempt still reports it next launch.
  return mode === "quit" ? attempt.target : undefined;
};

/** `updates.json` in the library folder: update preferences and the install in progress. */
export function createUpdatePreferences(path: string) {
  return {
    // Only an I/O failure rejects: the controller reports it as a permissions problem.
    async read(): Promise<{
      channel?: UpdateChannel;
      automaticUpdates?: boolean;
      install?: { from: string; target: string };
    }> {
      const text = await readFile(path, "utf8").catch((error: unknown) =>
        isMissing(error) ? null : Promise.reject(error),
      );
      return Option.getOrElse(
        decodeUpdatePreferences(text),
        (): typeof UpdatePreferences.Type => ({}),
      );
    },
    async write(value: object) {
      await mkdir(dirname(path), { recursive: true });
      const temporary = `${path}.${process.pid}.tmp`;
      try {
        await writeFile(temporary, JSON.stringify(value) + "\n", { mode: 0o600 });
        await rename(temporary, path);
      } finally {
        await rm(temporary, { force: true });
      }
    },
  };
}

/**
 * Runs one update action at a time. A download is verified against the feed's
 * SHA-512 before it counts, and again before it installs; versions only move
 * forward on the chosen channel. Automatic updates change only who starts the
 * download and when installation runs, never those checks.
 */
export function createUpdateController({
  autoUpdater,
  currentVersion,
  disabledReason = null,
  localBuild = false,
  preferences,
  install,
  onChange = () => {},
  onDownloaded = () => {},
}: {
  autoUpdater: UpdaterLike;
  currentVersion: string;
  disabledReason?: string | null;
  /** An unpackaged build always runs Nightly. */
  localBuild?: boolean;
  preferences: ReturnType<typeof createUpdatePreferences>;
  install: (
    file: string,
    version: string,
    sha512: string,
    mode: "restart" | "quit",
  ) => Promise<void>;
  onChange?: (state: UpdateState) => void;
  /** Gets each verified download, to make ready what installing it will need. */
  onDownloaded?: (file: string) => void;
}) {
  autoUpdater.autoDownload = false;
  autoUpdater.autoInstallOnAppQuit = false;
  let state: UpdateState = {
    channel: localBuild || prerelease(currentVersion)?.[0] === "nightly" ? "nightly" : "latest",
    automaticUpdates: false,
    currentVersion,
    status: disabledReason ? "disabled" : "idle",
    availableVersion: null,
    downloadedVersion: null,
    progress: null,
    message: disabledReason,
    errorContext: null,
    installFailureTarget: null,
  };
  const snapshot = () => ({ ...state });
  const set = (patch: Partial<UpdateState>) => {
    state = { ...state, ...patch };
    onChange(snapshot());
  };
  let active = false;
  let operations = 0;
  let activeOperation:
    | {
        kind: "check" | "preference" | "download" | "install";
        promise: Promise<unknown>;
      }
    | undefined;
  let quitDecision: { installVersion: string | null } | undefined;
  let cancellation: CancellationToken | undefined;
  let download: { file: string; hash: string; version: string } | undefined;
  let installRecord: { from: string; target: string } | undefined;
  let feedFiles: NonNullable<UpdateInfo["files"]> = [];
  const persisted = (channel = state.channel, automaticUpdates = state.automaticUpdates) => ({
    channel,
    ...(automaticUpdates ? { automaticUpdates } : {}),
    install: installRecord,
  });
  const applyChannel = () => {
    autoUpdater.channel = state.channel;
    autoUpdater.allowPrerelease = state.channel === "nightly";
    // electron-updater's channel setter implicitly enables downgrades.
    autoUpdater.allowDowngrade = false;
  };
  const installApplied = (target: string) =>
    valid(target) && valid(currentVersion)
      ? gte(currentVersion, target)
      : target === currentVersion;
  const ready = preferences
    .read()
    .then(async (saved) => {
      // updates.json can be shared with an installed build; local Nightly is not its saved choice.
      state.channel = localBuild ? "nightly" : (saved.channel ?? state.channel);
      state.automaticUpdates = saved.automaticUpdates ?? false;
      installRecord = saved.install;
      // A completed update is not a failed install after it or a newer version starts.
      if (installRecord && installApplied(installRecord.target)) {
        await preferences.write({
          channel: saved.channel ?? state.channel,
          ...(state.automaticUpdates ? { automaticUpdates: state.automaticUpdates } : {}),
        });
        installRecord = undefined;
      }
      if (installRecord) {
        log("warn", "the last update did not install", { version: installRecord.target });
        state.installFailureTarget = installRecord.target;
      }
      applyChannel();
    })
    .catch((error: unknown) => {
      log("warn", "the update settings could not be read", {}, error);
      disabledReason =
        "Update preferences could not be read. Check file permissions and restart inkling.";
      state = { ...state, status: "disabled", message: disabledReason };
    });
  const fail = (context: UpdateErrorContext, message: string) =>
    set({ status: "error", message, errorContext: context, progress: null });
  const installFailed = (message: string) =>
    set({
      status: "error",
      message,
      errorContext: "install",
      progress: null,
      installFailureTarget: installRecord?.target ?? null,
    });
  autoUpdater.on("download-progress", ({ percent }) => {
    if (state.status === "downloading" && Number.isFinite(percent))
      set({ progress: Math.max(0, Math.min(100, percent)) });
  });
  autoUpdater.on("error", (error) => {
    // Operation rejections below own errors; no provider URLs or credentials reach the renderer.
    if (state.status !== "installing") return;
    log("error", "the update installer failed", {}, error);
    installFailed(
      "The installer could not finish. Your library is unchanged; try again or install the release manually.",
    );
  });
  async function run<T>(
    kind: "check" | "preference" | "download" | "install",
    operation: () => Promise<T>,
  ) {
    operations++;
    try {
      await ready;
      if (active || state.status === "installing")
        throw new Error("An update action is already running.");
      if (disabledReason) throw new Error(disabledReason);
      active = true;
      const promise = Promise.resolve().then(operation);
      activeOperation = { kind, promise };
      try {
        return await promise;
      } finally {
        active = false;
        if (activeOperation?.promise === promise) activeOperation = undefined;
      }
    } finally {
      operations--;
    }
  }
  const updateWorkActive = () =>
    operations !== 0 ||
    active ||
    activeOperation !== undefined ||
    state.status === "checking" ||
    state.status === "downloading" ||
    state.status === "installing";
  const latchQuit = () => {
    // Shutdown work must not make an update installable after quit has begun.
    quitDecision ??= {
      installVersion:
        state.automaticUpdates && state.downloadedVersion && !updateWorkActive()
          ? state.downloadedVersion
          : null,
    };
    return quitDecision;
  };
  function acceptable(version: string) {
    if (!valid(version) || !gt(version, currentVersion)) return false;
    const pre = prerelease(version);
    return state.channel === "nightly"
      ? /^\d+\.\d+\.\d+-nightly\.\d{8}\.\d+$/.test(version)
      : pre === null;
  }
  type CheckPatch = Pick<
    UpdateState,
    "status" | "availableVersion" | "downloadedVersion" | "progress"
  >;
  type CheckOutcome = { ok: true; version: string | null; patch: CheckPatch } | { ok: false };
  const checkErrorMessage =
    "Could not check this release channel. Check your connection or try again later; the publisher may not have released this channel yet.";
  async function readFeed(): Promise<CheckOutcome> {
    try {
      const result = await autoUpdater.checkForUpdates();
      const version = result?.updateInfo.version;
      const offered =
        result?.isUpdateAvailable && version !== undefined && acceptable(version) ? version : null;
      feedFiles = offered ? (result?.updateInfo.files ?? []) : [];
      // A successful check is authoritative: a withdrawn or superseded download is no longer installable.
      const retainedDownload = offered && download?.version === offered ? download : undefined;
      download = retainedDownload;
      return {
        ok: true,
        version: offered,
        patch: {
          status: offered ? (retainedDownload ? "downloaded" : "available") : "up-to-date",
          availableVersion: offered,
          downloadedVersion: retainedDownload?.version ?? null,
          progress: null,
        },
      };
    } catch (error) {
      log("warn", "the update check failed", { channel: state.channel }, error);
      return { ok: false };
    }
  }
  async function startCheck() {
    applyChannel();
    set({ status: "checking", message: null, errorContext: null });
    return readFeed();
  }
  function finishCheck(outcome: CheckOutcome) {
    if (!outcome.ok) {
      fail("check", checkErrorMessage);
      return null;
    }
    set(outcome.patch);
    return outcome.version ? { version: outcome.version } : null;
  }
  async function check() {
    return finishCheck(await startCheck());
  }
  const downloadUpdate = (expectedVersion: string) =>
    run("download", async () => {
      if (state.availableVersion !== expectedVersion || !acceptable(expectedVersion))
        throw new Error("Check for this update before downloading it.");
      cancellation = new CancellationToken();
      const token = cancellation;
      let freshPatch: CheckPatch | undefined;
      try {
        const fresh = await startCheck();
        if (fresh.ok) freshPatch = fresh.patch;
        if (token.cancelled) throw new Error("cancelled");
        if (!fresh.ok || fresh.version !== expectedVersion) {
          finishCheck(fresh);
          return snapshot();
        }
        // Drop a verified download only once its replacement starts, so a failed or
        // canceled refresh leaves it installable.
        download = undefined;
        set({
          status: "downloading",
          downloadedVersion: null,
          progress: 0,
          message: null,
          errorContext: null,
        });
        const files = await autoUpdater.downloadUpdate(token);
        if (token.cancelled) throw new Error("cancelled");
        if (!files[0]) throw new Error("No update file downloaded");
        const expectedHash = feedFiles.find(
          (file) =>
            basename(decodeURIComponent(new URL(file.url, "https://invalid.local/").pathname)) ===
            basename(files[0]),
        )?.sha512;
        if (!expectedHash || !/^[A-Za-z0-9+/]{86}==$/.test(expectedHash))
          throw new Error("The update feed has no matching SHA512 digest.");
        if ((await updateFileHash(files[0])) !== expectedHash)
          throw new Error("Downloaded bytes do not match the update feed.");
        if (token.cancelled) throw new Error("cancelled");
        download = { file: files[0], version: expectedVersion, hash: expectedHash };
        set({ status: "downloaded", downloadedVersion: expectedVersion, progress: 100 });
        onDownloaded(download.file);
      } catch (error) {
        if (!token.cancelled) log("warn", "the update download failed", {}, error);
        if (token.cancelled)
          set({
            ...freshPatch,
            status: "cancelled",
            downloadedVersion: download?.version ?? null,
            progress: null,
            message: "Download canceled. Nothing was installed.",
          });
        else
          fail(
            "download",
            "The update could not be downloaded or verified. Nothing was installed; try again.",
          );
      } finally {
        cancellation = undefined;
      }
      return snapshot();
    });

  function downloadAutomatically(version: string | null) {
    if (!version || quitDecision || !state.automaticUpdates || state.downloadedVersion === version)
      return;
    void downloadUpdate(version).catch(() => {});
  }

  const installDownloaded = (expectedVersion: string, mode: InstallMode) =>
    run("install", async () => {
      if (
        !download ||
        download.version !== expectedVersion ||
        state.downloadedVersion !== expectedVersion ||
        !acceptable(expectedVersion)
      )
        throw new Error("Download this update before installing it.");
      const target = { from: currentVersion, target: expectedVersion };
      let attempt: InstallAttempt = {
        phase: "before-handoff",
        prior: installRecord,
        target,
      };
      try {
        if ((await updateFileHash(download.file)) !== download.hash)
          throw new Error("Downloaded update changed");
        set({
          status: "installing",
          message: null,
          errorContext: null,
          installFailureTarget: null,
        });
        if (!sameInstallRecord(installRecord, target)) {
          installRecord = target;
          // The marker must be durable before the installer can detach or quit inkling.
          await preferences.write(persisted());
        }
        attempt = { phase: "handoff-invoked", target };
        await install(download.file, expectedVersion, download.hash, mode);
      } catch (error) {
        log("error", "the update install failed", { phase: attempt.phase, mode }, error);
        const recovery = failedInstallRecord(attempt, mode);
        installRecord = recovery;
        if (attempt.phase === "before-handoff" && recovery !== attempt.prior) {
          // Best effort: a failed recovery write must not wedge the controller in "installing".
          await preferences.write(persisted()).catch(() => {});
        }
        installFailed(
          "Installation was canceled or failed. Nothing is reported as installed; retry or use the release installer.",
        );
      }
      return snapshot();
    });

  return {
    getState: async () => {
      await ready;
      return snapshot();
    },
    checkForUpdates: async () => {
      const found = await run("check", check);
      if (found) downloadAutomatically(found.version);
      return found;
    },
    setChannel: (channel: UpdateChannel) =>
      run("preference", async () => {
        await preferences.write(persisted(channel));
        download = undefined;
        set({
          channel,
          status: "idle",
          availableVersion: null,
          downloadedVersion: null,
          progress: null,
          message: null,
          errorContext: null,
        });
        applyChannel();
        return snapshot();
      }),
    setAutomaticUpdates: async (automaticUpdates: boolean) => {
      const next = await run("preference", async () => {
        await preferences.write(persisted(state.channel, automaticUpdates));
        set({ automaticUpdates });
        return snapshot();
      });
      if (automaticUpdates) downloadAutomatically(next.availableVersion);
      return next;
    },
    downloadUpdate,
    cancelDownload: async () => {
      await ready;
      cancellation?.cancel();
      return snapshot();
    },
    installUpdate: (expectedVersion: string) => installDownloaded(expectedVersion, "restart"),
    beginQuit: () => {
      latchQuit();
    },
    cancelQuit: () => {
      quitDecision = undefined;
    },
    installUpdateOnQuit: async () => {
      await ready;
      const installVersion = quitDecision?.installVersion;
      if (!installVersion) return snapshot();
      return installDownloaded(installVersion, "quit");
    },
  };
}
