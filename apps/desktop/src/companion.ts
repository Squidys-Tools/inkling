import type {
  CaptureCompanionChange,
  CaptureCompanionState,
  CaptureCompanionWake,
} from "@inkling/contracts/desktop";
import { captureCompanionPort } from "@inkling/contracts/capture";
import { Option, Schema } from "effect";
import { spawn } from "node:child_process";
import { access, mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { tokenLooksValid } from "./capture/pairing-token.ts";

export type CaptureCompanionPreferences = {
  enabled: boolean;
  wake: CaptureCompanionWake;
};

const CompanionPreferencesFile = Schema.Struct({
  enabled: Schema.optionalKey(Schema.Boolean),
  wake: Schema.optionalKey(Schema.Literals(["wake", "defer"])),
});
const decodeCompanionPreferences = Schema.decodeUnknownOption(
  Schema.fromJsonString(CompanionPreferencesFile),
);
const isMissing = (error: unknown) =>
  error instanceof Error && (error as NodeJS.ErrnoException).code === "ENOENT";

/** `companion.json` in the library folder; machine-local like the library itself. */
export function createCompanionPreferences(path: string) {
  return {
    async read(): Promise<Partial<CaptureCompanionPreferences>> {
      const text = await readFile(path, "utf8").catch((error: unknown) =>
        isMissing(error) ? null : Promise.reject(error),
      );
      if (text === null) return {};
      const decoded = decodeCompanionPreferences(text);
      if (Option.isNone(decoded)) throw new Error("companion preferences are invalid");
      return decoded.value;
    },
    async write(value: CaptureCompanionPreferences) {
      await mkdir(dirname(path), { recursive: true });
      const temporary = `${path}.${process.pid}.tmp`;
      try {
        await writeFile(temporary, JSON.stringify(value) + "\n", { mode: 0o600 });
        await rename(temporary, path);
      } finally {
        await rm(temporary, { force: true }).catch(() => {});
      }
    },
  };
}

export type CompanionCommand = {
  executable: string;
  arguments: string[];
};

export function companionCommand({
  companionExecutable,
  libraryDirectory,
  inklingExecutable,
  wake,
}: {
  companionExecutable: string;
  libraryDirectory: string;
  inklingExecutable: string;
  wake: CaptureCompanionWake;
}): CompanionCommand {
  const args = ["--library-directory", libraryDirectory, "--inkling-executable", inklingExecutable];
  if (wake === "defer") args.push("--no-wake");
  return { executable: companionExecutable, arguments: args };
}

/** Why this build cannot manage the companion, or null when it can. */
export function companionDisabledReason({
  isPackaged,
  portable,
  platform,
}: {
  isPackaged: boolean;
  portable: boolean;
  platform: NodeJS.Platform;
}) {
  if (!isPackaged) return "Background capture is available only in installed release builds.";
  if (portable)
    return "Background capture is off in portable mode so nothing is registered outside the portable folder.";
  return platform === "linux" || platform === "darwin" || platform === "win32"
    ? null
    : "Background capture is not supported on this platform.";
}

/** Reads the app-mediated pairing token. The companion never creates it itself. */
async function readPairingToken(path: string) {
  try {
    const stored = await readFile(path, "utf8");
    return tokenLooksValid(stored) ? stored.trim() : null;
  } catch {
    return null;
  }
}

type CompanionProcess = {
  readonly pid?: number;
  kill: (signal?: NodeJS.Signals | number) => boolean;
  once: {
    (
      event: "exit",
      listener: (code: number | null, signal: NodeJS.Signals | null) => void,
    ): unknown;
    (event: "error", listener: (error: Error) => void): unknown;
  };
};

type CompanionResponse = { ok: boolean; status: number };
type CompanionFetchInit = {
  method?: string;
  headers?: Record<string, string>;
  signal?: AbortSignal;
  timeoutMs?: number;
};
type CompanionFetch = (url: string, init: CompanionFetchInit) => Promise<CompanionResponse>;
type SpawnCompanion = (command: CompanionCommand) => CompanionProcess;
type Sleep = (ms: number) => Promise<void>;

const pause: Sleep = (ms) =>
  new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    timer.unref();
  });

