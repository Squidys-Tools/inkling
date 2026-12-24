import type { AgentSetup } from "@inkling/contracts/desktop";
import { join } from "node:path";

/**
 * How an AI app starts `inkling mcp` for this copy of inkling. The bundle is run directly, as
 * Node, so nothing of the app itself starts.
 */
export function agentSetup({
  execPath,
  appImage,
  bundleDirectory,
  libraryDirectory,
}: {
  execPath: string;
  appImage: string | undefined;
  bundleDirectory: string;
  libraryDirectory: string;
}): AgentSetup {
  // Always named: an AI app may not pass on what the command would find the library with.
  const library = ["--library-directory", libraryDirectory];
  // An AppImage's files are only there while it runs, so it is the command itself.
  return appImage
    ? { command: appImage, args: ["mcp", ...library], env: {} }
    : {
        command: execPath,
        args: [join(bundleDirectory, "agent.mjs"), "mcp", ...library],
        env: { ELECTRON_RUN_AS_NODE: "1" },
      };
}
