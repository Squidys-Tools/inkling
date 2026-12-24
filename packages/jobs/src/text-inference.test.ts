import { expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { Worker } from "node:worker_threads";
import { slowTextModel } from "./test-fixtures.ts";
import { startTextInference } from "./text-inference.ts";

test("a lane closes only once idle, never with a window waiting, and frees its thread", async () => {
  const directory = mkdtempSync(join(tmpdir(), "inkling-text-inference-"));
  try {
    // Replies well past the idle time: closing with a window waiting would reject it.
    const script = join(directory, "thread.mjs");
    writeFileSync(
      script,
      `import { parentPort } from "node:worker_threads";
       parentPort.on("message", ({ id }) =>
         setTimeout(() => parentPort.postMessage({ id, dims: [1] }), 300));`,
    );
    const thread = new Worker(script);
    const exited = new Promise((resolve) => thread.once("exit", resolve));
    const { promise: stopped, resolve } = Promise.withResolvers<void>();
    const { infer } = startTextInference("unused", resolve, { idleMillis: 50, thread });
    const window = { ids: [1], typeIds: [0], mask: [1] };
    // A long document sends its next window as the previous reply lands; it must not be closed.
    await infer(window);
    await infer(window);
    await stopped;
    await exited;
    await expect(infer(window)).rejects.toThrow("idle");
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}, 20_000);

test("a thread that cannot start fails the window waiting on it and reports that it stopped", async () => {
  const directory = mkdtempSync(join(tmpdir(), "inkling-text-inference-"));
  try {
    const { promise: stopped, resolve } = Promise.withResolvers<void>();
    const { infer } = startTextInference(join(directory, "missing.onnx"), resolve);
    const window = { ids: [1], typeIds: [0], mask: [1] };
    await expect(infer(window)).rejects.toThrow();
    await stopped;
    await expect(infer(window)).rejects.toThrow();
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}, 20_000);

// Under node, as in the app: exiting while the thread is inside onnxruntime aborts the process.
test("a process that closes a lane in the middle of a window exits cleanly", () => {
  const directory = mkdtempSync(join(tmpdir(), "inkling-text-inference-"));
  try {
    const modelPath = join(directory, "slow.onnx");
    writeFileSync(modelPath, slowTextModel());
    const script = join(directory, "exit.mjs");
    writeFileSync(
      script,
      `
      const { startTextInference } = await import(${JSON.stringify(
        pathToFileURL(join(import.meta.dir, "text-inference.ts")).href,
      )});
      const lane = startTextInference(${JSON.stringify(modelPath)}, () => {});
      const window = { ids: [1], typeIds: [0], mask: [1] };
      // The first reply shows that the model runs, so the next window is in it soon after.
      await lane.infer(window);
      const dropped = lane.infer(window).then(() => "answered", (error) => error.message);
      await new Promise((resolve) => setTimeout(resolve, 50));
      await lane.close();
      console.log(await dropped);
      process.exit(0);`,
    );
    const { status, signal, stdout, stderr } = spawnSync("node", ["--no-warnings", script], {
      encoding: "utf8",
    });
    // onnxruntime warns here about hardware it cannot identify, as on GitHub's Linux runners.
    const errors = stderr.replace(/^.*\[W:onnxruntime:.*\n/gmu, "");
    expect({ status, signal, stdout, errors }).toEqual({
      status: 0,
      signal: null,
      stdout: "text inference closed\n",
      errors: "",
    });
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}, 30_000);
