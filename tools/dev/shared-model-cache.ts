import { homedir } from "node:os";
import { join } from "node:path";

/** The machine-wide cache only dev:app uses for the immutable embedding models. */
export function sharedModelCacheDirectory({
  env = process.env,
  homeDirectory = homedir(),
  platform = process.platform,
}: {
  env?: NodeJS.ProcessEnv;
  homeDirectory?: string;
  platform?: NodeJS.Platform;
} = {}) {
  if (platform === "win32") {
    return join(env.LOCALAPPDATA ?? join(homeDirectory, "AppData", "Local"), "inkling", "models");
  }
  if (platform === "darwin") return join(homeDirectory, "Library", "Caches", "inkling", "models");
  return join(env.XDG_CACHE_HOME ?? join(homeDirectory, ".cache"), "inkling", "models");
}
