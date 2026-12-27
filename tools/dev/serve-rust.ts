import { spawn } from "node:child_process";
import { rmSync } from "node:fs";
import { copyFile, mkdtemp } from "node:fs/promises";
import { join, resolve } from "node:path";
import { modelRuntime } from "../../apps/desktop/src/rust-service.ts";
import { buildLibraryService } from "../repo/companion.ts";

// `bun run serve`, on the Rust library service: builds it, then runs it with the same flags.
const root = resolve(import.meta.dir, "../..");
const { version } = (await Bun.file(join(root, "package.json")).json()) as { version: string };
await buildLibraryService();

const file = process.platform === "win32" ? "inkling-library.exe" : "inkling-library";
// It starts itself again to read a page or run a model, so a later build must not take its file away.
const own = await mkdtemp(join(root, ".artifacts/serve-"));
const program = join(own, file);
await copyFile(join(root, ".artifacts/electron-resources/library-service", file), program);
const service = spawn(
  program,
  [
    "--serve",
    "--app-version",
    version,
    "--renderer-directory",
    join(root, "dist/renderer"),
    "--model-runtime",
    join(root, "node_modules/onnxruntime-node", modelRuntime()),
    "--text-model",
    join(root, "node_modules/@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz"),
    ...process.argv.slice(2),
  ],
  { stdio: "inherit" },
);
// Ctrl+C reaches the service by itself. This process waits for it to hand its jobs back.
process.on("SIGINT", () => {});
process.on("SIGTERM", () => service.kill("SIGTERM"));
service.once("close", (code) => {
  rmSync(own, { recursive: true, force: true });
  process.exit(code ?? 1);
});
