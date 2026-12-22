import { log } from "@inkling/rpc-electron/log";
import { app, shell } from "electron";
import { execFile, spawn } from "node:child_process";
import { chmod, mkdtemp, writeFile } from "node:fs/promises";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { findCommand } from "./agents.ts";

const run = promisify(execFile);
// Only the installed Windows app has these; elsewhere the app's own binary is the command.
const commandFolder = join(process.resourcesPath, "bin");
const hasCommand = () => process.platform === "win32" && app.isPackaged;

// How each terminal takes a command to run, the desktop's own choice first.
const linuxTerminals: [string, string[]][] = [
  ["x-terminal-emulator", ["-e"]],
  ["gnome-terminal", ["--"]],
  ["konsole", ["-e"]],
  ["kgx", ["--"]],
  ["xfce4-terminal", ["-x"]],
  ["kitty", []],
  ["alacritty", ["-e"]],
  ["xterm", ["-e"]],
];

const shellWord = (value: string) => `'${value.replaceAll("'", `'"'"'`)}'`;

/** Resolves once the program has started; it goes on without inkling. */
function startDetached(command: string, args: string[], options: { verbatim?: boolean } = {}) {
  return new Promise<void>((resolve, reject) => {
    const child = spawn(command, args, {
      // The terminal starts here, and stays open once the agent is done.
      cwd: homedir(),
      detached: true,
      stdio: "ignore",
      windowsVerbatimArguments: options.verbatim,
    });
    child.once("error", reject);
    child.once("spawn", () => {
      child.unref();
      resolve();
    });
  });
}

/**
 * Opens a terminal with `inkling triage` running in it, on this library. The rest happens there,
 * where the user sees what their agent reads and does.
 */
export async function openTriage(libraryDirectory: string) {
  log("info", "triage opened");
  const input = ["triage", "--library-directory", libraryDirectory];
  if (process.platform === "win32") {
    // cmd.exe takes the outer pair of quotes off and reads what is left. `/k` keeps the window
    // open at the end, so the last words can be read.
    const line = [join(commandFolder, "inkling.cmd"), ...input]
      .map((part) => `"${part}"`)
      .join(" ");
    return startDetached(
      "cmd.exe",
      ["/d", "/s", "/c", `"start "inkling triage" cmd.exe /d /s /k "${line}""`],
      { verbatim: true },
    );
  }
  const script = [
    "#!/bin/sh",
    "export ELECTRON_RUN_AS_NODE=1",
    `${[process.execPath, fileURLToPath(new URL("./cli.mjs", import.meta.url)), ...input].map(shellWord).join(" ")}`,
    'printf "\\nYou can close this window.\\n"',
    "",
  ].join("\n");
  const file = join(await mkdtemp(join(tmpdir(), "inkling-triage-")), "inkling-triage.command");
  await writeFile(file, script);
  await chmod(file, 0o700);
  if (process.platform === "darwin") {
    const error = await shell.openPath(file);
    if (error) throw new Error(error);
    return;
  }
  for (const [name, flags] of linuxTerminals) {
    const terminal = findCommand(name);
    if (terminal) return startDetached(terminal, [...flags, "sh", file]);
  }
  throw new Error("No terminal was found.");
}

async function userPath(action: "add" | "remove" | "check") {
  const { stdout } = await run(
    join(process.env.SystemRoot ?? "C:\\Windows", "System32/WindowsPowerShell/v1.0/powershell.exe"),
    [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      join(commandFolder, "user-path.ps1"),
      action,
    ],
    { windowsHide: true, timeout: 30_000 },
  );
  return stdout.trim() === "True";
}

/** Whether `inkling` works in the user's terminals, or null where this app does not offer it. */
export const terminalCommand = async () => (hasCommand() ? userPath("check") : null);

/** Puts `inkling` on the user's PATH, or takes it off again. */
export async function setTerminalCommand(on: boolean) {
  if (!hasCommand()) throw new Error("This inkling has no terminal command to add.");
  await userPath(on ? "add" : "remove");
  log("info", "terminal command", { on });
  return userPath("check");
}
