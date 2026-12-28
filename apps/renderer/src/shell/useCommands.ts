import {
  type Command,
  type PageAction,
  bindingsFor,
  isShortcutAction,
  menuBinding,
  shortcuts,
} from "inkling-library-core/shortcuts";
import { useHotkeys } from "@tanstack/react-hotkeys";
import { useRouter } from "@tanstack/react-router";
import { useEffect, useMemo } from "react";
import { desktop, platform } from "../desktop.ts";
import { trashFocusedCard } from "../cards/cardActions.ts";
import { chooseMenuItem } from "../menu/contextMenu.tsx";
import { modal, runHandledCommand } from "./commands.ts";
import { answerConfirm } from "./confirm.ts";
import { clickControl, selectControl } from "./controls.ts";
import { endShuffle } from "../shuffle/session.ts";
import { openSpaceDraft } from "./spaceDraft.ts";
import { readWindowState } from "./readWindowState.ts";

// Mod resolves from the same platform that picked the bindings, not from the user agent.
const hotkeyPlatform = { darwin: "mac", win32: "windows", linux: "linux" } as const;
const HOTKEY_OPTIONS = { platform: hotkeyPlatform[platform] } as const;

type Router = ReturnType<typeof useRouter>;

// Precompute static global shortcut descriptors once at module load instead of rebuilding per render.
const GLOBAL_SHORTCUT_SPECS = (Object.keys(shortcuts) as Command[]).flatMap((command) => {
  const entry = shortcuts[command];
  if (entry.local) return [];
  const editsText = Boolean(entry.editsText);
  const ownedByMenu = desktop && platform === "darwin" && !editsText ? menuBinding(command) : null;
  return bindingsFor(command, platform)
    .filter((binding) => binding !== ownedByMenu)
    .map((binding) => ({
      command,
      hotkey: binding,
      // Alt+Left is Back even in a field; bare keys and text-editing keys leave a field alone.
      options: {
        ignoreInputs: editsText || (!binding.mod && !binding.alt),
      },
    }));
});

// Dialogs that still take some commands: the settings sheet lives in the URL, so back and
// forward from the mouse or the menu still close and reopen it (Base UI keeps Alt+arrow keys
// inside the sheet), and the quick preview steps through the grid and closes by name.
const passing: Record<string, ReadonlySet<Command>> = {
  "settings-sheet": new Set<Command>(["back", "forward"]),
  "quick-preview": new Set<Command>(["quickPreview", "previousItem", "nextItem"]),
};

function declined(command: Command | null) {
  // An open dialog owns the keyboard: it keeps Escape and the shortcuts until it closes.
  for (const dialog of document.querySelectorAll(modal)) {
    if (!command || !passing[dialog.id]?.has(command)) return true;
  }
  return false;
}

const reachable = (selector: string) => {
  for (const element of document.querySelectorAll<HTMLElement>(selector)) {
    if (!element.closest('[inert], [aria-hidden="true"]')) return element;
  }
  return undefined;
};

/** Runs what a program asked for the way a person's click would, so it passes the same checks. */
function act(router: Router, action: PageAction) {
  // The open menu or confirm is what these answer, so a dialog does not decline them.
  if (action.command === "choose") return chooseMenuItem(action.id);
  if (action.command === "answer") return answerConfirm(action.confirm);
  // Only controls a person can reach are listed, so a dialog already scopes these.
  if (action.command === "click") return clickControl(action.control);
  if (action.command === "select") return selectControl(action.control, action.value);
  if (declined(null)) return;
  if (action.command === "navigate") return router.history.push(action.to);
  if (action.command === "newSpace") return openSpaceDraft();
  const target =
    "item" in action
      ? `[data-item-id="${CSS.escape(action.item)}"]`
      : `[data-space-id="${CSS.escape(action.space)}"]`;
  // The row's or card's own context-menu handler builds the menu a right-click shows.
  reachable(target)?.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
  );
}

function run(router: Router, command: Command) {
  if (declined(command)) return;
  switch (command) {
    case "addNote":
      return router.navigate({ to: "/add/note" });
    case "addQuote":
      return router.navigate({ to: "/add/quote" });
    case "openSettings":
      return router.navigate({ to: ".", search: (prev) => ({ ...prev, settings: "general" }) });
    case "shuffle":
      // Always a new session, even from inside one.
      endShuffle();
      return router.navigate({ to: "/shuffle" });
    case "back":
      return router.history.back();
    case "forward":
      return router.history.forward();
    case "search":
    case "addFile":
    case "toggleSidebar":
    case "showShortcuts":
    case "largerCards":
    case "smallerCards":
    case "resetCardSize":
    case "quickPreview":
    case "previousItem":
    case "nextItem":
    case "selectAll":
    case "clearSelection":
      return runHandledCommand(command);
    // An open item answers it; otherwise it is the focused card's.
    case "moveToTrash":
      return runHandledCommand(command) || trashFocusedCard();
  }
}

/** Runs a shortcut command or a page action the way its shortcut or a program would. */
export const runAction = (router: Router, action: { command: Command } | PageAction) =>
  isShortcutAction(action) ? run(router, action.command) : act(router, action);

/** Runs shortcut commands, whether they come from the keyboard, the macOS menu or a mouse button. */
export function useCommands() {
  const router = useRouter();

  const hotkeys = useMemo(
    () =>
      GLOBAL_SHORTCUT_SPECS.map((spec) => ({
        hotkey: spec.hotkey,
        callback: () => void run(router, spec.command),
        options: spec.options,
      })),
    [router],
  );

  useHotkeys(hotkeys, HOTKEY_OPTIONS);

  useEffect(() => {
    // Chromium also steps history itself on an uncancelled side-button
    // mouseup, so without preventDefault one press moves two entries.
    const onMouseUp = (event: MouseEvent) => {
      if (event.button !== 3 && event.button !== 4) return;
      event.preventDefault();
      void run(router, event.button === 3 ? "back" : "forward");
    };
    window.addEventListener("mouseup", onMouseUp);
    const stopMenu = desktop?.onCommand((command) => void run(router, command));
    const stopActions = desktop?.onAction((action) => void act(router, action));
    const stopState = desktop?.answerWindowState(() => readWindowState(router.state.location.href));
    return () => {
      window.removeEventListener("mouseup", onMouseUp);
      stopMenu?.();
      stopActions?.();
      stopState?.();
    };
  }, [router]);
}
