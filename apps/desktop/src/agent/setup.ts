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
  namedLibrary,
}: {
  execPath: string;
  appImage: string | undefined;
  bundleDirectory: string;
  libraryDirectory: string;
  /** The library is not the one the command would find on its own. */
  namedLibrary: boolean;
}): AgentSetup {
  const library = namedLibrary ? ["--library-directory", libraryDirectory] : [];
  // An AppImage's files are only there while it runs, so it is the command itself.
  return appImage
    ? { command: appImage, args: ["mcp", ...library], env: {} }
    : {
        command: execPath,
        args: [join(bundleDirectory, "agent.mjs"), "mcp", ...library],
        env: { ELECTRON_RUN_AS_NODE: "1" },
      };
}
