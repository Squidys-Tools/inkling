import type { DesktopBridge, Platform, WindowChrome } from "inkling-library-core/desktop";
import { createConnectDesktopSubBridges } from "./desktopConnect.ts";

type TauriBootstrap = {
  apiUrl?: string;
  rpcBaseUrl?: string;
  token?: string;
  pairingToken?: string;
  mcpHttpUrl?: string;
  platform?: Platform;
};

declare global {
  interface Window {
    inkling?: DesktopBridge;
    __INKLING_BOOTSTRAP__?: TauriBootstrap;
  }
}

const userAgentPlatform = (): Platform =>
  typeof navigator === "undefined"
    ? "linux"
    : /Macintosh/.test(navigator.userAgent)
      ? "darwin"
      : /Windows/.test(navigator.userAgent)
        ? "win32"
        : "linux";

const noopUnsubscribe = () => () => {};

function resolveDesktopBridge(): DesktopBridge | undefined {
  if (typeof window === "undefined") return undefined;
  const existing = window.inkling;
  const bootstrap = window.__INKLING_BOOTSTRAP__;
  const apiUrl = bootstrap?.apiUrl ?? bootstrap?.rpcBaseUrl;
  const token = bootstrap?.token ?? bootstrap?.pairingToken;
  if (!apiUrl) return existing;

  const resolvedPlatform = bootstrap?.platform ?? userAgentPlatform();
  const subBridges = createConnectDesktopSubBridges(apiUrl, token);
  const defaultChrome: WindowChrome =
    resolvedPlatform === "darwin"
      ? { controls: "native-left", titlebarHeight: 38, controlsInset: 78 }
      : { controls: "system-frame", titlebarHeight: 32, controlsInset: 0 };

  const fallbackBridge: DesktopBridge = {
    platform: resolvedPlatform,
    chrome: defaultChrome,
    appVersion: async () => {
      try {
        const state = await subBridges.updates.state();
        return state.currentVersion;
      } catch {
        return "0.2.0";
      }
    },
    connectLibrary: () => {},
    window: {
      minimize: async () => {},
      toggleMaximize: async () => {},
      isMaximized: async () => false,
      onMaximized: noopUnsubscribe,
      close: async () => {
        window.close();
      },
      ready: async () => {},
      cardsShown: () => {},
      setTheme: async () => {},
    },
    onCommand: noopUnsubscribe,
    onAction: noopUnsubscribe,
    answerWindowState: noopUnsubscribe,
    onCaptures: noopUnsubscribe,
    onOpenItem: noopUnsubscribe,
    showContextMenu: async () => null,
    chooseDirectory: async (title) => {
      // Loaded on use: the web preview has no Tauri to answer it.
      const { open } = await import("@tauri-apps/plugin-dialog");
      return open({ directory: true, title });
    },
    showItemInFolder: async () => {},
    copyItemImage: async () => ({ scaled: false }),
    startItemDrag: async () => {},
    showLibraryFolder: async () => {},
    captureScreen: async () => ({ status: "unavailable" }),
    openExternal: async (url: string) => {
      window.open(url, "_blank", "noopener,noreferrer");
    },
    capture: {
      receiver: async () => {
        try {
          const parsed = new URL(apiUrl);
          return { running: true, port: Number(parsed.port) || null };
        } catch {
          return { running: true, port: null };
        }
      },
      regeneratePairingToken: async () => {},
      testReceiver: async () => {
        try {
          const res = await fetch(`${apiUrl.replace(/\/+$/, "")}/grpc.health.v1.Health/Check`, {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ service: "dev.getinkling.v1.LibraryService" }),
          });
          return res.ok;
        } catch {
          return false;
        }
      },
    },
    background: {
      state: async () => ({ enabled: false, status: "unsupported", message: null }),
      set: async () => ({ enabled: false, status: "unsupported", message: null }),
      onState: noopUnsubscribe,
    },
    rustService: {
      state: async () => ({ available: true, enabled: true }),
      set: async () => ({ available: true, enabled: true }),
    },
    ...subBridges,
  };

  if (existing) {
    return {
      ...fallbackBridge,
      ...existing,
      updates: existing.updates ?? subBridges.updates,
      diagnostics: existing.diagnostics ?? subBridges.diagnostics,
      screenshots: existing.screenshots ?? subBridges.screenshots,
      agents: existing.agents ?? subBridges.agents,
      remoteAccess: existing.remoteAccess ?? subBridges.remoteAccess,
    };
  }
  return fallbackBridge;
}

/** The desktop bridge in the Tauri v2 app (or undefined in the web preview). */
export const desktop: DesktopBridge | undefined = resolveDesktopBridge();

export const platform: Platform = desktop?.platform ?? userAgentPlatform();

// The web preview has no window frame to leave room for.
export const chrome: WindowChrome = desktop?.chrome ?? {
  controls: "system-frame",
  titlebarHeight: 32,
  controlsInset: 0,
};

/** The window's own buttons fill the top-right of the titlebar band, so controls there sit below it. */
export const controlsOnRight =
  chrome.controls === "overlay-right" || chrome.controls === "custom-right";
