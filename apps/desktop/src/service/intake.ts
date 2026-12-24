import type { FailedCapture } from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import type { Peer } from "@inkling/rpc-electron/peer";
import { join } from "node:path";
import { downloadImage } from "@inkling/ingestion/image-download";
import { importInbox } from "../capture/inbox.ts";
import { saveCapture } from "../capture/save.ts";
import { createScreenshotImporter } from "../capture/screenshot-import.ts";
import { startCaptureServer, type WindowDriver } from "../capture/server.ts";
import type { LibraryClient } from "../library-client.ts";
import type { AppCalls, Handlers, ServiceCalls } from "./protocol.ts";

/**
 * Captures that arrive whether or not the app is open: the browser extension's
 * loopback receiver, the inbox folder and the screenshot folders. The service saves
 * them itself; anything that needs a window is asked of the app.
 */
export function createIntake({
  libraryDirectory,
  picturesDirectory,
  library,
  app,
  openApp,
}: {
  libraryDirectory: string;
  picturesDirectory: string;
  library: () => Promise<LibraryClient>;
  /** The connected app, if one is. */
  app: () => Peer<AppCalls> | undefined;
  /** The connected app, started first if none is, for a question only the user can answer. */
  openApp: () => Promise<Peer<AppCalls>>;
}) {
  // What the user should see waits for the next app to connect.
  const pendingFailures: FailedCapture[] = [];
  let pendingOpen: string | null = null;
  const openExisting = (itemId: string) => {
    const connected = app();
    if (!connected) pendingOpen = itemId;
    else void connected.call("openItem", itemId).catch(() => {});
  };
  // Node's fetch, not net.fetch: it returns a redirect unfollowed, so each hop is checked first.
  const download = (url: string) => downloadImage(url, fetch);
  const reportFailure = (failure: FailedCapture) => {
    // Its `url` is what the user saved, so only the reason goes to the log.
    log("warn", "a capture from outside the app failed", {}, failure.message);
    const connected = app();
    if (!connected) pendingFailures.push(failure);
    else void connected.call("captureFailed", [failure]).catch(() => {});
  };

  let importingInbox = false;
  let importInboxAgain = false;
  let lastInbox = "";
  let inboxImport = Promise.resolve();
  let inboxRetry: NodeJS.Timeout | undefined;
  const inboxIdleWaiters: (() => void)[] = [];
  const inboxIdle = () => !importingInbox && inboxRetry === undefined;
  const reportInboxIdle = () => {
    if (!inboxIdle()) return;
    for (const resolve of inboxIdleWaiters.splice(0)) resolve();
  };
  const queueInboxImport = () => {
    if (inboxRetry) {
      clearTimeout(inboxRetry);
      inboxRetry = undefined;
    }
    if (importingInbox) {
      // A file can finish its atomic rename after the current scan has listed the inbox.
      importInboxAgain = true;
      return inboxImport;
    }
    importingInbox = true;
    inboxImport = (async () => {
      try {
        let retained = 0;
        do {
          importInboxAgain = false;
          const summary = await importInbox({
            libraryDirectory,
            save: (capture, source) =>
              library().then((client) => saveCapture(capture, client, download, source)),
            onFailure: reportFailure,
            onExisting: openExisting,
          });
          retained = summary.retained;
          // A retry every ten seconds finds the same files; only the first says so.
          const found = JSON.stringify(summary);
          if (found !== lastInbox && Object.values(summary).some((count) => count > 0))
            log(retained > 0 ? "warn" : "info", "capture inbox read", summary);
          lastInbox = found;
        } while (importInboxAgain);
        if (retained > 0) {
          inboxRetry = setTimeout(() => {
            inboxRetry = undefined;
            void queueInboxImport();
          }, 10_000);
          inboxRetry.unref();
        }
      } catch (error) {
        log("error", "the capture inbox could not be imported", {}, error);
      } finally {
        importingInbox = false;
        reportInboxIdle();
      }
    })();
    return inboxImport;
  };

  const driver: WindowDriver = {
    run: async (action) => (await app()?.call("runAction", action)) ?? false,
    state: async () => (await app()?.call("windowState")) ?? null,
    screenshot: async () => {
      const png = await app()?.call("windowScreenshot");
      return png ? Buffer.from(png, "base64") : null;
    },
  };
  // The request arrives while the user is in the browser, so the app comes forward to ask.
  const approvePairing = async (signal: AbortSignal) => {
    const asked = await openApp();
    if (signal.aborted) return false;
    const cancel = () => void asked.call("cancelPairing").catch(() => {});
    signal.addEventListener("abort", cancel, { once: true });
    try {
      return await asked.call("approvePairing");
    } finally {
      signal.removeEventListener("abort", cancel);
    }
  };

  let server: Awaited<ReturnType<typeof startCaptureServer>> | undefined;
  let serverStarting: Promise<void> | undefined;
  let stopping = false;
  let screenshots: ReturnType<typeof createScreenshotImporter> | undefined;
  const importer = () => {
    if (!screenshots) throw new Error("Capture intake is not running.");
    return screenshots;
  };
  const runningServer = () => {
    if (!server) throw new Error("The browser extension receiver is not running.");
    return server;
  };

  const calls: Handlers<Omit<ServiceCalls, "stop" | "setKeepRunning">> = {
    importInbox: () => void queueInboxImport(),
    inboxIdle: () =>
      inboxIdle()
        ? undefined
        : new Promise<void>((resolve) => {
            inboxIdleWaiters.push(resolve);
          }),
    captureReceiver: async () => {
      // The app asks as soon as it connects, which can be before the port is bound.
      await serverStarting;
      return server?.status() ?? { running: false, port: null };
    },
    regeneratePairingToken: async () => {
      await serverStarting;
      await runningServer().regeneratePairingToken();
    },
    testReceiver: async () => (await server?.answersHealthCheck()) ?? false,
    screenshotState: () => importer().getState(),
    configureScreenshots: (change) => importer().configure(change),
  };

  return {
    calls,
    /** Delivers what waited for an app. */
    appConnected() {
      const connected = app();
      if (!connected) return;
      if (pendingFailures.length > 0)
        void connected.call("captureFailed", pendingFailures.splice(0)).catch(() => {});
      if (pendingOpen) void connected.call("openItem", pendingOpen).catch(() => {});
      pendingOpen = null;
    },
    async start() {
      screenshots = createScreenshotImporter({
        preferencesPath: join(libraryDirectory, "screenshot-import.json"),
        defaultDirectory: join(picturesDirectory, "Screenshots"),
        save: async (input) => (await library()).saveScreenshot(input),
      });
      void queueInboxImport();
      serverStarting = (async () => {
        try {
          const started = await startCaptureServer({
            libraryDirectory,
            save: async (capture) => {
              const saved = await saveCapture(capture, await library(), download);
              if (saved.existing) openExisting(saved.id);
              return saved;
            },
            driver,
            approvePairing,
          });
          if (stopping) await started.close();
          else server = started;
          log("info", "the browser extension receiver started", {
            port: started.status().port ?? undefined,
          });
        } catch (error) {
          log("error", "the browser extension receiver did not start", {}, error);
        }
      })();
      await serverStarting;
    },
    async stop() {
      stopping = true;
      if (inboxRetry) {
        clearTimeout(inboxRetry);
        inboxRetry = undefined;
        reportInboxIdle();
      }
      await serverStarting;
      await screenshots?.close();
      await server?.close();
      await inboxImport;
    },
  };
}
