import { join } from "node:path";
import { devModelCacheDirectory } from "../dev/shared-model-cache.ts";

/** The per-worktree cache CI keeps, and the machine cache local runs share. */
export function electronModelCacheDirectories({
  workspace,
  env = process.env,
  homeDirectory,
  platform,
}: {
  workspace: string;
  env?: NodeJS.ProcessEnv;
  homeDirectory?: string;
  platform?: NodeJS.Platform;
}) {
  return {
    artifact: join(workspace, ".artifacts/electron-model-cache/models"),
    shared: env.CI ? undefined : devModelCacheDirectory({ env, homeDirectory, platform }),
  };
}
