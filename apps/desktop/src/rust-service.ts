import type { RustServiceState } from "@inkling/contracts/desktop";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** The Rust library service this copy of inkling carries, or null when it cannot run it. */
export function rustService({
  resourcesDirectory,
  appImage,
  platform = process.platform,
}: {
  resourcesDirectory: string;
  appImage: string | undefined;
  platform?: NodeJS.Platform;
}) {
  // An AppImage's files go when it exits, and the service has to outlive it.
  if (appImage) return null;
  const file = platform === "win32" ? "inkling-library.exe" : "inkling-library";
  const executable = join(resourcesDirectory, "library-service", file);
  return existsSync(executable) ? executable : null;
}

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
  node,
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
  /** Runs the bundled worker and migrations: inkling itself, acting as Node. */
  node: string;
}) {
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
      "--page-reader",
      unpacked("page-reader/page-reader.js"),
      "--model-runtime",
      installed("onnxruntime-node", modelRuntime()),
      ...modelDirectories,
      "--text-model",
      installed("@tesseract.js-data", "eng", "4.0.0_best_int", "eng.traineddata.gz"),
      ...repeated("--app", appCommand),
      ...repeated("--migrate", [node, join(bundleDirectory, "migrate.mjs")]),
      ...repeated("--worker", [
        node,
        join(bundleDirectory, "library-worker.mjs"),
        "--library-directory",
        libraryDirectory,
        ...modelDirectories,
      ]),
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

/** Whether the user has put this library on the Rust service. */
export const rustServiceChosen = (libraryDirectory: string) =>
  chosen(join(libraryDirectory, "service.json"));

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
