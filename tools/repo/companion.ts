// Builds the packaged Rust programs and stages them where electron-builder takes them from: the
// tray helper and the library service on every OS, and on Windows the installer's
// inkling-install.exe.

import { chmod, copyFile, mkdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";

const workspace = resolve(import.meta.dir, "../..");
const crates = {
  companion: { folder: "companion", binaries: ["inkling-companion"], stage: "electron-resources" },
  library: {
    folder: "library-service",
    // The service, and the `inkling` command that asks it.
    binaries: ["inkling-library", "inkling-command"],
    stage: "electron-resources",
  },
  installer: { folder: "installer", binaries: ["inkling-install"], stage: "" },
} as const;
type RustCrate = keyof typeof crates;

function crate(name: RustCrate) {
  const { folder, binaries, stage } = crates[name];
  return {
    binaries,
    manifestPath: join(workspace, "apps", folder, "Cargo.toml"),
    targetDirectory: join(workspace, `.artifacts/${folder}-target`),
    outputDirectory: join(workspace, ".artifacts", stage, folder),
  };
}

export function companionTarget(
  platform = process.platform,
  arch = process.arch,
  name: RustCrate = "companion",
) {
  if (platform === "win32" && arch === "x64") {
    // V8 comes built for this one alone.
    return name === "library" ? "x86_64-pc-windows-msvc" : "x86_64-pc-windows-gnu";
  }
  if (platform === "linux" && arch === "x64") return "x86_64-unknown-linux-gnu";
  if (platform === "darwin" && arch === "arm64") return "aarch64-apple-darwin";
  if (platform === "darwin" && arch === "x64") return "x86_64-apple-darwin";
  throw new Error(`No companion Rust target is defined for ${platform}/${arch}`);
}

export function companionBinaryName(platform = process.platform) {
  return platform === "win32" ? "inkling-companion.exe" : "inkling-companion";
}

export function companionCargo(
  args: string[],
  platform = process.platform,
  arch = process.arch,
  name: RustCrate = "companion",
) {
  return ["cargo", `+stable-${companionTarget(platform, arch, name)}`, ...args];
}

/**
 * Puts Visual C++'s runtime in the program, as a computer may not have it. The rest of C's comes
 * with Windows, and is linked from there because Tesseract's own build expects it to be.
 */
export const cargoEnvironment = {
  CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS: [
    "-Ctarget-feature=+crt-static",
    "-Clink-arg=/NODEFAULTLIB:libucrt.lib",
    "-Clink-arg=/DEFAULTLIB:ucrt.lib",
  ].join(" "),
};

export function companionCheckCommand(
  command: "fmt" | "clippy" | "test",
  platform = process.platform,
  arch = process.arch,
  name: RustCrate = "companion",
) {
  const { manifestPath, targetDirectory } = crate(name);
  if (command === "fmt") {
    const args = ["fmt", "--check", "--manifest-path", manifestPath];
    return companionCargo(args, platform, arch, name);
  }
  const target = companionTarget(platform, arch, name);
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
  return companionCargo(args, platform, arch, name);
}

async function build(name: RustCrate) {
  const { binaries, manifestPath, targetDirectory, outputDirectory } = crate(name);
  const { platform, arch } = process;
  const target = companionTarget(platform, arch, name);
  const args = ["build", "--release", "--locked", "--manifest-path", manifestPath];
  args.push("--target", target, "--target-dir", targetDirectory);
  const command = companionCargo(args, platform, arch, name);
  const { version } = (await Bun.file(join(workspace, "package.json")).json()) as {
    version: string;
  };
  const proc = Bun.spawn(command, {
    env: { ...process.env, ...cargoEnvironment, INKLING_VERSION: version },
    stdio: ["inherit", "inherit", "inherit"],
  });
  const code = await proc.exited;
  if (code !== 0) throw new Error(`${name} cargo build failed with exit code ${code}`);

  await rm(outputDirectory, { recursive: true, force: true });
  await mkdir(outputDirectory, { recursive: true });
  for (const binary of binaries) {
    const file = process.platform === "win32" ? `${binary}.exe` : binary;
    const output = join(outputDirectory, file);
    await copyFile(join(targetDirectory, target, "release", file), output);
    await chmod(output, 0o755);
    console.log(`Staged ${output}`);
  }
}

export const buildCompanion = () => build("companion");
/** build/installer.nsh packs it into the NSIS installer, and package.json into the app. */
export const buildInstallHelper = () => build("installer");

/** Beside the TypeScript service, which the user chooses between in Settings, and with the command. */
export const buildLibraryService = () => build("library");

if (import.meta.main) {
  await buildCompanion();
  await buildLibraryService();
}
