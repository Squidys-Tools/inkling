// Rebuilds all Inkling Rust/WASM crates for `wasm32-unknown-unknown` and copies the
// optimized `.wasm` artifacts into `packages/inkling-wasm/wasm/`.
import { copyFileSync, mkdirSync, statSync } from "node:fs";
import { resolve } from "node:path";

const CRATES = [
  "inkling-pixels-wasm",
  "inkling-mascot-wasm",
  "inkling-goo-wasm",
  "inkling-layout-wasm",
  "inkling-search-wasm",
] as const;

const root = resolve(import.meta.dir, "../..");
const outDir = resolve(root, "packages/inkling-wasm/wasm");
const targetDir = process.env.CARGO_TARGET_DIR
  ? resolve(process.env.CARGO_TARGET_DIR)
  : resolve(root, "target");

const args = [
  "build",
  "--target",
  "wasm32-unknown-unknown",
  "--profile",
  "wasm-release",
  ...CRATES.flatMap((crate) => ["-p", crate]),
];

const proc = Bun.spawn(["cargo", ...args], {
  cwd: root,
  stdout: "inherit",
  stderr: "inherit",
});
const code = await proc.exited;
if (code !== 0) {
  console.error(`cargo wasm build failed with exit code ${code}`);
  process.exit(code);
}

mkdirSync(outDir, { recursive: true });
for (const crate of CRATES) {
  const filename = `${crate.replaceAll("-", "_")}.wasm`;
  const src = resolve(targetDir, "wasm32-unknown-unknown/wasm-release", filename);
  const dst = resolve(outDir, filename);
  copyFileSync(src, dst);
  const sizeKb = (statSync(dst).size / 1024).toFixed(1);
  console.log(`  copied ${filename} (${sizeKb} KB)`);
}
