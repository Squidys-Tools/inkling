import { createHash } from "node:crypto";
import { lstat, mkdir, readFile, readdir, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { assert, choice, generated, g, host, test, type Choice } from "@anomaly/tear/mbt";
import type { OutsideCapture } from "./deep-link.ts";
import { importInbox, type InboxImportSummary } from "./inbox.ts";

type Slot = "a" | "b";
type Behavior = "good" | "permanent" | "transient";
type Act =
  | { op: "writeValid"; slot: Slot; version: number; behavior: Behavior }
  | { op: "writeInvalid"; slot: Slot; version: number }
  | { op: "remove"; slot: Slot }
  | { op: "armReplace"; slot: Slot; version: number }
  | { op: "import" };

type Replacement = { slot: Slot; fp: string };
type Reply =
  | { kind: "writeValid"; written: boolean; fp: string }
  | { kind: "writeInvalid"; written: boolean }
  | { kind: "remove" }
  | { kind: "armReplace"; armed: boolean; fp: string }
  | {
      kind: "import";
      ok: boolean;
      message?: string;
      summary?: InboxImportSummary;
      replacements: Replacement[];
    };

type FileSnapshot = { name: string; fingerprint: string };
type Snap = {
  inboxShape: string;
  rejectedShape: string;
  inboxFiles: FileSnapshot[];
  rejectedFiles: FileSnapshot[];
  created: string[];
  attempts: { fingerprint: string; count: number }[];
  invalidAttempts: string[];
  failures: number;
};
type App = {
  root: string;
  libraryDirectory: string;
  inbox: string;
  rejected: string;
  armed: Map<Slot, string>;
  replacementEvents: Replacement[];
  created: Set<string>;
  attempts: Map<string, number>;
  invalidAttempts: string[];
  failures: unknown[];
  existing: string[];
  writeSerial: number;
  slotWrites: Map<Slot, Promise<void>>;
};
type Tracked = {
  fp: string;
  slot: Slot;
  behavior: Behavior;
  stepWritten: number;
  importsAfter: number;
};
type State = { written: Tracked[] };

const slots = ["a", "b"] as const;
const behaviors = ["good", "permanent", "transient"] as const;
const inboxFileName = (slot: Slot) => `${slot.repeat(64)}.json`;
const fingerprint = (slot: Slot, version: number, behavior: Behavior) =>
  `${slot}-w${version}-${behavior}`;
const replacementFingerprint = (slot: Slot, version: number) => `${slot}-r${version}-good`;
const invalidFingerprint = (slot: Slot, version: number) => `${slot}-x${version}`;
const slotOf = (fp: string) => fp.slice(0, 1) as Slot;
const behaviorOf = (fp: string): Behavior =>
  fp.endsWith("permanent") ? "permanent" : fp.endsWith("transient") ? "transient" : "good";

const captureEnvelope = (fp: string) =>
  JSON.stringify({
    version: 1,
    receivedAt: "2026-01-02T03:04:05.000Z",
    source: "tear inbox model",
    payload: { version: 1, kind: "note", text: `capture ${fp}` },
  });
const invalidEnvelope = (slot: Slot, version: number) => {
  const fp = invalidFingerprint(slot, version);
  if (version % 2 === 0) return `{"version":1,"broken":"${fp}"`;
  return JSON.stringify({
    version: 99,
    receivedAt: "2026-01-02T03:04:05.000Z",
    source: "tear inbox model",
    payload: { version: 1, kind: "note", text: `invalid ${fp}` },
  });
};

const digest = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex").slice(0, 12);
const fileFingerprint = (bytes: Uint8Array) => {
  try {
    const parsed: unknown = JSON.parse(new TextDecoder().decode(bytes));
    if (typeof parsed !== "object" || parsed === null || !("payload" in parsed)) {
      return `unparseable:${digest(bytes)}`;
    }
    const payload = parsed.payload;
    if (typeof payload !== "object" || payload === null || !("text" in payload)) {
      return `unparseable:${digest(bytes)}`;
    }
    const text = payload.text;
    if (typeof text !== "string") return `unparseable:${digest(bytes)}`;
    if (text.startsWith("capture ")) return text.slice("capture ".length);
    if (text.startsWith("invalid ")) return `invalid:${text.slice("invalid ".length)}`;
    return `unknown:${digest(bytes)}`;
  } catch {
    return `unparseable:${digest(bytes)}`;
  }
};

const shape = async (path: string) => {
  const info = await lstat(path).catch(() => null);
  if (!info) return "missing";
  if (info.isSymbolicLink()) return "link";
  if (info.isDirectory()) return "directory";
  if (info.isFile()) return "file";
  return "other";
};

const captureFiles = async (directory: string): Promise<FileSnapshot[]> => {
  let names: string[];
  try {
    names = await readdir(directory);
  } catch {
    return [];
  }
  const rows: FileSnapshot[] = [];
  for (const name of names.sort()) {
    if (!/^[0-9a-f]{64}\.json$/u.test(name)) continue;
    const path = join(directory, name);
    const info = await lstat(path).catch(() => null);
    if (!info?.isFile()) {
      rows.push({ name, fingerprint: "not-regular-file" });
      continue;
    }
    const bytes = await readFile(path).catch(() => null);
    rows.push({ name, fingerprint: bytes ? fileFingerprint(bytes) : "unreadable" });
  }
  return rows
    .map((row) => ({ ...row, name: row.fingerprint }))
    .sort((left, right) => left.fingerprint.localeCompare(right.fingerprint));
};

const captureFingerprint = (capture: OutsideCapture) => {
  if (capture.kind !== "note") return null;
  if (capture.text.startsWith("invalid ")) return `invalid:${capture.text.slice(8)}`;
  if (!capture.text.startsWith("capture ")) return null;
  return capture.text.slice(8);
};

const nextTurn = () => new Promise<void>((resolve) => setImmediate(resolve));

const serializeSlotWrite = <T>(app: App, slot: Slot, write: () => Promise<T>) => {
  const previous = app.slotWrites.get(slot) ?? Promise.resolve();
  const result = previous.then(write);
  app.slotWrites.set(
    slot,
    result.then(
      () => undefined,
      () => undefined,
    ),
  );
  return result;
};

const writeAtomically = (app: App, slot: Slot, contents: string) =>
  serializeSlotWrite(app, slot, async () => {
    const temporary = join(app.inbox, `.write-${app.writeSerial++}.tmp`);
    await writeFile(temporary, contents, "utf8");
    await rename(temporary, join(app.inbox, inboxFileName(slot)));
  });

async function saveStub(app: App, capture: OutsideCapture) {
  await nextTurn();
  const fp = captureFingerprint(capture);
  if (!fp) throw new Error("the importer saved a capture the model did not write");
  if (fp.startsWith("invalid:")) {
    app.invalidAttempts.push(fp);
    throw new Error("an invalid capture reached save");
  }
  const slot = slotOf(fp);
  const replacement = app.armed.get(slot);
  if (replacement && replacement !== fp) {
    await writeAtomically(app, slot, captureEnvelope(replacement));
    app.armed.delete(slot);
    app.replacementEvents.push({ slot, fp: replacement });
  }
  app.attempts.set(fp, (app.attempts.get(fp) ?? 0) + 1);
  const behavior = behaviorOf(fp);
  if (behavior === "permanent") throw new Error("save exploded");
  if (behavior === "transient") throw new Error("database is locked");
  if (app.created.has(fp)) return { id: `item-${fp}`, existing: true };
  app.created.add(fp);
  return { id: `item-${fp}`, existing: false };
}

const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : "The capture could not be saved.";

const importer = host<App, Act, Reply, Snap>({
  open: async (ctx) => {
    const root = join(ctx.dataDir, "capture-inbox-model");
    await rm(root, { recursive: true, force: true });
    const libraryDirectory = join(root, "library");
    const inbox = join(libraryDirectory, "inbox");
    await mkdir(inbox, { recursive: true });
    return {
      root,
      libraryDirectory,
      inbox,
      rejected: join(inbox, "rejected"),
      armed: new Map(),
      replacementEvents: [],
      created: new Set(),
      attempts: new Map(),
      invalidAttempts: [],
      failures: [],
      existing: [],
      writeSerial: 0,
      slotWrites: new Map(),
    };
  },
  act: async (app, action) => {
    if (action.op === "writeValid") {
      const fp = fingerprint(action.slot, action.version, action.behavior);
      try {
        await writeAtomically(app, action.slot, captureEnvelope(fp));
        return { kind: "writeValid", written: true, fp };
      } catch {
        return { kind: "writeValid", written: false, fp };
      }
    }
    if (action.op === "writeInvalid") {
      try {
        await writeAtomically(app, action.slot, invalidEnvelope(action.slot, action.version));
        return { kind: "writeInvalid", written: true };
      } catch {
        return { kind: "writeInvalid", written: false };
      }
    }
    if (action.op === "remove") {
      await serializeSlotWrite(app, action.slot, async () => {
        await rm(join(app.inbox, inboxFileName(action.slot)), { force: true }).catch(
          () => undefined,
        );
      });
      return { kind: "remove" };
    }
    if (action.op === "armReplace") {
      const fp = replacementFingerprint(action.slot, action.version);
      app.armed.set(action.slot, fp);
      return { kind: "armReplace", armed: true, fp };
    }
    const replacementsAtStart = app.replacementEvents.length;
    try {
      const summary = await importInbox({
        libraryDirectory: app.libraryDirectory,
        save: (capture) => saveStub(app, capture),
        onFailure: (failure) => app.failures.push(failure),
        onExisting: (id) => app.existing.push(id),
        sleep: async () => {},
      });
      return {
        kind: "import",
        ok: true,
        summary,
        replacements: app.replacementEvents.slice(replacementsAtStart),
      };
    } catch (error) {
      return {
        kind: "import",
        ok: false,
        message: errorMessage(error),
        replacements: app.replacementEvents.slice(replacementsAtStart),
      };
    }
  },
  observe: async (app) => ({
    inboxShape: await shape(app.inbox),
    rejectedShape: await shape(app.rejected),
    inboxFiles: await captureFiles(app.inbox),
    rejectedFiles: await captureFiles(app.rejected),
    created: [...app.created].sort(),
    attempts: [...app.attempts.entries()]
      .map(([fingerprint, count]) => ({ fingerprint, count }))
      .sort((left, right) => left.fingerprint.localeCompare(right.fingerprint)),
    invalidAttempts: [...app.invalidAttempts].sort(),
    failures: app.failures.length,
  }),
  close: async (app) => {
    await rm(app.root, { recursive: true, force: true });
  },
});

export default test<Act, State, { importer: typeof importer }>({
  id: "capture-inbox-import",
  maxSteps: 12,
  concurrency: 2,
  hosts: { importer },
  state: () => ({ written: [] }),
  choices(w): Choice<Act>[] {
    const actions: Choice<Act>[] = [
      generated(
        "write-valid",
        g.object({
          op: "writeValid",
          slot: g.element(slots),
          version: g.int(0, 2),
          behavior: g.element(behaviors),
        }),
        5,
      ),
      generated(
        "write-invalid",
        g.object({ op: "writeInvalid", slot: g.element(slots), version: g.int(0, 1) }),
        1,
      ),
      choice<Act>({ op: "import" }, 6),
    ];
    const present = new Set<Slot>();
    for (const file of w.snapshots.importer.inboxFiles) {
      const slot = file.fingerprint.slice(0, 1);
      if (slot === "a" || slot === "b") present.add(slot);
    }
    for (const slot of present) {
      actions.push(choice<Act>({ op: "remove", slot }, 1));
      for (let version = 0; version <= 2; version += 1) {
        actions.push(choice<Act>({ op: "armReplace", slot, version }, 1));
      }
    }
    return actions;
  },
  act(w, action) {
    w.hosts.importer.send(action);
  },
  reply(w, sent, value) {
    const reply = value as Reply;
    const action = sent.action;
    const sortWritten = () => {
      w.state.written.sort((left, right) => left.fp.localeCompare(right.fp));
    };
    if (action.op === "writeValid" && reply.kind === "writeValid" && reply.written) {
      w.state.written = w.state.written.filter((row) => row.slot !== action.slot);
      w.state.written.push({
        fp: reply.fp,
        slot: action.slot,
        behavior: action.behavior,
        stepWritten: sent.step,
        importsAfter: 0,
      });
      sortWritten();
      return;
    }
    if (
      (action.op === "writeInvalid" && reply.kind === "writeInvalid" && reply.written) ||
      action.op === "remove"
    ) {
      w.state.written = w.state.written.filter((row) => row.slot !== action.slot);
      return;
    }
    if (action.op !== "import" || reply.kind !== "import") return;
    assert(reply.ok, "import-never-throws", reply.message ?? "importInbox threw");
    for (const replacement of reply.replacements) {
      w.state.written = w.state.written.filter((row) => row.slot !== replacement.slot);
      w.state.written.push({
        fp: replacement.fp,
        slot: replacement.slot,
        behavior: "good",
        stepWritten: sent.step,
        importsAfter: 0,
      });
    }
    sortWritten();
    for (const row of w.state.written) {
      if (row.stepWritten < sent.step) row.importsAfter += 1;
    }
  },
  check(w) {
    const snapshot = w.snapshots.importer;
    const created = new Set(snapshot.created);
    const inbox = new Set(snapshot.inboxFiles.map((file) => file.fingerprint));
    const rejected = new Set(snapshot.rejectedFiles.map((file) => file.fingerprint));
    const attempts = new Map(snapshot.attempts.map((row) => [row.fingerprint, row.count]));
    for (const row of w.state.written) {
      const inInbox = inbox.has(row.fp);
      const inRejected = rejected.has(row.fp);
      const saved = created.has(row.fp);
      assert(
        inInbox || inRejected || saved,
        "capture-never-lost",
        `${row.fp} vanished without being saved or rejected`,
      );
      if (row.behavior === "good" && row.importsAfter > 0) {
        assert(
          saved && !inInbox && !inRejected,
          "good-import-converges",
          `${row.fp}: saved=${saved} inbox=${inInbox} rejected=${inRejected} after ${row.importsAfter} imports`,
        );
      }
      if (row.behavior === "permanent" && row.importsAfter > 0) {
        const count = attempts.get(row.fp) ?? 0;
        assert(
          !saved && inRejected && !inInbox && count >= 3 && count % 3 === 0,
          "rejection-and-retention-sound",
          `${row.fp}: saved=${saved} inbox=${inInbox} rejected=${inRejected} attempts=${count}`,
        );
      }
      if (row.behavior === "transient" && row.importsAfter > 0) {
        assert(
          !saved && inInbox && !inRejected,
          "rejection-and-retention-sound",
          `${row.fp}: saved=${saved} inbox=${inInbox} rejected=${inRejected}`,
        );
      }
    }
    assert(
      snapshot.invalidAttempts.length === 0,
      "rejection-and-retention-sound",
      `invalid captures reached save: ${snapshot.invalidAttempts.join(",")}`,
    );
  },
});
