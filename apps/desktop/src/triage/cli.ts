import { spawn, spawnSync } from "node:child_process";
import { existsSync, openSync, readFileSync, readSync } from "node:fs";
import { dirname, join } from "node:path";
import { isatty } from "node:tty";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { isAgentCommand } from "../agent/commands.ts";
import { commandLibraryDirectory } from "../agent/library-directory.ts";
import { type Agent, agentCommand, agents, findCommand, isModelName } from "./agents.ts";
import { writeTriageSession } from "./session.ts";

// `inkling triage`: finds out what is wrong with this computer's inkling, with the user's own coding
// agent. It ships twice from this file. The app has it, on its own runtime but starting none of the app,
// so it also works when inkling does not open. And `npx inkling-app@latest triage` (build-triage.ts)
// runs it on the user's Node.js, for when inkling is damaged or not there at all.

// Node.js warns that its SQLite is experimental, which says nothing to someone looking for help.
process.removeAllListeners("warning");

const version = process.env.INKLING_VERSION ?? "development";
const commit = process.env.INKLING_COMMIT ?? "unknown";
const launchedAs = process.env.INKLING_LAUNCHED_AS || "inkling";
const isApp = process.versions.electron !== undefined;
const usage = isApp ? "inkling" : launchedAs;
const prompt = "Read PLAYBOOK.md in this folder and follow it.";

/** Only the installed Windows app has it: elsewhere the app's own binary is the command. */
const pathScript = join(dirname(process.execPath), "resources", "bin", "user-path.ps1");
const canChangePath =
  process.platform === "win32" && process.env.INKLING_PORTABLE !== "1" && existsSync(pathScript);

const help = `${isApp ? "inkling" : "inkling-app"} ${version}

  ${usage} triage

  Find out what is wrong with inkling, with your own coding agent, then get it working again
  or write a good report.
${isApp ? `\n  ${usage} search <words>  and list, get, file, spaces, add, mcp: see "${usage} search --help".\n` : ""}
    --agent <name>              ${agents.map(({ id }) => id).join(", ")}. Asks when you have several.
    --model <name>              A model for the agent. Its own default otherwise.
    --library-directory <dir>   Another library than the one inkling opens.
${
  canChangePath
    ? `
  inkling path add       Make "inkling" work in any new terminal, by adding its folder to your PATH.
  inkling path remove    Take it off again. Uninstalling inkling does too.
`
    : ""
}`;

const say = (text: string) => process.stdout.write(`${text}\n`);
function fail(message: string): never {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

function readArguments() {
  try {
    return parseArgs({
      allowPositionals: true,
      options: {
        agent: { type: "string" },
        model: { type: "string" },
        "library-directory": { type: "string" },
        help: { type: "boolean", short: "h" },
        version: { type: "boolean", short: "v" },
      },
    });
  } catch (error) {
    return fail(`${error instanceof Error ? error.message : String(error)}\n\n${help}`);
  }
}

/**
 * The terminal to read answers from and hand to the agent, or null when there is none. Electron
 * starts on Windows without its input, so there the console is opened by name.
 */
function openTerminal() {
  if (!isatty(1)) return null;
  if (process.platform !== "win32") return isatty(0) ? 0 : null;
  try {
    return openSync("\\\\.\\CONIN$", "r+");
  } catch {
    return null;
  }
}

/** Waits for a line. Not through process.stdin: a read it left waiting would take the agent's input. */
function readLine(terminal: number) {
  const buffer = Buffer.alloc(256);
  let line = "";
  while (!line.includes("\n")) {
    const read = readSync(terminal, buffer);
    if (read === 0) return null;
    line += buffer.toString("utf8", 0, read);
  }
  return line.trim();
}

function chooseAgent(installed: Agent[], terminal: number) {
  say("Which one should look into it?");
  installed.forEach(({ label }, index) => say(`  ${index + 1}. ${label}`));
  for (;;) {
    process.stdout.write("> ");
    const answer = readLine(terminal);
    if (answer === null) return null;
    const chosen = installed.find(
      ({ id }, index) => answer === String(index + 1) || answer.toLowerCase() === id,
    );
    if (chosen) return chosen;
  }
}

/** Beside the bundled command, or in the repository when it runs from source. */
function readPlaybook() {
  const bundled = fileURLToPath(new URL("./triage-playbook.md", import.meta.url));
  return readFileSync(
    existsSync(bundled)
      ? bundled
      : fileURLToPath(new URL("../../../../.github/triage/PLAYBOOK.md", import.meta.url)),
    "utf8",
  );
}

function start(agent: Agent, path: string, cwd: string, terminal: number | null, model?: string) {
  const { command, args, shell } = agentCommand(agent, path, prompt, model);
  // The agent and what it runs must not mistake themselves for inkling's own runtime, or take the
  // settings npx has for this one command as theirs.
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      ([name]) => !/^(?:INKLING_|npm_|(?:ELECTRON_RUN_AS_NODE|INIT_CWD)$)/u.test(name),
    ),
  );
  // Ctrl+C belongs to the agent while it runs.
  process.on("SIGINT", () => {});
  return new Promise<number>((resolve) => {
    const child = spawn(command, args, {
      cwd,
      env,
      shell,
      stdio: [terminal ?? "inherit", "inherit", "inherit"],
    });
    child.once("error", () => resolve(1));
    child.once("exit", (code) => resolve(code ?? 1));
  });
}

