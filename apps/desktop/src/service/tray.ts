import { log } from "@inkling/rpc-electron/log";
import { type ChildProcess, spawn } from "node:child_process";

const maxStarts = 3;

/**
 * The tray icon of a service that outlives the app: a small native helper, run while
 * `set(true)` holds. Closing its input ends it, so it also goes if the service dies.
 */
export function createTray({
  executable,
  args,
  env,
  onQuit,
}: {
  executable: string | undefined;
  args: string[];
  env: NodeJS.ProcessEnv;
  /** The user chose Quit in its menu. */
  onQuit: () => void;
}) {
  let child: ChildProcess | undefined;
  let starts = 0;

  const start = () => {
    if (!executable || child) return;
    starts += 1;
    const next = spawn(executable, args, {
      env,
      stdio: ["pipe", "ignore", "ignore"],
      windowsHide: true,
    });
    child = next;
    next.stdin?.on("error", () => {});
    next.on("error", (cause) => log("warn", "the tray helper could not start", {}, cause));
    next.once("close", (code) => {
      // `set(false)` let go of it first, so this is its own doing.
      if (child !== next) return;
      child = undefined;
      // It exits cleanly only when the user chose Quit.
      if (code === 0) return onQuit();
      log("warn", "the tray helper stopped", { code: code ?? undefined });
      if (starts < maxStarts) start();
    });
  };

  return {
    set(shown: boolean) {
      if (shown) return start();
      child?.stdin?.end();
      child = undefined;
      starts = 0;
    },
  };
}
