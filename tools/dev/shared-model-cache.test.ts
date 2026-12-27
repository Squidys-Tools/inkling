import { expect, test } from "bun:test";
import { join } from "node:path";
import { SHARED_MODEL_CACHE_ENVIRONMENT } from "@inkling/contracts/jobs";
import { devModelCacheDirectory, sharedModelCacheDirectory } from "./shared-model-cache.ts";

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

test("dev uses the machine cache unless the shared cache is already chosen", () => {
  const home = join("scratch", "home");
  expect(devModelCacheDirectory({ env: {}, homeDirectory: home, platform: "linux" })).toBe(
    join(home, ".cache", "inkling", "models"),
  );
  expect(
    devModelCacheDirectory({
      env: { [SHARED_MODEL_CACHE_ENVIRONMENT]: join("scratch", "chosen") },
      homeDirectory: home,
      platform: "linux",
    }),
  ).toBe(join("scratch", "chosen"));
});
