import type { AgentAccess } from "@inkling/contracts/agent";
import { log } from "@inkling/rpc-electron/log";
import { randomUUID } from "node:crypto";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import { isMissing } from "./storage/shared.ts";

const off: AgentAccess = { read: false, save: false };

async function load(path: string): Promise<AgentAccess> {
  try {
    const parsed = JSON.parse(await readFile(path, "utf8")) as Partial<AgentAccess>;
    if (typeof parsed.read === "boolean" && typeof parsed.save === "boolean")
      return { read: parsed.read, save: parsed.save };
    log("warn", "the AI tools settings are not valid, so both start turned off");
  } catch (cause) {
    if (!isMissing(cause))
      log("warn", "the AI tools settings could not be read, so both start turned off", {}, cause);
  }
  return off;
}

/** The two switches for the user's AI tools, kept beside the database so no export carries them. */
export async function createAgentAccess(path: string) {
  let settings = await load(path);
  let writing: Promise<void> = Promise.resolve();
  return {
    current: () => settings,
    /** Turning a switch off takes effect at once, before it is on disk. */
    set(next: AgentAccess) {
      settings = { read: next.read, save: next.save };
      const saved = settings;
      writing = writing
        .catch(() => {})
        .then(async () => {
          await mkdir(dirname(path), { recursive: true });
          const temporary = `${path}.${randomUUID()}.tmp`;
          try {
            await writeFile(temporary, JSON.stringify(saved), { flag: "wx", mode: 0o600 });
            await rename(temporary, path);
          } finally {
            await rm(temporary, { force: true }).catch(() => {});
          }
        });
      return writing.then(() => settings);
    },
  };
}

export type AgentAccessStore = Awaited<ReturnType<typeof createAgentAccess>>;
