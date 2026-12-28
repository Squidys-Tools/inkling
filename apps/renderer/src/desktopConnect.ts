import type {
  AiApp,
  AiConnection,
  DesktopBridge,
  UpdateChannel as UiUpdateChannel,
  UpdateState as UiUpdateState,
} from "inkling-library-core/desktop";
import {
  createInklingClients,
  UpdateChannel as PbUpdateChannel,
  type UpdateSnapshot,
  UpdateStatus as PbUpdateStatus,
} from "inkling-rpc";

type ConnectDesktopSubBridges = Pick<
  DesktopBridge,
  "updates" | "diagnostics" | "screenshots" | "agents" | "remoteAccess"
>;

const TRAILING_SLASHES_RE = /\/+$/u;
const UPDATE_STATUS_MAP: Partial<Record<PbUpdateStatus, UiUpdateState["status"]>> = {
  [PbUpdateStatus.CHECKING]: "checking",
  [PbUpdateStatus.UP_TO_DATE]: "up-to-date",
  [PbUpdateStatus.AVAILABLE]: "available",
  [PbUpdateStatus.DOWNLOADING]: "downloading",
  [PbUpdateStatus.READY]: "downloaded",
  [PbUpdateStatus.ERROR]: "error",
  [PbUpdateStatus.INSTALLING]: "installing",
};

const subBridgeCache = new Map<string, ConnectDesktopSubBridges>();

/** Clears cached Connect-RPC desktop sub-bridge instances (primarily for tests). */
export function clearConnectDesktopSubBridgeCache(): void {
  subBridgeCache.clear();
}

/** Maps a Protobuf `DesktopService.UpdateSnapshot` into Inkling's UI `UpdateState`. */
export function mapUpdateSnapshot(snapshot: UpdateSnapshot | undefined): UiUpdateState {
  const channel: UiUpdateChannel =
    snapshot?.channel === PbUpdateChannel.NIGHTLY ? "nightly" : "latest";
  const automaticUpdates = snapshot?.automaticUpdates ?? false;
  const currentVersion = snapshot?.currentVersion ?? "0.1.0";
  const release = snapshot?.release;

  if (!snapshot) {
    return {
      status: "idle",
      currentVersion,
      channel,
      automaticUpdates,
      availableVersion: null,
      downloadedVersion: null,
      progress: null,
      message: null,
      errorContext: null,
      installFailureTarget: null,
    };
  }

  const total = Number(snapshot.totalBytes);
  const done = Number(snapshot.downloadedBytes);
  const percent = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
  const mapped = UPDATE_STATUS_MAP[snapshot.status] ?? "idle";
  // READY with a message is an install that failed; the download is still there.
  const installFailed = mapped === "downloaded" && Boolean(snapshot.errorMessage);
  const status = installFailed ? "error" : mapped;
  // ERROR with a release is a download that failed, and can be retried.
  const errorContext = installFailed
    ? "install"
    : status !== "error"
      ? null
      : release
        ? "download"
        : "check";

  return {
    status,
    currentVersion,
    channel,
    automaticUpdates,
    availableVersion: release?.version ?? null,
    downloadedVersion: mapped === "downloaded" ? (release?.version ?? null) : null,
    progress: status === "downloading" ? percent : null,
    message: snapshot.errorMessage ?? null,
    errorContext,
    installFailureTarget: null,
  };
}

function mapScreenshotState(enabled: boolean, directories: readonly string[]) {
  const status = enabled ? ("watching" as const) : ("off" as const);
  return {
    enabled,
    folders: directories.map((directory) => ({
      directory,
      status,
      message: null,
    })),
    status,
    imported: 0,
    message: null,
  };
}

/**
 * Creates Connect-RPC backed desktop sub-bridges (`updates`, `diagnostics`,
 * `screenshots`, `agents`, `remoteAccess`) for the Tauri v2 in-process Rust host,
 * caching instances per normalized `(baseUrl, token)`.
 */
