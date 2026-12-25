import type { WindowState } from "@inkling/contracts/desktop";
import type { Action } from "@inkling/contracts/shortcuts";
import { log } from "@inkling/rpc-electron/log";
import { app, BrowserWindow, dialog, shell, type WebContents } from "electron";
import { createSingleFlightDirectoryPicker } from "./native-dialog.ts";

/**
 * `--offscreen` runs a development build for a program, on a computer someone is using. Its window
 * is painted but never shown, so it takes no focus, keys or space, and many can run at once. What
 * the app would do on the desktop (open a page, ask in a native dialog, copy) goes to the stand-ins
 * below, which the window state reports and the driver answers.
 */
export const offscreen = !app.isPackaged && app.commandLine.hasSwitch("offscreen");

/**
 * `--unfocused` opens the window for someone to look at while a program may still drive it. It
 * leaves the focus where it is, and everything in it works as usual.
 */
export const unfocused = !app.isPackaged && app.commandLine.hasSwitch("unfocused");

type Waiting =
  | { confirm: NonNullable<WindowState["confirm"]>; settle: (yes: boolean) => void }
  | { picker: string; settle: (path: string | null) => void };

let waiting: Waiting | undefined;
let clipboard = "";
/** Every page, file, folder and program the app would have opened, oldest first. */
export const opened: string[] = [];
let staged: WebContents | undefined;

function wait(next: Waiting) {
  // Only one native dialog is ever up, so a second one cancels the first.
  cancelWaiting();
  waiting = next;
}
function cancelWaiting() {
  const last = waiting;
  waiting = undefined;
  if (!last) return;
  if ("picker" in last) last.settle(null);
  else last.settle(false);
}
const pickPath = (picker: string) =>
  new Promise<string | null>((settle) => wait({ picker, settle }));

export const openExternal = async (url: string) =>
  offscreen ? void opened.push(url) : shell.openExternal(url);

/** Resolves to the reason it could not open, or to nothing. */
export async function openPath(path: string) {
  if (!offscreen) return shell.openPath(path);
  opened.push(path);
  return "";
}

export const showItemInFolder = (path: string) =>
  offscreen ? void opened.push(path) : shell.showItemInFolder(path);

/** Takes a copy meant for the clipboard, which belongs to the person at the computer. */
export const keepCopy = (copied: string) => void (clipboard = copied);

export const showErrorBox = (title: string, reason: string) =>
  offscreen ? log("error", title, {}, reason) : dialog.showErrorBox(title, reason);

/** A folder picker, at most one at a time in each part of the app that has one. */
export function directoryPicker() {
  const choose = createSingleFlightDirectoryPicker<BrowserWindow>((parent, options) =>
    dialog.showOpenDialog(parent, options),
  );
  return (parent: BrowserWindow | null | undefined, title: string) =>
    offscreen ? pickPath(title) : choose(parent, title);
}

/** Asks over the app's window, which comes forward. */
export async function askOverWindow(
  { message, detail, confirm }: { message: string; detail: string; confirm: string },
  signal: AbortSignal,
) {
  if (offscreen)
    return new Promise<boolean>((settle) => {
      const question = { confirm: { message, detail, confirmLabel: confirm }, settle };
      wait(question);
      signal.addEventListener("abort", () => waiting === question && cancelWaiting(), {
        once: true,
      });
    });
  if (!unfocused) app.focus({ steal: true });
  const options = {
    type: "question" as const,
    message,
    detail,
    buttons: [confirm, "Cancel"],
    defaultId: 1,
    cancelId: 1,
    signal,
  };
  const parent = BrowserWindow.getAllWindows().find((window) => window.isVisible());
  const { response } = await (parent
    ? dialog.showMessageBox(parent, options)
    : dialog.showMessageBox(options));
  return response === 0;
}

const COPIED = "inklingCopied";
const CLIPBOARD = "inklingClipboard";

/** The offscreen pages with a first frame. A picture asked for before it can wait forever. */
export const painted = new WeakSet<WebContents>();

/** Without focus Chromium drops typed keys and draws no focus ring or open search field. */
const FOCUSED = ["Emulation.setFocusEmulationEnabled", { enabled: true }] as const;

export function showWindow(window: BrowserWindow) {
  if (!unfocused) return window.show();
  window.webContents.debugger.attach();
  void window.webContents.debugger
    .sendCommand(...FOCUSED)
    .catch((error) => log("error", "the window cannot be typed in without focus", {}, error));
  window.showInactive();
}

