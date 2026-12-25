import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// The packaged app's `inkling` commands and MCP server against one scratch library: a command
// saves through a running service, and with no service running the MCP server starts one itself
// and answers from it over standard input and output. Then a command does with the Rust service.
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
const contents = mac
  ? appDirectory.endsWith(".app")
    ? join(appDirectory, "Contents")
    : join(appDirectory, "inkling.app/Contents")
  : appDirectory;
const resources = join(contents, mac ? "Resources" : "resources");
const inkling = join(contents, mac ? "MacOS/inkling" : windows ? "inkling.exe" : "inkling");
const bundle = (name: string) => join(resources, "app.asar/dist/desktop", name);
const program = join(
  resources,
  "library-service",
  windows ? "inkling-command.exe" : "inkling-command",
);
for (const file of [inkling, program]) assert(existsSync(file), `${file} is not packaged`);

// Spaces and an accent, as in many a Windows user name.
const scratch = await mkdtemp(join(tmpdir(), "inkling agent é "));
const library = join(scratch, "library");
await mkdir(library, { recursive: true });
const switches = (read: boolean, save: boolean) =>
  writeFile(join(library, "agent-access.json"), JSON.stringify({ read, save }));
await switches(true, true);

const asNode = { ...process.env, ELECTRON_RUN_AS_NODE: "1" };
const serviceRunning = () =>
  Bun.spawn(
    [
      inkling,
      bundle("service.mjs"),
      "--library-directory",
      library,
      "--app-version",
      "0.0.0",
      "--build",
      "smoke",
      "--pictures-directory",
      scratch,
      "--app-executable",
      inkling,
      "--packaged",
    ],
    { env: asNode, stdout: "inherit", stderr: "inherit" },
  );

async function waitFor(what: string, check: () => boolean) {
  const deadline = Date.now() + 45_000;
  while (!check()) {
    if (Date.now() > deadline) throw new Error(`${what} never happened`);
    await Bun.sleep(100);
  }
}

const readLog = () => readFile(join(library, "logs/inkling.log"), "utf8").catch(() => "");

/** The process id of the newest service, as it logged it. Bun cannot speak the service's wire. */
async function servicePid() {
  const pid = [...(await readLog()).matchAll(/library process started.*?pid=(\d+)/gu)].at(-1)?.[1];
  assert(pid, "no service logged its start");
  return Number(pid);
}

// The command as a user types it: Windows has a script for it, elsewhere the app is it.
const command = windows
  ? ["cmd.exe", "/d", "/c", join(resources, "bin/inkling.cmd")]
  : [inkling, ...(process.platform === "linux" ? ["--no-sandbox"] : [])];
async function run(...args: string[]) {
  const running = Bun.spawn([...command, ...args, "--library-directory", library], {
    env: { ...process.env, ELECTRON_RUN_AS_NODE: undefined },
    stdout: "pipe",
    stderr: "pipe",
  });
  const [out, errors, code] = await Promise.all([
    new Response(running.stdout).text(),
    new Response(running.stderr).text(),
    running.exited,
  ]);
  return { out, errors, code };
}

/** Sends requests to `inkling mcp` as an AI app does, then closes its input. */
async function mcp(...requests: { method: string; params?: object }[]) {
  const server = Bun.spawn([program, "mcp", "--library-directory", library], {
    stdin: "pipe",
    stdout: "pipe",
    stderr: "inherit",
  });
  const meta = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientInfo": { name: "smoke", version: "1" },
    "io.modelcontextprotocol/clientCapabilities": {},
  };
  const reader = server.stdout.pipeThrough(new TextDecoderStream()).getReader();
  let buffered = "";
  const answers: { result?: Record<string, unknown> }[] = [];
  const timer = setTimeout(() => server.kill(), 60_000);
  for (const [id, { method, params }] of requests.entries()) {
    server.stdin.write(
      `${JSON.stringify({ jsonrpc: "2.0", id, method, params: { ...params, _meta: meta } })}\n`,
    );
    await server.stdin.flush();
    while (!buffered.includes("\n")) {
      const { value, done } = await reader.read();
      assert(!done, `inkling mcp ended before answering ${method}`);
      buffered += value;
    }
    const end = buffered.indexOf("\n");
    answers.push(JSON.parse(buffered.slice(0, end)));
    buffered = buffered.slice(end + 1);
  }
  await server.stdin.end();
  assert.equal(await server.exited, 0, "inkling mcp did not end when its input closed");
  clearTimeout(timer);
  return answers;
}

const note = `packaged agent smoke ${Date.now()}`;
let service: ReturnType<typeof serviceRunning> | undefined = serviceRunning();
let startedPid: number | undefined;
try {
  await waitFor("the service noting how to start it", () =>
    existsSync(join(library, "service-launch.json")),
  );
  const added = await run("add", "--note", note);
  assert.equal(added.code, 0, added.errors);
  assert.match(added.out, /^Saved: /u);
  const found = await run("search", "packaged agent smoke");
  assert.equal(found.code, 0, found.errors);
  assert(found.out.includes(note), `search answered ${found.out}`);

  // With nothing running, the next request starts the service from what it noted.
  service.kill();
  await service.exited;
  service = undefined;
  const [, listed] = await mcp(
    { method: "tools/list" },
    { method: "tools/call", params: { name: "list_items", arguments: {} } },
  );
  assert(JSON.stringify(listed.result?.structuredContent).includes(note), JSON.stringify(listed));
  startedPid = await servicePid();

  await switches(false, false);
  process.kill(startedPid);
  startedPid = undefined;
  await Bun.sleep(1_000);
  service = serviceRunning();
  await Bun.sleep(1_000);
  const refused = await run("list");
  assert.equal(refused.code, 1, "a switched-off library answered");
  assert(refused.errors.includes("switched off"), refused.errors);
  assert(!(await readLog()).includes(note), "the log holds what was saved");

  // The same with the library on the Rust service, which the command starts itself.
  service.kill();
  await service.exited;
  service = undefined;
  await switches(true, true);
  await writeFile(join(library, "service.json"), JSON.stringify({ rust: true }));
  const logged = (await readLog()).length;
  const kept = await run("add", "--note", `${note} in Rust`);
  startedPid = await servicePid();
  assert.equal(kept.code, 0, kept.errors);
  assert(!(await readLog()).slice(logged).includes("library code loaded"), "not the Rust service");
  const both = await run("search", "packaged agent smoke");
  assert(both.out.includes(`${note} in Rust`), `search answered ${both.out}${both.errors}`);
  console.log("smoke: inkling's commands and MCP server work from the packaged app");
} finally {
  service?.kill();
  await service?.exited;
  if (startedPid) process.kill(startedPid);
  // Windows may hold the folder for a while after the processes in it are gone.
  const patience = { maxRetries: 20, retryDelay: 250 };
  await rm(scratch, { recursive: true, force: true, ...patience }).catch((error: unknown) =>
    console.warn(`smoke: left ${scratch} behind:`, error),
  );
}
