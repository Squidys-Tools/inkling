import { expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { constants, openSync, closeSync } from "node:fs";
import {
  chmod,
  lstat,
  mkdtemp,
  mkdir,
  readFile,
  rm,
  symlink,
  truncate,
  writeFile,
} from "node:fs/promises";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { createScreenshotImporter } from "./screenshot-import.ts";
import { openTestLibrary } from "@inkling/library/test-library";

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));
async function until(check: () => Promise<boolean>) {
  const start = Date.now();
  while (Date.now() - start < 4000) {
    if (await check()) return;
    await pause(20);
  }
  throw new Error("Screenshot assertion timed out");
}
async function fixture() {
  const root = await mkdtemp(join(tmpdir(), "inkling-screenshot-import-"));
  const directory = join(root, "Screenshots");
  await mkdir(directory);
  const library = await openTestLibrary(join(root, "library.sqlite3"));
  const options = {
    preferencesPath: join(root, "preferences.json"),
    defaultDirectory: directory,
    pollMillis: 25,
    stabilize: async () => {},
    save: (input: { fileName: string; kind: "image"; bytes: Buffer }) =>
      library.saveScreenshot(input),
  };
  // Titles are rewritten to "Screenshot - <date>"; the source file name stays in metadata.
  const importedNames = async () =>
    Promise.all(
      (await library.listActiveItems()).map(
        async (item) => (await library.getItem(item.id))?.metadata.fileName,
      ),
    );
  return { root, directory, library, options, importedNames };
}

test.skipIf(process.platform === "win32")(
  "a regular file replaced by a FIFO cannot block Off or shutdown",
  async () => {
    for (const action of ["off", "close"] as const) {
      const root = await mkdtemp(join(tmpdir(), "inkling-screenshot-fifo-"));
      const directory = join(root, "Screenshots");
      await mkdir(directory);
      const path = join(directory, "swap.png");
      let saves = 0;
      const observed = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      const importer = createScreenshotImporter({
        preferencesPath: join(root, "preferences.json"),
        defaultDirectory: directory,
        pollMillis: 1000000,
        stabilize: async () => {
          observed.resolve();
          await release.promise;
        },
        save: async () => {
          saves++;
          return true;
        },
      });
      let operation: Promise<unknown> | undefined;
      let scan: Promise<unknown> | undefined;
      let cleanupError: unknown;
      try {
        await importer.configure({ enabled: true });
        await importer.scanNow();
        await writeFile(path, "regular candidate before stabilization");
        scan = importer.scanNow();
        await observed.promise;
        await rm(path);
        execFileSync("mkfifo", [path]);
        release.resolve();
        // Prove the FIFO scan itself finishes before Off can generation-fence it.
        expect(await Promise.race([scan.then(() => true), pause(500).then(() => false)])).toBe(
          true,
        );
        operation = action === "off" ? importer.configure({ enabled: false }) : importer.close();
        expect(await Promise.race([operation.then(() => true), pause(500).then(() => false)])).toBe(
          true,
        );
        expect(saves).toBe(0);
        if (action === "off") expect((await importer.getState()).enabled).toBe(false);
      } finally {
        // Cleanup only: a failing old-version regression must not strand its FIFO reader.
        // The assertion above must finish without this writer being opened.
        try {
          const fd = openSync(path, constants.O_WRONLY | constants.O_NONBLOCK);
          closeSync(fd);
        } catch (error) {
          if (!["ENOENT", "ENXIO"].includes((error as NodeJS.ErrnoException).code ?? ""))
            cleanupError = error;
        }
        await scan;
        await operation;
        await importer.close();
        await rm(root, { recursive: true, force: true });
      }
      if (cleanupError) throw cleanupError;
    }
  },
);

