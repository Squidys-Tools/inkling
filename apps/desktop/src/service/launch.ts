import { log } from "@inkling/rpc-electron/log";
import { spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { readFile, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

// How the library service is started: by the app, and by the `inkling` command when the
// app is closed. Nothing here may import Electron, since the command runs on it as Node.

/** Tells a service made from other files apart, so it is replaced. */
export function serviceBuild(version: string, files: string[]) {
  const hash = createHash("sha256");
  for (const file of files) hash.update(readFileSync(file));
  return `${version}:${hash.digest("hex").slice(0, 16)}`;
}

/** The program that runs the service: inkling's own, acting as Node. */
export function serviceProgram({
  execPath,
  appImage,
  bundleDirectory,
}: {
  execPath: string;
  appImage: string | undefined;
  bundleDirectory: string;
}) {
  if (!appImage) return { executable: execPath, args: [join(bundleDirectory, "service.mjs")] };
  // An AppImage's files go when it exits, so the service is a run of its own, which finds its
  // script in its own mount. `--no-sandbox` keeps the launcher from adding it before `-e`.
  const script =
    "import(require('node:url').pathToFileURL(require('node:path')" +
    ".join(process.resourcesPath,'app.asar/dist/desktop/service.mjs')))";
  return { executable: appImage, args: ["-e", script, "--", "--no-sandbox"] };
}

/** What only the app knows about itself, and a service needs to be told. */
export type ServiceLaunch = {
  /** The program that opens inkling, and what it takes to open this library. */
  appExecutable: string;
  appArguments: string[];
  picturesDirectory: string;
  packaged: boolean;
};

export const serviceArguments = ({
  libraryDirectory,
  version,
  build,
  launch,
}: {
  libraryDirectory: string;
  version: string;
  build: string;
  launch: ServiceLaunch;
}) => [
  "--library-directory",
  libraryDirectory,
  "--app-version",
  version,
  "--build",
  build,
  "--pictures-directory",
  launch.picturesDirectory,
  "--app-executable",
  launch.appExecutable,
  ...launch.appArguments.flatMap((argument) => ["--app-argument", argument]),
  ...(launch.packaged ? ["--packaged"] : []),
];

export function startService({
  executable,
  args,
  libraryDirectory,
  environment,
}: {
  executable: string;
  args: string[];
  libraryDirectory: string;
  environment: NodeJS.ProcessEnv;
}) {
  const child = spawn(executable, args, {
    detached: true,
    stdio: "ignore",
    windowsHide: true,
    cwd: libraryDirectory,
    env: { ...environment, ELECTRON_RUN_AS_NODE: "1" },
  });
  child.on("error", (cause) => log("error", "the library service could not start", {}, cause));
  child.unref();
  return child;
}

// Not `service.json`, which holds the choice of which service runs the library.
const launchFile = (libraryDirectory: string) => join(libraryDirectory, "service-launch.json");

/** Left beside the library by each service, for a command that has to start the next one. */
export async function writeServiceLaunch(libraryDirectory: string, launch: ServiceLaunch) {
  const path = launchFile(libraryDirectory);
  const temporary = `${path}.${randomUUID()}.tmp`;
  try {
    await writeFile(temporary, JSON.stringify(launch), { flag: "wx", mode: 0o600 });
    await rename(temporary, path);
  } finally {
    await rm(temporary, { force: true }).catch(() => {});
  }
}

export async function readServiceLaunch(libraryDirectory: string): Promise<ServiceLaunch | null> {
  try {
    const value = JSON.parse(
      await readFile(launchFile(libraryDirectory), "utf8"),
    ) as Partial<ServiceLaunch>;
    const { appExecutable, appArguments, picturesDirectory, packaged } = value;
    if (
      typeof appExecutable !== "string" ||
      !Array.isArray(appArguments) ||
      !appArguments.every((argument) => typeof argument === "string") ||
      typeof picturesDirectory !== "string" ||
      typeof packaged !== "boolean"
    )
      return null;
    return { appExecutable, appArguments, picturesDirectory, packaged };
  } catch {
    return null;
  }
}
