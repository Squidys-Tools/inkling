import { homedir } from "node:os";
import { join } from "node:path";
import { libraryDirectory } from "../data-directory.ts";

// What Electron's `appData` path is, for a command that runs as plain Node.
function appDataDirectory() {
  if (process.platform === "win32")
    return process.env.APPDATA ?? join(homedir(), "AppData", "Roaming");
  if (process.platform === "darwin") return join(homedir(), "Library", "Application Support");
  return process.env.XDG_CONFIG_HOME || join(homedir(), ".config");
}

/** The library the installed app opens, unless another is named. */
export const commandLibraryDirectory = (overrideDirectory: string | undefined) =>
  libraryDirectory({
    executablePath: process.env.APPIMAGE ?? process.execPath,
    appDataDirectory: appDataDirectory(),
    portable: process.env.INKLING_PORTABLE === "1",
    overrideDirectory,
  });
