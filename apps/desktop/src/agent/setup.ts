import type { AgentSetup } from "@inkling/contracts/desktop";
import { agentProgram } from "./program.ts";

/** How an AI app starts `inkling mcp` for this copy of inkling, without starting the app. */
export function agentSetup({
  resourcesDirectory,
  appImage,
  libraryDirectory,
}: {
  resourcesDirectory: string;
  appImage: string | undefined;
  libraryDirectory: string;
}): AgentSetup {
  return {
    // An AppImage's files are only there while it runs, so it is the command itself.
    command: appImage ?? agentProgram(resourcesDirectory),
    // Always named: an AI app may not pass on what the command would find the library with.
    args: ["mcp", "--library-directory", libraryDirectory],
    env: {},
  };
}
