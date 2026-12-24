import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Database } from "bun:sqlite";
import { Schema } from "effect";

// The packaged app's background parts against one scratch library: its service takes a save from
// the receiver, the tray helper runs until the service lets go of it, and a sign-in entry written
// by an earlier version of the helper still has inkling take in what is waiting. Keeping inkling
// running is never turned on here, so nothing is registered to start at sign-in.
const root = resolve(import.meta.dirname, "../..");
const mac = process.platform === "darwin";
const windows = process.platform === "win32";
const positional = process.argv.slice(2).filter((argument) => !argument.startsWith("--"));
const appDirectory = resolve(
  positional[0] ??
    join(
      root,
      ".artifacts/electron",
      mac ? "mac-arm64" : windows ? "win-unpacked" : "linux-unpacked",
    ),
);
const scratchBase = positional[1] ? resolve(positional[1]) : tmpdir();
await mkdir(scratchBase, { recursive: true });
const scratch = await mkdtemp(join(scratchBase, "inkling-companion-smoke-"));
const libraryDirectory = join(scratch, "library");
await mkdir(libraryDirectory, { recursive: true });

const contents = mac
  ? appDirectory.endsWith(".app")
    ? join(appDirectory, "Contents")
    : join(appDirectory, "inkling.app/Contents")
  : appDirectory;
const resources = join(contents, mac ? "Resources" : "resources");
const inkling = join(contents, mac ? "MacOS/inkling" : windows ? "inkling.exe" : "inkling");
const companionExecutable = join(
  resources,
  "companion",
  windows ? "inkling-companion.exe" : "inkling-companion",
);
assert(existsSync(inkling), `packaged inkling is missing at ${inkling}`);
assert(existsSync(companionExecutable), `packaged companion is missing at ${companionExecutable}`);

// The Linux packaging container cannot run Chromium's sandbox. The first launch carries
// --no-sandbox itself; the helper's launch needs the same CI-only flag without making it a
// production launcher behavior.
const shellQuote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;
const launcher = process.platform === "linux" ? join(scratch, "inkling-no-sandbox") : inkling;
if (process.platform === "linux") {
  await writeFile(launcher, `#!/bin/sh\nexec ${shellQuote(inkling)} --no-sandbox "$@"\n`, {
    mode: 0o755,
  });
}

// `--rust` runs all of it on the Rust library service instead, as its switch in Settings does.
const rust = process.argv.includes("--rust");
if (rust) {
  const name = windows ? "inkling-library.exe" : "inkling-library";
  assert(existsSync(join(resources, "library-service", name)), "the Rust service is packaged");
  await writeFile(join(libraryDirectory, "service.json"), JSON.stringify({ rust }));
}

const token = randomBytes(32).toString("hex");
await writeFile(join(libraryDirectory, "pairing_token"), token, { mode: 0o600 });
const savedNote = `packaged service smoke ${randomBytes(4).toString("hex")}`;
const waitingNote = `packaged sign-in smoke ${randomBytes(4).toString("hex")}`;

const env = { ...process.env, ELECTRON_RUN_AS_NODE: undefined };
const readLog = (name: string) =>
  readFile(join(libraryDirectory, "logs", name), "utf8").catch(() => "");

async function waitFor<T>(what: string, check: () => Promise<T | undefined>, timeout = 45_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const found = await check();
    if (found !== undefined && found !== false) return found;
    await Bun.sleep(100);
  }
  throw new Error(`${what} never happened:\n${await readLog("inkling.log")}`);
}

const decodeNoteRow = Schema.decodeUnknownSync(
  Schema.Struct({ kind: Schema.Literal("note"), metadata: Schema.String }),
);
const decodeCaptureMetadata = Schema.decodeUnknownSync(
  Schema.fromJsonString(Schema.Struct({ captureSource: Schema.Literal("browser extension") })),
);

