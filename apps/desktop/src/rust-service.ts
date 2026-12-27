import type { RustServiceState } from "@inkling/contracts/desktop";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { appImageProgram } from "./service/launch.ts";

/** The Rust library service this copy of inkling carries, or null when it cannot run it. */
export function rustService({
  resourcesDirectory,
  platform = process.platform,
}: {
  resourcesDirectory: string;
  platform?: NodeJS.Platform;
}) {
  const file = platform === "win32" ? "inkling-library.exe" : "inkling-library";
  const executable = join(resourcesDirectory, "library-service", file);
  return existsSync(executable) ? executable : null;
}

/** Stands for the resources in the service's own mount, which service/app-image.ts puts in its place. */
const mounted = "{resources}";

/** The command that runs the Rust service, with what it needs of this copy of inkling. */
export function rustProgram({
  executable,
  libraryDirectory,
  build,
  appVersion,
  bundleDirectory,
  picturesDirectory,
  appCommand,
  resourcesDirectory,
  appImage,
}: {
  executable: string;
  libraryDirectory: string;
  build: string;
  appVersion: string;
  bundleDirectory: string;
  picturesDirectory: string;
  /** Opens inkling. */
  appCommand: string[];
  /** Where the packaged app carries its models and tray helper; a development build has neither. */
  resourcesDirectory: string | undefined;
  appImage: string | undefined;
}): { executable: string; args: string[] } {
  if (appImage) {
    const program = appImageProgram(appImage, "app-image.mjs");
    const { args } = rustProgram({
      executable,
      libraryDirectory,
      build,
      appVersion,
      bundleDirectory: `${mounted}/app.asar/dist/desktop`,
      picturesDirectory,
      appCommand,
      resourcesDirectory: mounted,
      appImage: undefined,
    });
    return { ...program, args: [...program.args, ...args] };
  }
  const repeated = (flag: string, command: string[]) => command.flatMap((part) => [flag, part]);
  // Only Electron can read inside app.asar, so what the service itself opens is kept beside it.
  const unpacked = (path: string) =>
    join(bundleDirectory, "..", path).replace(/app\.asar(?=[\\/])/u, "app.asar.unpacked");
  const installed = (...path: string[]) => unpacked(join("..", "node_modules", ...path));
  const modelDirectories = [
    "--model-cache-directory",
    join(libraryDirectory, "models"),
    ...(resourcesDirectory
      ? ["--bundled-model-directory", join(resourcesDirectory, "models")]
      : []),
  ];
  const companion = process.platform === "win32" ? "inkling-companion.exe" : "inkling-companion";
  return {
    executable,
    args: [
      "--library-directory",
      libraryDirectory,
      "--build",
      build,
      "--app-version",
      appVersion,
      "--pictures-directory",
      picturesDirectory,
      "--renderer-directory",
      unpacked("renderer"),
      "--model-runtime",
      installed("onnxruntime-node", modelRuntime()),
      ...modelDirectories,
      "--text-model",
      installed("@tesseract.js-data", "eng", "4.0.0_best_int", "eng.traineddata.gz"),
      ...repeated("--app", appCommand),
      ...(resourcesDirectory
        ? repeated("--tray", [
            join(resourcesDirectory, "companion", companion),
            "--tray",
            "--library-directory",
            libraryDirectory,
            "--inkling-executable",
            appCommand[0],
          ])
        : []),
    ],
  };
}

/** The ONNX Runtime library that `onnxruntime-node` carries for this computer, from its folder. */
export const modelRuntime = () => {
  const names: Partial<Record<NodeJS.Platform, string>> = {
    win32: "onnxruntime.dll",
    darwin: "libonnxruntime.1.dylib",
  };
  const file = names[process.platform] ?? "libonnxruntime.so.1";
  return join("bin", "napi-v6", process.platform, process.arch, file);
};

const chosen = (path: string) => {
  try {
    return (JSON.parse(readFileSync(path, "utf8")) as { rust?: unknown } | null)?.rust === true;
  } catch {
    return false;
  }
};

/**
 * Whether the Rust service runs this library instead of the TypeScript one. Off until the user
 * tries it; the choice is in `service.json` in the library folder.
 */
export function createServiceChoice({
  libraryDirectory,
  executable,
  restart,
}: {
  libraryDirectory: string;
  executable: string | null;
  /** Replaces the running service with the one now chosen, and settles once it answers. */
  restart: () => Promise<void>;
}) {
  const path = join(libraryDirectory, "service.json");
  let enabled = executable !== null && chosen(path);

  const state = (): RustServiceState => ({ available: executable !== null, enabled });
  const choose = (next: boolean) => {
    const temporary = `${path}.${process.pid}.tmp`;
    writeFileSync(temporary, `${JSON.stringify({ rust: next })}\n`, { mode: 0o600 });
    renameSync(temporary, path);
    enabled = next;
  };

  let queue: Promise<unknown> = Promise.resolve();
  const change = (next: boolean) => {
    const changed = queue.then(async () => {
      if (next === enabled || executable === null) return state();
      choose(next);
      await restart().catch((error: unknown) => {
        // One that could not run has been given up by now, which the state says.
        if (enabled === next) throw error;
      });
      return state();
    });
    queue = changed.catch(() => {});
    return changed;
  };

  return {
    state,
    /** The program to run, or null for the TypeScript service. */
    executable: () => (enabled ? executable : null),
    set: change,
    /** Goes back to the TypeScript service after the Rust one could not run. */
    giveUp: () => choose(false),
  };
}
