// One table drives the macOS menu, the renderer's key handler and every hint in
// the UI, so a binding changes in one place. Keep it free of runtime imports:
// the main process and the preload both load it.

export type Platform = "darwin" | "win32" | "linux";

export type Command =
  | "search"
  | "addNote"
  | "addQuote"
  | "addFile"
  | "toggleSidebar"
  | "showShortcuts"
  | "openSettings"
  | "back"
  | "forward";

/** `mod` is Cmd on macOS and Ctrl elsewhere. `key` is a KeyboardEvent.key value. */
type Binding = { key: string; mod?: boolean; shift?: boolean; alt?: boolean };

type Shortcut = {
  label: string;
  /** The first binding is the one menus and hints show. */
  mac: readonly Binding[];
  other: readonly Binding[];
};

const same = (...bindings: Binding[]) => ({ mac: bindings, other: bindings });

export const shortcuts: Record<Command, Shortcut> = {
  search: { label: "Search", ...same({ key: "k", mod: true }, { key: "/" }) },
  addNote: { label: "New note", ...same({ key: "n", mod: true }, { key: "n" }) },
  addQuote: { label: "New quote", ...same({ key: "n", mod: true, shift: true }) },
  addFile: { label: "Add files", ...same({ key: "o", mod: true }) },
  toggleSidebar: { label: "Show or hide the sidebar", ...same({ key: "\\", mod: true }) },
  showShortcuts: { label: "Keyboard shortcuts", ...same({ key: "/", mod: true }, { key: "?" }) },
  openSettings: { label: "Settings", ...same({ key: ",", mod: true }) },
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
};

export const isCommand = (value: unknown): value is Command =>
  typeof value === "string" && Object.hasOwn(shortcuts, value);

export const bindingsFor = (command: Command, platform: Platform) =>
  platform === "darwin" ? shortcuts[command].mac : shortcuts[command].other;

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

const macSymbols: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→" };

/** How a binding reads in a hint: ⌘⇧N on macOS, Ctrl+Shift+N elsewhere. */
export function bindingLabel({ key, mod, shift, alt }: Binding, platform: Platform) {
  const name = key.length === 1 ? key.toUpperCase() : (macSymbols[key] ?? key);
  if (platform === "darwin") return `${alt ? "⌥" : ""}${shift ? "⇧" : ""}${mod ? "⌘" : ""}${name}`;
  const words = { ArrowLeft: "Left", ArrowRight: "Right" } as Record<string, string>;
  return [mod && "Ctrl", alt && "Alt", shift && "Shift", words[key] ?? name]
    .filter(Boolean)
    .join("+");
}
