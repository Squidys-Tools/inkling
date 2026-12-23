import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";
import { findInstalledApp } from "../../apps/desktop/src/triage/installed-app.ts";

// Runs the packaged app's `inkling triage`, and the npm package's through npx, with a stand-in for the
// user's coding agent. Checks what the agent is given: the guide, the facts and the log, and nothing of
// the library.
const app = resolve(process.argv[2]);
const npmPackage = resolve(process.argv[3]);
const windows = process.platform === "win32";
const executable = windows
  ? join(app, "resources/bin/inkling.cmd")
  : process.platform === "darwin"
    ? join(app, "inkling.app/Contents/MacOS/inkling")
    : join(app, "inkling");
// Spaces and an accent, as in many a Windows user name.
const root = await mkdtemp(join(tmpdir(), "inkling triage é "));
const [library, bin, seen] = [join(root, "library"), join(root, "bin"), join(root, "seen")];
await Promise.all([mkdir(join(library, "logs"), { recursive: true }), mkdir(bin), mkdir(seen)]);
await writeFile(join(library, "logs/inkling.log"), "2026-12-22 09:00:00.000  info   app  smoke\n");
await writeFile(join(library, "pairing_token"), "a-secret");
await writeFile(
  join(bin, windows ? "claude.cmd" : "claude"),
  windows
    ? '@echo off\r\necho %*>"%SMOKE_SEEN%\\arguments"\r\ncd>"%SMOKE_SEEN%\\folder"\r\nset>"%SMOKE_SEEN%\\environment"\r\nexit /b 7\r\n'
    : '#!/bin/sh\necho "$*" >"$SMOKE_SEEN/arguments"\npwd >"$SMOKE_SEEN/folder"\nenv >"$SMOKE_SEEN/environment"\nexit 7\n',
  { mode: 0o755 },
);

const expected = (condition: boolean, what: string) => {
  if (!condition) throw new Error(`inkling triage: ${what}`);
};
const folders: string[] = [];

async function triage(command: string[], environment: Record<string, string> = {}) {
  const running = Bun.spawn([...(windows ? ["cmd.exe", "/d", "/c"] : []), ...command], {
    env: {
      ...process.env,
      PATH: `${bin}${delimiter}${process.env.PATH}`,
      SMOKE_SEEN: seen,
      ...environment,
    },
    stdout: "pipe",
    stderr: "inherit",
  });
  const [said, code] = await Promise.all([new Response(running.stdout).text(), running.exited]);
  console.log(said);
  expected(code === 7, `the agent's exit code was lost: ${code}`);
  const read = (name: string) => readFile(join(seen, name), "utf8");
  expected((await read("arguments")).includes("Read PLAYBOOK.md"), "the agent got no prompt");
  expected(
    !/^(?:ELECTRON_RUN_AS_NODE|INKLING_|npm_|INIT_CWD)/mu.test(await read("environment")),
    "a leaked setting",
  );
  const folder = said.split("\n").at(-2)?.trim() ?? "";
  expected(folder.includes("inkling-triage-"), "the folder was not named");
  folders.push(folder);
  expected((await read("folder")).trim().endsWith(folder.slice(-6)), "the agent started elsewhere");
  const files = (await readdir(folder, { recursive: true })).sort();
  expected(
    ["PLAYBOOK.md", "context.md"].every((name) => files.includes(name)),
    `got ${files}`,
  );
  const context = await readFile(join(folder, "context.md"), "utf8");
  expected(!context.includes("a-secret"), "a secret in the facts");
  console.log(context);
  return { context, hasLog: files.some((name) => name.endsWith("inkling.log")) };
}

const asked = ["triage", "--agent", "claude"];
const inLibrary = ["--library-directory", library];
const packaged = await triage([
  executable,
  ...(process.platform === "linux" ? ["--no-sandbox"] : []),
  ...asked,
  ...inLibrary,
]);
expected(packaged.hasLog, "the log was not copied");
expected(/inkling: \d+\.\d+\.\d+\S*, commit \w+/u.test(packaged.context), "no version");

// What a tester types, from the package npm would serve. Its app is another one than this command.
const npx = ["npx", "--yes", `--package=${npmPackage}`, "inkling-app", ...asked];
const separate = await triage([...npx, ...inLibrary]);
expected(separate.hasLog, "npx: the log was not copied");
expected(
  separate.context.includes("- Installed inkling: "),
  "npx: nothing about the installed app",
);
expected(/a separate copy, version \d+\.\d+\.\d+/u.test(separate.context), "npx: no version");
expected(separate.context.includes("The database cannot be opened"), "npx: no library check");
// An install that failed leaves no library.
const empty = join(root, "nobody");
const bare = await triage(npx, { HOME: empty, APPDATA: empty, XDG_CONFIG_HOME: empty });
expected(bare.context.includes("There is no library folder"), "npx: stopped without a library");

const mac = process.platform === "darwin";
const place = {
  directory: mac ? join(app, "inkling.app") : app,
  program: mac ? "Contents/MacOS/inkling" : windows ? "inkling.exe" : "inkling",
  archive: `${mac ? "Contents/Resources" : "resources"}/app.asar`,
};
const { version } = (await Bun.file("package.json").json()) as { version: string };
const found = findInstalledApp([place]);
expected(
  found?.version === version && !found.problem,
  `the app was read as ${JSON.stringify(found)}`,
);

// The user's real PATH, so only on a CI runner.
if (windows && process.env.CI) {
  const powershell = ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"];
  const userPath = () => Bun.$`reg query HKCU\\Environment /v Path`.nothrow().text();
  const isOnPath = async () =>
    (await Bun.$`${powershell} ${join(app, "resources/bin/user-path.ps1")} check`.text()).trim();
  const before = await userPath();
  await Bun.$`cmd.exe /d /c ${executable} path add`;
  expected((await isOnPath()) === "True", "the command was not put on the PATH");
  await Bun.$`cmd.exe /d /c ${executable} path remove`;
  expected((await userPath()) === before, "the PATH is not as it was");
}
console.log(
  "smoke: inkling triage gave the agent its guide, facts and log, from the app and through npx",
);
await Promise.all([root, ...folders].map((path) => rm(path, { recursive: true, force: true })));