const spawnDetached: SpawnCompanion = (command) => {
  const child = spawn(command.executable, command.arguments, {
    detached: true,
    stdio: "ignore",
    windowsHide: true,
  });
  // The companion's purpose is to outlive the app; the parent must not wait for it.
  child.unref();
  return child;
};

const fileExists = async (path: string) => {
  try {
    await access(path);
    return true;
  } catch {
    return false;
  }
};

const errorDetail = (error: unknown) => {
  if (!(error instanceof Error) || !error.message) return "";
  const [first] = error.message.split(/\r?\n/u, 1);
  return `: ${first.slice(0, 160)}`;
};

const fetchLoopback: CompanionFetch = (url, { timeoutMs: _timeoutMs, ...init }) => fetch(url, init);

type Health = "ok" | "occupied" | "silent";

type OwnedCompanion = {
  process: CompanionProcess;
  key: string;
  confirmed: boolean;
  intentional: boolean;
  exited: boolean;
  error: Error | null;
  exit: Promise<void>;
  stableTimer?: NodeJS.Timeout;
};

export type CaptureCompanion = {
  state: () => Promise<CaptureCompanionState>;
  start: () => Promise<void>;
  set: (change: CaptureCompanionChange) => Promise<CaptureCompanionState>;
  /** Marks app shutdown without stopping the companion: when enabled it is meant to outlive inkling. */
  close: () => Promise<void>;
  /** Stops the companion before a verified installer handoff, retrying for at most 90 seconds. */
  suspendForUpdate: () => Promise<void>;
  /** Restores the enabled state after a canceled or failed install handoff. */
  resumeAfterUpdate: () => Promise<CaptureCompanionState>;
};

