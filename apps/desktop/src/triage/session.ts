import type { LibraryCheck } from "@inkling/library/library-check";
import { captureCompanionPort, captureReceiverPorts } from "@inkling/contracts/capture";
import { existsSync } from "node:fs";
import {
  copyFile,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  stat,
  statfs,
  writeFile,
} from "node:fs/promises";
import { arch, homedir, release, tmpdir, totalmem } from "node:os";
import { join } from "node:path";
import { findInstalledApp, lastStart } from "./installed-app.ts";

const repository = "https://github.com/Squidys-Tools/inkling";
const megabytes = (bytes: number) =>
  bytes < 1024 ** 2 ? "less than 1 MB" : `${Math.round(bytes / 1024 ** 2)} MB`;

export type TriageSource = {
  /** This command's own build. */
  version: string;
  commit: string;
  /** Whether that build is the installed app too, or a copy from npm that only looks at it. */
  isApp: boolean;
  /** What the user typed to get here, so the guide can tell them how to come back. */
  launchedAs: string;
  libraryDirectory: string;
  playbook: string;
};

/** What answers on a port inkling listens on: nothing at all, inkling, or another program. */
async function answers(port: number) {
  try {
    await fetch(`http://127.0.0.1:${port}/v1/health`, { signal: AbortSignal.timeout(500) });
    return true;
  } catch {
    return false;
  }
}

async function readSettings(path: string) {
  try {
    const value: unknown = JSON.parse(await readFile(path, "utf8"));
    return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "ENOENT" ? {} : null;
  }
}

const onOff = (settings: Record<string, unknown> | null) =>
  settings === null ? "its settings file cannot be read" : settings.enabled === true ? "on" : "off";

function updateChannel(settings: Record<string, unknown> | null) {
  if (settings === null) return "its settings file cannot be read";
  const { channel } = settings;
  return channel === "latest" || channel === "nightly" ? channel : "the one it was installed from";
}

/** The logs, copied so the agent needs nothing outside its own folder. */
async function copyLogs(libraryDirectory: string, target: string) {
  await mkdir(target, { recursive: true });
  const logs = join(libraryDirectory, "logs");
  const names = (await readdir(logs).catch(() => [])).filter((name) => name.endsWith(".log"));
  const copied: string[] = [];
  for (const [from, name] of [
    ...names.map((name) => [join(logs, name), name]),
    [join(tmpdir(), "inkling-setup.log"), "inkling-setup.log"],
  ]) {
    const done = await copyFile(from, join(target, name)).then(
      () => true,
      () => false,
    );
    if (done) copied.push(name);
  }
  return copied.sort();
}

function describeLibrary(check: LibraryCheck, appSchema: number, isApp: boolean) {
  if (!check.opened) return [`- The database cannot be opened: ${check.reason}`];
  const list = (counts: { name: string; count: number }[]) =>
    counts.map(({ name, count }) => `${name} ${count}`).join(", ") || "none";
  const { schema, integrity, contents } = check;
  return [
    isApp
      ? `- Schema: ${schema} (this version of inkling writes ${appSchema})`
      : `- Schema: ${schema}${schema === appSchema ? "" : `. This command knows ${appSchema}, which only means that it and the installed inkling are different versions`}`,
    `- SQLite's quick check: ${integrity}`,
    ...("reason" in contents
      ? [
          `- Its items and jobs could not be counted${schema === appSchema ? "" : ", which the other schema can explain"}: ${contents.reason}`,
        ]
      : [
          `- Items by kind: ${list(contents.items)}; archived: ${contents.archived}`,
          `- Background jobs by state: ${list(contents.jobs)}`,
          `- Search index: ${contents.searchIndexPending ? "still being built" : "complete"}`,
          ...(contents.failures.length > 0
            ? [
                "- Failed jobs, most common first:",
                ...contents.failures.map(({ name, count }) => `  - ${count} × ${name}`),
              ]
            : []),
        ]),
  ];
}

async function readLibrary(path: string, isApp: boolean) {
  try {
    // Loaded here because an older Node.js than inkling's own has no SQLite.
    const { appSchema, checkLibrary } = await import("@inkling/library/library-check");
    return describeLibrary(checkLibrary(path), appSchema, isApp);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "ERR_UNKNOWN_BUILTIN_MODULE") throw error;
    return [
      `- The database was not checked: that needs Node.js 22.13 or later, and this is ${process.version}. It says nothing about the library.`,
    ];
  }
}

