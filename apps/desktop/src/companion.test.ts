import { expect, test } from "bun:test";
import { EventEmitter, once } from "node:events";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  companionCommand,
  companionDisabledReason,
  createCaptureCompanion,
  type CompanionCommand,
} from "./companion.ts";

class FakeCompanionProcess extends EventEmitter {
  readonly pid = 4321;
  killed = false;
  exited = false;
  kill() {
    this.killed = true;
    this.finish();
    return true;
  }
  finish(code = 0) {
    if (this.exited) return;
    this.exited = true;
    this.emit("exit", code, null);
  }
}

type FetchCall = { url: string; method: string; authorization?: string };

async function waitForStatus(events: EventEmitter, status: string) {
  for (;;) {
    const [state] = (await once(events, "state")) as [{ status: string }];
    if (state.status === status) return;
  }
}

async function fixture({
  existingExecutable = true,
  token = "a".repeat(64),
  restartDelays = [1],
  preferencesText,
  updateStopTimeoutMs,
}: {
  existingExecutable?: boolean;
  token?: string;
  restartDelays?: readonly number[];
  preferencesText?: string;
  updateStopTimeoutMs?: number;
} = {}) {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-test-"));
  if (preferencesText !== undefined) await writeFile(join(root, "companion.json"), preferencesText);
  const companionExecutable = join(root, "inkling-companion.exe");
  const inklingExecutable = join(root, "inkling.exe");
  if (existingExecutable) await writeFile(companionExecutable, "binary");
  if (token) await writeFile(join(root, "pairing_token"), token);
  const processes: FakeCompanionProcess[] = [];
  const loginCalls: { enabled: boolean; command: CompanionCommand }[] = [];
  const fetchCalls: FetchCall[] = [];
  const stateEvents = new EventEmitter();
  const sleeps: number[] = [];
  const port = { foreign: false };
  let time = 0;

  const companion = createCaptureCompanion({
    libraryDirectory: root,
    command: (wake) =>
      companionCommand({ companionExecutable, libraryDirectory: root, inklingExecutable, wake }),
    login: {
      set: async (enabled, command) => {
        loginCalls.push({ enabled, command });
      },
    },
    spawnCompanion: () => {
      const process = new FakeCompanionProcess();
      processes.push(process);
      return process;
    },
    fetchImpl: async (url, init) => {
      fetchCalls.push({
        url,
        method: init.method ?? "GET",
        authorization: init.headers?.Authorization,
      });
      if (port.foreign) return { ok: false, status: 401 };
      const current = processes.findLast((process) => !process.exited);
      if (!current) throw new Error("connection refused");
      if (url.endsWith("/v1/quit")) {
        current.finish();
        return { ok: true, status: 202 };
      }
      return { ok: true, status: 200 };
    },
    executableExists: async () => existingExecutable,
    sleep: async (ms) => {
      sleeps.push(ms);
      time += ms;
    },
    now: () => time,
    startupTimeoutMs: 20,
    healthPollMs: 1,
    updateStopTimeoutMs,
    restartDelays,
    onChange: (state) => stateEvents.emit("state", state),
  });

  return {
    root,
    companion,
    companionExecutable,
    inklingExecutable,
    processes,
    stateEvents,
    loginCalls,
    fetchCalls,
    sleeps,
    port,
    token,
    cleanup: () => rm(root, { recursive: true, force: true }),
  };
}

test("build support is explicit: dev and portable builds do not register login entries", () => {
  expect(
    companionDisabledReason({
      isPackaged: false,
      portable: false,
      platform: "win32",
    }),
  ).toContain("installed release");
  expect(
    companionDisabledReason({
      isPackaged: true,
      portable: true,
      platform: "win32",
    }),
  ).toContain("portable");
  expect(
    companionDisabledReason({ isPackaged: true, portable: false, platform: "linux" }),
  ).toBeNull();
  expect(
    companionDisabledReason({ isPackaged: true, portable: false, platform: "freebsd" }),
  ).toContain("not supported");
});

test("malformed preferences are reported unreadable instead of silently looking off", async () => {
  const f = await fixture({ preferencesText: "{not json" });
  try {
    await f.companion.start();

    const state = await f.companion.state();
    expect(state.status).toBe("error");
    expect(state.message).toContain("could not be read");
    expect(f.processes).toHaveLength(0);
    expect(f.loginCalls).toHaveLength(0);

    const recovered = await f.companion.set({ enabled: true });
    expect(recovered.status).toBe("running");
    expect(f.loginCalls.at(-1)?.enabled).toBe(true);
  } finally {
    await f.cleanup();
  }
});

