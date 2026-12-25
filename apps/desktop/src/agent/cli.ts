import { agentPageLimit } from "@inkling/contracts/agent";
import { statSync } from "node:fs";
import { readFile, writeFile } from "node:fs/promises";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { type AgentSession, createAgentSession } from "./connect.ts";
import { commandLibraryDirectory } from "./library-directory.ts";
import { shellWord } from "./shell-word.ts";
import { BadInput, checkDetails, dated, toFilters } from "./view.ts";

// inkling from a terminal, and as an MCP server for AI tools. It runs on the app's own runtime
// as Node, asks the library's background service, and never opens the database itself.

process.removeAllListeners("warning");

const version = process.env.INKLING_VERSION ?? "development";
const maxFileBytes = 50 * 1024 * 1024;

const help = `inkling ${version}

  inkling search <words>      Find saved items.
  inkling list                The newest saved items.
  inkling get <id>            Everything about one item.
  inkling file <id>           Copy the file an item keeps into this folder.
  inkling spaces              Your Spaces.
  inkling add <link|file>     Save a link or a file.
  inkling add --note <text>   Save a note. "-" reads it from the input.
  inkling add --quote <text>  Save a quote, with --attribution and --url.
  inkling mcp                 Serve these to an AI tool over MCP.

    --kind <kind>             For search and list: only one kind, such as Article or Image.
    --space <name>            For search and list: only what is in one Space.
    --since, --until <date>   For search and list: by the day saved, like 2026-03-31.
    --limit <number>          At most ${agentPageLimit}.
    --cursor <cursor>         The next page of a list.
    --offset <number>         The next part of a long item's text.
    --title <title>           A title for what you add.
    --out <path>              Where "file" writes.
    --json                    Answer as JSON.
    --library-directory <dir> Another library than the one inkling opens.

Reading and saving are each off until you turn them on in inkling's Settings, under AI tools.
`;

// Saved text often comes from web pages, and must not be able to drive the terminal.
const printable = (text: string) =>
  text.replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/gu, "");
const say = (text: string) => process.stdout.write(`${printable(text)}\n`);
const sayJson = (value: unknown) =>
  process.stdout.write(
    `${JSON.stringify(value, null, 2).replace(/[\u007f-\u009f]/gu, (character) => `\\u00${character.charCodeAt(0).toString(16)}`)}\n`,
  );

const options = {
  json: { type: "boolean" },
  kind: { type: "string" },
  space: { type: "string" },
  since: { type: "string" },
  until: { type: "string" },
  limit: { type: "string" },
  cursor: { type: "string" },
  offset: { type: "string" },
  title: { type: "string" },
  note: { type: "string" },
  quote: { type: "string" },
  attribution: { type: "string" },
  url: { type: "string" },
  out: { type: "string" },
  "library-directory": { type: "string" },
  help: { type: "boolean", short: "h" },
  version: { type: "boolean", short: "v" },
} as const;

type Values = ReturnType<
  typeof parseArgs<{ options: typeof options; allowPositionals: true }>
>["values"];

// What each command reads besides `--json` and `--library-directory`. Another option is a
// mistake, and a command that ran without it would look as if it had done what was asked.
const narrows = ["kind", "space", "since", "until", "limit"] as const;
const takes: Record<string, ReadonlyArray<string>> = {
  search: narrows,
  list: [...narrows, "cursor"],
  get: ["offset"],
  file: ["out"],
  spaces: [],
  add: ["title", "note", "quote", "attribution", "url"],
  mcp: [],
};

function count(value: string | undefined, name: string) {
  if (value === undefined) return undefined;
  if (!/^\d+$/u.test(value)) throw new BadInput(`${name} takes a number.`);
  return Number(value);
}

type Listed = { id: string; kind: string; title: string; url: string | null; savedAt: number };

function printList(items: ReadonlyArray<Listed & { excerpt: string }>) {
  if (!items.length) return say("Nothing found.");
  for (const item of items) {
    const saved = new Date(item.savedAt).toLocaleDateString();
    say(`${item.id}  ${item.kind}  ${saved}  ${item.title.replaceAll("\n", " ") || "(untitled)"}`);
    const detail = item.url ?? item.excerpt.replaceAll("\n", " ").slice(0, 100);
    if (detail) say(`    ${detail}`);
  }
}

async function add(session: AgentSession, values: Values, positionals: string[]) {
  const given = [values.note !== undefined, values.quote !== undefined, positionals.length > 0];
  if (given.filter(Boolean).length !== 1 || positionals.length > 1)
    throw new BadInput("Add one thing: a link, a file, --note or --quote.");
  const words = async (value: string) => {
    if (value !== "-") return value;
    let text = "";
    for await (const chunk of process.stdin.setEncoding("utf8")) text += chunk;
    return text;
  };
  const { title, attribution, url } = values;
  const details = { title, attribution, source: url };
  if (values.note !== undefined || values.quote !== undefined)
    checkDetails(values.note !== undefined ? "note" : "quote", details);
  if (values.note !== undefined)
    return session.call("agentSaveNote", { text: await words(values.note), title });
  if (values.quote !== undefined)
    return session.call("agentSaveQuote", {
      text: await words(values.quote),
      attribution,
      url,
    });
  const [target] = positionals;
  if (!/^https?:\/\//iu.test(target)) {
    const file = statSync(target, { throwIfNoEntry: false });
    if (file?.isFile()) {
      checkDetails("file", details);
      if (file.size > maxFileBytes) throw new BadInput("That file is over the 50 MB limit.");
      return session.call("agentSaveFile", {
        fileName: basename(target),
        bytes: new Uint8Array(await readFile(target)),
      });
    }
    if (file || /^[.~/\\]/u.test(target)) throw new BadInput(`There is no file ${target}.`);
  }
  checkDetails("link", details);
  return session.call("agentSaveLink", { url: target, title });
}

