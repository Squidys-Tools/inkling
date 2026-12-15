import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { access, chmod, copyFile, mkdir, rename, rm } from "node:fs/promises";
import { join } from "node:path";
import type { CompanionCommand } from "./companion.ts";

async function fileHash(path: string) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("hex");
}

/**
 * An AppImage's resources live under a temporary mount, so its companion cannot
 * be a login entry target there. Keep an exact current copy in the user's cache;
 * atomic replacement means a crash never leaves a partially written executable.
 */
export async function prepareAppImageCompanionCommand({
  command,
  cacheDirectory,
}: {
  command: CompanionCommand;
  cacheDirectory: string;
}): Promise<CompanionCommand> {
  const executableIndex = command.arguments.indexOf("--inkling-executable");
  const inklingExecutable =
    executableIndex >= 0 ? command.arguments[executableIndex + 1] : undefined;
  if (!inklingExecutable) throw new Error("The AppImage companion has no inkling executable path.");
  try {
    await access(inklingExecutable);
  } catch {
    throw new Error("The updated inkling executable path is not available.");
  }
  const target = join(cacheDirectory, "companion", "inkling-companion");
  const [sourceHash, targetHash] = await Promise.all([
    fileHash(command.executable),
    fileHash(target).catch(() => null),
  ]);
  if (sourceHash !== targetHash) {
    await mkdir(join(cacheDirectory, "companion"), { recursive: true });
    const temporary = `${target}.${process.pid}.tmp`;
    try {
      await copyFile(command.executable, temporary);
      await chmod(temporary, 0o755);
      await rename(temporary, target);
    } finally {
      await rm(temporary, { force: true }).catch(() => {});
    }
  }
  return { ...command, executable: target };
}
