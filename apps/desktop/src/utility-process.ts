import { supervise } from "@inkling/rpc-electron/supervise";
import { type MessagePortMain, utilityProcess } from "electron";

/** Supervises an Electron utility process: see `supervise` for the restart policy. */
export function superviseUtilityProcess({
  entry,
  args,
  env = process.env,
  serviceName,
  onRestart,
  onGiveUp,
}: {
  entry: string;
  args: string[];
  env?: NodeJS.ProcessEnv;
  serviceName: string;
  onRestart: () => void;
  onGiveUp: (code: number) => void;
}) {
  return supervise<MessagePortMain>({
    spawn: () => utilityProcess.fork(entry, args, { serviceName, env, stdio: "inherit" }),
    onRestart,
    onGiveUp,
  });
}
