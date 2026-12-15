import type { UpdateChannel, UpdateState } from "@inkling/contracts/desktop";
import { assert, choice, generated, g, host, test, type Choice } from "@anomaly/tear/mbt";
import type { CancellationToken } from "builder-util-runtime";
import { EventEmitter } from "node:events";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { createUpdateController } from "./controller.ts";

const CURRENT_VERSION = "0.1.0";
const VERSION_A = "0.2.0";
const VERSION_B = "0.3.0";
const NIGHTLY_A = "0.2.0-nightly.20261214.1";
const NIGHTLY_B = "0.3.0-nightly.20261214.1";
const ALL_VERSIONS = [VERSION_A, VERSION_B, NIGHTLY_A, NIGHTLY_B] as const;

type Version = (typeof ALL_VERSIONS)[number];
type Offer = "a" | "b" | "nightly-a" | "nightly-b" | "none" | "error";
type Delay = 0 | 6 | 14 | 24;
type InstallOutcome = "success" | "failure";
type Act =
  | { op: "feed"; offer: Offer; delay: 0 | 6 | 14 }
  | { op: "check"; delay: 0 | 4 }
  | { op: "download"; version: Version; delay: Delay }
  | { op: "cancel"; delay: Delay }
  | { op: "automatic"; enabled: boolean }
  | { op: "channel"; channel: UpdateChannel }
  | { op: "install"; version: Version; delay: Delay; installer: InstallOutcome }
  | { op: "quit"; phase: "begin" | "cancel" }
  | { op: "quit"; phase: "finish"; installer: InstallOutcome };
type Reply =
  | { op: Act["op"]; ok: false; message: string }
  | { op: "feed"; ok: true; offer: Offer }
  | { op: "check"; ok: true; version: string | null }
  | {
      op: "download" | "automatic" | "channel" | "cancel" | "install" | "quit";
      ok: true;
      state: UpdateState;
    };
type InstallAudit = {
  version: string;
  mode: "restart" | "quit";
  seenStatus: UpdateState["status"] | null;
  seenAvailableVersion: string | null;
  seenDownloadedVersion: string | null;
  quitAutomatic: boolean | null;
  quitDownloadedVersion: string | null;
  quitStatus: UpdateState["status"] | null;
};
type SavedPreferences = {
  channel?: UpdateChannel;
  automaticUpdates?: boolean;
  install?: { from: string; target: string };
};
type Snap = {
  state: UpdateState;
  counts: { checks: number; downloads: number };
  downloadVersions: string[];
  installAudits: InstallAudit[];
  statusLog: string[];
  preferences: {
    channel: string | null;
    automaticUpdates: boolean | null;
    install: { from: string; target: string } | null;
  };
  updater: {
    autoDownload: boolean;
    autoInstallOnAppQuit: boolean;
    allowDowngrade: boolean;
    allowPrerelease: boolean;
    channel: string | null;
  };
};
type QuitObservation = {
  armed: boolean;
  automatic: boolean | null;
  downloadedVersion: string | null;
  status: UpdateState["status"] | null;
};
type App = {
  controller: ReturnType<typeof createUpdateController>;
  updater: FakeUpdater;
  preferences: {
    read: () => Promise<SavedPreferences>;
    write: (value: object) => Promise<void>;
  };
  feed: { value: Offer };
  installer: { outcome: InstallOutcome };
  visible: { state: UpdateState };
  quit: QuitObservation;
  counts: { checks: number; downloads: number };
  downloadVersions: string[];
  installAudits: InstallAudit[];
  statusLog: string[];
  root: string;
};
type State = {
  quitArmed: boolean;
  quitInstallCalled: boolean;
  visibleDownloadedVersion: string | null;
  roundStep: number;
  roundSignatures: string[];
};

