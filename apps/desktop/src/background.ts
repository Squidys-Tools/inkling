import { captureCompanionPort } from "@inkling/contracts/capture";
import type { BackgroundState } from "@inkling/contracts/desktop";
import { Option, Schema } from "effect";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { tokenLooksValid } from "./capture/pairing-token.ts";

const PreferencesFile = Schema.Struct({ enabled: Schema.optionalKey(Schema.Boolean) });
const decode = Schema.decodeUnknownOption(Schema.fromJsonString(PreferencesFile));

const readText = (path: string) =>
  readFile(path, "utf8").catch((error: NodeJS.ErrnoException) =>
    error.code === "ENOENT" ? null : Promise.reject(error),
  );

async function writeAtomically(directory: string, path: string, contents: string) {
  await mkdir(directory, { recursive: true });
  const temporary = `${path}.${process.pid}.tmp`;
  try {
    await writeFile(temporary, contents, { mode: 0o600 });
    await rename(temporary, path);
  } finally {
    await rm(temporary, { force: true }).catch(() => {});
  }
}

const reason = (error: unknown) => {
  if (!(error instanceof Error) || !error.message) return "";
  const [first] = error.message.split(/\r?\n/u, 1);
  return `: ${first.slice(0, 160)}`;
};

/**
 * Asks the capture companion an earlier version left running to quit, so it does not
 * keep its port and tray icon until the next sign-in.
 */
export async function retireCaptureCompanion(libraryDirectory: string) {
  const token = (await readText(join(libraryDirectory, "pairing_token")))?.trim();
  if (!token || !tokenLooksValid(token)) return;
  await fetch(`http://127.0.0.1:${captureCompanionPort}/v1/quit`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    signal: AbortSignal.timeout(1_000),
    // None was running.
  }).catch(() => {});
}

/** Why this build cannot keep running after it quits, or null when it can. */
export function backgroundDisabledReason({
  isPackaged,
  portable,
}: {
  isPackaged: boolean;
  portable: boolean;
}) {
  if (!isPackaged) return "Keeping inkling running works only in installed release builds.";
  if (portable)
    return "Keeping inkling running is off in portable mode so nothing is registered outside the portable folder.";
  return null;
}

/**
 * Whether the library service stays after the app quits, and starts at sign-in. The
 * choice is in `background.json` in the library folder, machine-local like the library.
 */
export function createBackgroundSetting({
  libraryDirectory,
  disabledReason,
  setLoginEntry,
  onMigrated = async () => {},
  onChange = () => {},
}: {
  libraryDirectory: string;
  disabledReason: string | null;
  /** Adds or removes the entry that starts inkling in the background at sign-in. */
  setLoginEntry: (enabled: boolean) => Promise<void>;
  /** The capture companion's setting was taken over, so its process should end. */
  onMigrated?: () => Promise<void>;
  onChange?: (state: BackgroundState) => void;
}) {
  const path = join(libraryDirectory, "background.json");
  let enabled = false;
  // Unknown until a choice is read or made; nothing registered is touched before then.
  let chosen = false;
  let message: string | null = disabledReason;
  let failed = false;

  const state = (): BackgroundState => ({
    enabled,
    status: disabledReason ? "unsupported" : failed ? "error" : enabled ? "on" : "off",
    message,
  });

  const register = async () => {
    message = null;
    try {
      await setLoginEntry(enabled);
    } catch (error) {
      message = enabled
        ? `Starting at sign-in could not be saved${reason(error)}`
        : `The sign-in entry could not be removed${reason(error)}`;
    }
  };

  const save = () => writeAtomically(libraryDirectory, path, `${JSON.stringify({ enabled })}\n`);

  const load = async () => {
    const own = await readText(path);
    // The capture companion's switch carries over to the service that replaced it.
    const text = own ?? (await readText(join(libraryDirectory, "companion.json")));
    if (text === null) return;
    const decoded = decode(text);
    if (Option.isNone(decoded)) throw new Error("the settings file is damaged");
    enabled = decoded.value.enabled === true;
    chosen = true;
    if (own !== null) return;
    await save();
    if (enabled) await onMigrated().catch(() => {});
  };

  let queue: Promise<unknown> = (async () => {
    if (disabledReason) return;
    try {
      await load();
    } catch (error) {
      failed = true;
      message = `The background setting could not be read${reason(error)}`;
      return;
    }
    // Written again each launch: the app may have moved, as an updated AppImage does.
    if (chosen) await register();
  })();
  const ready = queue.then(() => {});

  return {
    ready,
    /** Valid once `ready` settles. */
    enabled: () => !disabledReason && enabled,
    async state() {
      await queue;
      return state();
    },
    set(next: boolean) {
      const result = queue.then(async () => {
        if (disabledReason) throw new Error(disabledReason);
        const previous = enabled;
        enabled = next;
        try {
          await save();
        } catch (error) {
          enabled = previous;
          throw error;
        }
        chosen = true;
        failed = false;
        await register();
        onChange(state());
        return state();
      });
      queue = result.catch(() => {});
      return result;
    },
  };
}
