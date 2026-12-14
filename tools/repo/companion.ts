// Builds the Rust capture companion and stages it where electron-builder copies it.

import { chmod, copyFile, mkdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";

const workspace = resolve(import.meta.dir, "../..");
const manifestPath = join(workspace, "apps/companion/Cargo.toml");
const targetDirectory = join(workspace, ".artifacts/companion-target");
const resourceDirectory = join(workspace, ".artifacts/electron-resources/companion");

export function companionTarget(platform = process.platform, arch = process.arch) {
  if (platform === "win32" && arch === "x64") return "x86_64-pc-windows-gnu";
  if (platform === "linux" && arch === "x64") return "x86_64-unknown-linux-gnu";
  if (platform === "darwin" && arch === "arm64") return "aarch64-apple-darwin";
  if (platform === "darwin" && arch === "x64") return "x86_64-apple-darwin";
  throw new Error(`No companion Rust target is defined for ${platform}/${arch}`);
}

export function companionBinaryName(platform = process.platform) {
  return platform === "win32" ? "inkling-companion.exe" : "inkling-companion";
}

export function companionCargo(args: string[], platform = process.platform, arch = process.arch) {
  const target = companionTarget(platform, arch);
  return ["cargo", `+stable-${target}`, ...args];
}

export function companionCheckCommand(
  command: "fmt" | "clippy" | "test",
  platform = process.platform,
  arch = process.arch,
) {
  if (command === "fmt") {
    return companionCargo(["fmt", "--check", "--manifest-path", manifestPath], platform, arch);
  }
  const target = companionTarget(platform, arch);
  const args = [
    command,
    "--locked",
    "--manifest-path",
    manifestPath,
    "--target",
    target,
    "--target-dir",
    targetDirectory,
  ];
  if (command === "clippy") args.push("--all-targets", "--", "-D", "warnings");
  return companionCargo(args, platform, arch);
}

export async function buildCompanion() {
  const target = companionTarget();
  const binaryName = companionBinaryName();
  const build = companionCargo([
    "build",
    "--release",
    "--locked",
    "--manifest-path",
    manifestPath,
    "--target",
    target,
    "--target-dir",
    targetDirectory,
  ]);
  const proc = Bun.spawn(build, { stdio: ["inherit", "inherit", "inherit"] });
  const code = await proc.exited;
  if (code !== 0) throw new Error(`companion cargo build failed with exit code ${code}`);

  await rm(resourceDirectory, { recursive: true, force: true });
  await mkdir(resourceDirectory, { recursive: true });
  const built = join(targetDirectory, target, "release", binaryName);
  const output = join(resourceDirectory, binaryName);
  await copyFile(built, output);
  await chmod(output, 0o755);
  console.log(`Staged ${output}`);
  return output;
}

if (import.meta.main) await buildCompanion();
