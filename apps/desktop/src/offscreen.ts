import type { WindowState } from "@inkling/contracts/desktop";
import type { Action, InputAction } from "@inkling/contracts/shortcuts";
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

type Waiting =
  | { confirm: NonNullable<WindowState["confirm"]>; settle: (yes: boolean) => void }
  | { picker: string; settle: (path: string | null) => void };

let waiting: Waiting | undefined;
let clipboard = "";
const opened: string[] = [];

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
  app.focus({ steal: true });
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

/** Makes a page that is never shown behave as the focused window, with stand-ins of its own. */
export function stage(window: BrowserWindow, size: { width: number; height: number }) {
  const contents = window.webContents;
  const page = contents.debugger;
  // Without a display Electron fits the window to a screen of no size.
  window.setSize(size.width, size.height);
  contents.setAudioMuted(true);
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
  // Without focus Chromium drops typed keys and draws no focus ring or open search field.
  send("Emulation.setFocusEmulationEnabled", { enabled: true });
  send("Page.setInterceptFileChooserDialog", { enabled: true });
  send("Runtime.addBinding", { name: COPIED });
  contents.on("dom-ready", () => {
    void contents.executeJavaScript(
      `Clipboard.prototype.writeText = async (text) => ${COPIED}(String(text)); 0`,
    );
  });
}

/** Copy, cut and paste against the stand-in clipboard; false for any other key. */
export function pressedClipboardKey(contents: WebContents, action: InputAction) {
  if (action.command !== "press" || !action.mod || action.alt) return false;
  const key = action.key.toLowerCase();
  if (key !== "c" && key !== "x" && key !== "v") return false;
  const text = JSON.stringify(clipboard);
  const script =
    key === "v"
      ? `{
          const clipboardData = new DataTransfer();
          clipboardData.setData("text/plain", ${text});
          const paste = new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true });
          if ((document.activeElement ?? document.body).dispatchEvent(paste))
            document.execCommand("insertText", false, ${text});
        }`
      : `{
          const field = document.activeElement;
          const selected = typeof field?.selectionStart === "number"
            ? field.value.slice(field.selectionStart, field.selectionEnd)
            : String(getSelection());
          if (selected) {
            ${COPIED}(selected);
            ${key === "x" ? `document.execCommand("delete");` : ""}
          }
        }`;
  void contents.executeJavaScript(script, true).catch(() => {});
  return true;
}

/** The driver's side of the stand-ins: it answers what the app asked and reads what it did. */
export const standIns = {
  run(action: Action) {
    if (!offscreen) return false;
    if (action.command === "setClipboard") {
      clipboard = action.text;
      return true;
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
      },
    };
  },
};