/** `stop` comes once it records. */
let recording: { file: string; stop?: () => void } | undefined;

/** Resolves once the recording has ended and its file is written, or could not be. */
async function record(contents: WebContents, file: string) {
  recording = { file };
  const { recordPage } = await import("./recorder.ts");
  const { stop, ended } = await recordPage(contents, file);
  recording = { file, stop };
  await ended;
}

/** Makes a page that is never shown behave as the focused window, with stand-ins of its own. */
export function stage(window: BrowserWindow, size: { width: number; height: number }) {
  const contents = window.webContents;
  const page = contents.debugger;
  // Without a display Electron fits the window to a screen of no size.
  window.setSize(size.width, size.height);
  contents.setAudioMuted(true);
  contents.once("paint", () => painted.add(contents));
  staged = contents;
  page.attach();
  page.on("message", (_event, method, params) => {
    if (method === "Runtime.bindingCalled" && params.name === COPIED) keepCopy(params.payload);
    if (method === "Page.fileChooserOpened")
      void pickPath("Choose a file").then((path) =>
        path
          ? page.sendCommand("DOM.setFileInputFiles", {
              files: [path],
              backendNodeId: params.backendNodeId,
            })
          : undefined,
      );
  });
  // Not awaited: the commands wait for the page's process, which starts with its first load.
  const send = (method: string, parameters?: object) =>
    void page
      .sendCommand(method, parameters)
      .catch((error) => log("error", "the offscreen page refused a setting", { method }, error));
  send("Page.enable");
  send("Runtime.enable");
  send(...FOCUSED);
  send("Page.setInterceptFileChooserDialog", { enabled: true });
  send("Runtime.addBinding", { name: COPIED });
  contents.on("dom-ready", () => {
    void contents.executeJavaScript(
      `Clipboard.prototype.writeText = async (text) => ${COPIED}(String(text)); ${clipboardKeys} 0`,
    );
  });
}

/**
 * Ctrl+C, Ctrl+X and Ctrl+V against the stand-in clipboard. They run in the page, so they keep
 * their turn, and before its fields, which may stop a key that would then reach the real clipboard.
 */
const clipboardKeys = `addEventListener("keydown", (event) => {
  const key = event.key.toLowerCase();
  if (!(event.ctrlKey || event.metaKey) || event.altKey || !"cxv".includes(key)) return;
  event.preventDefault();
  const field = document.activeElement ?? document.body;
  if (key === "v") {
    const text = globalThis.${CLIPBOARD} ?? "";
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain", text);
    const paste = new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true });
    if (field.dispatchEvent(paste)) document.execCommand("insertText", false, text);
    return;
  }
  const selected = typeof field.selectionStart === "number"
    ? field.value.slice(field.selectionStart, field.selectionEnd)
    : String(getSelection());
  if (!selected) return;
  ${COPIED}(selected);
  if (key === "x") document.execCommand("delete");
}, true);`;

/** Puts the stand-in clipboard within the page's reach, ahead of a key that may paste it. */
export const lendClipboard = (contents: WebContents) =>
  contents.executeJavaScript(`globalThis.${CLIPBOARD} = ${JSON.stringify(clipboard)}; 0`);

/** The driver's side of the stand-ins: it answers what the app asked and reads what it did. */
export const standIns = {
  run(action: Action) {
    if (!offscreen) return false;
    if (action.command === "setClipboard") {
      clipboard = action.text;
      return true;
    }
    if (action.command === "record") {
      if (!staged || recording) return false;
      void record(staged, action.path)
        .catch((error) => log("error", "the recording was lost", {}, error))
        .finally(() => (recording = undefined));
      return true;
    }
    if (action.command === "stopRecording") {
      recording?.stop?.();
      return recording?.stop !== undefined;
    }
    if (!waiting) return false;
    if (action.command === "answer" && !action.confirm) {
      cancelWaiting();
      return true;
    }
    const current = waiting;
    if (action.command === "answer" && "confirm" in current) current.settle(true);
    else if (action.command === "pick" && "picker" in current) current.settle(action.path);
    else return false;
    waiting = undefined;
    return true;
  },
  describe(state: WindowState | null): WindowState | null {
    if (!offscreen || !state) return state;
    return {
      ...state,
      confirm: waiting && "confirm" in waiting ? waiting.confirm : state.confirm,
      desktop: {
        picker: waiting && "picker" in waiting ? waiting.picker : null,
        opened: [...opened],
        clipboard,
        recording: recording?.stop ? recording.file : null,
      },
    };
  },
};
