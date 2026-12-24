// Delete the worktree's `.dev/` after stopping the verification processes its runs recorded.
// Refuses if any other process still references `.dev`. Each run's build and Electron logs are
// copied into its evidence folder first. Evidence lives under `.artifacts/` and survives cleanup.

import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  lstatSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmdirSync,
  rmSync,
} from "node:fs";
import { dirname, join, resolve, sep } from "node:path";

const win = process.platform === "win32";
/** For every child process: Windows opens a console window, which takes focus, for one without. */
export const hidden = { windowsHide: true } as const;
export const fold = (value: string) => (win ? value.toLowerCase().replaceAll("/", "\\") : value);

export const root = resolve(realpathSync(import.meta.dir), "../../../..");
export const devDir = join(root, ".dev");

const withinRoot = (path: string) => {
  const target = fold(path);
  const base = fold(root);
  return target === base || target.startsWith(base + sep);
};

// Every guard below exists because this script deletes a directory tree.
export const assertWorktree = () => {
  if (!existsSync(join(root, ".git")) || !existsSync(join(root, "t3.json")))
    throw new Error(`refusing: ${root} is not an inkling worktree root`);
  if (!withinRoot(realpathSync(process.cwd())))
    throw new Error(`refusing: cwd ${process.cwd()} is outside the worktree ${root}`);
  if (existsSync(devDir)) {
    const info = lstatSync(devDir);
    if (info.isSymbolicLink() || !info.isDirectory())
      throw new Error(`refusing: ${devDir} is not a plain directory`);
  }
};

export type Process = { pid: number; name: string; command: string };
export type RunState = {
  runId: string;
  library: string;
  evidenceDir: string;
  seeded: boolean;
  startedAt: string;
  launcherPid?: number;
  electronPid?: number;
  /** The receiver port that answered last, so a command need not look for it. */
  port?: number;
  /** Set by `launch --show`: a real window on the screen, for a person to watch. */
  shown?: boolean;
  /** The `launch` still setting this run up, until its app has started. */
  launchingPid?: number;
  /** That `launch` builds the app too, which the runs beside it wait for. */
  building?: boolean;
  // Set by `launch --installer`: the setup window is the "electron" pid, and the
  // test-identity app installs here until cleanup uninstalls it.
  installDir?: string;
  // Set by `launch --screenshots`: the watched folder, preconfigured because the
  // folder picker needs an offscreen run.
  screenshotDir?: string;
};

// The test-identity installer's fixed NSIS guid, so cleanup can confirm its registry keys are gone.
export const SETUP_VERIFY_GUID = "bbf65adc-c826-4291-bfd0-9e266345089d";
const uninstallKey = `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${SETUP_VERIFY_GUID}`;
const locationKey = `HKCU\\Software\\${SETUP_VERIFY_GUID}`;
// Its package name: NSIS copies each installer it runs into `%LOCALAPPDATA%\<name>-updater`.
export const SETUP_VERIFY_NAME = "inkling-setup-verify";

export const listProcesses = (): Process[] => {
  if (win) {
    const run = spawnSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Get-CimInstance Win32_Process | Select-Object ProcessId,Name,CommandLine | ConvertTo-Json -Compress",
      ],
      { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, ...hidden },
    );
    if (run.status !== 0) throw new Error(`process listing failed: ${run.stderr}`);
    type CimProcess = {
      ProcessId: number;
      Name: string | null;
      CommandLine: string | null;
    };
    // ConvertTo-Json prints a lone object, not an array, when only one process matches.
    return ([] as CimProcess[]).concat(JSON.parse(run.stdout)).map((p) => ({
      pid: p.ProcessId,
      name: p.Name ?? "",
      command: p.CommandLine ?? "",
    }));
  }
  const run = spawnSync("ps", ["-axo", "pid=,command="], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`process listing failed: ${run.stderr}`);
  return run.stdout
    .split("\n")
    .flatMap((line) => {
      const m = line.match(/^\s*(\d+)\s+(.*)$/);
      return m ? [m] : [];
    })
    .map((m) => ({ pid: Number(m[1]), name: "", command: m[2] }));
};

// `.dev-library` (dev:app's scratch library) starts with the same text, so the match must end at a path boundary.
export const mentions = (process_: Process, directory = devDir) => {
  const command = fold(process_.command);
  const dir = fold(directory);
  for (let at = command.indexOf(dir); at !== -1; at = command.indexOf(dir, at + 1)) {
    const next = command[at + dir.length];
    if (next === undefined || !/[\w.-]/.test(next)) return true;
  }
  return false;
};

export const runStates = (): RunState[] => {
  const parent = join(devDir, "verify-inkling");
  if (!existsSync(parent)) return [];
  return readdirSync(parent, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap((entry) => {
      try {
        return [JSON.parse(readFileSync(join(parent, entry.name, "run.json"), "utf8"))];
      } catch {
        return [];
      }
    });
};

/** Several runs can be live in one worktree; INKLING_RUN says which one a command is for. */
export const pickRun = <Run extends { runId: string }>(runs: Run[], wanted?: string) => {
  const ids = runs.map((run) => run.runId).join(", ");
  if (runs.length === 0) throw new Error("no run found under .dev; start one with `launch`");
  if (!wanted && runs.length > 1)
    throw new Error(`${runs.length} runs are here; set INKLING_RUN to yours, one of ${ids}`);
  const run = wanted ? runs.find(({ runId }) => runId === wanted) : runs[0];
  if (!run) throw new Error(`no run ${wanted}; there is ${ids}`);
  return run;
};

/** Everything a run writes, apart from its evidence. */
export const runDirectory = (run: RunState) => dirname(run.library);

export const isAlive = (pid: number | undefined) => {
  if (pid === undefined) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    // Alive, but another user's.
    return (error as { code?: string }).code === "EPERM";
  }
};

