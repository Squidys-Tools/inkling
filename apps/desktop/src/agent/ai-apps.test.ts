import { afterEach, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parse } from "smol-toml";
import { type AiAppHost, connectAiApp, connectedAiApps, disconnectAiApp } from "./ai-apps.ts";
import { shellWord } from "./shell-word.ts";

const homes: string[] = [];
afterEach(() => {
  for (const home of homes.splice(0)) rmSync(home, { recursive: true, force: true });
});

const setup = {
  command: "/Apps/My Apps/inkling",
  args: ["mcp", "--library-directory", "/My Library"],
  env: { ELECTRON_RUN_AS_NODE: "1" },
};

function computer(overrides: Partial<AiAppHost> = {}) {
  const home = mkdtempSync(join(tmpdir(), "inkling-ai-apps-"));
  homes.push(home);
  const opened: string[] = [];
  const copied: string[] = [];
  const host: AiAppHost = {
    platform: "linux",
    home,
    appData: join(home, ".config"),
    env: {},
    hasLinkHandler: () => true,
    openLink: async (url) => void opened.push(url),
    run: async () => {},
    copy: (text) => void copied.push(text),
    ...overrides,
  };
  const write = (path: string, text: string) => {
    mkdirSync(join(home, path, ".."), { recursive: true });
    writeFileSync(join(home, path), text);
  };
  const read = (path: string) => readFileSync(join(home, path), "utf8");
  return { host, home, opened, copied, write, read };
}

test("a JSON settings file keeps the user's other servers and settings", async () => {
  const { host, write, read } = computer();
  const file = ".config/Claude/claude_desktop_config.json";
  write(file, '{"theme":"dark","mcpServers":{"other":{"command":"x"}}}');
  expect(await connectAiApp("claude", setup, host)).toBe("added");
  expect(JSON.parse(read(file))).toEqual({
    theme: "dark",
    mcpServers: { other: { command: "x" }, inkling: setup },
  });
});

test("a settings file that does not read is left alone", async () => {
  const { host, write, read } = computer();
  write(".config/Claude/claude_desktop_config.json", "{ // mine\n");
  expect(await connectAiApp("claude", setup, host)).toBe("unreadable");
  expect(read(".config/Claude/claude_desktop_config.json")).toBe("{ // mine\n");

  write(".codex/config.toml", 'mcp_servers = { inkling = { command = "old" } }\n');
  expect(await connectAiApp("codex", setup, host)).toBe("unreadable");
  expect(read(".codex/config.toml")).toBe('mcp_servers = { inkling = { command = "old" } }\n');
});

test("a TOML settings file keeps comments and replaces only inkling's entry", async () => {
  const { host, write, read } = computer();
  write(
    ".codex/config.toml",
    [
      "# my settings",
      'model = "x"',
      "",
      "[mcp_servers.inkling]",
      'command = "old"',
      "[mcp_servers.inkling.env]",
      'STALE = "1"',
      "",
      "[mcp_servers.other] # keep",
      'command = "y"',
      "",
    ].join("\n"),
  );
  expect(await connectAiApp("codex", setup, host)).toBe("added");
  const text = read(".codex/config.toml");
  expect(text).toContain("# my settings");
  expect(text).toContain("[mcp_servers.other] # keep");
  expect(parse(text)).toEqual({
    model: "x",
    mcp_servers: { other: { command: "y" }, inkling: setup },
  });
});

test("an app that is not there is reported and nothing is created", async () => {
  const { host, home, opened } = computer({ hasLinkHandler: () => false });
  for (const app of ["claude", "codex", "grok", "antigravity", "cursor"] as const)
    expect(await connectAiApp(app, setup, host)).toBe("missing");
  expect(existsSync(join(home, ".codex"))).toBe(false);
  expect(opened).toEqual([]);
});

test("the Microsoft Store Claude on Windows gets its redirected folder", async () => {
  const { host, home, write, read } = computer({ platform: "win32" });
  host.env = { LOCALAPPDATA: join(home, "Local") };
  const folder = "Local/Packages/Claude_abc/LocalCache/Roaming/Claude";
  write(`${folder}/claude_desktop_config.json`, "{}");
  expect(await connectAiApp("claude", setup, host)).toBe("added");
  expect(JSON.parse(read(`${folder}/claude_desktop_config.json`)).mcpServers.inkling).toEqual(
    setup,
  );
});

