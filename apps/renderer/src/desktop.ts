import type { DesktopBridge, Platform, WindowChrome } from "inkling-library-core/desktop";
import { createConnectDesktopSubBridges } from "./desktopConnect.ts";

type TauriBootstrap = {
  apiUrl?: string;
  token?: string;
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

function resolveDesktopBridge(): DesktopBridge | undefined {
  if (typeof window === "undefined") return undefined;
  const existing = window.inkling;
  const bootstrap = window.__INKLING_BOOTSTRAP__;
  if (!bootstrap?.apiUrl) return existing;
  const subBridges = createConnectDesktopSubBridges(bootstrap.apiUrl, bootstrap.token);
  if (existing) {
    return {
      ...existing,
      updates: existing.updates ?? subBridges.updates,
      diagnostics: existing.diagnostics ?? subBridges.diagnostics,
      screenshots: existing.screenshots ?? subBridges.screenshots,
      agents: existing.agents ?? subBridges.agents,
      remoteAccess: existing.remoteAccess ?? subBridges.remoteAccess,
    };
  }
  return {
    platform: bootstrap.platform ?? userAgentPlatform(),
    chrome: { controls: "system-frame", titlebarHeight: 32, controlsInset: 0 },
    ...subBridges,
  } as DesktopBridge;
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
