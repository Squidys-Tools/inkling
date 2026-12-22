import { appSchema, checkLibrary, type LibraryCheck } from "@inkling/library/library-check";
import { captureCompanionPort, captureReceiverPorts } from "@inkling/contracts/capture";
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
import { arch, release, tmpdir, totalmem } from "node:os";
import { join } from "node:path";

const repository = "https://github.com/Squidys-Tools/inkling";
const megabytes = (bytes: number) =>
  bytes < 1024 ** 2 ? "less than 1 MB" : `${Math.round(bytes / 1024 ** 2)} MB`;

export type TriageSource = {
  version: string;
  commit: string;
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

function describeLibrary(check: LibraryCheck) {
  if (!check.opened) return [`- The database cannot be opened: ${check.reason}`];
  const list = (counts: { name: string; count: number }[]) =>
    counts.map(({ name, count }) => `${name} ${count}`).join(", ") || "none";
  return [
    `- Schema: ${check.schema} (this version of inkling writes ${appSchema})`,
    `- SQLite's quick check: ${check.integrity}`,
    `- Items by kind: ${list(check.items)}; archived: ${check.archived}`,
    `- Background jobs by state: ${list(check.jobs)}`,
    `- Search index: ${check.searchIndexPending ? "still being built" : "complete"}`,
    ...(check.failures.length > 0
      ? [
          "- Failed jobs, most common first:",
          ...check.failures.map(({ name, count }) => `  - ${count} × ${name}`),
        ]
      : []),
  ];
}

/** What the guide needs to know of this computer. Apart from the folders at the end, it can be shared. */
async function describeMachine(source: TriageSource, logs: string[]) {
  const { libraryDirectory } = source;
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
  const disk = await statfs(libraryDirectory).then(
    ({ bavail, bsize }) => megabytes(bavail * bsize),
    () => "unknown",
  );
  return [
    "# This computer",
    "",
    "Written by `inkling triage`. It holds counts and settings, nothing the user saved. The folder names at the end can hold the user's name, so keep those out of anything public.",
    "",
    `- inkling: ${source.version}, commit ${source.commit}`,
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
    `- Database: ${await size("library.sqlite3")}, not yet merged into it: ${await size("library.sqlite3-wal")}`,
    ...describeLibrary(checkLibrary(file("library.sqlite3"))),
    "",
    "## Files",
    "",
    `- Logs, copied beside this file into \`logs/\`: ${logs.length > 0 ? logs.join(", ") : "none were found"}`,
    `- The live logs, to read again after the user repeats the problem: \`${join(libraryDirectory, "logs")}\``,
    `- The library folder. **Never open anything in it but \`logs\`:** \`${libraryDirectory}\``,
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
