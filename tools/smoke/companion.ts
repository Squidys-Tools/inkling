import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { Database } from "bun:sqlite";
import { captureCompanionPort } from "@inkling/contracts/capture";
import { Schema } from "effect";
import { pageTarget } from "./cdp.ts";

// Starts the packaged app and companion against one scratch library. The companion's capture
// must appear in inbox/, wake the already-running app through --import-inbox, become a note,
// and prove the token-authenticated quit endpoint exits the companion.
const root = resolve(import.meta.dirname, "../..");
const mac = process.platform === "darwin";
const windows = process.platform === "win32";
const appDirectory = resolve(
  process.argv[2] ??
    join(
      root,
      ".artifacts/electron",
      mac ? "mac-arm64" : windows ? "win-unpacked" : "linux-unpacked",
    ),
);
const scratchBase = process.argv[3] ? resolve(process.argv[3]) : tmpdir();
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
// --no-sandbox itself; the companion's wake needs the same CI-only flag without making it a
// production launcher behavior.
const shellQuote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;
const wakeExecutable = process.platform === "linux" ? join(scratch, "inkling-no-sandbox") : inkling;
if (process.platform === "linux") {
  await writeFile(wakeExecutable, `#!/bin/sh\nexec ${shellQuote(inkling)} --no-sandbox "$@"\n`, {
    mode: 0o755,
  });
}

const token = randomBytes(32).toString("hex");
await writeFile(join(libraryDirectory, "pairing_token"), token, { mode: 0o600 });
const port = captureCompanionPort;
const debugPort = 9800 + Math.floor(Math.random() * 500);
const note = `packaged companion smoke ${randomBytes(4).toString("hex")}`;
const inboxDirectory = join(libraryDirectory, "inbox");
await mkdir(inboxDirectory, { recursive: true });
// Importing this capture first proves the launch-time inbox scan is over; without that
// ordering the scan, rather than the companion's wake, could pass the check below.
const startupNote = `packaged companion startup ${randomBytes(4).toString("hex")}`;
const startupName = `${randomBytes(32).toString("hex")}.json`;
await writeFile(
  join(inboxDirectory, startupName),
  JSON.stringify({
    version: 1,
    receivedAt: new Date().toISOString(),
    source: "browser extension",
    payload: { version: 1, kind: "note", text: startupNote },
  }),
);

const withoutHarnessElectronMode = { ...process.env, ELECTRON_RUN_AS_NODE: undefined };
const app = Bun.spawn(
  [
    inkling,
    `--user-data-dir=${libraryDirectory}`,
    `--remote-debugging-port=${debugPort}`,
    ...(process.platform === "linux" ? ["--no-sandbox"] : []),
  ],
  { stdout: "inherit", stderr: "inherit", env: withoutHarnessElectronMode },
);
let companion: Bun.Subprocess | undefined;

async function waitFor(what: string, check: () => Promise<boolean>, timeout = 30_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (companion && companion.exitCode !== null) {
      throw new Error(`the companion exited with ${companion.exitCode} while waiting for ${what}`);
    }
    if (await check()) return;
    await Bun.sleep(100);
  }
  throw new Error(`${what} never happened`);
}

async function captureNames() {
  try {
    return (await readdir(join(libraryDirectory, "inbox"))).filter((name) =>
      /^[0-9a-f]{64}\.json$/u.test(name),
    );
  } catch {
    return [];
  }
}

async function stopCompanion() {
  if (!companion) return true;
  if (companion.exitCode !== null) return false;
  try {
    await fetch(`http://127.0.0.1:${port}/v1/quit`, {
      method: "POST",
      headers: { authorization: `Bearer ${token}` },
    });
  } catch {}
  const exited = await Promise.race([
    companion.exited.then(() => true),
    Bun.sleep(5_000).then(() => false),
  ]);
  if (!exited && companion.exitCode === null) {
    companion.kill();
    await companion.exited;
    return false;
  }
  return true;
}

const decodeNoteRow = Schema.decodeUnknownSync(
  Schema.Struct({ kind: Schema.Literal("note"), body: Schema.String, metadata: Schema.String }),
);
const decodeCaptureMetadata = Schema.decodeUnknownSync(
  Schema.fromJsonString(Schema.Struct({ captureSource: Schema.Literal("browser extension") })),
);

function readNoteRow(text: string) {
  const database = new Database(join(libraryDirectory, "library.sqlite3"), { readonly: true });
  try {
    return decodeNoteRow(
      database.query("SELECT kind, body, metadata FROM items WHERE body = ?").get(text),
    );
  } finally {
    database.close();
  }
}

try {
  await pageTarget(debugPort);
  await waitFor("the launch-time inbox scan", async () => {
    const names = await captureNames();
    return !names.includes(startupName);
  });
  decodeCaptureMetadata(readNoteRow(startupNote).metadata);

  companion = Bun.spawn(
    [
      companionExecutable,
      "--library-directory",
      libraryDirectory,
      "--inkling-executable",
      wakeExecutable,
    ],
    { stdout: "inherit", stderr: "inherit", env: withoutHarnessElectronMode },
  );

  await waitFor("the companion health endpoint", async () => {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/v1/health`, {
        headers: { authorization: `Bearer ${token}` },
        signal: AbortSignal.timeout(500),
      });
      return response.ok;
    } catch {
      return false;
    }
  });

  let captureName = "";
  const captureWatcher = (async () => {
    const deadline = Date.now() + 30_000;
    while (!captureName && Date.now() < deadline) {
      const names = await captureNames();
      if (names.length > 0) captureName = names[0];
      else await Bun.sleep(2);
    }
  })();

  const accepted = await fetch(`http://127.0.0.1:${port}/v1/captures`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
    },
    body: JSON.stringify({ version: 1, kind: "note", text: note }),
  });
  assert.equal(accepted.status, 202, "the companion accepts the capture for the inbox");

  await waitFor("the inbox capture file", async () => captureName !== "");
  await captureWatcher;
  assert.match(captureName, /^[0-9a-f]{64}\.json$/u);

  await waitFor("inkling importing the inbox capture", async () => {
    const names = await captureNames();
    return !names.includes(captureName);
  });

  const row = readNoteRow(note);
  assert.equal(row.body, note);
  decodeCaptureMetadata(row.metadata);
  const readLog = (name: string) => readFile(join(libraryDirectory, "logs", name), "utf8");
  const companionLog = await readLog("companion.log");
  assert.match(companionLog, /Z {2}info {3}companion started/u);
  assert.match(companionLog, /Z {2}info {3}capture kept for inkling\n/u);
  const logs = companionLog + (await readLog("inkling.log"));
  for (const kept of [note, startupNote, token])
    assert(!logs.includes(kept), "the logs hold nothing the user saved, and no pairing token");
  assert.equal(await stopCompanion(), true, "the token-authenticated quit exits the companion");

  console.log("smoke: packaged companion wrote the inbox capture and inkling imported it");
} finally {
  await stopCompanion();
  if (app.exitCode === null) app.kill();
  await app.exited;
  await rm(scratch, { recursive: true, force: true }).catch((error: unknown) =>
    console.warn(`smoke: left ${scratch} behind:`, error),
  );
}
