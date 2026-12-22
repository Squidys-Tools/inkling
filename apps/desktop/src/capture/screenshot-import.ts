import { constants, watch, type FSWatcher } from "node:fs";
import {
  lstat,
  mkdir,
  open,
  readFile,
  readdir,
  realpath,
  rename,
  rm,
  writeFile,
} from "node:fs/promises";
import { basename, dirname, extname, join, resolve } from "node:path";
import type { ScreenshotFolder, ScreenshotImportState } from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";

const MAX_BYTES = 50 * 1024 * 1024;
const MAX_FILES = 4096;
const MAX_FOLDERS = 16;
const extensions = new Set([".png", ".jpg", ".jpeg", ".webp"]);
const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
const signature = (info: { size: number; mtimeMs: number; ino: number }) =>
  `${info.ino}:${info.size}:${info.mtimeMs}`;

type Seen = Record<string, string>;
type Folder = { directory: string; seen: Seen };
type Preferences = { enabled: boolean; folders: Folder[] };
/** What one watched folder is doing in this process; never persisted. */
type Watch = {
  watcher?: FSWatcher;
  acceptedRoot?: string;
  status: ScreenshotFolder["status"];
  message: string | null;
};
/** One change at a time: turn import on or off, add a folder, or remove one. */
export type ScreenshotChange = { enabled?: boolean; add?: string; remove?: string };

const isSeen = (value: unknown): value is Seen =>
  !!value &&
  typeof value === "object" &&
  !Array.isArray(value) &&
  Object.keys(value).length <= MAX_FILES &&
  Object.values(value).every((stamp) => typeof stamp === "string");

/** Reads the current file and the single-folder one that earlier versions wrote. */
function parsePreferences(saved: unknown): Preferences {
  if (!saved || typeof saved !== "object") throw new Error("Invalid screenshot preferences");
  const { enabled, folders, directory, seen } = saved as Record<string, unknown>;
  if (typeof enabled !== "boolean") throw new Error("Invalid screenshot preferences");
  if (folders === undefined) {
    if (typeof directory !== "string" || !isSeen(seen))
      throw new Error("Invalid screenshot preferences");
    return { enabled, folders: [{ directory: resolve(directory), seen }] };
  }
  if (!Array.isArray(folders) || folders.length === 0 || folders.length > MAX_FOLDERS)
    throw new Error("Invalid screenshot preferences");
  const parsed: Folder[] = [];
  for (const folder of folders as unknown[]) {
    const { directory: path, seen: stamps } = (folder ?? {}) as Record<string, unknown>;
    if (typeof path !== "string" || !isSeen(stamps))
      throw new Error("Invalid screenshot checkpoint");
    if (!parsed.some((other) => other.directory === resolve(path)))
      parsed.push({ directory: resolve(path), seen: stamps });
  }
  return { enabled, folders: parsed };
}

