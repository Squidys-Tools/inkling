import { log } from "@inkling/rpc-electron/log";
import { spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

// How the app starts the library service. With the app closed the `inkling` command does, the same
// way: `apps/library-service/src/command/service.rs`. Nothing here may import Electron, since
// the service runs on it as Node.

/** Tells a service made from other files apart, so it is replaced. */
export function serviceBuild(version: string, files: string[]) {
  const hash = createHash("sha256");
  for (const file of files) hash.update(readFileSync(file));
  return `${version}:${hash.digest("hex").slice(0, 16)}`;
}

/**
 * An AppImage's files go when it exits, so a service is a run of its own, which finds `script` in
 * its own mount. `--no-sandbox` keeps the launcher from adding it before `-e`.
 */
export const appImageProgram = (appImage: string, script: string) => ({
  executable: appImage,
  args: [
    "-e",
    "import(require('node:url').pathToFileURL(require('node:path')" +
      `.join(process.resourcesPath,'app.asar/dist/desktop/${script}')))`,
    "--",
    "--no-sandbox",
  ],
});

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
  return appImageProgram(appImage, "service.mjs");
}

/** What only the app knows about itself, and a service needs to be told. The command reads it. */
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
