import { expect, test } from "bun:test";
import { LibraryServedElsewhere } from "./handshake.ts";
import { reachService } from "./reach.ts";

/** A socket with whichever service holds it, and what `start` would put there. */
function host({ running, installed }: { running?: string; installed?: string }) {
  let current = running;
  const events: string[] = [];
  return {
    events,
    dial: async () => {
      const build = current;
      if (!build) throw new Error("nothing is listening");
      return {
        build,
        stop: async () => {
          events.push(`stopped ${build}`);
          current = undefined;
        },
      };
    },
    start: () => {
      events.push("started");
      current = installed;
      return { running: () => current !== undefined };
    },
  };
}

test("a running service of this build is used as it is", async () => {
  const service = host({ running: "2", installed: "2" });
  expect((await reachService({ build: "2", ...service })).build).toBe("2");
  expect(service.events).toEqual([]);
});

test("a service left by another build is replaced", async () => {
  const service = host({ running: "1", installed: "2" });
  expect((await reachService({ build: "2", ...service })).build).toBe("2");
  expect(service.events).toEqual(["stopped 1", "started"]);
});

test("files replaced by an update under a running app do not restart the service for ever", async () => {
  const service = host({ installed: "3" });
  expect((await reachService({ build: "2", ...service })).build).toBe("3");
  expect(service.events).toEqual(["started"]);
});

test("a service that never answers is given up on", async () => {
  const service = host({});
  await expect(reachService({ build: "2", timeoutMillis: 100, ...service })).rejects.toThrow(
    "nothing is listening",
  );
});

test("a command takes a running service of any version rather than replace it", async () => {
  const service = host({ running: "1", installed: "2" });

  expect((await reachService({ build: null, ...service })).build).toBe("1");
  expect(service.events).toEqual([]);
});

test("a library that a self-hosted inkling serves is left alone at once", async () => {
  const service = host({ installed: "2" });
  const dial = async () => {
    throw new LibraryServedElsewhere();
  };
  await expect(reachService({ build: "2", ...service, dial })).rejects.toThrow("self-hosted");
  expect(service.events).toEqual([]);
});
