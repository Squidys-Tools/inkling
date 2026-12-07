import { readFileSync } from "node:fs";

// Also the `bun test` preload: a Bun that differs from the pin fails here instead of as broken module resolution.
const expected = readFileSync(`${import.meta.dir}/../../.bun-version`, "utf8").trim();
if (Bun.version !== expected) {
  console.error(`Expected Bun ${expected}, found ${Bun.version}`);
  process.exit(1);
}
if (import.meta.main) console.log(`Bun ${Bun.version} matches .bun-version`);
