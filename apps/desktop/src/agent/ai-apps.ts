import { type AiApp, type AiConnection, type AgentSetup } from "@inkling/contracts/desktop";
import { existsSync } from "node:fs";
import {
  chmod,
  mkdir,
  readdir,
  readFile,
  realpath,
  rename,
  stat,
  writeFile,
} from "node:fs/promises";
import { delimiter, dirname, join } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { parse, stringify } from "smol-toml";

/** What connecting needs from the computer. */
export type AiAppHost = {
  platform: NodeJS.Platform;
  home: string;
  /** Where desktop apps keep their settings: `app.getPath("appData")`. */
  appData: string;
  env: NodeJS.ProcessEnv;
  hasLinkHandler: (url: string) => boolean;
  openLink: (url: string) => Promise<void>;
  run: (file: string, args: string[]) => Promise<void>;
  copy: (text: string) => Promise<void> | void;
};

/**
 * Adds inkling to one AI app, the way that app documents it: its own install link, its own
 * command, or its settings file. Adding again replaces the entry, so a moved inkling is fixed
 * by connecting once more.
 */
export async function connectAiApp(
  app: AiApp,
  setup: AgentSetup,
  host: AiAppHost,
): Promise<AiConnection> {
  const entry = {
    command: setup.command,
    args: setup.args,
    ...(Object.keys(setup.env).length > 0 && { env: setup.env }),
  };
  const base64 = () => encodeURIComponent(Buffer.from(JSON.stringify(entry)).toString("base64"));
  switch (app) {
    case "cursor":
      return openInstallLink(
        host,
        "cursor://",
        () => `cursor://anysphere.cursor-deeplink/mcp/install?name=inkling&config=${base64()}`,
      );
    case "vscode":
      return openInstallLink(host, "vscode://", () => {
        const server = { name: "inkling", type: "stdio", ...entry };
        return `vscode:mcp/install?${encodeURIComponent(JSON.stringify(server))}`;
      });
    case "lmstudio":
      return openInstallLink(
        host,
        "lmstudio://",
        () => `lmstudio://add_mcp?name=inkling&config=${base64()}`,
      );
    case "claude-code":
      return addWithClaudeCode(setup, host);
    case "claude": {
      const directory = await claudeDirectory(host);
      if (!existsSync(directory)) return "missing";
      return addToJson(join(directory, "claude_desktop_config.json"), entry);
    }
    case "antigravity": {
      const directory = join(host.home, ".gemini");
      if (!existsSync(directory)) return "missing";
      return addToJson(join(directory, "config", "mcp_config.json"), entry);
    }
    case "codex":
      return addToToml(host.env.CODEX_HOME || join(host.home, ".codex"), entry);
    case "grok":
      return addToToml(join(host.home, ".grok"), entry);
  }
}

async function openInstallLink(
  host: AiAppHost,
  scheme: string,
  url: () => string,
): Promise<AiConnection> {
  if (!host.hasLinkHandler(scheme)) return "missing";
  await host.openLink(url());
  return "opened";
}

// Claude Code's settings file is its own to write, so this goes through its command. An app
// opened from the dock has a short PATH, so where the installers put it is checked too, and
// when it still cannot be run the user gets the command to paste.
async function addWithClaudeCode(setup: AgentSetup, host: AiAppHost): Promise<AiConnection> {
  const args = [
    "mcp",
    "add",
    "--scope",
    "user",
    ...Object.entries(setup.env).flatMap(([name, value]) => ["--env", `${name}=${value}`]),
    // Claude Code reads a name right after `--env` as another variable, so an option sits between.
    "--transport",
    "stdio",
    "inkling",
    "--",
    setup.command,
    ...setup.args,
  ];
  // A `.cmd` shim would need a shell, which the paths here cannot be passed through safely.
  const name = host.platform === "win32" ? "claude.exe" : "claude";
  const claude = [
    ...(host.env.PATH ?? "").split(delimiter).filter(Boolean),
    join(host.home, ".local", "bin"),
    "/opt/homebrew/bin",
    "/usr/local/bin",
  ]
    .map((directory) => join(directory, name))
    .find((file) => existsSync(file));
  if (claude) {
    // Adding over an entry is an error, and there is none to remove the first time.
    await host.run(claude, ["mcp", "remove", "--scope", "user", "inkling"]).catch(() => {});
    const added = await host.run(claude, args).then(
      () => true,
      () => false,
    );
    if (added) return "added";
  }
  await host.copy(["claude", ...args].map(quoted).join(" "));
  return "copied";
}

