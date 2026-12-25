import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { agentProgram } from "./program.ts";

// Hands `inkling search` and the other library commands to the Rust program that answers them,
// for `resources/bin/inkling.cmd` and for an AI app that was set up to run this file.
const bundleDirectory = dirname(fileURLToPath(import.meta.url));
const { status, error } = spawnSync(
  agentProgram(
    bundleDirectory.includes("app.asar")
      ? process.resourcesPath
      : join(bundleDirectory, "../../.artifacts/electron-resources"),
  ),
  process.argv.slice(2),
  { stdio: "inherit" },
);
if (error) process.stderr.write(`inkling's command could not start: ${error.message}\n`);
process.exitCode = status ?? 1;