/** Which inkling this is about, and where it is. Apart from the app itself, only its files can say. */
function describeApp({ version, commit, isApp, libraryDirectory }: TriageSource) {
  if (isApp) return { lines: [`- inkling: ${version}, commit ${commit}`], directory: null };
  const app = findInstalledApp();
  const start = lastStart(join(libraryDirectory, "logs"));
  const found = app
    ? `${app.version ?? "found, version unknown"}${app.problem ? `. **Its files are not as they should be:** ${app.problem}` : ""}`
    : "not found where its installers put it. It may be an AppImage or in another folder: ask";
  return {
    lines: [
      `- Installed inkling: ${found}`,
      `- Last start in its log: ${start ? `${start.version}, commit ${start.commit ?? "unknown"}, at ${start.at}` : "none"}`,
      `- This command: a separate copy, version ${version}, commit ${commit}. It is not the inkling with the problem.`,
    ],
    directory: app?.directory ?? null,
  };
}

/** What the guide needs to know of this computer. Apart from the folders at the end, it can be shared. */
async function describeMachine(source: TriageSource, logs: string[]) {
  const { libraryDirectory } = source;
  const hasLibrary = existsSync(libraryDirectory);
  const installed = describeApp(source);
  const file = (name: string) => join(libraryDirectory, name);
  const size = (name: string) =>
    stat(file(name)).then(
      (info) => megabytes(info.size),
      () => "missing",
    );
  const [app, companion, updates, web, remote, autoImport, companionSettings] = await Promise.all([
    Promise.all(captureReceiverPorts.map(answers)).then((found) =>
      captureReceiverPorts.filter((_, index) => found[index]),
    ),
    answers(captureCompanionPort),
    readSettings(file("updates.json")),
    readSettings(file("web-access.json")),
    readSettings(file("remote-access.json")),
    readSettings(file("screenshot-import.json")),
    readSettings(file("companion.json")),
  ]);
  const disk = await statfs(hasLibrary ? libraryDirectory : homedir()).then(
    ({ bavail, bsize }) => megabytes(bavail * bsize),
    () => "unknown",
  );
  return [
    "# This computer",
    "",
    "Written by `inkling triage`. It holds counts and settings, nothing the user saved. The folder names at the end can hold the user's name, so keep those out of anything public.",
    "",
    ...installed.lines,
    `- Update channel: ${updateChannel(updates)}`,
    `- System: ${process.platform} ${release()} ${arch()}, ${megabytes(totalmem())} of memory`,
    `- Free disk space: ${disk}`,
    `- Something answers on inkling's port: ${app.length > 0 ? `yes, ${app.join(" and ")}, so inkling is probably running` : "no, so inkling is probably closed"}`,
    `- Capture companion: ${onOff(companionSettings)}, ${companion ? "answering" : "not answering"}`,
    `- Web access: ${onOff(web)}; Reach from anywhere: ${onOff(remote)}; auto-import: ${onOff(autoImport)}`,
    `- Started with: \`${source.launchedAs} triage\``,
    `- Source: ${repository}`,
    "",
    "## Library",
    "",
    ...(hasLibrary
      ? [
          `- Database: ${await size("library.sqlite3")}, not yet merged into it: ${await size("library.sqlite3-wal")}`,
          ...(await readLibrary(file("library.sqlite3"), source.isApp)),
        ]
      : [
          "- There is no library folder. Either inkling has never started on this account, or its library is somewhere else.",
        ]),
    "",
    "## Files",
    "",
    `- Logs, copied beside this file into \`logs/\`: ${logs.length > 0 ? logs.join(", ") : "none were found"}`,
    `- The live logs, to read again after the user repeats the problem: \`${join(libraryDirectory, "logs")}\``,
    `- The library folder. **Never open anything in it but \`logs\`:** \`${libraryDirectory}\``,
    ...(installed.directory ? [`- The installed app: \`${installed.directory}\``] : []),
    "",
  ].join("\n");
}

/**
 * Writes the folder an agent works in: the guide, facts about this computer and copies of the logs.
 * It is a new private folder in the system's temporary one, outside the library, so an agent that
 * may read its own folder still cannot read the library.
 */
export async function writeTriageSession(source: TriageSource) {
  const directory = await mkdtemp(join(tmpdir(), "inkling-triage-"));
  const logs = await copyLogs(source.libraryDirectory, join(directory, "logs"));
  await writeFile(join(directory, "PLAYBOOK.md"), source.playbook);
  await writeFile(join(directory, "context.md"), await describeMachine(source, logs));
  return directory;
}
