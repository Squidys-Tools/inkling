// Checks the Rust library service: format, lints, its own tests, then the contract tests that
// hold its answers to the TypeScript service's. CI and check:changed both run this.

import { join, resolve } from "node:path";
import { companionCargo, companionTarget } from "./companion.ts";

const workspace = resolve(import.meta.dir, "../..");
const manifest = join(workspace, "apps/library-service/Cargo.toml");
const targetDirectory = join(workspace, ".artifacts/library-service-target");

async function run(command: string[], env: Record<string, string> = {}) {
  const code = await Bun.spawn(command, {
    cwd: workspace,
    env: { ...process.env, ...env },
    stdio: ["inherit", "inherit", "inherit"],
  }).exited;
  if (code !== 0) process.exit(code);
}

async function main() {
  const target = companionTarget();
  const cargo = (command: string, ...args: string[]) =>
    run(
      companionCargo([
        command,
        "--locked",
        "--manifest-path",
        manifest,
        "--target",
        target,
        "--target-dir",
        targetDirectory,
        ...args,
      ]),
    );
  await run(companionCargo(["fmt", "--all", "--check", "--manifest-path", manifest]));
  await cargo("clippy", "--workspace", "--all-targets", "--", "-D", "warnings");
  await cargo("test", "--workspace");
  // Not the release build, which would compile every dependency again. The package jobs run that one.
  await cargo("build");
  const binary = process.platform === "win32" ? "inkling-library.exe" : "inkling-library";
  // A Windows runner has needed over five seconds, bun's default, just to delete the two libraries.
  await run([process.execPath, "test", "--timeout", "30000", "./tools/contract"], {
    INKLING_RUST_LIBRARY: join(targetDirectory, target, "debug", binary),
  });
}

if (import.meta.main) await main();
