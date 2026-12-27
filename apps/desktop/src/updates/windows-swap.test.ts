import { peek } from "bun";
import { afterAll, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createWindowsSwap } from "./windows-swap.ts";

const root = mkdtempSync(join(tmpdir(), "inkling-windows-swap-"));
afterAll(() => rmSync(root, { recursive: true, force: true }));
const resourcesPath = join(root, "resources");
for (const folder of [join(resourcesPath, "bin"), join(root, ".update")]) {
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "inkling-install.exe"), "");
}

function swap(prepare: number | null | "missing") {
  const runs: { program: string; args: string[]; detached: boolean }[] = [];
  const windowsSwap = createWindowsSwap({
    resourcesPath,
    run: (program, args, detached) => {
      runs.push({ program, args, detached });
      const started =
        prepare === "missing" ? Promise.reject(new Error("ENOENT")) : Promise.resolve();
      return { started, exited: Promise.resolve(prepare === "missing" ? null : prepare) };
    },
  });
  return { ...windowsSwap, runs };
}

test("a prepared update is handed to the helper outside the files it replaces", async () => {
  const { prepare, handOver, runs } = swap(0);
  prepare("new.exe");
  expect(await handOver("new.exe", "restart")).toBe(true);
  expect(await handOver("new.exe", "quit")).toBe(true);
  const program = join(root, ".update", "inkling-install.exe");
  const args = ["switch", "--from", "new.exe", "--to", root];
  expect(runs.slice(1)).toEqual([
    { program, args: [...args, "--start"], detached: true },
    { program, args, detached: true },
  ]);
});

test("the installer does the work when nothing, or another version, was prepared", async () => {
  expect(await swap(0).handOver("new.exe", "restart")).toBe(false);
  const other = swap(0);
  other.prepare("older.exe");
  expect(await other.handOver("new.exe", "restart")).toBe(false);
});

test("the installer does the work when the helper failed or could not start", async () => {
  for (const outcome of [6, null, "missing"] as const) {
    const { prepare, handOver, runs } = swap(outcome);
    prepare("new.exe");
    expect(await handOver("new.exe", "restart")).toBe(false);
    expect(runs).toHaveLength(1);
  }
});

test("an update still being unpacked is waited for, and another one is not", async () => {
  let finish = (_code: number) => {};
  const { prepare, ready } = createWindowsSwap({
    resourcesPath,
    run: () => ({
      started: Promise.resolve(),
      exited: new Promise((resolve) => (finish = resolve)),
    }),
  });
  prepare("new.exe");
  await ready("older.exe");
  const waiting = ready("new.exe");
  expect(peek.status(waiting)).toBe("pending");
  finish(6);
  await waiting;
});
