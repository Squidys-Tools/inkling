import { accessSync, constants, statSync } from "node:fs";
import { delimiter, join } from "node:path";

/** A coding agent the user may have: their own install, on their own account. */
export type Agent = {
  id: "claude" | "codex" | "antigravity";
  label: string;
  command: string;
  /** What comes before the prompt to start a conversation with it. */
  promptFlags: string[];
};
export const agents: Agent[] = [
  { id: "claude", label: "Claude Code", command: "claude", promptFlags: [] },
  { id: "codex", label: "Codex", command: "codex", promptFlags: [] },
  {
    id: "antigravity",
    label: "Antigravity",
    command: "agy",
    promptFlags: ["--prompt-interactive"],
  },
];

type Environment = Record<string, string | undefined>;

function runnable(path: string, platform: NodeJS.Platform) {
  try {
    if (!statSync(path).isFile()) return false;
    if (platform !== "win32") accessSync(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

/** Where `command` is on the PATH, or null. Only what Windows can start by itself or through cmd.exe counts there. */
export function findCommand(
  command: string,
  env: Environment = process.env,
  platform = process.platform,
) {
  const path = Object.entries(env).find(([name]) => name.toUpperCase() === "PATH")?.[1] ?? "";
  const endings = platform === "win32" ? [".exe", ".cmd", ".bat"] : [""];
  for (const directory of path.split(delimiter)) {
    if (!directory) continue;
    for (const ending of endings) {
      const candidate = join(directory.replace(/^"|"$/gu, ""), `${command}${ending}`);
      if (runnable(candidate, platform)) return candidate;
    }
  }
  return null;
}

export const isModelName = (value: string) => /^[\w.:/@[\]-]{1,100}$/u.test(value);

/**
 * How to start an agent with its first message. A `.cmd` starts only through cmd.exe, which reads
 * the line again: the prompt is fixed text and the model name is checked, so neither can end a quote.
 */
export function agentCommand(agent: Agent, path: string, prompt: string, model?: string) {
  const args = [...(model ? ["--model", model] : []), ...agent.promptFlags, prompt];
  if (!/\.(?:cmd|bat)$/iu.test(path)) return { command: path, args, shell: false };
  // Node.js hands cmd.exe this line as it is.
  const line = [path, ...args].map((part) => `"${part}"`).join(" ");
  return { command: line, args: [], shell: true };
}
