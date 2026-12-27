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

/** Maps a Protobuf `DesktopService.UpdateSnapshot` into Inkling's UI `UpdateState`. */
export function mapUpdateSnapshot(snapshot: UpdateSnapshot | undefined): UiUpdateState {
  const channel: UiUpdateChannel =
    snapshot?.channel === PbUpdateChannel.NIGHTLY ? "nightly" : "latest";
  const automaticUpdates = snapshot?.automaticChecks ?? true;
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

  let status: UiUpdateState["status"] = "idle";
  switch (snapshot.status) {
    case PbUpdateStatus.CHECKING:
      status = "checking";
      break;
    case PbUpdateStatus.UP_TO_DATE:
      status = "up-to-date";
      break;
    case PbUpdateStatus.AVAILABLE:
      status = "available";
      break;
    case PbUpdateStatus.DOWNLOADING:
      status = "downloading";
      break;
    case PbUpdateStatus.READY:
      status = "downloaded";
      break;
    case PbUpdateStatus.ERROR:
      status = "error";
      break;
    default:
      status = "idle";
  }

  return {
    status,
    currentVersion,
    channel,
    automaticUpdates,
    availableVersion: release?.version ?? null,
    downloadedVersion: status === "downloaded" ? (release?.version ?? null) : null,
    progress: status === "downloading" ? percent : null,
    message: snapshot.errorMessage ?? null,
    errorContext: status === "error" ? "check" : null,
    installFailureTarget: null,
  };
}

/**
 * Creates Connect-RPC backed desktop sub-bridges (`updates`, `diagnostics`,
 * `screenshots`, `agents`, `remoteAccess`) for the Tauri v2 in-process Rust host.
 */
export function createConnectDesktopSubBridges(baseUrl: string, token?: string): Pick<
  DesktopBridge,
  "updates" | "diagnostics" | "screenshots" | "agents" | "remoteAccess"
> {
  const { desktop } = createInklingClients({ baseUrl, token, desktopClient: true });

  return {
    updates: {
      state: async () => mapUpdateSnapshot((await desktop.getUpdateState({})).state),
      check: async () => mapUpdateSnapshot((await desktop.checkForUpdates({})).state),
      download: async () => mapUpdateSnapshot((await desktop.downloadUpdate({})).state),
      install: async () => mapUpdateSnapshot((await desktop.getUpdateState({})).state),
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
    screenshots: (() => {
      const mapState = (enabled: boolean, directories: readonly string[]) => ({
        enabled,
        folders: directories.map((directory) => ({
          directory,
          status: enabled ? ("watching" as const) : ("off" as const),
          message: null,
        })),
        status: enabled ? ("watching" as const) : ("off" as const),
        imported: 0,
        message: null,
      });
      return {
        state: async () => {
          const res = await desktop.getScreenshotSettings({});
          return mapState(res.enabled, res.directories);
        },
        setEnabled: async (enabled: boolean) => {
          const cur = await desktop.getScreenshotSettings({});
          const res = await desktop.setScreenshotSettings({
            enabled,
            directories: [...cur.directories],
          });
          return mapState(res.enabled, res.directories);
        },
        addDirectory: async () => {
          const res = await desktop.getScreenshotSettings({});
          return mapState(res.enabled, res.directories);
        },
        removeDirectory: async (directory: string) => {
          const cur = await desktop.getScreenshotSettings({});
          const next = cur.directories.filter((d) => d !== directory);
          const res = await desktop.setScreenshotSettings({
            enabled: cur.enabled,
            directories: next,
          });
          return mapState(res.enabled, res.directories);
        },
      };
    })(),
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
}
