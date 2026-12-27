import { formatRecord } from "@inkling/rpc-electron/log-file";
import { afterEach, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, truncateSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { findInstalledApp, installPlaces, lastStart } from "./installed-app.ts";

const roots: string[] = [];
const temporaryRoot = () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-installed-"));
  roots.push(root);
  return root;
};
afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true });
});

/** An `app.asar` as electron-builder writes one: sizes, the list of files, the files. */
function writeArchive(path: string, files: Record<string, string>) {
  let offset = 0;
  const listed = Object.fromEntries(
    Object.entries(files).map(([name, text]) => {
      const entry = { size: Buffer.byteLength(text), offset: String(offset) };
      offset += entry.size;
      return [name, entry];
    }),
  );
  const json = Buffer.from(JSON.stringify({ files: listed }));
  const padded = Math.ceil(json.length / 4) * 4;
  const header = Buffer.alloc(16 + padded);
  [4, padded + 8, padded + 4, json.length].forEach((size, index) =>
    header.writeUInt32LE(size, index * 4),
  );
  json.copy(header, 16);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, Buffer.concat([header, Buffer.from(Object.values(files).join(""))]));
}

test("the installed app's version is read from its files, and damage is named", () => {
  const home = temporaryRoot();
  const places = installPlaces(
    "win32",
    { LOCALAPPDATA: home, ProgramFiles: join(home, "x") },
    home,
  );
  expect(findInstalledApp(places)).toBeNull();

  const directory = join(home, "Programs", "inkling");
  const archive = join(directory, "resources/app.asar");
  writeArchive(archive, {
    "é.txt": "é",
    "package.json": '{"version":"0.1.1-nightly.20261222.130"}',
  });
  writeFileSync(join(directory, "inkling.exe"), "");
  expect(findInstalledApp(places)).toEqual({ directory, version: "0.1.1-nightly.20261222.130" });

  truncateSync(archive, 60);
  rmSync(join(directory, "inkling.exe"));
  expect(findInstalledApp(places)).toEqual({
    directory,
    version: null,
    problem: "`inkling.exe` is missing, `resources/app.asar` cannot be read: it is cut short",
  });
  rmSync(archive);
  expect(findInstalledApp(places)?.problem).toContain("`resources/app.asar` is missing");
});

test("the last launch is the newest one in the logs, older files included", () => {
  const logs = temporaryRoot();
  expect(lastStart(join(logs, "none"))).toBeNull();
  const launch = (version: string, date: Date) =>
    formatRecord(
      "app",
      { level: "info", event: "inkling started", fields: { at: 1, version, commit: "abc123" } },
      date,
    );
  const [first, second] = [new Date(2026, 11, 20, 9), new Date(2026, 11, 21, 9)];
  writeFileSync(join(logs, "inkling.1.log"), launch("0.1.0", first) + launch("0.1.1", second));
  // A long run can fill a file of its own, with no launch in it.
  writeFileSync(join(logs, "inkling.log"), "2026-12-22 09:00:00.000  info   app      memory\n");
  expect(lastStart(logs)).toEqual({
    at: "2026-12-21 09:00:00",
    version: "0.1.1",
    commit: "abc123",
  });
});