const microtasks = async (count: number) => {
  for (let i = 0; i < count; i++) await Promise.resolve();
};
const macrotask = () => new Promise<void>((resolve) => setImmediate(resolve));
const payload = (version: Version) => `verified update payload ${version}`;
const isVersion = (value: string | null): value is Version =>
  value === VERSION_A || value === VERSION_B || value === NIGHTLY_A || value === NIGHTLY_B;
const versionFor = (offer: Offer): Version | null => {
  if (offer === "a") return VERSION_A;
  if (offer === "b") return VERSION_B;
  if (offer === "nightly-a") return NIGHTLY_A;
  if (offer === "nightly-b") return NIGHTLY_B;
  return null;
};
const memoryPreferences = () => {
  let saved: SavedPreferences = {};
  const installFrom = (value: unknown) => {
    if (typeof value !== "object" || value === null || !("from" in value) || !("target" in value)) {
      throw new Error("test preferences write had a bad install record");
    }
    if (typeof value.from !== "string" || typeof value.target !== "string") {
      throw new Error("test preferences write had a bad install record");
    }
    return { from: value.from, target: value.target };
  };
  return {
    read: async () => ({
      ...(saved.channel === undefined ? {} : { channel: saved.channel }),
      ...(saved.automaticUpdates === undefined ? {} : { automaticUpdates: saved.automaticUpdates }),
      ...(saved.install === undefined ? {} : { install: { ...saved.install } }),
    }),
    write: async (value: object) => {
      await microtasks(1);
      const channel = "channel" in value ? value.channel : undefined;
      const automaticUpdates = "automaticUpdates" in value ? value.automaticUpdates : undefined;
      const install = "install" in value ? value.install : undefined;
      if (channel !== undefined && channel !== "latest" && channel !== "nightly") {
        throw new Error("test preferences write had a bad channel");
      }
      if (automaticUpdates !== undefined && typeof automaticUpdates !== "boolean") {
        throw new Error("test preferences write had bad automaticUpdates");
      }
      saved = {
        ...(channel === undefined ? {} : { channel }),
        ...(automaticUpdates === undefined ? {} : { automaticUpdates }),
        ...(install === undefined ? {} : { install: installFrom(install) }),
      };
    },
  };
};

class FakeUpdater extends EventEmitter {
  autoDownload = true;
  autoInstallOnAppQuit = true;
  allowDowngrade = true;
  allowPrerelease = true;
  channel: string | null = null;
  private lastVersion: Version | null = null;

  constructor(
    private readonly feed: { value: Offer },
    private readonly files: Record<Version, { path: string; sha512: string }>,
    private readonly counts: { checks: number; downloads: number },
    private readonly downloadVersions: string[],
  ) {
    super();
  }

  async checkForUpdates() {
    this.counts.checks++;
    await microtasks(10);
    const offer = this.feed.value;
    if (offer === "error") throw new Error("update feed offline");
    const version = versionFor(offer);
    this.lastVersion = version;
    return {
      isUpdateAvailable: version !== null,
      updateInfo: {
        version: version ?? CURRENT_VERSION,
        files:
          version === null
            ? []
            : [
                {
                  url: `${version}.deb`,
                  sha512: this.files[version].sha512,
                },
              ],
      },
    };
  }

  async downloadUpdate(_token?: CancellationToken) {
    this.counts.downloads++;
    const version = this.lastVersion;
    this.downloadVersions.push(version ?? "none");
    await microtasks(8);
    this.emit("download-progress", { percent: 42 });
    await microtasks(16);
    return version === null ? [] : [this.files[version].path];
  }
}

