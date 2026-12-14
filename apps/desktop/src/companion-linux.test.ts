import { expect, test } from "bun:test";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { prepareAppImageCompanionCommand } from "./companion-linux.ts";

test("an AppImage companion is copied intact to a stable executable path", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-appimage-companion-"));
  try {
    const mounted = join(root, "mounted", "inkling-companion");
    await mkdir(join(root, "mounted"), { recursive: true });
    await writeFile(mounted, "companion-binary");
    const command = {
      executable: mounted,
      arguments: ["--library-directory", join(root, "library")],
    };

    const prepared = await prepareAppImageCompanionCommand({
      command,
      cacheDirectory: join(root, "cache"),
    });
    expect(prepared.executable).toBe(join(root, "cache", "companion", "inkling-companion"));
    expect(prepared.arguments).toEqual(command.arguments);
    await expect(readFile(prepared.executable, "utf8")).resolves.toBe("companion-binary");

    await writeFile(prepared.executable, "corrupt");
    const repaired = await prepareAppImageCompanionCommand({
      command,
      cacheDirectory: join(root, "cache"),
    });
    await expect(readFile(repaired.executable, "utf8")).resolves.toBe("companion-binary");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