async function triage(options: { agent?: string; model?: string; "library-directory"?: string }) {
  const { agent: wanted, model } = options;
  if (wanted !== undefined && !agents.some(({ id }) => id === wanted))
    fail(`There is no agent called "${wanted}". Choose ${agents.map(({ id }) => id).join(", ")}.`);
  if (model !== undefined && !isModelName(model)) fail("That is not a model name.");
  const libraryDirectory = commandLibraryDirectory(options["library-directory"]);
  // Only a folder they named has to be there: an install that failed never made one.
  if (options["library-directory"] !== undefined && !existsSync(libraryDirectory))
    fail(`There is no folder ${libraryDirectory}.`);

  say("Checking inkling on this computer…");
  if (!existsSync(libraryDirectory))
    say(
      `There is no library in ${libraryDirectory}, so this looks at the rest.\nPass --library-directory if yours is somewhere else.`,
    );
  const folder = await writeTriageSession({
    version,
    commit,
    isApp,
    launchedAs,
    libraryDirectory,
    playbook: readPlaybook(),
  });
  const byHand = `To do it by hand, start any coding agent in this folder and tell it:\n  ${prompt}\n\n  ${folder}`;

  const installed = agents.filter(({ command }) => findCommand(command));
  if (wanted && !installed.some(({ id }) => id === wanted))
    fail(`${agents.find(({ id }) => id === wanted)?.label} is not installed.\n\n${byHand}`);
  if (installed.length === 0) {
    say(`\nNo coding agent was found (${agents.map(({ label }) => label).join(", ")}).\n${byHand}`);
    return 0;
  }

  say(`
Your own coding agent will now look into it, on your own account.

  - It reads inkling's log and the check just made. Neither holds anything you saved.
  - What it reads goes to its provider, as in any other conversation with it.
  - It is told never to open your library, and to ask before it changes anything.
  - Nothing is posted anywhere until you have read it and said yes.
`);
  const terminal = openTerminal();
  if (terminal === null && !wanted) {
    say(`There is no terminal to ask in. Add --agent ${installed[0].id} to start it.\n${byHand}`);
    return 0;
  }
  let agent = installed.find(({ id }) => id === wanted);
  if (!agent && terminal !== null) {
    if (installed.length > 1) agent = chooseAgent(installed, terminal) ?? undefined;
    else {
      process.stdout.write(`Press Enter to start ${installed[0].label}, or Ctrl+C to stop. `);
      if (readLine(terminal) !== null) agent = installed[0];
    }
  }
  const path = agent && findCommand(agent.command);
  if (!agent || !path) return 0;
  const code = await start(agent, path, folder, terminal, model);
  if (code !== 0) say(`\n${agent.label} stopped with code ${code}.\n${byHand}`);
  return code;
}

function changePath(action: string) {
  if (!canChangePath) fail("Only the installed Windows app can change your PATH.");
  const { status } = spawnSync(
    join(process.env.SystemRoot ?? "C:\\Windows", "System32/WindowsPowerShell/v1.0/powershell.exe"),
    ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", pathScript, action],
    { stdio: ["ignore", "ignore", "inherit"], windowsHide: true, timeout: 30_000 },
  );
  if (status !== 0) fail("Could not change your PATH.");
  say(
    action === "add"
      ? 'Done. "inkling triage" now works in any new terminal.'
      : "Done. inkling is no longer on your PATH.",
  );
}

async function runTriageCommand() {
  const { values, positionals } = readArguments();
  const [command, action] = positionals;
  if (values.version) say(`${isApp ? "inkling" : "inkling-app"} ${version} (${commit})`);
  else if (values.help || !command) say(help);
  else if (command === "triage" && positionals.length === 1)
    process.exitCode = await triage(values);
  else if (command === "path" && positionals.length === 2 && ["add", "remove"].includes(action))
    changePath(action);
  else fail(help);
}

// The app's other commands are a bundle of their own, which the npm package does not carry:
// named at run time, so that package's build does not follow it.
if (isApp && isAgentCommand(process.argv[2]))
  await import(new URL("./agent.mjs", import.meta.url).href);
else await runTriageCommand();