test("install links carry the whole server", async () => {
  const { host, opened } = computer();
  for (const app of ["cursor", "vscode", "lmstudio"] as const)
    expect(await connectAiApp(app, setup, host)).toBe("opened");
  const [cursor, vscode, lmstudio] = opened.map((url) => url.slice(url.indexOf("?") + 1));
  const decoded = (query: string) =>
    JSON.parse(Buffer.from(new URLSearchParams(query).get("config")!, "base64").toString());
  expect(decoded(cursor!)).toEqual(setup);
  expect(decoded(lmstudio!)).toEqual(setup);
  expect(JSON.parse(decodeURIComponent(vscode!))).toEqual({
    name: "inkling",
    type: "stdio",
    ...setup,
  });
});

test("Claude Code gets the command to paste when its program cannot be run", async () => {
  const { host, copied, write } = computer({
    run: async () => {
      throw new Error("no");
    },
  });
  write(".local/bin/claude", "");
  // A path a shell would otherwise read into has to arrive as it is.
  const awkward = { ...setup, args: ["mcp", "--library-directory", "/$HOME's `id`"] };
  expect(await connectAiApp("claude-code", awkward, host)).toBe("copied");
  expect(copied).toEqual([
    "claude mcp add --scope user --env ELECTRON_RUN_AS_NODE=1 --transport stdio inkling -- " +
      "'/Apps/My Apps/inkling' mcp --library-directory '/$HOME'\\''s `id`'",
  ]);
});

test("a Space name in a command to paste on Windows keeps its quotes and signs", () => {
  expect(shellWord("My Birds", "win32")).toBe('"My Birds"');
  expect(shellWord('Saved "drafts"', "win32")).toBe(`'Saved "drafts"'`);
  expect(shellWord("Bob's $5", "win32")).toBe("'Bob''s $5'");
});

test("disconnecting takes out only inkling, and the switches follow the files", async () => {
  const { host, write, read } = computer();
  const json = ".cursor/mcp.json";
  write(
    json,
    '{\n\t"mcpServers": { "inkling": { "command": "x" }, "other": { "command": "y" } }\n}',
  );
  const toml = ".grok/config.toml";
  write(
    toml,
    '# mine\n[mcp_servers.inkling]\ncommand = "x"\n\n# how it looks\n[ui]\ntheme = "dark"\n',
  );
  expect(await connectedAiApps(host)).toEqual(["grok", "cursor"]);

  expect(await disconnectAiApp("cursor", host)).toBe("removed");
  expect(await disconnectAiApp("grok", host)).toBe("removed");
  expect(JSON.parse(read(json))).toEqual({ mcpServers: { other: { command: "y" } } });
  expect(read(toml)).toBe('# mine\n\n# how it looks\n[ui]\ntheme = "dark"\n');
  expect(await connectedAiApps(host)).toEqual([]);
});

test("disconnecting Claude Code asks its command, or gives the user the line", async () => {
  const ran: string[][] = [];
  const { host, copied, write } = computer({ run: async (_, args) => void ran.push(args) });
  expect(await disconnectAiApp("claude-code", host)).toBe("copied");
  expect(copied).toEqual(["claude mcp remove --scope user inkling"]);
  write(".local/bin/claude", "");
  expect(await disconnectAiApp("claude-code", host)).toBe("removed");
  expect(ran).toEqual([["mcp", "remove", "--scope", "user", "inkling"]]);
});

test("VS Code's settings can hold comments and trailing commas, which stay", async () => {
  const { host, write, read } = computer();
  const file = ".config/Code/User/mcp.json";
  write(
    file,
    [
      "{",
      "  // my servers 🐙",
      '  "servers": {',
      '    "inkling": {',
      '      "command": "x",',
      '      "args": ["mcp", "}"], // old',
      "    },",
      "    /* keep */",
      '    "other": { "url": "http://localhost/*" },',
      "  },",
      "}",
      "",
    ].join("\n"),
  );
  expect(await connectedAiApps(host)).toEqual(["vscode"]);
  expect(await disconnectAiApp("vscode", host)).toBe("removed");
  expect(read(file)).toBe(
    [
      "{",
      "  // my servers 🐙",
      '  "servers": {',
      "    /* keep */",
      '    "other": { "url": "http://localhost/*" },',
      "  },",
      "}",
      "",
    ].join("\n"),
  );
  expect(await connectedAiApps(host)).toEqual([]);
});