test("off by default, enable skips old files, new screenshots save once and Off ignores its interval", async () => {
  const f = await fixture();
  const importer = createScreenshotImporter(f.options);
  try {
    expect((await importer.getState()).enabled).toBe(false);
    await writeFile(join(f.directory, "existing.png"), "old pixels");
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(0);
    await importer.configure({ enabled: true });
    await writeFile(join(f.directory, "new.png"), "new screenshot pixels");
    await until(async () => (await f.library.listActiveItems()).length === 1);
    await writeFile(join(f.directory, "same-pixels.png"), "new screenshot pixels");
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(1);
    const item = (await f.library.listActiveItems())[0];
    await f.library.archiveItem(item.id);
    await writeFile(join(f.directory, "same-again.png"), "new screenshot pixels");
    await importer.scanNow();
    expect((await f.library.getItem(item.id))?.archived).toBe(true);
    expect((await f.library.listActiveItems()).length).toBe(0);
    await importer.configure({ enabled: false });
    await writeFile(join(f.directory, "while-off.png"), "private off period pixels");
    await importer.scanNow();
    await importer.configure({ enabled: true });
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(0);
    await writeFile(join(f.directory, "after-on.png"), "post reenable pixels");
    await until(async () => (await f.library.listActiveItems()).length === 1);
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8")).enabled).toBe(true);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("enabled restart imports offline arrivals without reimporting committed files; Off restart stays off", async () => {
  const f = await fixture();
  let importer = createScreenshotImporter(f.options);
  try {
    await importer.configure({ enabled: true });
    await writeFile(join(f.directory, "one.png"), "one");
    await until(async () => (await f.library.listActiveItems()).length === 1);
    await importer.close();
    await writeFile(join(f.directory, "two.png"), "two");
    importer = createScreenshotImporter(f.options);
    expect((await importer.getState()).enabled).toBe(true);
    await until(async () => (await f.library.listActiveItems()).length === 2);
    expect((await f.importedNames()).sort()).toEqual(["one.png", "two.png"]);
    await importer.configure({ enabled: false });
    await importer.close();
    await writeFile(join(f.directory, "three.png"), "three");
    importer = createScreenshotImporter(f.options);
    expect((await importer.getState()).enabled).toBe(false);
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(2);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("links, oversize, hidden and non-image files are ignored; a rejected image does not block the next one", async () => {
  const f = await fixture();
  const importer = createScreenshotImporter({
    ...f.options,
    save: async (input) => {
      if (input.fileName === "bad.png") throw new Error("Invalid image header");
      return f.options.save(input);
    },
  });
  try {
    await importer.configure({ enabled: true });
    const external = join(f.root, "private.png");
    await writeFile(external, "outside screenshot folder");
    await symlink(external, join(f.directory, "link.png"));
    await writeFile(join(f.directory, "big.png"), "");
    await truncate(join(f.directory, "big.png"), 50 * 1024 * 1024 + 1);
    await writeFile(join(f.directory, ".temp.png"), "hidden");
    await writeFile(join(f.directory, "note.txt"), "not an image");
    await writeFile(join(f.directory, "bad.png"), "rejected");
    await writeFile(join(f.directory, "good.png"), "valid accepted pixels");
    await until(async () => (await f.library.listActiveItems()).length === 1);
    expect(await f.importedNames()).toEqual(["good.png"]);
    // The SQLite commit precedes the scan's checkpoint/status publication.
    await importer.scanNow();
    expect((await importer.getState()).status).toBe("error");
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("disable drains a held save, fences a concurrent setting change, and stops new admission", async () => {
  const f = await fixture();
  let release!: () => void;
  let entered!: () => void;
  const held = new Promise<void>((done) => {
    release = done;
  });
  const started = new Promise<void>((done) => {
    entered = done;
  });
  let active = 0,
    peak = 0;
  const importer = createScreenshotImporter({
    ...f.options,
    save: async (input) => {
      peak = Math.max(peak, ++active);
      entered();
      await held;
      try {
        return await f.options.save(input);
      } finally {
        active--;
      }
    },
  });
  try {
    await importer.configure({ enabled: true });
    await writeFile(join(f.directory, "held.png"), "held screenshot");
    await started;
    const off = importer.configure({ enabled: false });
    await importer.getState();
    await expect(importer.configure({ enabled: true })).rejects.toThrow("already changing");
    release();
    expect((await off).enabled).toBe(false);
    await writeFile(join(f.directory, "after-off.png"), "not permitted");
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(1);
    expect(peak).toBe(1);
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8")).enabled).toBe(false);
  } finally {
    release();
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("close drains an admitted Off through a held save and restart stays off", async () => {
  const f = await fixture();
  const entered = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let importer = createScreenshotImporter({
    ...f.options,
    save: async (input) => {
      entered.resolve();
      await release.promise;
      return f.options.save(input);
    },
  });
  try {
    await importer.configure({ enabled: true });
    await writeFile(join(f.directory, "held.png"), "held screenshot");
    await entered.promise;
    let offSettled = false;
    const off = importer.configure({ enabled: false }).then((state) => {
      offSettled = true;
      return state;
    });
    const closing = importer.close();
    await expect(importer.configure({ enabled: true })).rejects.toThrow("closed");
    release.resolve();
    await closing;
    expect(offSettled).toBe(true);
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8")).enabled).toBe(false);
    expect((await off).enabled).toBe(false);
    await writeFile(join(f.directory, "offline.png"), "must not import after restart");
    importer = createScreenshotImporter(f.options);
    expect((await importer.getState()).enabled).toBe(false);
    await importer.scanNow();
    expect(await f.importedNames()).toEqual(["held.png"]);
  } finally {
    release.resolve();
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("an Off admitted before startup resolves is persisted before close returns", async () => {
  const f = await fixture();
  await writeFile(
    f.options.preferencesPath,
    JSON.stringify({ enabled: true, directory: f.directory, seen: {} }),
  );
  const importer = createScreenshotImporter(f.options);
  try {
    const off = importer.configure({ enabled: false });
    await importer.close();
    expect((await off).enabled).toBe(false);
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8")).enabled).toBe(false);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test.skipIf(process.platform === "win32" || process.getuid?.() === 0)(
  "Off persists when its parent can no longer create or rename files, and restart stays Off",
  async () => {
    const f = await fixture();
    const parent = join(f.root, "preferences");
    await mkdir(parent);
    const options = { ...f.options, preferencesPath: join(parent, "screenshots.json") };
    let importer = createScreenshotImporter(options);
    try {
      await importer.configure({ enabled: true });
      expect(JSON.parse(await readFile(options.preferencesPath, "utf8")).enabled).toBe(true);
      await chmod(parent, 0o500);
      await expect(writeFile(join(parent, "cannot-create"), "probe")).rejects.toThrow();
      expect((await importer.configure({ enabled: false })).enabled).toBe(false);
      expect(JSON.parse(await readFile(options.preferencesPath, "utf8")).enabled).toBe(false);
      await importer.close();
      importer = createScreenshotImporter(options);
      expect((await importer.getState()).enabled).toBe(false);
      await writeFile(join(f.directory, "after-restart.png"), "must stay private");
      await importer.scanNow();
      expect(await f.library.listActiveItems()).toEqual([]);
    } finally {
      await chmod(parent, 0o700);
      await importer.close();
      await f.library.close();
      await rm(f.root, { recursive: true, force: true });
    }
  },
);

test("a folder chosen while Off on a fresh install survives restart", async () => {
  const f = await fixture();
  const chosen = join(f.root, "Chosen screenshots");
  await mkdir(chosen);
  let importer = createScreenshotImporter(f.options);
  try {
    const directories = (state: { folders: { directory: string }[] }) =>
      state.folders.map((folder) => folder.directory);
    expect(directories(await importer.configure({ add: chosen }))).toEqual([f.directory, chosen]);
    await importer.close();
    importer = createScreenshotImporter(f.options);
    const state = await importer.getState();
    expect(state.enabled).toBe(false);
    expect(directories(state)).toEqual([f.directory, chosen]);
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8"))).toMatchObject({
      enabled: false,
      folders: [{ directory: f.directory }, { directory: chosen }],
    });
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("missing folder and corrupted preferences fail closed", async () => {
  const f = await fixture();
  let importer = createScreenshotImporter(f.options);
  try {
    await expect(
      importer.configure({ enabled: true, add: join(f.root, "missing") }),
    ).rejects.toThrow();
    expect((await importer.getState()).message).toContain("“missing”");
    expect((await importer.getState()).enabled).toBe(false);
    await importer.close();
    await writeFile(f.options.preferencesPath, "not-json");
    importer = createScreenshotImporter(f.options);
    const state = await importer.getState();
    expect(state.enabled).toBe(false);
    expect(state.status).toBe("error");
    await writeFile(join(f.directory, "secret.png"), "not allowed while off");
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(0);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a single-folder preferences file from an earlier version keeps importing after upgrade", async () => {
  const f = await fixture();
  await writeFile(join(f.directory, "before-upgrade.png"), "already seen");
  const info = await lstat(join(f.directory, "before-upgrade.png"));
  const stamp = `${info.ino}:${info.size}:${info.mtimeMs}`;
  await writeFile(
    f.options.preferencesPath,
    JSON.stringify({
      enabled: true,
      directory: f.directory,
      seen: { "before-upgrade.png": stamp },
    }),
  );
  const importer = createScreenshotImporter(f.options);
  try {
    const state = await importer.getState();
    expect(state.enabled).toBe(true);
    expect(state.folders.map((folder) => folder.directory)).toEqual([f.directory]);
    await writeFile(join(f.directory, "after-upgrade.png"), "new after upgrade");
    await until(async () => (await f.library.listActiveItems()).length === 1);
    expect(await f.importedNames()).toEqual(["after-upgrade.png"]);
    // The item commits before the scan writes its checkpoint; this waits for that scan to end.
    await importer.scanNow();
    const saved = JSON.parse(await readFile(f.options.preferencesPath, "utf8"));
    expect(saved.folders[0].directory).toBe(f.directory);
    expect(Object.keys(saved.folders[0].seen).sort()).toEqual([
      "after-upgrade.png",
      "before-upgrade.png",
    ]);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("several folders import independently; adding skips existing files and removing stops a folder", async () => {
  const f = await fixture();
  const second = join(f.root, "Phone");
  await mkdir(second);
  await writeFile(join(second, "old.png"), "already in the second folder");
  const importer = createScreenshotImporter(f.options);
  try {
    await importer.configure({ enabled: true });
    await importer.configure({ add: second });
    // Adding the same folder twice keeps one entry.
    const state = await importer.configure({ add: second });
    expect(state.folders.map((folder) => folder.directory)).toEqual([f.directory, second]);
    await writeFile(join(f.directory, "first.png"), "first folder pixels");
    await writeFile(join(second, "second.png"), "second folder pixels");
    await until(async () => (await f.library.listActiveItems()).length === 2);
    expect((await f.importedNames()).sort()).toEqual(["first.png", "second.png"]);

    // A folder that disappears is reported on its own and the other keeps working.
    await rm(second, { recursive: true });
    await writeFile(join(f.directory, "still.png"), "first folder still watched");
    await until(async () => (await f.library.listActiveItems()).length === 3);
    await importer.scanNow();
    const missing = await importer.getState();
    expect(missing.folders.map((folder) => folder.status)).toEqual(["watching", "missing-folder"]);
    expect(missing.status).toBe("missing-folder");

    await mkdir(second);
    await importer.configure({ remove: second });
    await writeFile(join(second, "after-remove.png"), "not watched any more");
    await importer.scanNow();
    expect((await f.library.listActiveItems()).length).toBe(3);
    await expect(importer.configure({ remove: f.directory })).rejects.toThrow("at least one");
    expect(JSON.parse(await readFile(f.options.preferencesPath, "utf8")).folders).toHaveLength(1);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});

test("a folder that can't be read is not added and the others keep importing", async () => {
  const f = await fixture();
  const importer = createScreenshotImporter(f.options);
  try {
    await importer.configure({ enabled: true });
    await expect(importer.configure({ add: join(f.root, "nowhere") })).rejects.toThrow();
    const state = await importer.getState();
    expect(state.enabled).toBe(true);
    expect(state.folders.map((folder) => folder.directory)).toEqual([f.directory]);
    await writeFile(join(f.directory, "after.png"), "still imported");
    await until(async () => (await f.library.listActiveItems()).length === 1);
  } finally {
    await importer.close();
    await f.library.close();
    await rm(f.root, { recursive: true, force: true });
  }
});
