import { log } from "@inkling/rpc-electron/log";
import { supervise } from "@inkling/rpc-electron/supervise";
import { type MessagePortMain, utilityProcess } from "electron";
import { logEnvironment, logProcess } from "./app-log.ts";

/** Supervises an Electron utility process and logs it: see `supervise` for the restart policy. */
export function superviseUtilityProcess({
  entry,
  args,
  env = process.env,
  name,
  onRestart,
  onGiveUp,
}: {
  entry: string;
  args: string[];
  env?: NodeJS.ProcessEnv;
  name: "library" | "worker";
  onRestart: () => void;
  onGiveUp: (code: number) => void;
}) {
  return supervise<MessagePortMain>({
    spawn: () => {
      const child = utilityProcess.fork(entry, args, {
        serviceName: `inkling ${name}`,
        env: { ...env, ...logEnvironment() },
        // Not inherited: a terminal that started the app would wait on these processes too.
        stdio: ["ignore", "pipe", "pipe"],
      });
      logProcess(child, name);
      return child;
    },
    onRestart,
    onGiveUp: (code) => {
      log("error", `${name} process keeps stopping and was given up`, { code });
      onGiveUp(code);
    },
  });
}
