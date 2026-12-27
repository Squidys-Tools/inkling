import { expect, test } from "bun:test";
import { join } from "node:path";
import { electronModelCacheDirectories } from "./cache-directory.ts";

test("local packaging shares the machine model cache while CI keeps its cached artifact path", () => {
  const workspace = join("scratch", "worktree");
  const local = electronModelCacheDirectories({
    workspace,
    env: { LOCALAPPDATA: join("scratch", "local") },
    homeDirectory: join("scratch", "home"),
    platform: "win32",
  });
  expect(local.artifact).toBe(join(workspace, ".artifacts/electron-model-cache/models"));
  expect(local.shared).toBe(join("scratch", "local", "inkling", "models"));

  const ci = electronModelCacheDirectories({
    workspace,
    env: { CI: "true" },
    homeDirectory: join("scratch", "home"),
    platform: "win32",
  });
  expect(ci.artifact).toBe(local.artifact);
  expect(ci.shared).toBeUndefined();
});
