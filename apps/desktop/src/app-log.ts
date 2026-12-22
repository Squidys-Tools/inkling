import {
  launchStep,
  log,
  LOG_STARTED,
  type LogRecord,
  logUncaughtErrors,
  sendLogTo,
} from "@inkling/rpc-electron/log";
import { lastRunClosed, type LogSource, openLog, readOutput } from "@inkling/rpc-electron/log-file";
import { describePrintedError } from "@inkling/rpc-electron/log-text";
import { app, shell, type UtilityProcess, type WebContents } from "electron";
import { readFile } from "node:fs/promises";
import { arch, cpus, release, totalmem } from "node:os";
import { join } from "node:path";

/**
 * When Windows, macOS or Linux created this process. The time from here to the first line of
 * main's code is Electron's own start and whatever scans the app before it runs.
 */
export function processCreatedAt() {
  const ran = Math.round(performance.timeOrigin);
  const created = Math.round(process.getCreationTime() ?? ran);
  return created <= ran && ran - created < 600_000 ? created : ran;
}

let startedAt: number | undefined;
let file: ReturnType<typeof openLog> | undefined;

const write = (source: LogSource, record: LogRecord) => file?.write(source, record);

/**
 * Opens the log in the library's folder. Only the app that holds the single-instance lock may
 * call it: a second launch hands over to this one, which records it.
 */
export function startAppLog({
  libraryDirectory,
  createdAt,
  pageUrl,
  background,
}: {
  libraryDirectory: string;
  createdAt: number;
  pageUrl: string;
  /** A launch that opens no window, to take in captures. */
  background: boolean;
}) {
  startedAt = createdAt;
  const directory = join(libraryDirectory, "logs");
  const closed = lastRunClosed(directory);
  file = openLog({
    directory,
    echo: app.isPackaged ? undefined : (text) => process.stderr.write(text),
  });
  sendLogTo((record) => write("app", record), startedAt);
  const zone = -new Date().getTimezoneOffset() / 60;
  launchStep("inkling started", {
    version: app.getVersion(),
    commit: process.env.INKLING_COMMIT,
    packaged: app.isPackaged,
    system: `${process.platform}-${release()}-${arch()}`,
    electron: process.versions.electron,
    cores: cpus().length,
    memory: `${Math.round(totalmem() / 1024 ** 3)}GB`,
    utc: `${zone < 0 ? "" : "+"}${zone}`,
    background,
  });
  if (closed === false) log("warn", "the last run ended without closing");
  logUncaughtErrors();
  process.on("exit", (code) => log("info", "inkling closed", { code }));
  app.on("web-contents-created", (_event, contents) => logPage(contents, pageUrl));
  app.on("child-process-gone", (_event, { type, reason, exitCode, name }) => {
    if (reason !== "clean-exit")
      log("error", "a process stopped", { type, name, reason, code: exitCode });
  });
}

function logPage(contents: WebContents, pageUrl: string) {
  contents.on("console-message", ({ level, message, sourceId, lineNumber }) => {
    // Videos and posts the user opened report on themselves; only inkling's own page counts.
    if ((level !== "error" && level !== "warning") || !sourceId.startsWith(pageUrl)) return;
    const script = /[\w.-]+\.js$/u.exec(sourceId)?.[0];
    write("page", {
      level: level === "error" ? "error" : "warn",
      event: "page message",
      fields: { script: script && `${script}:${lineNumber}` },
      error: describePrintedError(message),
    });
  });
  contents.on("render-process-gone", (_event, { reason, exitCode }) => {
    if (reason !== "clean-exit")
      write("page", { level: "error", event: "the page stopped", fields: { reason, exitCode } });
  });
  contents.on("unresponsive", () => write("page", { level: "warn", event: "the page froze" }));
  contents.on("responsive", () =>
    write("page", { level: "info", event: "the page answers again" }),
  );
  contents.on("did-fail-load", (_event, code, description, _url, isMainFrame) => {
    // -3 is a load that another one replaced.
    if (isMainFrame && code !== -3)
      write("page", { level: "error", event: "the page did not load", fields: { description } });
  });
  contents.on("preload-error", (_event, _path, error) =>
    log("error", "the preload script failed", {}, error),
  );
}

const reportLines = 500;

/** The end of the log, small enough to paste. */
export async function logReport() {
  const texts = await Promise.all(
    (file?.paths ?? []).map((path) => readFile(path, "utf8").catch(() => "")),
  );
  const lines = texts.join("").split("\n");
  return lines.slice(-reportLines - 1).join("\n");
}

export async function showLogFolder() {
  const error = await shell.openPath(file?.directory ?? "");
  if (error) throw new Error(error);
}

/** What a process needs in its environment for `log` to reach main. */
export const logEnvironment = () => (startedAt ? { [LOG_STARTED]: String(startedAt) } : {});

const tailLines = 40;
const saysWhy = /error|fatal|abort|exception|cannot|failed|memory|^\s*at /iu;

/**
 * Follows a library or worker process: its records go to the log as they come. Anything else it
 * prints waits, and reaches the log only when the process dies, to say why.
 */
export function logProcess(child: UtilityProcess, source: "library" | "worker") {
  const printed: string[] = [];
  readOutput([child.stdout, child.stderr], {
    onRecord: (record) => write(source, record),
    onLine: (line) => {
      if (!app.isPackaged) process.stderr.write(`${line}\n`);
      if (saysWhy.test(line)) printed.push(line);
      if (printed.length > tailLines) printed.shift();
    },
  });
  child.once("spawn", () => launchStep(`${source} process started`, { pid: child.pid }));
  child.once("exit", (code) => {
    if (code === 0) return log("info", `${source} process closed`);
    log("error", `${source} process stopped`, { code });
    // Its last words can still be in the pipe.
    setTimeout(() => {
      for (const line of printed)
        write(source, { level: "error", event: "printed", error: describePrintedError(line) });
    }, 250).unref();
  });
}
