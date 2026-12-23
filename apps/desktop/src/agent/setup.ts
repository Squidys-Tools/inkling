import type { AgentSetup } from "@inkling/contracts/desktop";
import { join } from "node:path";

/**
 * How an AI app starts `inkling mcp` for this copy of inkling, and how a terminal starts the
 * command. The bundle is run directly, as Node, so nothing of the app itself starts.
 */
export function agentSetup({
  platform,
  execPath,
  appImage,
  bundleDirectory,
  resourcesPath,
  libraryDirectory,
  namedLibrary,
}: {
  platform: NodeJS.Platform;
  execPath: string;
  appImage: string | undefined;
  bundleDirectory: string;
  resourcesPath: string;
  libraryDirectory: string;
  /** The library is not the one the command would find on its own. */
  namedLibrary: boolean;
}): AgentSetup {
  const library = namedLibrary ? ["--library-directory", libraryDirectory] : [];
  // An AppImage's files are only there while it runs, so it is the command itself.
  const server: Pick<AgentSetup, "command" | "args" | "env"> = appImage
    ? { command: appImage, args: ["mcp", ...library], env: {} }
    : {
        command: execPath,
        args: [join(bundleDirectory, "agent.mjs"), "mcp", ...library],
        env: { ELECTRON_RUN_AS_NODE: "1" },
      };
  const terminal =
    platform === "win32" ? join(resourcesPath, "bin", "inkling.cmd") : (appImage ?? execPath);
  return { ...server, terminal };
}
