import type {
  CaptureReceiver,
  FailedCapture,
  ScreenshotImportState,
  WindowState,
} from "@inkling/contracts/desktop";
import type { Action } from "@inkling/contracts/shortcuts";
import type { LogRecord } from "@inkling/rpc-electron/log";
import type { LogSource } from "@inkling/rpc-electron/log-file";
import type { ScreenshotChange } from "../capture/screenshot-import.ts";

/** What the app asks of the service, over the host connection. */
export type ServiceCalls = {
  /** Whether the service stays, with its tray icon, once no app is connected. */
  setKeepRunning: (enabled: boolean) => void;
  importInbox: () => void;
  /** Settles when no inbox scan or retained-file retry is still active. */
  inboxIdle: () => void;
  captureReceiver: () => CaptureReceiver;
  regeneratePairingToken: () => void;
  testReceiver: () => boolean;
  screenshotState: () => ScreenshotImportState;
  configureScreenshots: (change: ScreenshotChange) => ScreenshotImportState;
  /** Hands running jobs back, closes the database and exits. */
  stop: () => void;
};

/** What the service asks of the app: everything that needs a window or the operating system. */
export type AppCalls = {
  /** False when no window can take the action, and null when it is not one: programs send these. */
  runAction: (action: Action) => boolean | null;
  windowState: () => WindowState | null;
  /** A PNG as base64. */
  windowScreenshot: () => string | null;
  approvePairing: () => boolean;
  cancelPairing: () => void;
  /** A PNG as base64. */
  shellThumbnail: (input: { path: string; edge: number }) => string | null;
  captureFailed: (failures: FailedCapture[]) => void;
  /** A capture the library already had, to show instead. */
  openItem: (itemId: string) => void;
  log: (input: { source: LogSource; record: LogRecord }) => void;
  cannotOpen: (reason: string) => void;
  /** The tray's Quit: the app goes too. */
  quit: () => void;
};

/** How an end answers its calls: at once, or when it has the answer. */
export type Handlers<Calls> = {
  [Name in keyof Calls]: Calls[Name] extends (...input: infer Input) => infer Output
    ? (...input: Input) => Output | Promise<Output>
    : never;
};