async function run(
  session: AgentSession,
  command: string,
  positionals: string[],
  values: Values,
  /** What a command printed for the user to run next needs, to ask the same library. */
  library: string,
) {
  const limit = count(values.limit, "--limit");
  const [id] = positionals;
  const needsId = () => {
    if (positionals.length !== 1) throw new BadInput(`Use: inkling ${command} <id>`);
    return id;
  };
  const noArguments = () => {
    if (positionals.length) throw new BadInput(`inkling ${command} takes no arguments.`);
  };

  if (command === "search") {
    const query = positionals.join(" ");
    if (!query.trim()) throw new BadInput("Use: inkling search <words>");
    const filters = await toFilters(session, values);
    const { items } = await session.call("agentSearch", { query, limit, ...filters });
    return values.json ? sayJson({ items: items.map(dated) }) : printList(items);
  }
  if (command === "list") {
    noArguments();
    const filters = await toFilters(session, values);
    const page = await session.call("agentList", { cursor: values.cursor, limit, ...filters });
    if (values.json) return sayJson({ items: page.items.map(dated), next: page.next });
    printList(page.items);
    // The next page is of the same list only when it is narrowed the same way.
    const narrowing = narrows
      .map((name) => (values[name] === undefined ? "" : ` --${name} ${shellWord(values[name])}`))
      .join("");
    if (page.next) say(`\nMore: inkling list${narrowing} --cursor ${page.next}${library}`);
    return;
  }
  if (command === "get") {
    const item = await session.call("agentItem", {
      id: needsId(),
      textOffset: count(values.offset, "--offset"),
    });
    if (values.json) return sayJson(dated(item));
    say(
      `${item.title || "(untitled)"}\n${item.kind}, saved ${new Date(item.savedAt).toLocaleString()}`,
    );
    if (item.url) say(item.url);
    if (item.attribution) say(`By ${item.attribution}`);
    if (item.spaces.length) say(`In ${item.spaces.join(", ")}`);
    if (item.file) say(`File: ${item.file.name} (copy it with: inkling file ${item.id}${library})`);
    if (item.note) say(`\nYour note:\n${item.note}`);
    if (item.text) say(`\n${item.text}`);
    if (item.nextTextOffset !== null)
      say(`\nMore: inkling get ${item.id} --offset ${item.nextTextOffset}${library}`);
    return;
  }
  if (command === "file") {
    const file = await session.call("agentFile", { id: needsId() });
    const name = basename(file.fileName);
    const folder = values.out && statSync(values.out, { throwIfNoEntry: false })?.isDirectory();
    const path = resolve(values.out ? (folder ? join(values.out, name) : values.out) : name);
    await writeFile(path, file.bytes, { flag: "wx" }).catch((error: NodeJS.ErrnoException) => {
      throw new BadInput(
        error.code === "EEXIST"
          ? `${path} is already there. Pass --out to write somewhere else.`
          : `Could not write ${path}: ${error.message}`,
      );
    });
    return values.json ? sayJson({ path }) : say(path);
  }
  if (command === "spaces") {
    noArguments();
    const spaces = await session.call("agentSpaces", {});
    if (values.json) return sayJson({ spaces });
    if (!spaces.length) return say("You have no Spaces.");
    for (const space of spaces)
      say(`${space.id}  ${space.name}${space.smart ? "  (Smart Space)" : `  ${space.itemCount}`}`);
    return;
  }
  if (command === "add") {
    const saved = await add(session, values, positionals);
    if (values.json) return sayJson(saved);
    return say(
      `${{ created: "Saved", existing: "Already saved", restored: "Brought back from the Trash" }[saved.status]}: ${saved.id}`,
    );
  }
  throw new BadInput(help);
}

async function main(argv: string[]) {
  const { values, positionals } = parseArgs({ args: argv, options, allowPositionals: true });
  const [command, ...rest] = positionals;
  if (values.version) return say(`inkling ${version}`);
  if (values.help || !command || command === "help") return say(help);
  const stray = Object.keys(values).find(
    (name) => name !== "json" && name !== "library-directory" && !takes[command]?.includes(name),
  );
  if (stray && takes[command]) throw new BadInput(`inkling ${command} does not take --${stray}.`);
  const connection = {
    libraryDirectory: commandLibraryDirectory(values["library-directory"]),
    bundleDirectory: fileURLToPath(new URL(".", import.meta.url)),
    version,
  };
  if (command === "mcp") {
    if (rest.length) throw new BadInput("inkling mcp takes no arguments.");
    const { serveMcp } = await import("./mcp.ts");
    return serveMcp({ session: createAgentSession(connection), version });
  }
  const library = values["library-directory"]
    ? ` --library-directory ${shellWord(connection.libraryDirectory)}`
    : "";
  const session = createAgentSession(connection);
  try {
    await run(session, command, rest, values, library);
  } finally {
    await session.close();
  }
}

// A pipe that closes early, as in `inkling list | head`, is not a failure.
process.stdout.on("error", (error: NodeJS.ErrnoException) => {
  if (error.code === "EPIPE") process.exit(0);
  throw error;
});

try {
  await main(process.argv.slice(2));
} catch (error) {
  process.stderr.write(`${printable(error instanceof Error ? error.message : String(error))}\n`);
  process.exitCode = 1;
}