test("turning background capture on writes its login entry and starts the companion with the library", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    const state = await f.companion.set({ enabled: true });

    expect(state).toMatchObject({ enabled: true, wake: "wake", status: "running" });
    expect(f.loginCalls.at(-1)?.enabled).toBe(true);
    expect(f.processes).toHaveLength(1);
    expect(f.loginCalls.at(-1)?.command.arguments).toEqual([
      "--library-directory",
      f.root,
      "--inkling-executable",
      f.inklingExecutable,
    ]);
    expect(await readFile(join(f.root, "companion.json"), "utf8")).toContain('"enabled":true');
  } finally {
    await f.cleanup();
  }
});

test("turning it off asks the companion to quit with the pairing token and removes login", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    const before = f.fetchCalls.length;
    const state = await f.companion.set({ enabled: false });

    expect(state.status).toBe("off");
    expect(f.loginCalls.at(-1)?.enabled).toBe(false);
    const quit = f.fetchCalls.slice(before).find((call) => call.url.endsWith("/v1/quit"));
    expect(quit).toMatchObject({
      method: "POST",
      authorization: `Bearer ${f.token}`,
    });
    expect(f.processes[0].exited).toBe(true);
    expect(f.processes[0].killed).toBe(false);
  } finally {
    await f.cleanup();
  }
});

test("closing the app leaves an enabled companion running", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    const calls = f.fetchCalls.length;
    await f.companion.close();

    expect(f.processes[0].exited).toBe(false);
    expect(f.processes[0].killed).toBe(false);
    expect(f.fetchCalls.slice(calls).some((call) => call.url.endsWith("/v1/quit"))).toBe(false);
  } finally {
    await f.cleanup();
  }
});

test("changing wake to defer restarts the companion with --no-wake", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    const state = await f.companion.set({ wake: "defer" });

    expect(state).toMatchObject({ wake: "defer", status: "running" });
    expect(f.processes).toHaveLength(2);
    expect(f.processes[0].exited).toBe(true);
    expect(f.loginCalls.at(-1)?.command.arguments).toContain("--no-wake");
  } finally {
    await f.cleanup();
  }
});

test("a missing companion binary is a concise settings error, not an app crash", async () => {
  const f = await fixture({ existingExecutable: false });
  try {
    await f.companion.start();
    const state = await f.companion.set({ enabled: true });

    expect(state.status).toBe("error");
    expect(state.message).toContain("missing");
    expect(f.processes).toHaveLength(0);
  } finally {
    await f.cleanup();
  }
});

test("a confirmed unexpected exit is reported and restarted without crashing the app", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    f.processes[0].finish(1);
    expect((await f.companion.state()).status).toBe("error");

    const running = waitForStatus(f.stateEvents, "running");
    expect(f.processes).toHaveLength(1);
    await running;
    expect(f.processes.length).toBeGreaterThan(1);
    expect((await f.companion.state()).status).toBe("running");
  } finally {
    await f.cleanup();
  }
});

test("repeated unstable exits use the next restart delay instead of resetting at health", async () => {
  const f = await fixture({ restartDelays: [997, 1_993] });
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    f.processes[0].finish(1);
    await waitForStatus(f.stateEvents, "running");
    expect(f.processes).toHaveLength(2);
    expect(f.sleeps.filter((ms) => ms === 997)).toHaveLength(1);

    f.processes[1].finish(1);
    await waitForStatus(f.stateEvents, "running");
    expect(f.processes).toHaveLength(3);
    expect(f.sleeps.filter((ms) => ms === 997)).toHaveLength(1);
    expect(f.sleeps.filter((ms) => ms === 1_993)).toHaveLength(1);
  } finally {
    await f.cleanup();
  }
});

test("update preparation quits the companion and a failed install handoff restores it", async () => {
  const f = await fixture();
  try {
    await f.companion.start();
    await f.companion.set({ enabled: true });
    const before = f.fetchCalls.length;
    await f.companion.suspendForUpdate();

    const quit = f.fetchCalls.slice(before).find((call) => call.url.endsWith("/v1/quit"));
    expect(quit?.authorization).toBe(`Bearer ${f.token}`);
    expect(f.processes[0].exited).toBe(true);
    expect((await f.companion.state()).status).toBe("stopping");
    await expect(f.companion.set({ wake: "defer" })).rejects.toThrow("update is installing");
    expect(f.processes).toHaveLength(1);

    const restored = await f.companion.resumeAfterUpdate();
    expect(restored.status).toBe("running");
    expect(f.processes).toHaveLength(2);
  } finally {
    await f.cleanup();
  }
});