// Recorded pids that are still alive AND still carry the run's path: a recycled pid never matches.
const liveOwned = (runs: RunState[]) => {
  const pids = runs.map((run) => ({ run, pids: [run.launcherPid, run.electronPid] }));
  if (!pids.some(({ pids }) => pids.some(isAlive))) return [];
  const table = listProcesses();
  return pids.flatMap(({ run, pids }) =>
    table.filter((p) => pids.includes(p.pid) && mentions(p, runDirectory(run))),
  );
};
export const runIsLive = (run: RunState) =>
  isAlive(run.launchingPid) || liveOwned([run]).length > 0;

// Detection only, never a kill list: anything else naming the directory blocks its removal.
const strays = (directory: string) =>
  listProcesses().filter((p) => p.pid !== process.pid && mentions(p, directory));

const kill = (pid: number, force: boolean) => {
  if (win) spawnSync("taskkill", ["/PID", String(pid), "/T", ...(force ? ["/F"] : [])], hidden);
  else
    try {
      process.kill(pid, force ? "SIGKILL" : "SIGTERM");
    } catch {}
};

export const stopOwned = async (runs = runStates()) => {
  for (const force of [false, true]) {
    for (const p of liveOwned(runs)) kill(p.pid, force);
    const deadline = Date.now() + (force ? 10_000 : 4_000);
    while (Date.now() < deadline && liveOwned(runs).length > 0) await Bun.sleep(250);
    if (liveOwned(runs).length === 0) return;
  }
};

// The logs are the only record of a failed launch, so they are copied into the run's evidence folder first.
const keepLogs = (runs: RunState[]) => {
  for (const run of runs) {
    if (!existsSync(run.evidenceDir)) continue;
    for (const name of ["build.log", "electron.log", "progress.log"]) {
      const source = join(dirname(run.library), name);
      if (existsSync(source)) copyFileSync(source, join(run.evidenceDir, name));
    }
  }
};

// `_?=` runs the uninstaller in place and synchronously; without it NSIS copies
// itself to %TEMP% and returns at once.
// A failed install (`launch --installer --fail`) removes its own keys in build/installer.nsh,
// so a key that survives here is a regression, not something to delete.
const uninstallTestApp = (runs: RunState[]) => {
  if (!win) return;
  const registered = () =>
    [uninstallKey, locationKey].some(
      (key) => spawnSync("reg", ["query", key], { stdio: "ignore", ...hidden }).status === 0,
    );
  for (const run of runs) {
    if (!run.installDir) continue;
    const uninstaller = join(run.installDir, "Uninstall inkling.exe");
    if (!existsSync(uninstaller)) continue;
    spawnSync(uninstaller, ["/S", `_?=${run.installDir}`], {
      stdio: "ignore",
      timeout: 120_000,
      ...hidden,
    });
  }
  const localAppData = process.env.LOCALAPPDATA;
  if (localAppData && runs.some((run) => run.installDir))
    rmSync(join(localAppData, `${SETUP_VERIFY_NAME}-updater`), { recursive: true, force: true });
  if (registered())
    throw new Error(
      `the test install is still registered (${uninstallKey} or ${locationKey}); its uninstaller did not finish`,
    );
};

// Every guard above, then: stop what the runs recorded, keep their logs, delete the directory.
const remove = async (directory: string, runs: RunState[]) => {
  await stopOwned(runs);
  uninstallTestApp(runs);
  // The app's children and its library service close the library and leave by themselves after it.
  const leaving = Date.now() + 15_000;
  while (strays(directory).length > 0 && Date.now() < leaving) await Bun.sleep(250);
  const blocking = strays(directory);
  if (blocking.length > 0) {
    const list = blocking.map((p) => `${p.pid} (${p.name || p.command.slice(0, 60)})`).join(", ");
    throw new Error(
      `refusing to delete ${directory}: ${blocking.length} process(es) still reference it: ${list}. ` +
        "They were not recorded by a verification run, so close them yourself, then rerun.",
    );
  }
  keepLogs(runs);
  rmSync(directory, { recursive: true, force: true });
  if (existsSync(directory)) throw new Error(`still there after removal: ${directory}`);
  return { removed: true, note: `removed ${directory}` };
};

/** Stops and removes one run, and leaves the worktree's other runs alone. */
export const cleanRun = async (run: RunState) => {
  assertWorktree();
  const directory = runDirectory(run);
  const done = await remove(directory, [run]);
  // Only when empty: another run may have started meanwhile.
  try {
    rmdirSync(dirname(directory));
    rmdirSync(devDir);
  } catch {}
  return done;
};

// Shared by `cleanup --all` and the worktree's settle action.
export const cleanDev = async () => {
  assertWorktree();
  if (!existsSync(devDir)) return { removed: false, note: "no .dev directory; nothing to clean" };
  return remove(devDir, runStates());
};

// The old settle action ran this file with --settle. Fail loudly so that action cannot look like a success.
if (import.meta.main) {
  console.error(
    "clean-dev.ts has no settle command; the worktree action is `bun tools/repo/clean-worktree.ts` (Clean up worktree).",
  );
  process.exit(1);
}
