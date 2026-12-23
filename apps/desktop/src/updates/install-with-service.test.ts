import { expect, test } from "bun:test";
import { installWithServiceStopped } from "./install-with-service.ts";

test("the service stops before install, and failure before completion restores it", async () => {
  const events: string[] = [];
  const stop = async () => {
    events.push("stop");
  };
  const restore = async () => {
    events.push("restore");
  };

  await installWithServiceStopped({
    stopService: stop,
    install: async () => {
      events.push("install");
    },
    restoreService: restore,
  });
  expect(events).toEqual(["stop", "install"]);

  const failure = new Error("canceled");
  await expect(
    installWithServiceStopped({
      stopService: stop,
      install: async () => {
        events.push("failed-install");
        throw failure;
      },
      restoreService: restore,
    }),
  ).rejects.toBe(failure);
  expect(events).toEqual(["stop", "install", "stop", "failed-install", "restore"]);
});

test("a service that will not stop prevents the installer handoff", async () => {
  let installed = false;
  let restored = false;
  await expect(
    installWithServiceStopped({
      stopService: async () => {
        throw new Error("still running");
      },
      install: async () => {
        installed = true;
      },
      restoreService: async () => {
        restored = true;
      },
    }),
  ).rejects.toThrow("still running");
  expect(installed).toBe(false);
  expect(restored).toBe(true);
});
