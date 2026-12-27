import { closeSync, existsSync, openSync, readdirSync, readFileSync, readSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

// The npx copy of `inkling triage` is not the app: it can be newer or older, and the app may be
// damaged or gone. This finds the app and what it was from its files alone, without starting it.

export type InstalledApp = {
  directory: string;
  /** Null when its package cannot be read, which `problem` then explains. */
  version: string | null;
  problem?: string;
};
export type LastStart = { at: string; version: string; commit?: string };
type Environment = Record<string, string | undefined>;

/** Where inkling's own installers put it. An AppImage can be anywhere, so it is never found. */
export function installPlaces(
  platform: NodeJS.Platform = process.platform,
  env: Environment = process.env,
  home = homedir(),
) {
  if (platform === "win32")
    return [
      join(env.LOCALAPPDATA ?? join(home, "AppData", "Local"), "Programs", "inkling"),
      join(env.ProgramFiles ?? "C:\\Program Files", "inkling"),
    ].map((directory) => ({ directory, program: "inkling.exe", archive: "resources/app.asar" }));
  if (platform === "darwin")
    return ["/Applications", join(home, "Applications")].map((folder) => ({
      directory: join(folder, "inkling.app"),
      program: "Contents/MacOS/inkling",
      archive: "Contents/Resources/app.asar",
    }));
  return [{ directory: "/opt/inkling", program: "inkling", archive: "resources/app.asar" }];
}

/** The version in a packaged app's `app.asar`: a header that lists its files, then the files. */
function packagedVersion(archive: string) {
  const file = openSync(archive, "r");
  try {
    const read = (length: number, position: number) => {
      const bytes = Buffer.alloc(length);
      if (readSync(file, bytes, 0, length, position) < length) throw new Error("it is cut short");
      return bytes;
    };
    const sizes = read(16, 0);
    const [headerLength, jsonLength] = [sizes.readUInt32LE(4), sizes.readUInt32LE(12)];
    if (sizes.readUInt32LE(0) !== 4 || jsonLength > headerLength || headerLength > 64 * 1024 ** 2)
      throw new Error("it is not an app package");
    const { files } = JSON.parse(read(jsonLength, 16).toString("utf8")) as {
      files: Record<string, { offset?: string; size?: number }>;
    };
    const { offset, size } = files["package.json"] ?? {};
    if (offset === undefined || !size || size > 1024 ** 2) throw new Error("it names no version");
    const { version } = JSON.parse(
      read(size, 8 + headerLength + Number(offset)).toString("utf8"),
    ) as { version?: unknown };
    if (typeof version !== "string" || !isVersion(version)) throw new Error("it names no version");
    return version;
  } finally {
    closeSync(file);
  }
}

const isVersion = (text: string) => /^\d+\.\d+\.\d+[\w.+-]{0,60}$/u.test(text);

export function findInstalledApp(places = installPlaces()): InstalledApp | null {
  const place = places.find(({ directory }) => existsSync(directory));
  if (!place) return null;
  const { directory, program, archive } = place;
  let version: string | null = null;
  const problems = existsSync(join(directory, program)) ? [] : [`\`${program}\` is missing`];
  try {
    version = packagedVersion(join(directory, archive));
  } catch (error) {
    const { code } = error as NodeJS.ErrnoException;
    const reason = error instanceof SyntaxError ? "it is damaged" : (error as Error).message;
    problems.push(
      code === "ENOENT"
        ? `\`${archive}\` is missing`
        : `\`${archive}\` cannot be read: ${code ?? reason}`,
    );
  }
  return { directory, version, ...(problems.length > 0 && { problem: problems.join(", ") }) };
}

/** The newest launch in inkling's logs, whose first line names the build. */
export function lastStart(logsDirectory: string): LastStart | null {
  let names: string[] = [];
  try {
    names = readdirSync(logsDirectory);
  } catch {
    // No log yet.
  }
  for (const name of ["inkling.log", "inkling.1.log", "inkling.2.log"]) {
    if (!names.includes(name)) continue;
    const starts = readFileSync(join(logsDirectory, name), "utf8").matchAll(
      /^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d)\.\d{3} .*? {2}inkling started {2}.*?version=(\S+)(?: {2}commit=(\w+))?/gmu,
    );
    const last = [...starts].at(-1);
    if (last && isVersion(last[2])) return { at: last[1], version: last[2], commit: last[3] };
  }
  return null;
}