/** Owns one fixed-port companion process and its login entry; serialized operations converge after crashes. */
export function createCaptureCompanion({
  libraryDirectory,
  disabledReason = null,
  command,
  prepareCommand = async (prepared: CompanionCommand) => prepared,
  login,
  preferences = createCompanionPreferences(join(libraryDirectory, "companion.json")),
  spawnCompanion = spawnDetached,
  fetchImpl = fetchLoopback,
  readToken = () => readPairingToken(join(libraryDirectory, "pairing_token")),
  executableExists = fileExists,
  sleep = pause,
  now = () => Date.now(),
  port = captureCompanionPort,
  startupTimeoutMs = 5_000,
  healthPollMs = 100,
  updateStopTimeoutMs = 90_000,
  restartDelays = [1_000, 2_000, 4_000],
  onChange = () => {},
}: {
  libraryDirectory: string;
  disabledReason?: string | null;
  command: (wake: CaptureCompanionWake) => CompanionCommand;
  prepareCommand?: (command: CompanionCommand) => Promise<CompanionCommand>;
  login: { set: (enabled: boolean, command: CompanionCommand) => Promise<void> };
  preferences?: ReturnType<typeof createCompanionPreferences>;
  spawnCompanion?: SpawnCompanion;
  fetchImpl?: CompanionFetch;
  readToken?: () => Promise<string | null>;
  executableExists?: (path: string) => Promise<boolean>;
  sleep?: Sleep;
  now?: () => number;
  port?: number;
  startupTimeoutMs?: number;
  healthPollMs?: number;
  updateStopTimeoutMs?: number;
  restartDelays?: readonly number[];
  onChange?: (state: CaptureCompanionState) => void;
}): CaptureCompanion {
  let saved: CaptureCompanionPreferences = { enabled: false, wake: "wake" };
  let status: CaptureCompanionState["status"] = disabledReason ? "unsupported" : "off";
  let message: string | null = disabledReason;
  let child: OwnedCompanion | undefined;
  let restartGeneration = 0;
  let restartAttempts = 0;
  let updateSuspended = false;
  let closed = false;
  let loginWarning: string | null = null;
  let preferencesReadable = true;
  let hasSavedPreference = false;

  const snapshot = (): CaptureCompanionState => ({
    enabled: saved.enabled,
    wake: saved.wake,
    status,
    message,
  });
  const report = (
    nextStatus: CaptureCompanionState["status"],
    nextMessage: string | null,
  ): CaptureCompanionState => {
    status = nextStatus;
    message = nextMessage;
    const state = snapshot();
    onChange(state);
    return state;
  };

  let queue = Promise.resolve();
  const serial = <T>(operation: () => Promise<T>): Promise<T> => {
    const result = queue.then(operation);
    queue = result.then(
      () => undefined,
      () => undefined,
    );
    return result;
  };

  const cancelRestart = () => {
    restartGeneration += 1;
  };

  const url = (path: string) => `http://127.0.0.1:${port}${path}`;
  const authorization = (token: string | null) =>
    token ? { Authorization: `Bearer ${token}` } : undefined;

  const deadlineExpired = (deadlineAt?: number) => deadlineAt !== undefined && now() >= deadlineAt;
  const deadlineError = () => new Error("the update shutdown deadline was reached");
  const operationTimeout = (timeoutMs: number, deadlineAt?: number) => {
    if (deadlineAt === undefined) return timeoutMs;
    const remaining = deadlineAt - now();
    if (remaining <= 0) throw deadlineError();
    return Math.min(timeoutMs, remaining);
  };
  const throwIfPastDeadline = (deadlineAt?: number) => {
    if (deadlineExpired(deadlineAt)) throw deadlineError();
  };

  async function healthStatus(deadlineAt?: number): Promise<Health> {
    try {
      if (deadlineExpired(deadlineAt)) throw deadlineError();
      const token = await readToken();
      throwIfPastDeadline(deadlineAt);
      const timeoutMs = operationTimeout(800, deadlineAt);
      const response = await fetchImpl(url("/v1/health"), {
        headers: authorization(token),
        signal: AbortSignal.timeout(timeoutMs),
        timeoutMs,
      });
      throwIfPastDeadline(deadlineAt);
      return response.ok ? "ok" : "occupied";
    } catch (error) {
      if (deadlineExpired(deadlineAt)) throw error;
      return "silent";
    }
  }

  async function endpointReachable(deadlineAt?: number) {
    return (await healthStatus(deadlineAt)) !== "silent";
  }

  async function postQuit(deadlineAt?: number) {
    if (deadlineExpired(deadlineAt)) throw deadlineError();
    const token = await readToken();
    throwIfPastDeadline(deadlineAt);
    if (!token) return false;
    try {
      const timeoutMs = operationTimeout(1_000, deadlineAt);
      const response = await fetchImpl(url("/v1/quit"), {
        method: "POST",
        headers: authorization(token),
        signal: AbortSignal.timeout(timeoutMs),
        timeoutMs,
      });
      throwIfPastDeadline(deadlineAt);
      return response.status === 202;
    } catch (error) {
      if (deadlineExpired(deadlineAt)) throw error;
      return false;
    }
  }

  async function waitForSilence(
    timeoutMs: number,
    answering = endpointReachable,
    deadlineAt?: number,
  ) {
    const localDeadline = now() + timeoutMs;
    const effectiveDeadline =
      deadlineAt === undefined ? localDeadline : Math.min(localDeadline, deadlineAt);
    for (;;) {
      if (now() >= effectiveDeadline) return false;
      if (!(await answering(effectiveDeadline))) return true;
      const remaining = effectiveDeadline - now();
      if (remaining <= 0) return false;
      await sleep(Math.min(healthPollMs, remaining));
    }
  }

  function unexpectedExit() {
    if (closed || updateSuspended || !saved.enabled || disabledReason) return;
    restartAttempts += 1;
    const delay = restartDelays[restartAttempts - 1];
    if (delay === undefined) {
      report(
        "error",
        "The capture companion stopped unexpectedly. Turn background capture off and on to start it again.",
      );
      return;
    }
    report("error", "The capture companion stopped unexpectedly. Trying again…");
    const generation = ++restartGeneration;
    void sleep(delay)
      .then(() =>
        serial(async () => {
          if (generation === restartGeneration && !closed && !updateSuspended && saved.enabled)
            await reconcileEnabled();
        }),
      )
      .catch(() => {});
  }

  function watchProcess(process: CompanionProcess, key: string) {
    let resolveExit!: () => void;
    const exit = new Promise<void>((resolve) => {
      resolveExit = resolve;
    });
    const owned: OwnedCompanion = {
      process,
      key,
      confirmed: false,
      intentional: false,
      exited: false,
      error: null,
      exit,
    };
    const finish = (error?: Error) => {
      if (owned.exited) return;
      owned.exited = true;
      owned.error = error ?? null;
      if (owned.stableTimer) clearTimeout(owned.stableTimer);
      resolveExit();
      if (child === owned) child = undefined;
      if (owned.confirmed && !owned.intentional) unexpectedExit();
    };
    process.once("error", (error) => finish(error));
    process.once("exit", () => finish());
    return owned;
  }

  async function waitForExit(owned: OwnedCompanion, timeoutMs: number, deadlineAt?: number) {
    if (owned.exited) return true;
    const boundedMs = operationTimeout(timeoutMs, deadlineAt);
    const exited = await Promise.race([
      owned.exit.then(() => true),
      sleep(boundedMs).then(() => false),
    ]);
    if (deadlineExpired(deadlineAt)) throw deadlineError();
    return exited;
  }

  async function stopProcess({
    gracefulMs,
    externalMs,
    deadlineAt,
  }: {
    gracefulMs: number;
    externalMs: number;
    deadlineAt?: number;
  }) {
    cancelRestart();
    const owned = child;
    if (owned) {
      owned.intentional = true;
      await postQuit(deadlineAt);
      if (!owned.exited && !(await waitForExit(owned, gracefulMs, deadlineAt))) {
        owned.process.kill();
        if (!(await waitForExit(owned, 1_000, deadlineAt)))
          throw new Error("The capture companion did not stop.");
      }
      if (child === owned) child = undefined;
      restartAttempts = 0;
      return;
    }
    if (!(await endpointReachable(deadlineAt))) {
      restartAttempts = 0;
      return;
    }
    await postQuit(deadlineAt);
    if (!(await waitForSilence(externalMs, endpointReachable, deadlineAt)))
      throw new Error("The capture companion did not stop.");
    restartAttempts = 0;
  }

  async function stopExternalBeforeSpawn() {
    if (!(await endpointReachable())) return;
    await postQuit();
    if (await waitForSilence(2_000)) return;
    throw new Error(`Port ${port} is already in use, so the capture companion cannot start.`);
  }

  async function waitForStartup(owned: OwnedCompanion) {
    const deadline = now() + startupTimeoutMs;
    let occupied = false;
    while (now() < deadline) {
      if (owned.exited) return { kind: "exited" as const, occupied };
      const health = await healthStatus();
      if (health === "ok") return { kind: "running" as const, occupied };
      occupied ||= health === "occupied";
      await sleep(healthPollMs);
    }
    return { kind: "timeout" as const, occupied };
  }

  async function spawnAndConfirm(desired: CompanionCommand) {
    if (!(await executableExists(desired.executable))) {
      report("error", "The capture companion is missing from this installation.");
      return false;
    }
    report("starting", null);
    let process: CompanionProcess;
    try {
      process = spawnCompanion(desired);
    } catch (error) {
      report("error", `The capture companion could not start${errorDetail(error)}`);
      return false;
    }
    const key = JSON.stringify(desired);
    const owned = watchProcess(process, key);
    child = owned;
    const outcome = await waitForStartup(owned);
    if (outcome.kind === "running") {
      owned.confirmed = true;
      owned.stableTimer = setTimeout(() => {
        if (child === owned) restartAttempts = 0;
      }, 30_000);
      owned.stableTimer.unref();
      report("running", loginWarning);
      return true;
    }

    if (!owned.exited) {
      owned.intentional = true;
      owned.process.kill();
      await waitForExit(owned, 500);
    }
    if (child === owned) child = undefined;
    const occupied = outcome.occupied || (await endpointReachable());
    if (occupied) {
      report("error", `Port ${port} is already in use, so the capture companion cannot start.`);
    } else if (outcome.kind === "timeout") {
      report("error", "The capture companion did not answer during startup.");
    } else {
      report("error", `The capture companion stopped during startup${errorDetail(owned.error)}`);
    }
    return false;
  }

  async function reconcileEnabled() {
    let desired: CompanionCommand;
    try {
      desired = await prepareCommand(command(saved.wake));
    } catch (error) {
      report("error", `The capture companion could not be prepared${errorDetail(error)}`);
      return;
    }
    loginWarning = null;
    try {
      await login.set(true, desired);
    } catch (error) {
      loginWarning = `Running now, but starting at login could not be saved${errorDetail(error)}`;
    }
    const key = JSON.stringify(desired);
    if (child?.key === key && !child.exited) {
      report(child.confirmed ? "running" : "starting", child.confirmed ? loginWarning : null);
      return;
    }
    try {
      if (child) await stopProcess({ gracefulMs: 1_500, externalMs: 1_500 });
      else await stopExternalBeforeSpawn();
      await spawnAndConfirm(desired);
    } catch (error) {
      report("error", `The capture companion could not be started${errorDetail(error)}`);
    }
  }

  async function reconcileOff() {
    if (status !== "off") report("stopping", null);
    loginWarning = null;
    const problems: string[] = [];
    try {
      await login.set(false, command(saved.wake));
    } catch (error) {
      problems.push(`its login entry could not be removed${errorDetail(error)}`);
    }
    try {
      await stopProcess({ gracefulMs: 1_500, externalMs: 1_500 });
    } catch (error) {
      problems.push(`it did not stop${errorDetail(error)}`);
    }
    if (problems.length > 0)
      report("error", `The capture companion is off, but ${problems.join(" and ")}.`);
    else report("off", null);
  }

  const ready = serial(async () => {
    try {
      const stored = await preferences.read();
      hasSavedPreference = stored.enabled !== undefined || stored.wake !== undefined;
      saved = {
        enabled: stored.enabled === true,
        wake: stored.wake === "defer" ? "defer" : "wake",
      };
    } catch {
      preferencesReadable = false;
      if (!disabledReason)
        report(
          "error",
          "Background capture settings could not be read. The companion settings file may be corrupted or unreadable.",
        );
    }
  });

  async function reconcile() {
    if (disabledReason) {
      report("unsupported", disabledReason);
      return;
    }
    // With no trustworthy preference, touching the process or login entry could undo the user's choice.
    if (!preferencesReadable) return;
    if (saved.enabled) await reconcileEnabled();
    else if (hasSavedPreference) await reconcileOff();
    else report("off", null);
  }

  return {
    state: async () => {
      await ready;
      return snapshot();
    },
    start: () =>
      serial(async () => {
        await reconcile();
      }),
    set: (change) =>
      serial(async () => {
        if (disabledReason) throw new Error(disabledReason);
        if (updateSuspended)
          throw new Error("Background capture cannot change while an update is installing.");
        const next: CaptureCompanionPreferences = {
          enabled: change.enabled ?? saved.enabled,
          wake: change.wake ?? saved.wake,
        };
        if (next.enabled === saved.enabled && next.wake === saved.wake) return snapshot();
        await preferences.write(next);
        preferencesReadable = true;
        hasSavedPreference = true;
        saved = next;
        restartAttempts = 0;
        if (saved.enabled) await reconcileEnabled();
        else await reconcileOff();
        return snapshot();
      }),
    close: () =>
      serial(async () => {
        closed = true;
        cancelRestart();
      }),
    suspendForUpdate: () =>
      serial(async () => {
        updateSuspended = true;
        cancelRestart();
        if (saved.enabled) report("stopping", "Stopping the capture companion before the update.");
        const deadline = now() + updateStopTimeoutMs;
        let delay = 100;
        let lastError: unknown;
        for (;;) {
          if (now() >= deadline) break;
          try {
            await stopProcess({ gracefulMs: 1_000, externalMs: 1_000, deadlineAt: deadline });
            return;
          } catch (error) {
            lastError = error;
          }
          const remaining = deadline - now();
          if (remaining <= 0) break;
          await sleep(Math.min(delay, remaining));
          delay = Math.min(delay * 2, 2_000);
        }
        updateSuspended = false;
        const failure = `The capture companion did not stop before the update${errorDetail(lastError)}`;
        report("error", failure);
        throw new Error(failure);
      }),
    resumeAfterUpdate: () =>
      serial(async () => {
        updateSuspended = false;
        if (disabledReason) return snapshot();
        if (saved.enabled) await reconcileEnabled();
        else await reconcileOff();
        return snapshot();
      }),
  };
}