// Quoted for the shell the user pastes into: the paths hold spaces on most computers.
const quoted = (value: string) =>
  /^[\w./:=\\-]+$/u.test(value) ? value : `"${value.replaceAll('"', '\\"')}"`;

// The Microsoft Store kind of install on Windows reads a redirected folder, not %APPDATA%.
async function claudeDirectory({ platform, env, appData }: AiAppHost) {
  if (platform === "win32" && env.LOCALAPPDATA) {
    const packages = join(env.LOCALAPPDATA, "Packages");
    const names = await readdir(packages).catch(() => []);
    for (const name of names.filter((entry) => entry.startsWith("Claude_"))) {
      const directory = join(packages, name, "LocalCache", "Roaming", "Claude");
      if (existsSync(directory)) return directory;
    }
  }
  return join(appData, "Claude");
}

type Entry = { command: string; args: string[]; env?: Record<string, string> };

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const textOf = (file: string) =>
  readFile(file, "utf8").then(
    (text) => text.replace(/^\uFEFF/u, ""),
    (error: NodeJS.ErrnoException) => {
      if (error.code === "ENOENT") return "";
      throw error;
    },
  );

// These files belong to another app and hold the user's other servers and keys. A file that
// does not read as expected is left alone, and a write replaces it whole or not at all.
async function replaceFile(file: string, text: string) {
  const target = await realpath(file).catch(() => file);
  const mode = await stat(target).then(
    (stats) => stats.mode & 0o777,
    () => 0o600,
  );
  await mkdir(dirname(target), { recursive: true });
  const next = `${target}.inkling-${process.pid}`;
  await writeFile(next, text, { mode });
  await chmod(next, mode);
  await rename(next, target);
}

async function addToJson(file: string, entry: Entry): Promise<AiConnection> {
  const text = await textOf(file);
  let settings: unknown = {};
  try {
    if (text.trim()) settings = JSON.parse(text);
  } catch {
    return "unreadable";
  }
  if (!isRecord(settings)) return "unreadable";
  const servers = settings.mcpServers ?? {};
  if (!isRecord(servers)) return "unreadable";
  const next = { ...settings, mcpServers: { ...servers, inkling: entry } };
  await replaceFile(file, `${JSON.stringify(next, null, 2)}\n`);
  return "added";
}

const ourTable = /^\s*\[\s*mcp_servers\s*\.\s*(?:inkling|"inkling"|'inkling')\s*[.\]]/u;

/** Everything in a settings file that is not inkling's entry, to compare before and after. */
function others(toml: string) {
  const { mcp_servers: servers = {}, ...rest } = parse(toml);
  if (!isRecord(servers)) throw new Error("mcp_servers is not a table");
  const { inkling: _, ...kept } = servers;
  return { rest, kept };
}

// Edits the text rather than writing the parsed file back, which would drop the user's comments.
async function addToToml(directory: string, entry: Entry): Promise<AiConnection> {
  if (!existsSync(directory)) return "missing";
  const file = join(directory, "config.toml");
  const text = await textOf(file);
  let inside = false;
  const kept = text
    .split("\n")
    .filter((line) => {
      if (/^\s*\[/u.test(line)) inside = ourTable.test(line);
      return !inside;
    })
    .join("\n")
    .trimEnd();
  const next = `${kept && `${kept}\n\n`}${stringify({ mcp_servers: { inkling: entry } })}\n`;
  try {
    // Catches what the line filter cannot, such as an entry written inline.
    if (!isDeepStrictEqual(others(text), others(next))) return "unreadable";
  } catch {
    return "unreadable";
  }
  await replaceFile(file, next);
  return "added";
}