export function createScreenshotImporter({
  preferencesPath,
  defaultDirectory,
  save,
  pollMillis = 2000,
  stabilize = () => pause(100),
}: {
  preferencesPath: string;
  defaultDirectory: string;
  save: (input: { fileName: string; kind: "image"; bytes: Buffer }) => Promise<boolean>;
  pollMillis?: number;
  stabilize?: () => Promise<void>;
}) {
  let preferences: Preferences = {
    enabled: false,
    folders: [{ directory: resolve(defaultDirectory), seen: {} }],
  };
  // A problem that belongs to no one folder: unreadable preferences or a failed change.
  let problem: string | null = null;
  let imported = 0;
  let watches = new Map<string, Watch>();
  let timer: ReturnType<typeof setInterval> | undefined;
  let serial = Promise.resolve();
  let generation = 0;
  let queued = false;
  let closed = false;
  let changing = false;
  const snapshot = (): ScreenshotImportState => {
    const folders = preferences.folders.map(({ directory }): ScreenshotFolder => {
      const current = preferences.enabled ? watches.get(directory) : undefined;
      return current
        ? { directory, status: current.status, message: current.message }
        : { directory, status: "off", message: null };
    });
    const worst = (["error", "missing-folder", "watching"] as const).find((status) =>
      folders.some((folder) => folder.status === status),
    );
    return {
      enabled: preferences.enabled,
      folders,
      status: problem ? "error" : (worst ?? "off"),
      imported,
      message: problem,
    };
  };
  const persist = async (next: Preferences) => {
    if (!next.enabled) {
      // Off must not depend on creating/renaming a sibling file: the parent may
      // have become unwritable after On. Invalidate the existing record first;
      // an interrupted write is empty/invalid JSON and startup remains off.
      const handle = await open(
        preferencesPath,
        constants.O_WRONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0),
      ).catch((error) => {
        if ((error as NodeJS.ErrnoException).code === "ENOENT") return null;
        // If the file itself is no longer writable but its parent still is,
        // removing the stale On record also makes restart default to Off.
        return rm(preferencesPath, { force: true }).then(
          () => null,
          () => {
            throw error;
          },
        );
      });
      if (handle) {
        try {
          if (!(await handle.stat()).isFile())
            throw new Error("Screenshot preferences must be a regular file.");
          await handle.truncate(0);
          await handle.sync();
          await handle.writeFile(JSON.stringify(next) + "\n");
          await handle.sync();
        } finally {
          await handle.close();
        }
        return;
      }
      // A fresh Off configuration must still retain its chosen folders.
      // With no stale On record left, use the normal atomic creation below.
    }
    await mkdir(dirname(preferencesPath), { recursive: true });
    const temporary = `${preferencesPath}.${process.pid}.tmp`;
    try {
      await writeFile(temporary, JSON.stringify(next) + "\n", { mode: 0o600 });
      await rename(temporary, preferencesPath);
    } finally {
      await rm(temporary, { force: true });
    }
  };
  const files = async (directory: string) => {
    const entries = await readdir(directory, { withFileTypes: true });
    if (entries.length > MAX_FILES)
      throw new Error("This folder has too many files. Choose a smaller screenshots folder.");
    const rows: { name: string; stamp: string; size: number }[] = [];
    for (const entry of entries) {
      if (
        !entry.isFile() ||
        entry.name.startsWith(".") ||
        !extensions.has(extname(entry.name).toLowerCase())
      )
        continue;
      try {
        const info = await lstat(join(directory, entry.name));
        if (info.isFile() && !info.isSymbolicLink())
          rows.push({ name: entry.name, stamp: signature(info), size: info.size });
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== "ENOENT") throw error;
      }
    }
    return rows;
  };
  /** Files already in a folder when it starts being watched are never imported. */
  const checkpoint = async (directory: string) => {
    const acceptedRoot = await realpath(directory);
    const seen: Seen = Object.fromEntries(
      (await files(directory)).map((row) => [row.name, row.stamp]),
    );
    return { acceptedRoot, seen };
  };
  const stop = () => {
    generation++;
    for (const current of watches.values()) {
      current.watcher?.close();
      current.watcher = undefined;
    }
    if (timer) clearInterval(timer);
    timer = undefined;
  };
  const failure = (current: Watch, error: unknown) => {
    // The folder is read again every few seconds, so only the first failure in a row is logged.
    if (current.status === "watching") log("warn", "auto-import has a problem", {}, error);
    current.status =
      (error as NodeJS.ErrnoException).code === "ENOENT" ? "missing-folder" : "error";
    current.message =
      current.status === "missing-folder"
        ? "Folder not found. Put it back or remove it here."
        : error instanceof Error && error.message.startsWith("This folder")
          ? error.message
          : "Couldn’t read or save a file from this folder. Check it and try again.";
  };
  const live = (epoch: number) => !closed && preferences.enabled && epoch === generation;
  const scanFolder = async (directory: string, current: Watch, epoch: number) => {
    const folder = () => preferences.folders.find((entry) => entry.directory === directory);
    try {
      const currentRoot = await realpath(directory);
      if (current.acceptedRoot && current.acceptedRoot !== currentRoot)
        throw new Error("Screenshots folder changed its target.");
      current.acceptedRoot = currentRoot;
      const rows = await files(directory);
      const names = new Set(rows.map((row) => row.name));
      const known = folder();
      if (!known) return;
      for (const name of Object.keys(known.seen)) if (!names.has(name)) delete known.seen[name];
      let rejected = false;
      for (const row of rows) {
        if (!live(epoch)) return;
        if (folder()?.seen[row.name] === row.stamp) continue;
        if (row.size <= 0 || row.size > MAX_BYTES) continue;
        try {
          const path = join(directory, row.name);
          await stabilize();
          if (!live(epoch)) return;
          // A regular file can become a FIFO during stabilization. Never wait
          // for a device/pipe writer before the descriptor's regular-file check.
          const handle = await open(
            path,
            constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0),
          );
          try {
            const before = await handle.stat();
            if (!before.isFile() || signature(before) !== row.stamp) continue;
            const bytes = Buffer.alloc(row.size);
            let offset = 0;
            while (offset < bytes.length) {
              const { bytesRead } = await handle.read(bytes, offset, bytes.length - offset, offset);
              if (!bytesRead) break;
              offset += bytesRead;
            }
            if (offset !== bytes.length) continue;
            const after = await handle.stat();
            const latest = await lstat(path);
            if (
              signature(after) !== row.stamp ||
              signature(latest) !== row.stamp ||
              latest.isSymbolicLink() ||
              bytes.length !== row.size
            )
              continue;
            if (!live(epoch)) return;
            if ((await realpath(directory)) !== current.acceptedRoot) continue;
            const added = await save({ fileName: row.name, kind: "image", bytes });
            // Storage atomically remembers the content hash with its random-ID item,
            // so losing this watcher checkpoint cannot duplicate a committed capture.
            const next = {
              ...preferences,
              folders: preferences.folders.map((entry) =>
                entry.directory === directory
                  ? { ...entry, seen: { ...entry.seen, [row.name]: row.stamp } }
                  : entry,
              ),
            };
            await persist(next);
            preferences = next;
            if (added) imported++;
          } finally {
            await handle.close();
          }
        } catch (error) {
          if (epoch === generation && preferences.enabled) {
            rejected = true;
            failure(current, error);
          }
        }
      }
      if (epoch === generation && preferences.enabled && !rejected) {
        current.status = "watching";
        current.message = null;
      }
    } catch (error) {
      if (epoch === generation && preferences.enabled) failure(current, error);
    }
  };
  // One folder that can't be read never stops the others.
  const scan = async (epoch: number) => {
    for (const [directory, current] of watches) {
      if (!live(epoch)) return;
      await scanFolder(directory, current, epoch);
    }
  };
  const schedule = () => {
    if (queued || closed || !preferences.enabled) return;
    queued = true;
    const epoch = generation;
    serial = serial
      .then(() => scan(epoch))
      .finally(() => {
        queued = false;
      });
  };
  const start = () => {
    if (closed || !preferences.enabled) return;
    for (const current of watches.values()) {
      current.watcher?.close();
      current.watcher = undefined;
    }
    for (const [directory, current] of watches) {
      try {
        const watcher = watch(directory, schedule);
        current.watcher = watcher;
        watcher.on("error", (error) => {
          failure(current, error);
          watcher.close();
          if (current.watcher === watcher) current.watcher = undefined;
        });
      } catch (error) {
        failure(current, error);
      }
    }
    timer = setInterval(schedule, pollMillis);
    timer.unref();
    schedule();
  };
  const watchesFor = (folders: Folder[], keep?: Map<string, Watch>) =>
    new Map(
      folders.map(({ directory }): [string, Watch] => {
        const kept = keep?.get(directory);
        return [
          directory,
          {
            acceptedRoot: kept?.acceptedRoot,
            status: kept?.status ?? "watching",
            message: kept?.message ?? null,
          },
        ];
      }),
    );
  const ready = (async () => {
    try {
      preferences = parsePreferences(JSON.parse(await readFile(preferencesPath, "utf8")));
      watches = watchesFor(preferences.folders);
      start();
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return;
      log("warn", "the auto-import settings could not be read", {}, error);
      problem = "Screenshot preferences could not be read. Import remains off.";
    }
  })();
  const configurations = new Set<Promise<ScreenshotImportState>>();
  const configure = async (change: ScreenshotChange) => {
    await ready;
    if (changing) throw new Error("Screenshot settings are already changing.");
    changing = true;
    try {
      const enabled = change.enabled ?? preferences.enabled;
      const listed = (directory: string) =>
        preferences.folders.some((folder) => folder.directory === directory);
      const add = change.add === undefined ? undefined : resolve(change.add);
      const adding = add !== undefined && !listed(add) ? add : undefined;
      const remove = change.remove === undefined ? undefined : resolve(change.remove);
      if (adding && preferences.folders.length >= MAX_FOLDERS)
        throw new Error(`Screenshot import watches at most ${MAX_FOLDERS} folders.`);
      if (remove && listed(remove) && preferences.folders.length === 1)
        throw new Error("Keep at least one screenshots folder.");
      const staysOn = enabled && preferences.enabled;
      // A folder added while On is read before anything stops, so one that can't
      // be read leaves the others watching as they were.
      const fresh = adding && staysOn ? await checkpoint(adding) : undefined;
      stop();
      await serial;
      const before = preferences;
      const folders: Folder[] = before.folders
        .filter((folder) => folder.directory !== remove)
        .map(({ directory, seen }) => ({ directory, seen: staysOn ? seen : {} }));
      if (adding) folders.push({ directory: adding, seen: fresh?.seen ?? {} });
      const next: Preferences = { enabled, folders };
      const nextWatches = watchesFor(folders, staysOn ? watches : undefined);
      if (adding && fresh) nextWatches.get(adding)!.acceptedRoot = fresh.acceptedRoot;
      preferences = next;
      let unreadable: string | undefined;
      try {
        // Switching on never ingests an existing folder or files created while off.
        if (enabled && !staysOn)
          for (const folder of folders) {
            unreadable = folder.directory;
            const taken = await checkpoint(folder.directory);
            folder.seen = taken.seen;
            nextWatches.get(folder.directory)!.acceptedRoot = taken.acceptedRoot;
          }
        unreadable = undefined;
        await persist(next);
      } catch (error) {
        log("warn", "auto-import could not be changed", { enabled }, error);
        // Fail closed in this process even if the previous preference was enabled.
        preferences = { ...before, enabled: false };
        problem = unreadable
          ? `Couldn’t read “${basename(unreadable) || unreadable}”. Check it or remove it, then turn import on again.`
          : enabled
            ? "Couldn’t change screenshot import. Check the folders and try again."
            : "Screenshot import is off for this session, but Off could not be saved. It may resume after restart; check the preferences file permissions.";
        throw error;
      }
      watches = nextWatches;
      problem = null;
      start();
      return snapshot();
    } finally {
      changing = false;
    }
  };
  return {
    getState: async () => {
      await ready;
      return snapshot();
    },
    configure: (change: ScreenshotChange) => {
      // Register admission before the first await, including startup. An accepted
      // Off must still persist if close fences further settings in the same turn.
      if (closed) return Promise.reject(new Error("Screenshot importer is closed."));
      const pending = configure(change);
      configurations.add(pending);
      void pending.then(
        () => configurations.delete(pending),
        () => configurations.delete(pending),
      );
      return pending;
    },
    scanNow: async () => {
      await ready;
      // Unlike a coalesced watcher notification, an explicit scan must observe
      // files written while an earlier scan was already queued or running.
      const epoch = generation;
      serial = serial.then(() => scan(epoch));
      await serial;
      return snapshot();
    },
    close: async () => {
      closed = true;
      stop();
      await ready;
      // Settings wait for scans, never the other way around. Drain their final
      // preference writes too, without putting them on their own scan queue.
      await Promise.allSettled(configurations);
      await serial;
    },
  };
}
