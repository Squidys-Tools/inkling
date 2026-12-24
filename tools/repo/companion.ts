// Builds the packaged Rust programs and stages them where electron-builder takes them from: the
// tray helper and the library service on every OS, and on Windows the installer's
// inkling-install.exe.

import { chmod, copyFile, mkdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";

const workspace = resolve(import.meta.dir, "../..");
const crates = {
  companion: { folder: "companion", binary: "inkling-companion", stage: "electron-resources" },
  library: {
    folder: "library-service",
    binary: "inkling-library",
    stage: "electron-resources",
  },
  installer: { folder: "installer", binary: "inkling-install", stage: "" },
} as const;
type RustCrate = keyof typeof crates;

function crate(name: RustCrate) {
  const { folder, binary, stage } = crates[name];
  return {
    binary,
    manifestPath: join(workspace, "apps", folder, "Cargo.toml"),
    targetDirectory: join(workspace, `.artifacts/${folder}-target`),
    outputDirectory: join(workspace, ".artifacts", stage, folder),
  };
}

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
  name: RustCrate = "companion",
) {
  const { manifestPath, targetDirectory } = crate(name);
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

async function build(name: RustCrate) {
  const { binary, manifestPath, targetDirectory, outputDirectory } = crate(name);
  const target = companionTarget();
  const file = process.platform === "win32" ? `${binary}.exe` : binary;
  const command = companionCargo([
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
  const proc = Bun.spawn(command, { stdio: ["inherit", "inherit", "inherit"] });
  const code = await proc.exited;
  if (code !== 0) throw new Error(`${name} cargo build failed with exit code ${code}`);

  await rm(outputDirectory, { recursive: true, force: true });
  await mkdir(outputDirectory, { recursive: true });
  const output = join(outputDirectory, file);
  await copyFile(join(targetDirectory, target, "release", file), output);
  await chmod(output, 0o755);
  console.log(`Staged ${output}`);
  return output;
}

export const buildCompanion = () => build("companion");
/** build/installer.nsh packs it into the NSIS installer, and package.json into the app. */
export const buildInstallHelper = () => build("installer");

/** Beside the TypeScript service: the user chooses in Settings which one runs. */
export const buildLibraryService = () => build("library");

if (import.meta.main) {
  await buildCompanion();
  await buildLibraryService();
}
