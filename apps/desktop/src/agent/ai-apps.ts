import { type AgentSetup, type AiApp, aiApps, type AiConnection } from "@inkling/contracts/desktop";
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
import { shellWord } from "./shell-word.ts";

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

type Entry = { command: string; args: string[]; env?: Record<string, string> };

/** Where one app keeps its MCP servers. Also how to tell whether inkling is among them. */
type Settings =
  | { format: "json" | "jsonc"; file: string; key: "mcpServers" | "servers" }
  | { format: "toml"; file: string };

async function settingsOf(app: AiApp, host: AiAppHost): Promise<Settings> {
  const { home, env, appData } = host;
  const json = (file: string) => ({ format: "json", file, key: "mcpServers" }) as const;
  const toml = (file: string) => ({ format: "toml", file }) as const;
  switch (app) {
    case "claude":
      return json(join(await claudeDirectory(host), "claude_desktop_config.json"));
    case "claude-code":
      return json(join(env.CLAUDE_CONFIG_DIR || home, ".claude.json"));
    case "codex":
      return toml(join(env.CODEX_HOME || join(home, ".codex"), "config.toml"));
    case "grok":
      return toml(join(home, ".grok", "config.toml"));
    case "antigravity":
      return json(join(home, ".gemini", "config", "mcp_config.json"));
    case "cursor":
      return json(join(home, ".cursor", "mcp.json"));
    case "vscode":
      return { format: "jsonc", file: join(appData, "Code", "User", "mcp.json"), key: "servers" };
    case "lmstudio":
      return json(join(home, ".lmstudio", "mcp.json"));
  }
}

/** The apps that have an `inkling` server now. One whose settings do not read counts as not. */
export async function connectedAiApps(host: AiAppHost): Promise<AiApp[]> {
  const found = await Promise.all(
    aiApps.map(async (app) => {
      try {
        const settings = await settingsOf(app, host);
        const text = await textOf(settings.file);
        if (!text.trim()) return false;
        const servers =
          settings.format === "toml"
            ? parse(text).mcp_servers
            : (settings.format === "jsonc" ? parseJsonc(text) : JSON.parse(text))[settings.key];
        return isRecord(servers) && servers.inkling !== undefined;
      } catch {
        return false;
      }
    }),
  );
  return aiApps.filter((_, index) => found[index]);
}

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
  const entry: Entry = {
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
    default: {
      // The app's own folder says it is there. Antigravity's `config` may not exist yet.
      const settings = await settingsOf(app, host);
      const folder = app === "antigravity" ? join(host.home, ".gemini") : dirname(settings.file);
      if (!existsSync(folder)) return "missing";
      return (await write(settings, entry)) ? "added" : "unreadable";
    }
  }
}

/** Takes inkling's entry out of one AI app, and leaves the rest of its settings as they were. */
export async function disconnectAiApp(app: AiApp, host: AiAppHost): Promise<AiConnection> {
  if (app === "claude-code") {
    const args = ["mcp", "remove", "--scope", "user", "inkling"];
    return runClaudeCode(host, args, "removed");
  }
  return (await write(await settingsOf(app, host), undefined)) ? "removed" : "unreadable";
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

// Claude Code's settings file is its own to write, so changes go through its command. An app
// opened from the dock has a short PATH, so where the installers put it is checked too, and
// when it still cannot be run the user gets the command to paste.
async function runClaudeCode(
  host: AiAppHost,
  args: string[],
  done: "added" | "removed",
): Promise<AiConnection> {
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
    if (done === "added")
      await host.run(claude, ["mcp", "remove", "--scope", "user", "inkling"]).catch(() => {});
    const ran = await host.run(claude, args).then(
      () => true,
      () => false,
    );
    if (ran) return done;
  }
  await host.copy(["claude", ...args].map((word) => shellWord(word, host.platform)).join(" "));
  return "copied";
}

const addWithClaudeCode = (setup: AgentSetup, host: AiAppHost) =>
  runClaudeCode(
    host,
    [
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
    ],
    "added",
  );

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

/** Puts `entry` under `inkling`, or takes it out. False when the file was left alone. */
async function write(settings: Settings, entry: Entry | undefined) {
  const text = await textOf(settings.file);
  if (!text && !entry) return true;
  const next =
    settings.format === "toml"
      ? nextToml(text, entry)
      : // VS Code adds inkling through its own link, so only removal edits its file.
        settings.format === "jsonc" && !entry
        ? withoutInkling(text, settings.key)
        : nextJson(text, settings.key, entry);
  if (next === null) return false;
  await replaceFile(settings.file, next);
  return true;
}

