// One table drives the macOS menu, the renderer's key handler and every hint in
// the UI, so a binding changes in one place. Keep it free of runtime imports
// beyond controls.ts: the main process and the preload both load it.

import { type ControlId, isControlId } from "inkling-ui/controls";

export type Platform = "darwin" | "win32" | "linux";

export type Command =
  | "search"
  | "addNote"
  | "addQuote"
  | "addFile"
  | "toggleSidebar"
  | "showShortcuts"
  | "openSettings"
  | "shuffle"
  | "back"
  | "forward"
  | "largerCards"
  | "smallerCards"
  | "resetCardSize"
  | "quickPreview"
  | "previousItem"
  | "nextItem"
  | "selectAll"
  | "clearSelection"
  | "moveToTrash";

/** `mod` is Cmd on macOS and Ctrl elsewhere. `key` is a KeyboardEvent.key value. */
export type Binding = { key: string; mod?: boolean; shift?: boolean; alt?: boolean };

// Letters are capitals and the space bar is Space, as the renderer's hotkeys library types them;
// it matches either case.
type ShortcutKey =
  | "K"
  | "/"
  | "N"
  | "O"
  | "S"
  | "\\"
  | "?"
  | ","
  | "["
  | "]"
  | "ArrowLeft"
  | "ArrowRight"
  | "="
  | "+"
  | "-"
  | "0"
  | "Space"
  | "A"
  | "Escape"
  | "Backspace"
  | "Delete";
type ShortcutBinding = Binding & { key: ShortcutKey };

type Shortcut = {
  label: string;
  /** The first binding is the one menus and hints show. */
  mac: readonly ShortcutBinding[];
  other: readonly ShortcutBinding[];
  /**
   * Its keys also edit text, so it runs only outside a text field, even with Cmd or Ctrl,
   * and the macOS menu leaves it to the renderer: a menu accelerator would take the key
   * from fields too.
   */
  editsText?: true;
  /**
   * Answered by the surface the key belongs to (the focused card, the quick preview, the item
   * view), which knows when the key is free. The window-wide handler leaves its keys alone, so
   * Space still presses a focused button; programs still run it by name.
   */
  local?: true;
};

const same = (...bindings: ShortcutBinding[]) => ({ mac: bindings, other: bindings });

export const shortcuts: Record<Command, Shortcut> = {
  search: { label: "Search", ...same({ key: "K", mod: true }, { key: "/" }) },
  addNote: { label: "New note", ...same({ key: "N", mod: true }, { key: "N" }) },
  addQuote: { label: "New quote", ...same({ key: "N", mod: true, shift: true }) },
  addFile: { label: "Add files", ...same({ key: "O", mod: true }) },
  toggleSidebar: { label: "Show or hide the sidebar", ...same({ key: "\\", mod: true }) },
  showShortcuts: { label: "Keyboard shortcuts", ...same({ key: "/", mod: true }, { key: "?" }) },
  openSettings: { label: "Settings", ...same({ key: ",", mod: true }) },
  shuffle: { label: "Shuffle", ...same({ key: "S", mod: true, shift: true }) },
  back: {
    label: "Back",
    mac: [{ key: "[", mod: true }],
    other: [{ key: "ArrowLeft", alt: true }],
  },
  forward: {
    label: "Forward",
    mac: [{ key: "]", mod: true }],
    other: [{ key: "ArrowRight", alt: true }],
  },
  // Undo in the toast brings the item back, so the key needs no confirm.
  moveToTrash: {
    label: "Move to Trash",
    mac: [{ key: "Backspace", mod: true }, { key: "Backspace" }],
    other: [{ key: "Delete" }, { key: "Backspace" }],
    editsText: true,
  },
  // As a browser zooms. `+` is Shift and `=` on most layouts, so both step up.
  largerCards: { label: "Larger cards", ...same({ key: "=", mod: true }, { key: "+", mod: true }) },
  smallerCards: { label: "Smaller cards", ...same({ key: "-", mod: true }) },
  resetCardSize: { label: "Default card size", ...same({ key: "0", mod: true }) },
  // Browsing keys, kept together: the shortcuts dialog lists commands in this order.
  previousItem: { label: "Previous item", ...same({ key: "ArrowLeft" }), local: true },
  nextItem: { label: "Next item", ...same({ key: "ArrowRight" }), local: true },
  quickPreview: { label: "Quick preview", ...same({ key: "Space" }), local: true },
  // The grid answers these while no field has focus, so Cmd+A still selects text in one.
  selectAll: { label: "Select all", ...same({ key: "A", mod: true }), local: true },
  clearSelection: { label: "Clear selection", ...same({ key: "Escape" }), local: true },
};

export const isCommand = (value: unknown): value is Command =>
  typeof value === "string" && Object.hasOwn(shortcuts, value);

/** What a program can do in the window beyond the shortcut commands, through `POST /v1/commands`. */
export type PageAction =
  /** Any route the app has, such as `/item/12/write` or `/?settings=library`. */
  | { command: "navigate"; to: string }
  | { command: "newSpace" }
  /** The menu a right-click opens on a card or a Space row the person can reach. */
  | { command: "openMenu"; item: string }
  | { command: "openMenu"; space: string }
  /** Picks an item of the open menu by its id. */
  | { command: "choose"; id: string }
  /** Answers the open confirm dialog. */
  | { command: "answer"; confirm: boolean }
  /** Clicks a control the person can reach, by the id it carries in `data-control`. */
  | { command: "click"; control: ControlId }
  /** Sets a `<select>` or radio group the person can reach, by its `data-control` id, to one of its values. */
  | { command: "select"; control: ControlId; value: string };

