import { expect, test } from "bun:test";
import { installWithCompanionStopped } from "./install-with-companion.ts";

test("the companion stops before install, and failure before completion restores it", async () => {
  const events: string[] = [];
  const stop = async () => {
    events.push("stop");
  };
  const restore = async () => {
    events.push("restore");
  };

  await installWithCompanionStopped({
    stopCompanion: stop,
    install: async () => {
      events.push("install");
    },
    restoreCompanion: restore,
  });
  expect(events).toEqual(["stop", "install"]);

  const failure = new Error("canceled");
  await expect(
    installWithCompanionStopped({
      stopCompanion: stop,
      install: async () => {
        events.push("failed-install");
        throw failure;
      },
      restoreCompanion: restore,
    }),
  ).rejects.toBe(failure);
  expect(events).toEqual(["stop", "install", "stop", "failed-install", "restore"]);
});

test("a companion that will not stop prevents the installer handoff", async () => {
  let installed = false;
  let restored = false;
  await expect(
    installWithCompanionStopped({
      stopCompanion: async () => {
        throw new Error("still running");
      },
      install: async () => {
        installed = true;
      },
      restoreCompanion: async () => {
        restored = true;
      },
    }),
  ).rejects.toThrow("still running");
  expect(installed).toBe(false);
  expect(restored).toBe(true);
});
