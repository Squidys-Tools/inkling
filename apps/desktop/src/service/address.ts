import { createHash, randomBytes } from "node:crypto";
import { chmod, lstat, mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

// A Unix socket's path has to fit in `sockaddr_un`: 104 bytes on macOS, 108 on Linux.
const maxSocketPathBytes = 100;

/** Where the service for one library listens: a socket or, on Windows, a named pipe. */
export function serviceAddress(
  libraryDirectory: string,
  { platform = process.platform, temporaryDirectory = tmpdir(), user = process.getuid?.() } = {},
) {
  const library = resolve(libraryDirectory);
  const id = createHash("sha256")
    // Windows paths ignore case, so two spellings of one library must meet at one pipe.
    .update(platform === "win32" ? library.toLowerCase() : library)
    .digest("hex")
    .slice(0, 16);
  if (platform === "win32") return `\\\\.\\pipe\\inkling-${id}`;
  const beside = join(library, "service.sock");
  return Buffer.byteLength(beside) <= maxSocketPathBytes
    ? beside
    : join(temporaryDirectory, `inkling-${user ?? 0}`, `${id}.sock`);
}

/** Makes the folder a socket outside the library goes in, and refuses one someone else owns. */
export async function prepareSocketDirectory(address: string, libraryDirectory: string) {
  if (process.platform === "win32" || dirname(address) === resolve(libraryDirectory)) return;
  const directory = dirname(address);
  await mkdir(directory, { recursive: true, mode: 0o700 });
  const info = await lstat(directory);
  if (!info.isDirectory() || (process.getuid && info.uid !== process.getuid()))
    throw new Error("the folder for inkling's socket belongs to someone else");
  await chmod(directory, 0o700);
}

const tokenPattern = /^[0-9a-f]{64}$/u;

/**
 * The secret both ends of the service's socket prove they hold, so no other user of
 * the computer can drive the library or pose as it. It stays beside the database,
 * never in it, so an export does not carry it.
 */
export async function serviceToken(libraryDirectory: string): Promise<string> {
  const path = join(libraryDirectory, "service.token");
  const read = async () => {
    const stored = (await readFile(path, "utf8").catch(() => "")).trim();
    return tokenPattern.test(stored) ? stored : null;
  };
  const stored = await read();
  if (stored) return stored;
  await mkdir(libraryDirectory, { recursive: true });
  const token = randomBytes(32).toString("hex");
  try {
    await writeFile(path, token, { flag: "wx", mode: 0o600 });
    return token;
  } catch (error) {
    // Another launch wrote it first; or what is there is damaged and is replaced.
    const theirs = await read();
    if (theirs) return theirs;
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
    await writeFile(path, token, { mode: 0o600 });
    return token;
  }
}
