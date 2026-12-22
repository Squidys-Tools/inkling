import { afterEach, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { agentCommand, agents, findCommand, isModelName } from "./agents.ts";

const roots: string[] = [];
afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true });
});
const [claude, , antigravity] = agents;

test("an agent is found where the PATH has something that can start", () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-agents-"));
  roots.push(root);
  const [first, second] = [join(root, "first"), join(root, "second folder")];
  // A folder with the command's name is not the command, and npm's extensionless script is not
  // something Windows can start.
  mkdirSync(join(first, "claude.cmd"), { recursive: true });
  mkdirSync(second);
  for (const name of ["claude", "claude.cmd"])
    writeFileSync(join(second, name), "", { mode: 0o755 });
  const env = { Path: [first, "", second].join(delimiter) };
  expect(findCommand("claude", env, "win32")).toBe(join(second, "claude.cmd"));
  expect(findCommand("codex", env, "win32")).toBeNull();
  if (process.platform === "win32") return;
  expect(findCommand("claude", env, "linux")).toBe(join(second, "claude"));
  writeFileSync(join(second, "codex"), "", { mode: 0o644 });
  expect(findCommand("codex", env, "linux")).toBeNull();
});

test("a script starts through cmd.exe as one quoted line, and a program starts by itself", () => {
  expect(agentCommand(claude, "C:\\npm folder\\claude.cmd", "Read it.", "opus")).toEqual({
    command: '"C:\\npm folder\\claude.cmd" "--model" "opus" "Read it."',
    args: [],
    shell: true,
  });
  expect(agentCommand(antigravity, "/bin/agy", "Read it.")).toEqual({
    command: "/bin/agy",
    args: ["--prompt-interactive", "Read it."],
    shell: false,
  });
});

test("a model name cannot carry anything a shell would read", () => {
  for (const name of ["opus", "claude-opus-5[1m]", "openai/gpt-5.2"])
    expect(isModelName(name)).toBe(true);
  for (const name of ["", 'a" & calc', "%PATH%", "a b"]) expect(isModelName(name)).toBe(false);
});
