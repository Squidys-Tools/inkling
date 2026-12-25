import { expect, test } from "bun:test";
import { join } from "node:path";
import { sharedModelCacheDirectory } from "./shared-model-cache.ts";

test("the shared dev model cache follows each platform's cache directory", () => {
  const home = join("scratch", "home");
  expect(
    sharedModelCacheDirectory({
      env: { LOCALAPPDATA: join("scratch", "local") },
      homeDirectory: home,
      platform: "win32",
    }),
  ).toBe(join("scratch", "local", "inkling", "models"));
  expect(sharedModelCacheDirectory({ env: {}, homeDirectory: home, platform: "darwin" })).toBe(
    join(home, "Library", "Caches", "inkling", "models"),
  );
  expect(
    sharedModelCacheDirectory({
      env: { XDG_CACHE_HOME: join("scratch", "xdg") },
      homeDirectory: home,
      platform: "linux",
    }),
  ).toBe(join("scratch", "xdg", "inkling", "models"));
  expect(sharedModelCacheDirectory({ env: {}, homeDirectory: home, platform: "linux" })).toBe(
    join(home, ".cache", "inkling", "models"),
  );
});
