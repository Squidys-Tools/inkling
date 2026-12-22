import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";

// Runs the packaged app's `inkling triage` with a stand-in for the user's coding agent, and checks
// what the agent is given: the guide, the facts and the log, and nothing of the library.
const app = resolve(process.argv[2]);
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

const command = Bun.spawn(
  [
    ...(windows ? ["cmd.exe", "/d", "/c"] : []),
    executable,
    ...(process.platform === "linux" ? ["--no-sandbox"] : []),
    "triage",
    "--agent",
    "claude",
    "--library-directory",
    library,
  ],
  {
    env: {
      ...process.env,
      PATH: `${bin}${delimiter}${process.env.PATH}`,
      SMOKE_SEEN: seen,
    },
    stdout: "pipe",
    stderr: "inherit",
  },
);
const [said, code] = await Promise.all([new Response(command.stdout).text(), command.exited]);
console.log(said);
const expected = (condition: boolean, what: string) => {
  if (!condition) throw new Error(`inkling triage: ${what}`);
};
expected(code === 7, `the agent's exit code was lost: ${code}`);
const read = (name: string) => readFile(join(seen, name), "utf8");
expected((await read("arguments")).includes("Read PLAYBOOK.md"), "the agent got no prompt");
expected(
  !/^(?:ELECTRON_RUN_AS_NODE|INKLING_)/mu.test(await read("environment")),
  "a leaked setting",
);
const folder = said.split("\n").at(-2)?.trim() ?? "";
expected(folder.includes("inkling-triage-"), "the folder was not named");
expected((await read("folder")).trim().endsWith(folder.slice(-6)), "the agent started elsewhere");
const files = (await readdir(folder, { recursive: true })).sort();
expected(
  ["PLAYBOOK.md", "context.md"].every((name) => files.includes(name)),
  `got ${files}`,
);
expected(
  files.some((name) => name.endsWith("inkling.log")),
  "the log was not copied",
);
const context = await readFile(join(folder, "context.md"), "utf8");
expected(/inkling: \d+\.\d+\.\d+\S*, commit \w+/u.test(context), "no version");
expected(!context.includes("a-secret"), "a secret in the facts");
console.log(context);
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
console.log("smoke: inkling triage gave the agent its guide, facts and log");
await Promise.all([root, folder].map((path) => rm(path, { recursive: true, force: true })));
