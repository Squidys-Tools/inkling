import { Database } from "bun:sqlite";
import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, readlink, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { rustProgram } from "../../apps/desktop/src/rust-service.ts";
import { startService } from "../../apps/desktop/src/service/launch.ts";

// The Rust service on a real AppImage, started as the app starts it, keeps the files of its mount
// once the launcher is gone: it saves a note and runs the search model on it. Linux only, and the
// AppImage needs FUSE: bun tools/smoke/app-image.ts <file>.
const appImage = resolve(process.argv[2] ?? "");
assert(existsSync(appImage), `no AppImage at ${appImage}`);
const scratch = await mkdtemp(join(tmpdir(), "inkling-app-image-smoke-"));
const libraryDirectory = join(scratch, "library");
await mkdir(libraryDirectory);
const token = "a".repeat(64);
await writeFile(join(libraryDirectory, "pairing_token"), token, { mode: 0o600 });

async function waitFor<T>(what: string, check: () => Promise<T | undefined>) {
  const deadline = Date.now() + 45_000;
  for (;;) {
    const found = await check();
    if (found) return found;
    if (Date.now() > deadline) throw new Error(`${what} never happened`);
    await Bun.sleep(100);
  }
}
const logged = async (words: RegExp) => {
  const log = await readFile(join(libraryDirectory, "logs/inkling.log"), "utf8").catch(() => "");
  return words.exec(log)?.[1];
};

startService({
  ...rustProgram({
    executable: "",
    libraryDirectory,
    build: "smoke",
    appVersion: "0.0.0",
    bundleDirectory: "",
    picturesDirectory: scratch,
    // Never opened: nothing here asks the user anything.
    appCommand: ["/bin/true"],
    resourcesDirectory: undefined,
    appImage,
  }),
  libraryDirectory,
  environment: process.env,
});
let pid: number | undefined;
try {
  pid = Number(await waitFor("the service starting", () => logged(/process started.* pid=(\d+)/u)));
  const port = await waitFor("its receiver starting", () =>
    logged(/receiver started {2}port=(\d+)/u),
  );
  const program = await readlink(`/proc/${pid}/exe`);
  assert.match(program, /\/resources\/library-service\/inkling-library$/u);

  const saved = await fetch(`http://127.0.0.1:${port}/v1/captures`, {
    method: "POST",
    headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
    body: JSON.stringify({ version: 1, kind: "note", text: "A note from an AppImage" }),
  });
  assert.equal(saved.status, 201);
  await waitFor("the note's embedding", async () => {
    const database = new Database(join(libraryDirectory, "library.sqlite3"), { readonly: true });
    try {
      const { count } = database.query("SELECT count(*) count FROM item_embeddings").get() as {
        count: number;
      };
      return count > 0 || undefined;
    } finally {
      database.close();
    }
  });
  assert(existsSync(program), "the service still has its files");

  process.kill(pid, "SIGTERM");
  await waitFor("its mount going with it", async () => !existsSync(program) || undefined);
  pid = undefined;
  console.log("PASS the Rust service runs from an AppImage and keeps its mount until it stops");
} finally {
  if (pid) process.kill(pid, "SIGKILL");
  await rm(scratch, { recursive: true, force: true });
}
