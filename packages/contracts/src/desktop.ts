import type { Command, PageAction, Platform } from "./shortcuts.ts";
import type { ScreenCaptureResult } from "./screenshot.ts";

export type { Platform } from "./shortcuts.ts";

/**
 * Main chooses native macOS traffic lights, the app's own right-hand buttons,
 * the native Window Controls Overlay, or a full system frame.
 */
export type WindowChrome = {
  controls: "native-left" | "custom-right" | "overlay-right" | "system-frame";
  /** Height of the draggable band the renderer draws, in CSS pixels. */
  titlebarHeight: number;
  /** Width the renderer must leave free for OS controls on that side. */
  controlsInset: number;
};

/** The Appearance theme: System follows the operating system's light or dark setting. */
export type ThemeSource = "system" | "light" | "dark";

export type ContextMenuItem =
  | {
      type: "item";
      id: string;
      label: string;
      enabled?: boolean;
      destructive?: boolean;
      /** Marks the current choice among siblings, such as a Space's color. */
      checked?: boolean;
    }
  | { type: "separator" };

export type UpdateChannel = "latest" | "nightly";
export type UpdateErrorContext = "check" | "download" | "install";
export type UpdateState = {
  channel: UpdateChannel;
  /** When true, a found update downloads itself and installs as inkling quits. */
  automaticUpdates: boolean;
  currentVersion: string;
  status:
    | "disabled"
    | "idle"
    | "checking"
    | "up-to-date"
    | "available"
    | "downloading"
    | "downloaded"
    | "installing"
    | "cancelled"
    | "error";
  availableVersion: string | null;
  /** The verified download that Restart and install would apply. */
  downloadedVersion: string | null;
  progress: number | null;
  message: string | null;
  /** Which step an `error` status belongs to. */
  errorContext: UpdateErrorContext | null;
  /** The target of a quit-time install that did not apply, or null once it or a newer version is running. */
  installFailureTarget: string | null;
};

export type CaptureReceiver = { running: boolean; port: number | null };

/** Whether inkling keeps its library service running, with a tray icon, after it quits. */
export type BackgroundState = {
  enabled: boolean;
  status: "unsupported" | "off" | "on" | "error";
  /** Why it is unavailable or degraded, for the user. */
  message: string | null;
};
/** Whether the library runs on the Rust service instead of the TypeScript one it is replacing. */
export type RustServiceState = {
  /** This copy of inkling carries it and can run it. */
  available: boolean;
  enabled: boolean;
};
export type ScreenshotFolder = {
  directory: string;
  status: "off" | "watching" | "missing-folder" | "error";
  /** Why this folder is not being watched, when it is not. */
  message: string | null;
};
export type ScreenshotImportState = {
  enabled: boolean;
  /** The folders watched while import is on, in the order they were added. */
  folders: ScreenshotFolder[];
  /** The most serious of the folders' statuses, or `error` when `message` is set. */
  status: ScreenshotFolder["status"];
  imported: number;
  /** A problem that belongs to no one folder, such as unreadable preferences. */
  message: string | null;
};

/**
 * Reaching this library from the hosted web app. The computer keeps a connection to
 * a signaling server, ours unless `signalingUrl` names another, and browsers holding
 * `link` connect to it directly. `link` carries the pairing key.
 */
export type RemoteAccess = {
  enabled: boolean;
  signalingUrl: string | null;
  status: "off" | "connecting" | "online" | "error";
  link: string | null;
  message: string | null;
};

/**
 * An outside capture main could not save. Main saves every capture itself; saved
 * ones reach the window as library changes, failures through `onCaptures`. `url`
 * is the capture's address when it has one, otherwise the failed inbox file name.
 */
export type FailedCapture = { url: string; message: string };

/**
 * What the window shows, reported by the page for programs that drive it through the
 * capture receiver. Names are the accessible names a person's screen reader would read.
 */
export type WindowState = {
  /** The router location, such as `/?settings=general`. */
  route: string;
  /** Open dialogs by name, outermost first. */
  dialogs: string[];
  focus: { role: string; name: string } | null;
  /** Ids of the cards a person can reach, in order: the virtualized grid renders only those near view. */
  cards: string[];
  /**
   * The open context menu, or else the search field's command list (typed after `>`):
   * `choose` takes one of its item ids.
   */
  menu: {
    label: string;
    items: { id: string; label: string; enabled: boolean; checked?: boolean }[];
  } | null;
  /** The open confirm dialog, which `answer` settles. */
  confirm: { message: string; detail: string | null; confirmLabel: string } | null;
  /** Titles of the toasts on screen, errors included. */
  toasts: string[];
  /**
   * Controls the person can reach that `click` and `select` take, by `data-control` id.
   * A `<select>` or radio group also lists its `value` and the enabled `options` `select` takes.
   */
  controls: { id: string; label: string; enabled: boolean; value?: string; options?: string[] }[];
  /**
   * Only from an app run with `--offscreen`: what it would have done on the person's desktop. The
   * picker it waits on takes `pick`, and a native question shows as `confirm`.
   */
  desktop?: {
    picker: string | null;
    opened: string[];
    clipboard: string;
    /** The file a recording goes to, until it is written. */
    recording: string | null;
  };
};