function assertSaved(text: string) {
  const database = new Database(join(libraryDirectory, "library.sqlite3"), { readonly: true });
  try {
    const row = decodeNoteRow(
      database.query("SELECT kind, metadata FROM items WHERE body = ?").get(text),
    );
    decodeCaptureMetadata(row.metadata);
  } finally {
    database.close();
  }
}

/** How many times the log has said the library was closed. */
const closes = async () =>
  (await readLog("inkling.log")).split("library process closed").length - 1;

const app = Bun.spawn(
  [
    inkling,
    `--user-data-dir=${libraryDirectory}`,
    ...(process.platform === "linux" ? ["--no-sandbox"] : []),
  ],
  { stdout: "inherit", stderr: "inherit", env },
);
let tray: Bun.Subprocess<"pipe", "inherit", "inherit"> | undefined;

try {
  const port = await waitFor(
    "the service's receiver starting",
    async () =>
      /the browser extension receiver started {2}port=(\d+)/u.exec(
        await readLog("inkling.log"),
      )?.[1],
  );
  const accepted = await fetch(`http://127.0.0.1:${port}/v1/captures`, {
    method: "POST",
    headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
    body: JSON.stringify({ version: 1, kind: "note", text: savedNote }),
  });
  assert.equal(accepted.status, 201, "the service saves the capture");
  assertSaved(savedNote);

  // With keeping it running off, the service ends once its app is gone.
  app.kill();
  await app.exited;
  await waitFor("the service stopping after its app", async () => (await closes()) > 0);

  tray = Bun.spawn(
    [
      companionExecutable,
      "--tray",
      "--library-directory",
      libraryDirectory,
      "--inkling-executable",
      launcher,
    ],
    { stdin: "pipe", stdout: "inherit", stderr: "inherit", env },
  );
  await waitFor("the tray starting", async () =>
    /Z {2}info {3}tray started/u.test(await readLog("companion.log")),
  );
  tray.stdin.end();
  const code = await Promise.race([tray.exited, Bun.sleep(10_000).then(() => "running")]);
  assert.equal(code, 0, "the tray helper exits when the service lets go of it");

  const inbox = join(libraryDirectory, "inbox");
  await mkdir(inbox, { recursive: true });
  await writeFile(
    join(inbox, `${randomBytes(32).toString("hex")}.json`),
    JSON.stringify({
      version: 1,
      receivedAt: new Date().toISOString(),
      source: "browser extension",
      payload: { version: 1, kind: "note", text: waitingNote },
    }),
  );
  const closedBefore = await closes();
  const launched = Bun.spawn(
    [
      companionExecutable,
      "--library-directory",
      libraryDirectory,
      "--inkling-executable",
      launcher,
      "--no-wake",
    ],
    { stdout: "inherit", stderr: "inherit", env },
  );
  assert.equal(await launched.exited, 0, "an earlier version's sign-in entry starts inkling");
  await waitFor("inkling importing the waiting capture", async () =>
    (await readdir(inbox)).every((name) => !name.endsWith(".json")),
  );
  assertSaved(waitingNote);
  // It opened no window, so it quits by itself and its service goes with it.
  await waitFor("the background launch finishing", async () => (await closes()) > closedBefore);

  assert(
    !(await readLog("inkling.log")).includes("was given up"),
    "the Rust service ran the library itself",
  );
  const logs = (await readLog("companion.log")) + (await readLog("inkling.log"));
  // Both runs quit while the worker was still loading or using its models.
  assert(
    !logs.includes("worker process stopped"),
    `the worker leaves by itself when inkling quits:\n${logs}`,
  );
  for (const kept of [savedNote, waitingNote, token])
    assert(!logs.includes(kept), "the logs hold nothing the user saved, and no pairing token");

  console.log(
    `smoke: the packaged ${rust ? "Rust" : "TypeScript"} service and the tray helper work`,
  );
} finally {
  tray?.kill();
  if (app.exitCode === null) app.kill();
  await app.exited;
  await rm(scratch, { recursive: true, force: true }).catch((error: unknown) =>
    console.warn(`smoke: left ${scratch} behind:`, error),
  );
}