test("an occupied port stays alive for update shutdown even when it does not authenticate", async () => {
  const f = await fixture({ updateStopTimeoutMs: 50 });
  try {
    f.port.foreign = true;
    await f.companion.start();
    await expect(f.companion.suspendForUpdate()).rejects.toThrow("did not stop");
    expect(f.fetchCalls.some((call) => call.url.endsWith("/v1/quit"))).toBe(true);
  } finally {
    await f.cleanup();
  }
});

test("rate-limited health still means the companion is alive during update shutdown", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-rate-limit-test-"));
  const token = "c".repeat(64);
  await writeFile(join(root, "pairing_token"), token);
  const fetchCalls: FetchCall[] = [];
  let time = 0;
  let health = 0;
  try {
    const companion = createCaptureCompanion({
      libraryDirectory: root,
      command: (wake) =>
        companionCommand({
          companionExecutable: join(root, "companion"),
          libraryDirectory: root,
          inklingExecutable: join(root, "inkling"),
          wake,
        }),
      login: { set: async () => {} },
      spawnCompanion: () => {
        throw new Error("this test models an externally started companion");
      },
      fetchImpl: async (url, init) => {
        fetchCalls.push({
          url,
          method: init.method ?? "GET",
          authorization: init.headers?.Authorization,
        });
        if (url.endsWith("/v1/quit")) return { ok: true, status: 202 };
        health += 1;
        return health <= 60 ? { ok: true, status: 200 } : { ok: false, status: 429 };
      },
      executableExists: async () => true,
      sleep: async (ms) => {
        time += ms;
      },
      now: () => time,
      healthPollMs: 25,
      updateStopTimeoutMs: 5_000,
    });

    await companion.start();
    await expect(companion.suspendForUpdate()).rejects.toThrow("did not stop");
    const quits = fetchCalls.filter((call) => call.url.endsWith("/v1/quit"));
    expect(quits.length).toBeGreaterThan(0);
    expect(quits.every((call) => call.authorization === `Bearer ${token}`)).toBe(true);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("the update shutdown deadline includes slow quit, health and process waits", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-deadline-test-"));
  await writeFile(join(root, "pairing_token"), "d".repeat(64));
  let time = 0;
  try {
    const companion = createCaptureCompanion({
      libraryDirectory: root,
      command: (wake) =>
        companionCommand({
          companionExecutable: join(root, "companion"),
          libraryDirectory: root,
          inklingExecutable: join(root, "inkling"),
          wake,
        }),
      login: { set: async () => {} },
      spawnCompanion: () => {
        throw new Error("this test models an externally started companion");
      },
      fetchImpl: async (url, init) => {
        time += Math.min(10, init.timeoutMs ?? 10);
        return { ok: true, status: url.endsWith("/v1/quit") ? 202 : 200 };
      },
      executableExists: async () => true,
      sleep: async (ms) => {
        time += ms;
      },
      now: () => time,
      healthPollMs: 100,
      updateStopTimeoutMs: 9_000,
    });

    await companion.start();
    const started = time;
    await expect(companion.suspendForUpdate()).rejects.toThrow("did not stop");
    expect(time - started).toBeLessThanOrEqual(9_000);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("update preparation retries a still-answering companion with exponential backoff capped at 90 seconds", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-test-"));
  const token = "b".repeat(64);
  await writeFile(join(root, "pairing_token"), token);
  const fetchCalls: FetchCall[] = [];
  const sleeps: number[] = [];
  let time = 0;
  try {
    const companion = createCaptureCompanion({
      libraryDirectory: root,
      command: (wake) =>
        companionCommand({
          companionExecutable: join(root, "companion"),
          libraryDirectory: root,
          inklingExecutable: join(root, "inkling"),
          wake,
        }),
      login: { set: async () => {} },
      spawnCompanion: () => new FakeCompanionProcess(),
      fetchImpl: async (url, init) => {
        fetchCalls.push({
          url,
          method: init.method ?? "GET",
          authorization: init.headers?.Authorization,
        });
        return { ok: true, status: url.endsWith("/v1/quit") ? 202 : 200 };
      },
      executableExists: async () => true,
      sleep: async (ms) => {
        sleeps.push(ms);
        time += ms;
      },
      now: () => time,
      healthPollMs: 500,
    });

    await companion.start();
    await expect(companion.suspendForUpdate()).rejects.toThrow("did not stop");
    expect(time).toBeGreaterThanOrEqual(90_000);
    const backoff = sleeps.filter((ms) => ms !== 500);
    expect(backoff.slice(0, 7)).toEqual([100, 200, 400, 800, 1_600, 2_000, 2_000]);
    const quits = fetchCalls.filter((call) => call.url.endsWith("/v1/quit"));
    expect(quits.length).toBeGreaterThan(1);
    expect(quits.every((call) => call.authorization === `Bearer ${token}`)).toBe(true);
    expect((await companion.state()).status).toBe("error");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}, 10_000);
