import { log } from "@inkling/rpc-electron/log";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { constants, setPriority } from "node:os";
import { dirname, join } from "node:path";

type Start = (
  program: string,
  args: string[],
  detached: boolean,
) => { started: Promise<void>; exited: Promise<number | null> };

const start: Start = (program, args, detached) => {
  const child = spawn(program, args, { stdio: "ignore", windowsHide: true, detached });
  const started = new Promise<void>((resolve, reject) => {
    child.once("spawn", resolve);
    child.once("error", reject);
  });
  const exited = new Promise<number | null>((resolve) => {
    child.once("exit", resolve);
    child.once("error", () => resolve(null));
  });
  if (detached) child.unref();
  // Unpacking takes every core for a few seconds; the user is still working in inkling.
  else if (child.pid !== undefined)
    try {
      setPriority(child.pid, constants.priority.PRIORITY_BELOW_NORMAL);
    } catch {
      // It already ended.
    }
  return { started, exited };
};

/**
 * Installs a downloaded Windows update without running its installer first. `prepare` has
 * `inkling-install.exe` (apps/installer) unpack the changed files beside the running app, so that
 * `handOver` leaves it only a few renames once inkling has closed. Both are optional steps: when
 * either cannot run, `handOver` answers false and the installer itself does all of the work.
 */
export function createWindowsSwap({
  resourcesPath,
  run = start,
}: {
  resourcesPath: string;
  run?: Start;
}) {
  const root = dirname(resourcesPath);
  let prepared: { file: string; ready: Promise<boolean> } | undefined;
  const failed = (error: unknown) => {
    log("warn", "the update helper could not start", {}, error);
    return false;
  };
  return {
    prepare: (file: string) => {
      const helper = join(resourcesPath, "bin", "inkling-install.exe");
      if (!existsSync(helper)) return;
      const { started, exited } = run(helper, ["prepare", "--from", file, "--to", root], false);
      const ready = started.then(async () => {
        const code = await exited;
        log(code === 0 ? "info" : "warn", "the update was prepared", { code: code ?? "none" });
        return code === 0;
      }, failed);
      prepared = { file, ready };
    },
    /** Settles once `prepare` is done with this file, whether or not it worked. */
    ready: async (file: string) => {
      if (prepared?.file === file) await prepared.ready;
    },
    /** True once a process that outlives inkling has taken over; inkling must then close. */
    handOver: async (file: string, mode: "restart" | "quit") => {
      if (prepared?.file !== file || !(await prepared.ready)) return false;
      // The copy that `prepare` left outside the files it replaces.
      const helper = join(root, ".update", "inkling-install.exe");
      if (!existsSync(helper)) return false;
      const args = ["switch", "--from", file, "--to", root];
      if (mode === "restart") args.push("--start");
      return run(helper, args, true).started.then(() => true, failed);
    },
  };
}
