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
    await writeFile(join(root, "inkling.AppImage"), "appimage");
    const command = {
      executable: mounted,
      arguments: [
        "--library-directory",
        join(root, "library"),
        "--inkling-executable",
        join(root, "inkling.AppImage"),
      ],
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

test("an AppImage companion fails closed when its inkling executable path does not exist", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-appimage-missing-target-"));
  try {
    const mounted = join(root, "mounted", "inkling-companion");
    await mkdir(join(root, "mounted"), { recursive: true });
    await writeFile(mounted, "companion-binary");

    await expect(
      prepareAppImageCompanionCommand({
        command: {
          executable: mounted,
          arguments: ["--inkling-executable", join(root, "deleted", "inkling.AppImage")],
        },
        cacheDirectory: join(root, "cache"),
      }),
    ).rejects.toThrow("updated inkling executable path is not available");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