/** What the preload exposes as `window.inkling`. Nothing here reaches files or the shell directly. */
export type DesktopBridge = {
  platform: Platform;
  chrome: WindowChrome;
  appVersion: () => Promise<string>;
  /** Asks main for a fresh port to the library process; it arrives as a window message. */
  connectLibrary: () => void;
  window: {
    minimize: () => Promise<void>;
    toggleMaximize: () => Promise<void>;
    isMaximized: () => Promise<boolean>;
    onMaximized: (listener: (maximized: boolean) => void) => () => void;
    close: () => Promise<void>;
    /** Shows the window once the first frame worth showing has painted. */
    ready: () => Promise<void>;
    /** Says the first cards are on screen, the last step of a launch the log times. */
    cardsShown: () => void;
    /** Matches the title bar, native dialogs and the next launch's first frame to the theme. */
    setTheme: (theme: ThemeSource) => Promise<void>;
  };
  onCommand: (listener: (command: Command) => void) => () => void;
  /** Actions a local program asked the window to take through the capture receiver. */
  onAction: (listener: (action: PageAction) => void) => () => void;
  /** The page answers main's state requests with `provider`; the last one registered answers. */
  answerWindowState: (provider: () => WindowState) => () => void;
  onCaptures: (listener: (failures: FailedCapture[]) => void) => () => void;
  /** An outside capture repeated an item the library already had; the window opens that item. */
  onOpenItem: (listener: (itemId: string) => void) => () => void;
  showContextMenu: (items: ContextMenuItem[]) => Promise<string | null>;
  chooseDirectory: (title: string) => Promise<string | null>;
  showItemInFolder: (itemId: string) => Promise<void>;
  copyItemImage: (itemId: string) => Promise<{ scaled: boolean }>;
  startItemDrag: (itemId: string) => Promise<void>;
  showLibraryFolder: () => Promise<void>;
  /** Hides inkling, lets the person drag a region over a frozen screen, and answers its PNG. */
  captureScreen: () => Promise<ScreenCaptureResult>;
  openExternal: (url: string) => Promise<void>;
  updates: {
    state: () => Promise<UpdateState>;
    check: () => Promise<UpdateState>;
    download: () => Promise<UpdateState>;
    /** Installs `version` only if it is the verified download; the renderer has already asked. */
    install: (version: string) => Promise<UpdateState>;
    /** Stops a download in progress; the download call then answers `cancelled`. */
    cancel: () => Promise<UpdateState>;
    setChannel: (channel: UpdateChannel) => Promise<UpdateState>;
    setAutomaticUpdates: (automaticUpdates: boolean) => Promise<UpdateState>;
    onState: (listener: (state: UpdateState) => void) => () => void;
  };
  screenshots: {
    state: () => Promise<ScreenshotImportState>;
    setEnabled: (enabled: boolean) => Promise<ScreenshotImportState>;
    /** Asks for a folder with the system picker and adds it; cancelling changes nothing. */
    addDirectory: () => Promise<ScreenshotImportState>;
    removeDirectory: (directory: string) => Promise<ScreenshotImportState>;
  };
  remoteAccess: {
    state: () => Promise<RemoteAccess>;
    /** Turning it on also turns on web access, which serves the library to the connection. */
    set: (change: { enabled: boolean; signalingUrl: string | null }) => Promise<RemoteAccess>;
    onState: (listener: (state: RemoteAccess) => void) => () => void;
  };
  diagnostics: {
    /** The newest part of the log, to paste somewhere: it holds nothing the user saved. */
    report: () => Promise<string>;
    showFolder: () => Promise<void>;
  };
  capture: {
    receiver: () => Promise<CaptureReceiver>;
    /** Every paired browser must connect again afterwards. */
    regeneratePairingToken: () => Promise<void>;
    /** Main asks the receiver's health URL itself: the page's CSP blocks loopback requests. */
    testReceiver: () => Promise<boolean>;
  };
  agents: {
    /** How to start inkling for an AI app, to copy from Settings. */
    setup: () => Promise<AgentSetup>;
    /** The AI apps that have inkling now. */
    connected: () => Promise<AiApp[]>;
    /** Adds inkling to one AI app, or takes it out again. */
    set: (app: AiApp, connected: boolean) => Promise<AiConnection>;
  };
  background: {
    state: () => Promise<BackgroundState>;
    /** Starts inkling at sign-in too, so saves are caught without opening it. */
    set: (enabled: boolean) => Promise<BackgroundState>;
    onState: (listener: (state: BackgroundState) => void) => () => void;
  };
  rustService: {
    state: () => Promise<RustServiceState>;
    /** Replaces the running service, and settles once the chosen one has the library. */
    set: (enabled: boolean) => Promise<RustServiceState>;
  };
};

/** The AI apps inkling can add itself to. */
export const aiApps = [
  "claude",
  "claude-code",
  "codex",
  "antigravity",
  "grok",
  "cursor",
  "vscode",
  "lmstudio",
] as const;

export type AiApp = (typeof aiApps)[number];

/**
 * What connecting or disconnecting an AI app did. `opened`: the app is asking the user to
 * confirm. `copied`: the command is on the clipboard to run by hand. `unreadable`: its settings
 * file was left alone.
 */
export type AiConnection = "added" | "removed" | "opened" | "copied" | "missing" | "unreadable";

/** The program an AI app runs to use this library over MCP. */
export type AgentSetup = {
  command: string;
  args: string[];
  env: Record<string, string>;
};

/** The window message that carries the library port from the preload to the page. */
export const libraryPortMessage = "inkling:library-port";
