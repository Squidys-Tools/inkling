import { useEffect, useSyncExternalStore } from "react";
import { loadAllStyles } from "./allStyles.ts";

const STORAGE_KEY = "inkling:cloud-pages-enabled";
const EVENT_NAME = "inkling:cloud-pages-change";

declare global {
  interface Window {
    inklingTemp?: {
      enableCloudPages: () => boolean;
      disableCloudPages: () => boolean;
      isCloudPagesEnabled: () => boolean;
    };
  }
}

export function isGatedCloudPath(pathname: string): boolean {
  const normalized =
    pathname.endsWith("/") && pathname.length > 1 ? pathname.slice(0, -1) : pathname;
  return (
    normalized === "/cloud" ||
    normalized === "/pricing" ||
    normalized === "/security" ||
    normalized === "/legal" ||
    normalized.startsWith("/legal/")
  );
}

export function readCloudPagesEnabled(): boolean {
  if (typeof window === "undefined") return false;
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function writeCloudPagesEnabled(enabled: boolean): boolean {
  if (typeof window === "undefined") return false;
  try {
    if (enabled) {
      window.localStorage.setItem(STORAGE_KEY, "1");
    } else {
      window.localStorage.removeItem(STORAGE_KEY);
    }
  } catch {
    // Ignore storage quota / private-mode restrictions.
  }
  if (enabled) {
    void loadAllStyles();
  }
  window.dispatchEvent(new Event(EVENT_NAME));
  return enabled;
}

export function registerCloudPagesConsoleApi(): void {
  if (typeof window === "undefined") return;
  window.inklingTemp = {
    enableCloudPages: () => writeCloudPagesEnabled(true),
    disableCloudPages: () => writeCloudPagesEnabled(false),
    isCloudPagesEnabled: () => readCloudPagesEnabled(),
  };
}

function subscribe(onStoreChange: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === STORAGE_KEY) onStoreChange();
  };
  window.addEventListener(EVENT_NAME, onStoreChange);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener(EVENT_NAME, onStoreChange);
    window.removeEventListener("storage", onStorage);
  };
}

export function useCloudPagesEnabled(): boolean {
  const enabled = useSyncExternalStore(subscribe, readCloudPagesEnabled, () => false);
  useEffect(() => {
    registerCloudPagesConsoleApi();
    if (enabled) {
      void loadAllStyles();
    }
  }, [enabled]);
  return enabled;
}
