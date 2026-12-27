import { join } from "node:path";

/** The Rust program behind `inkling search`, `add`, `mcp` and the rest. */
export const agentProgram = (resourcesDirectory: string) =>
  join(
    resourcesDirectory,
    "library-service",
    process.platform === "win32" ? "inkling-command.exe" : "inkling-command",
  );