const updates = host<App, Act, Reply, Snap>({
  open: async (ctx) => {
    await mkdir(ctx.dataDir, { recursive: true });
    const root = await mkdtemp(join(ctx.dataDir, "fixture-"));
    const files = {
      [VERSION_A]: { path: join(root, `${VERSION_A}.deb`), sha512: "" },
      [VERSION_B]: { path: join(root, `${VERSION_B}.deb`), sha512: "" },
      [NIGHTLY_A]: { path: join(root, `${NIGHTLY_A}.deb`), sha512: "" },
      [NIGHTLY_B]: { path: join(root, `${NIGHTLY_B}.deb`), sha512: "" },
    };
    for (const version of ALL_VERSIONS) {
      files[version].sha512 = createHash("sha512").update(payload(version)).digest("base64");
      await writeFile(files[version].path, payload(version));
    }
    const feed = { value: "a" as Offer };
    const installer = { outcome: "success" as InstallOutcome };
    const counts = { checks: 0, downloads: 0 };
    const downloadVersions: string[] = [];
    const installAudits: InstallAudit[] = [];
    const statusLog: string[] = [];
    const updater = new FakeUpdater(feed, files, counts, downloadVersions);
    const preferences = memoryPreferences();
    const quit: QuitObservation = {
      armed: false,
      automatic: null,
      downloadedVersion: null,
      status: null,
    };
    const current: { controller?: ReturnType<typeof createUpdateController> } = {};
    const visible: { state: UpdateState } = {
      state: {
        channel: "latest",
        automaticUpdates: false,
        currentVersion: CURRENT_VERSION,
        status: "idle",
        availableVersion: null,
        downloadedVersion: null,
        progress: null,
        message: null,
        errorContext: null,
        installFailureTarget: null,
      },
    };
    const controller = createUpdateController({
      autoUpdater: updater,
      currentVersion: CURRENT_VERSION,
      preferences,
      install: async (_file, version, _sha512, mode) => {
        const seen = current.controller ? await current.controller.getState() : null;
        installAudits.push({
          version,
          mode,
          seenStatus: seen?.status ?? null,
          seenAvailableVersion: seen?.availableVersion ?? null,
          seenDownloadedVersion: seen?.downloadedVersion ?? null,
          quitAutomatic: quit.automatic,
          quitDownloadedVersion: quit.downloadedVersion,
          quitStatus: quit.status,
        });
        await microtasks(6);
        if (installer.outcome === "failure") throw new Error("installer refused");
      },
      onChange: (state) => {
        visible.state = { ...state };
        statusLog.push(state.status);
      },
    });
    current.controller = controller;
    visible.state = await controller.getState();
    return {
      controller,
      updater,
      preferences,
      feed,
      installer,
      visible,
      quit,
      counts,
      downloadVersions,
      installAudits,
      statusLog,
      root,
    };
  },
  act: async (app, action) => {
    if ("delay" in action) await microtasks(action.delay);
    try {
      if (action.op === "feed") {
        app.feed.value = action.offer;
        return { op: "feed", ok: true, offer: action.offer };
      }
      if (action.op === "check") {
        const found = await app.controller.checkForUpdates();
        return { op: "check", ok: true, version: found?.version ?? null };
      }
      if (action.op === "download") {
        return {
          op: "download",
          ok: true,
          state: await app.controller.downloadUpdate(action.version),
        };
      }
      if (action.op === "cancel") {
        return { op: "cancel", ok: true, state: await app.controller.cancelDownload() };
      }
      if (action.op === "automatic") {
        return {
          op: "automatic",
          ok: true,
          state: await app.controller.setAutomaticUpdates(action.enabled),
        };
      }
      if (action.op === "channel") {
        return { op: "channel", ok: true, state: await app.controller.setChannel(action.channel) };
      }
      if (action.op === "install") {
        app.installer.outcome = action.installer;
        return {
          op: "install",
          ok: true,
          state: await app.controller.installUpdate(action.version),
        };
      }
      if (action.phase === "begin") {
        app.quit.armed = true;
        app.quit.automatic = app.visible.state.automaticUpdates;
        app.quit.downloadedVersion = app.visible.state.downloadedVersion;
        app.quit.status = app.visible.state.status;
        app.controller.beginQuit();
        return { op: "quit", ok: true, state: await app.controller.getState() };
      }
      if (action.phase === "cancel") {
        app.quit.armed = false;
        app.quit.automatic = null;
        app.quit.downloadedVersion = null;
        app.quit.status = null;
        app.controller.cancelQuit();
        return { op: "quit", ok: true, state: await app.controller.getState() };
      }
      if (!("installer" in action)) throw new Error("unknown update action");
      app.installer.outcome = action.installer;
      return { op: "quit", ok: true, state: await app.controller.installUpdateOnQuit() };
    } catch (error) {
      return {
        op: action.op,
        ok: false,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  },
  settle: async (app) => {
    await macrotask();
    for (let i = 0; i < 5_000; i++) {
      const status = (await app.controller.getState()).status;
      if (status !== "checking" && status !== "downloading") return;
      await macrotask();
    }
    assert(false, "update-work-settles", "checking or downloading survived 5000 macrotasks");
  },
  observe: async (app) => {
    const state = await app.controller.getState();
    const preferences = await app.preferences.read();
    return {
      state: { ...state },
      counts: { ...app.counts },
      downloadVersions: [...app.downloadVersions],
      installAudits: app.installAudits.map((audit) => ({ ...audit })),
      statusLog: [...app.statusLog],
      preferences: {
        channel: preferences.channel ?? null,
        automaticUpdates: preferences.automaticUpdates ?? null,
        install: preferences.install ? { ...preferences.install } : null,
      },
      updater: {
        autoDownload: app.updater.autoDownload,
        autoInstallOnAppQuit: app.updater.autoInstallOnAppQuit,
        allowDowngrade: app.updater.allowDowngrade,
        allowPrerelease: app.updater.allowPrerelease,
        channel: app.updater.channel,
      },
    };
  },
  close: async (app) => {
    await rm(app.root, { recursive: true, force: true });
  },
});

const offerGen = g.element<Offer>(["a", "b", "nightly-a", "nightly-b", "none", "error"]);
const legalTransition = (from: string, to: string) => {
  if (to === "checking") return from !== "installing";
  if (to === "up-to-date" || to === "available") return from === "checking";
  if (to === "downloading") return from === "checking";
  if (to === "downloaded") return from === "downloading" || from === "checking";
  if (to === "cancelled") return from === "checking" || from === "downloading";
  if (to === "installing") return from === "downloaded" || from === "error" || from === "cancelled";
  if (to === "error") {
    return ["checking", "downloading", "downloaded", "error", "installing"].includes(from);
  }
  if (to === "idle") return from !== "checking" && from !== "downloading" && from !== "installing";
  return false;
};
const expectedRejection = (message: string) =>
  message.includes("An update action is already running.") ||
  message.includes("Check for this update before downloading it.") ||
  message.includes("Download this update before installing it.");

export default test<Act, State, { updates: typeof updates }>({
  id: "update-controller",
  maxSteps: 14,
  concurrency: 2,
  hosts: { updates },
  state: () => ({
    quitArmed: false,
    quitInstallCalled: false,
    visibleDownloadedVersion: null,
    roundStep: 0,
    roundSignatures: [],
  }),
  choices(w): Choice<Act>[] {
    const state = w.snapshots.updates.state;
    if (state.status === "installing" || w.state.quitInstallCalled) return [];
    const versionGen = isVersion(state.availableVersion)
      ? g.constant<Version>(state.availableVersion)
      : g.element<Version>(ALL_VERSIONS);
    const acts: Choice<Act>[] = [
      generated<Act>(
        "feed",
        g.object({
          op: g.constant("feed"),
          offer: offerGen,
          delay: g.element<0 | 6 | 14>([0, 6, 14]),
        }),
        3,
      ),
      generated<Act>(
        "check",
        g.object({ op: g.constant("check"), delay: g.element<0 | 4>([0, 4]) }),
        4,
      ),
      generated<Act>(
        "download",
        g.object({
          op: g.constant("download"),
          version: versionGen,
          delay: g.element<Delay>([0, 6, 14, 24]),
        }),
        state.availableVersion === null ? 1 : 5,
      ),
      generated<Act>(
        "cancel",
        g.object({ op: g.constant("cancel"), delay: g.element<Delay>([0, 6, 14, 24]) }),
        3,
      ),
      generated<Act>(
        "install",
        g.object({
          op: g.constant("install"),
          version: versionGen,
          delay: g.element<Delay>([0, 6, 14, 24]),
          installer: g.element<InstallOutcome>(["success", "failure"]),
        }),
        state.downloadedVersion === null ? 1 : state.status === "error" ? 10 : 4,
      ),
      choice<Act>({ op: "automatic", enabled: !state.automaticUpdates }, 2),
      choice<Act>({ op: "channel", channel: state.channel === "latest" ? "nightly" : "latest" }, 1),
    ];
    if (state.downloadedVersion !== null) {
      acts.push(choice<Act>({ op: "feed", offer: "error", delay: 0 }, 5));
      acts.push(choice<Act>({ op: "feed", offer: "none", delay: 0 }, 1));
    }
    if (state.status === "downloaded" && isVersion(state.downloadedVersion)) {
      acts.push(choice<Act>({ op: "download", version: state.downloadedVersion, delay: 0 }, 5));
    }
    if (state.status === "error" && isVersion(state.downloadedVersion)) {
      acts.push(
        choice<Act>(
          { op: "install", version: state.downloadedVersion, delay: 0, installer: "success" },
          8,
        ),
      );
    }
    if (!w.state.quitArmed) {
      acts.push(
        choice<Act>({ op: "quit", phase: "begin" }, state.downloadedVersion === null ? 1 : 3),
      );
    }
    if (w.state.quitArmed) {
      if (!w.state.quitInstallCalled) {
        const readyToInstall = state.downloadedVersion !== null;
        acts.push(choice<Act>({ op: "quit", phase: "cancel" }, 1));
        acts.push(
          choice<Act>(
            { op: "quit", phase: "finish", installer: "success" },
            readyToInstall ? 5 : 1,
          ),
        );
        acts.push(
          choice<Act>(
            { op: "quit", phase: "finish", installer: "failure" },
            readyToInstall ? 2 : 1,
          ),
        );
      }
    }
    return acts;
  },
  act(w, action) {
    if (w.state.roundStep !== w.step) {
      w.state.roundStep = w.step;
      w.state.roundSignatures = [];
    }
    w.state.roundSignatures.push(
      action.op === "automatic" ? `automatic:${action.enabled}` : action.op,
    );
    w.state.visibleDownloadedVersion = w.snapshots.updates.state.downloadedVersion;
    if (action.op === "quit") {
      if (action.phase === "begin") w.state.quitArmed = true;
      if (action.phase === "cancel") {
        w.state.quitArmed = false;
        w.state.quitInstallCalled = false;
      }
      if (action.phase === "finish") w.state.quitInstallCalled = true;
    }
    w.hosts.updates.send(action);
  },
  reply(w, sent, value) {
    const reply = value as Reply;
    if (!reply.ok) {
      assert(
        expectedRejection(reply.message),
        "expected-rejection",
        `${sent.action.op} rejected unexpectedly: ${reply.message}`,
      );
      const invalidatingWork = w.state.roundSignatures.some(
        (signature) =>
          signature === "check" ||
          signature === "download" ||
          signature === "channel" ||
          signature === "automatic:true",
      );
      if (
        reply.op === "install" &&
        reply.message.includes("Download this update before installing it.") &&
        sent.action.op === "install" &&
        w.state.visibleDownloadedVersion === sent.action.version &&
        !invalidatingWork
      ) {
        assert(
          false,
          "visible-download-installable",
          `${sent.action.version} was visibly downloaded at quiet but install rejected: ${reply.message}`,
        );
      }
      return;
    }
    if (reply.op === "check" && reply.version !== null) {
      assert(isVersion(reply.version), "check-reply-version", `check offered ${reply.version}`);
    }
    if (
      (reply.op === "download" || reply.op === "install") &&
      sent.action.op === reply.op &&
      reply.state.status === "downloaded"
    ) {
      assert(
        reply.state.downloadedVersion === sent.action.version,
        "downloaded-reply-version",
        `downloaded ${reply.state.downloadedVersion ?? "nothing"} for ${sent.action.version}`,
      );
    }
    if ((reply.op === "install" || reply.op === "quit") && reply.state.status === "installing") {
      assert(
        reply.state.downloadedVersion !== null,
        "install-target-visible",
        "an install started without a visible downloaded version",
      );
    }
  },
  check(w) {
    const snap = w.snapshots.updates;
    const state = snap.state;
    assert(
      state.progress === null || (state.progress >= 0 && state.progress <= 100),
      "progress-range",
      `progress is ${String(state.progress)}`,
    );
    if (state.downloadedVersion !== null) {
      assert(
        state.availableVersion === state.downloadedVersion,
        "downloaded-offer-match",
        `downloaded ${state.downloadedVersion} while offering ${state.availableVersion ?? "nothing"}`,
      );
    }
    if (state.status === "idle" || state.status === "up-to-date") {
      assert(
        state.availableVersion === null && state.downloadedVersion === null,
        "empty-state-has-no-versions",
        `${state.status} still names ${state.availableVersion ?? "no offer"}/${state.downloadedVersion ?? "no download"}`,
      );
    }
    if (state.status === "available") {
      assert(state.availableVersion !== null, "available-status-has-version");
    }
    if (state.status === "downloaded" || state.status === "installing") {
      assert(
        state.downloadedVersion !== null,
        "downloaded-status-has-version",
        `${state.status} has no downloaded version`,
      );
    }
    assert(!snap.updater.autoDownload, "updater-auto-download-disabled");
    assert(!snap.updater.autoInstallOnAppQuit, "updater-auto-install-disabled");
    assert(!snap.updater.allowDowngrade, "updater-downgrades-disabled");
    for (let i = 1; i < snap.statusLog.length; i++) {
      const from = snap.statusLog[i - 1];
      const to = snap.statusLog[i];
      if (from === to) continue;
      assert(legalTransition(from, to), "lifecycle-transition", `status moved ${from} -> ${to}`);
    }
    for (const audit of snap.installAudits) {
      assert(
        audit.seenStatus === "installing",
        "install-handoff-status",
        `${audit.version} installer saw ${audit.seenStatus ?? "no state"}`,
      );
      assert(
        audit.seenDownloadedVersion === audit.version,
        "install-handoff-downloaded",
        `${audit.version} installer saw downloaded ${audit.seenDownloadedVersion ?? "nothing"}`,
      );
      assert(
        audit.seenAvailableVersion === audit.version,
        "install-handoff-offered",
        `${audit.version} installer saw offer ${audit.seenAvailableVersion ?? "nothing"}`,
      );
      if (audit.mode === "quit") {
        assert(
          audit.quitAutomatic === true,
          "quit-install-requires-opt-in-at-begin",
          `${audit.version} installed at quit after begin with automatic ${String(audit.quitAutomatic)}`,
        );
        assert(
          audit.quitDownloadedVersion === audit.version,
          "quit-install-version-frozen-at-begin",
          `${audit.version} installed at quit after begin frozen at ${audit.quitDownloadedVersion ?? "nothing"}`,
        );
        assert(
          audit.quitStatus !== "checking" &&
            audit.quitStatus !== "downloading" &&
            audit.quitStatus !== "installing",
          "quit-install-not-during-visible-update-work",
          `${audit.version} installed at quit after begin during ${audit.quitStatus ?? "no visible status"}`,
        );
      }
    }
  },
});