/** Keyboard input, delivered as real key events to whatever has focus. */
export type InputAction = { command: "type"; text: string } | ({ command: "press" } & Binding);

/** Only an app run with `--offscreen` takes these: they reach its stand-ins for the desktop. */
export type DesktopAction =
  /** Gives the open file or folder picker a path; `answer` with `confirm: false` cancels it. */
  | { command: "pick"; path: string }
  /** Fills the stand-in clipboard, for a `press` of Ctrl+V to paste. */
  | { command: "setClipboard"; text: string }
  /** Records the window to an MP4 file until `stopRecording`, for a few minutes at most. */
  | { command: "record"; path: string }
  | { command: "stopRecording" };

export type Action = { command: Command } | PageAction | InputAction | DesktopAction;

const desktopActions = new Set<string>(["pick", "setClipboard", "record", "stopRecording"]);
export const isDesktopAction = (action: Action): action is DesktopAction =>
  desktopActions.has(action.command);

export const isShortcutAction = (action: Action): action is { command: Command } =>
  isCommand(action.command);

const MAX_TYPED = 10_000;

/** KeyboardEvent.key names `press` takes besides single characters; main maps each to Electron's. */
const namedKeys = new Set([
  "Enter",
  "Tab",
  "Escape",
  "Backspace",
  "Delete",
  "Insert",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  ...Array.from({ length: 24 }, (_, i) => `F${i + 1}`),
]);

/** Reads an action from untrusted JSON, or null if it is not one. */
export function parseAction(value: unknown): Action | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const field = (name: string): unknown =>
    Object.hasOwn(value, name) ? Reflect.get(value, name) : undefined;
  const command = field("command");
  const text = (name: string) => {
    const found = field(name);
    return typeof found === "string" && found.length > 0 ? found : null;
  };
  const flag = (name: string) => {
    const found = field(name);
    return found === undefined ? false : typeof found === "boolean" ? found : null;
  };
  switch (command) {
    case "navigate": {
      const to = text("to");
      // A path in the app: not protocol-relative, no whitespace or backslashes.
      return to && /^\/(?!\/)[^\s\\]*$/u.test(to) ? { command, to } : null;
    }
    case "newSpace":
    case "stopRecording":
      return { command };
    case "openMenu": {
      const item = text("item");
      const space = text("space");
      if (item && !space) return { command, item };
      return space && !item ? { command, space } : null;
    }
    case "choose": {
      const id = text("id");
      return id ? { command, id } : null;
    }
    case "click": {
      const control = text("control");
      return control && isControlId(control) ? { command, control } : null;
    }
    case "select": {
      const control = text("control");
      const chosen = text("value");
      return control && isControlId(control) && chosen && chosen.length <= 200
        ? { command, control, value: chosen }
        : null;
    }
    case "answer": {
      const confirm = field("confirm");
      return typeof confirm === "boolean" ? { command, confirm } : null;
    }
    case "type": {
      const typed = text("text");
      return typed && typed.length <= MAX_TYPED ? { command, text: typed } : null;
    }
    case "pick":
    case "record": {
      const path = text("path");
      return path ? { command, path } : null;
    }
    case "setClipboard": {
      const copied = text("text");
      return copied && copied.length <= MAX_TYPED ? { command, text: copied } : null;
    }
    case "press": {
      const key = text("key");
      const [mod, shift, alt] = [flag("mod"), flag("shift"), flag("alt")];
      // Electron maps only ASCII key codes; other text goes through `type`.
      if (!key || !(/^[ -~]$/u.test(key) || namedKeys.has(key))) return null;
      if (mod === null || shift === null || alt === null) return null;
      return { command, key, mod, shift, alt };
    }
    default:
      return isCommand(command) ? { command } : null;
  }
}

export const bindingsFor = (command: Command, platform: Platform) =>
  platform === "darwin" ? shortcuts[command].mac : shortcuts[command].other;

/** The binding a command's macOS menu item shows and answers; its other bindings stay the renderer's. */
export const menuBinding = (command: Command) =>
  bindingsFor(command, "darwin").find((binding) => binding.mod);

const acceleratorKeys: Record<string, string> = {
  ArrowLeft: "Left",
  ArrowRight: "Right",
  "\\": "Backslash",
  "/": "/",
};

/** Electron accelerator for a menu item, such as `CmdOrCtrl+Shift+N`. */
export function accelerator({ key, mod, shift, alt }: Binding) {
  const parts = [mod && "CmdOrCtrl", alt && "Alt", shift && "Shift"].filter(Boolean);
  return [...parts, acceleratorKeys[key] ?? key.toUpperCase()].join("+");
}

// Arrows read as glyphs everywhere, as the quick preview's keycaps draw them.
const symbols: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→" };
const macSymbols: Record<string, string> = { Backspace: "⌫", Delete: "⌦" };

/** How a binding reads in a hint: ⌘⇧N on macOS, Ctrl+Shift+N elsewhere. */
export function bindingLabel({ key, mod, shift, alt }: Binding, platform: Platform) {
  const name = key.length === 1 ? key.toUpperCase() : (symbols[key] ?? key);
  if (platform === "darwin")
    return `${alt ? "⌥" : ""}${shift ? "⇧" : ""}${mod ? "⌘" : ""}${macSymbols[key] ?? name}`;
  return [mod && "Ctrl", alt && "Alt", shift && "Shift", name].filter(Boolean).join("+");
}