function nextJson(text: string, key: string, entry: Entry | undefined) {
  let settings: unknown = {};
  try {
    if (text.trim()) settings = JSON.parse(text);
  } catch {
    return null;
  }
  if (!isRecord(settings)) return null;
  const servers = settings[key] ?? {};
  if (!isRecord(servers)) return null;
  const { inkling: _, ...others } = servers;
  const next = { ...settings, [key]: entry ? { ...servers, inkling: entry } : others };
  return `${JSON.stringify(next, null, /^[ \t]+/mu.exec(text)?.[0] ?? 2)}\n`;
}

const comments = /("(?:\\.|[^"\\])*")|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu;
const trailingCommas = /("(?:\\.|[^"\\])*")|,(?=\s*[}\]])/gu;

/** Turns what `pattern` matches to spaces, apart from strings, so the rest keeps its place. */
const blank = (text: string, pattern: RegExp) =>
  text.replace(pattern, (match, string?: string) =>
    string === undefined ? match.replace(/[^\n]/gu, (char) => " ".repeat(char.length)) : string,
  );

// Comments go first, so a comma's look ahead has only spaces to cross.
const asJson = (text: string) => blank(blank(text, comments), trailingCommas);

const parseJsonc = (text: string) => JSON.parse(asJson(text)) as Record<string, unknown>;

/** Cuts inkling's entry out of the text, which keeps the user's comments. Null if it cannot. */
function withoutInkling(text: string, key: string) {
  try {
    const expected = parseJsonc(text);
    const servers = expected[key];
    if (!isRecord(servers) || servers.inkling === undefined) return text;
    delete servers.inkling;
    const json = asJson(text);
    for (const name of json.matchAll(/"inkling"\s*:\s*(?=\{)/gu)) {
      let depth = 0;
      let end = name.index + name[0].length;
      for (const brace of json.slice(end).matchAll(/"(?:\\.|[^"\\])*"|[{}]/gu)) {
        if (brace[0] === "{") depth += 1;
        else if (brace[0] === "}" && --depth === 0) {
          end += brace.index + 1;
          break;
        }
      }
      end += /^\s*,/u.exec(text.slice(end))?.[0].length ?? 0;
      // Takes the whole lines when nothing else is on them.
      const before = text.slice(0, name.index).replace(/(?<=\n)[ \t]+$/u, "");
      let after = text.slice(end);
      if (before.endsWith("\n")) after = after.replace(/^[ \t]*(?:\/\/[^\n]*)?\r?\n/u, "");
      const next = before + after;
      // Another "inkling" elsewhere in the file fails this.
      if (isDeepStrictEqual(parseJsonc(next), expected)) return next;
    }
    return null;
  } catch {
    return null;
  }
}

const ourTable = /^\s*\[\s*mcp_servers\s*\.\s*(?:inkling|"inkling"|'inkling')\s*[.\]]/u;

/** A TOML file's settings, with inkling's entry apart from everything else in it. */
function split(toml: string) {
  const { mcp_servers: servers = {}, ...rest } = parse(toml);
  if (!isRecord(servers)) throw new Error("mcp_servers is not a table");
  const { inkling, ...kept } = servers;
  return { inkling, others: { rest, kept } };
}

// Edits the text rather than writing the parsed file back, which would drop the user's comments.
function nextToml(text: string, entry: Entry | undefined) {
  const lines: string[] = [];
  let inside = false;
  // Comments and blank lines at the end of inkling's table belong to what follows it.
  let pending: string[] = [];
  const keepComments = () => {
    if (pending.some((line) => line.trim())) lines.push(...pending);
    pending = [];
  };
  for (const line of text.split("\n")) {
    if (/^\s*\[/u.test(line)) {
      inside = ourTable.test(line);
      if (!inside) keepComments();
    }
    if (!inside) lines.push(line);
    else if (/^\s*(?:#|$)/u.test(line)) pending.push(line);
    else pending = [];
  }
  keepComments();
  const kept = lines.join("\n").trimEnd();
  const added = entry ? stringify({ mcp_servers: { inkling: entry } }) : "";
  const next = `${[kept, added.trimEnd()].filter(Boolean).join("\n\n")}\n`;
  try {
    // Catches what the line filter cannot, such as an entry written inline.
    const before = split(text);
    const after = split(next);
    if (!isDeepStrictEqual(before.others, after.others)) return null;
    // The parser's tables have no prototype; a clone does, as `entry` has.
    return isDeepStrictEqual(structuredClone(after.inkling), entry) ? next : null;
  } catch {
    return null;
  }
}