export function createConnectDesktopSubBridges(
  baseUrl: string,
  token?: string,
): ConnectDesktopSubBridges {
  const normalizedBaseUrl = baseUrl.trim().replace(TRAILING_SLASHES_RE, "");
  const normalizedToken = token?.trim() ?? "";
  const cacheKey = `${normalizedBaseUrl}\0${normalizedToken}`;
  const cached = subBridgeCache.get(cacheKey);
  if (cached) return cached;

  const { desktop } = createInklingClients({
    baseUrl: normalizedBaseUrl,
    token: normalizedToken || undefined,
    desktopClient: true,
  });

  const subBridges: ConnectDesktopSubBridges = {
    updates: {
      state: async () => mapUpdateSnapshot((await desktop.getUpdateState({})).state),
      check: async () => mapUpdateSnapshot((await desktop.checkForUpdates({})).state),
      download: async () => mapUpdateSnapshot((await desktop.downloadUpdate({})).state),
      install: async (version) =>
        mapUpdateSnapshot((await desktop.installUpdate({ version })).state),
      cancel: async () => mapUpdateSnapshot((await desktop.cancelUpdateDownload({})).state),
      setChannel: async (channel) =>
        mapUpdateSnapshot(
          (
            await desktop.setUpdateChannel({
              channel: channel === "nightly" ? PbUpdateChannel.NIGHTLY : PbUpdateChannel.STABLE,
            })
          ).state,
        ),
      setAutomaticUpdates: async (automaticUpdates) =>
        mapUpdateSnapshot((await desktop.setAutomaticUpdates({ enabled: automaticUpdates })).state),
      onState: (listener) => {
        const controller = new AbortController();
        void (async () => {
          try {
            for await (const ev of desktop.watchUpdateState({}, { signal: controller.signal })) {
              listener(mapUpdateSnapshot(ev.state));
            }
          } catch {
            // Stream closed on unmount.
          }
        })();
        return () => controller.abort();
      },
    },
    diagnostics: {
      report: async () => (await desktop.getDiagnosticsReport({})).report,
      showFolder: async () => {},
    },
    screenshots: {
      state: async () => {
        const res = await desktop.getScreenshotSettings({});
        return mapScreenshotState(res.enabled, res.directories);
      },
      setEnabled: async (enabled: boolean) => {
        const cur = await desktop.getScreenshotSettings({});
        const res = await desktop.setScreenshotSettings({
          enabled,
          directories: [...cur.directories],
        });
        return mapScreenshotState(res.enabled, res.directories);
      },
      addDirectory: async () => {
        const res = await desktop.getScreenshotSettings({});
        return mapScreenshotState(res.enabled, res.directories);
      },
      removeDirectory: async (directory: string) => {
        const cur = await desktop.getScreenshotSettings({});
        const next = cur.directories.filter((d) => d !== directory);
        const res = await desktop.setScreenshotSettings({
          enabled: cur.enabled,
          directories: next,
        });
        return mapScreenshotState(res.enabled, res.directories);
      },
    },
    agents: {
      setup: async () => {
        const res = await desktop.listConnectedAiApps({});
        return {
          command: "inkling-command",
          args: ["mcp"],
          env: { INKLING_MCP_URL: res.mcpHttpUrl },
        };
      },
      connected: async () => (await desktop.listConnectedAiApps({})).apps as AiApp[],
      set: async (app, connected) =>
        (await desktop.setAiAppConnection({ app, connected })).outcome as AiConnection,
    },
    remoteAccess: {
      state: async () => {
        const res = await desktop.getRemoteAccess({});
        return {
          enabled: res.remoteEnabled,
          signalingUrl: res.signalingUrl ?? null,
          pairingUrl: res.pairingUrl ?? null,
        } as unknown as Awaited<ReturnType<DesktopBridge["remoteAccess"]["state"]>>;
      },
      set: async (change) => {
        const res = await desktop.setRemoteAccess({
          enabled: change.enabled,
          signalingUrl: change.signalingUrl ?? undefined,
        });
        return {
          enabled: res.remoteEnabled,
          signalingUrl: res.signalingUrl ?? null,
          pairingUrl: res.pairingUrl ?? null,
        } as unknown as Awaited<ReturnType<DesktopBridge["remoteAccess"]["set"]>>;
      },
      onState: () => () => {},
    },
  };

  subBridgeCache.set(cacheKey, subBridges);
  return subBridges;
}
