import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import * as React from "react";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { JSDOM } from "jsdom";
import { Toast } from "@base-ui/react/toast";
import { type PageAction, bindingsFor, shortcuts } from "@inkling/contracts/shortcuts";
import { chooseMenuItem, showContextMenu } from "../menu/contextMenu.tsx";
import { answerConfirm, confirm } from "../shell/confirm.ts";
import { modal } from "../shell/commands.ts";
import { clickControl, selectControl } from "../shell/controls.ts";
import { readWindowState } from "../shell/readWindowState.ts";
import { useHotkey, useHotkeys } from "@tanstack/react-hotkeys";
import { createAtom } from "@tanstack/react-store";
import { createNotifications } from "./toasts.ts";

function load<T>(path: string, inject: Record<string, unknown>, exports: string): T {
  const source = readFileSync(new URL(path, import.meta.url), "utf8")
    .replace(/^import[\s\S]*?from ["'][^"']+["'];\n/gm, "")
    .replace(/export /gu, "");
  const code = new Bun.Transpiler({
    loader: path.endsWith(".tsx") ? "tsx" : "ts",
    tsconfig: { compilerOptions: { jsx: "react" } },
  }).transformSync(source);
  return new Function(...Object.keys(inject), `${code}\nreturn {${exports}};`)(
    ...Object.values(inject),
  ) as T;
}

function fixture() {
  const dom = new JSDOM('<button id="page">Page</button><div id="root"></div>', {
    pretendToBeVisual: true,
  });
  const names = [
    "window",
    "document",
    "navigator",
    "HTMLElement",
    "HTMLInputElement",
    "HTMLTextAreaElement",
    "HTMLSelectElement",
    "HTMLFieldSetElement",
    "PointerEvent",
    "Element",
    "Node",
    "NodeFilter",
    "MutationObserver",
    "Event",
    "KeyboardEvent",
    "MouseEvent",
    "FocusEvent",
    "ShadowRoot",
    "DocumentFragment",
    "getComputedStyle",
    "requestAnimationFrame",
    "cancelAnimationFrame",
    "IS_REACT_ACT_ENVIRONMENT",
  ];
  const previous = names.map((name) => Object.getOwnPropertyDescriptor(globalThis, name));
  const bound = new Set(["getComputedStyle", "requestAnimationFrame", "cancelAnimationFrame"]);
  for (const name of names) {
    const value = name === "IS_REACT_ACT_ENVIRONMENT" ? true : Reflect.get(dom.window, name);
    Object.defineProperty(globalThis, name, {
      configurable: true,
      value: bound.has(name) ? value.bind(dom.window) : value,
    });
  }
  return {
    dom,
    restore: () => {
      dom.window.close();
      names.forEach((name, i) => {
        const old = previous[i];
        if (old) Object.defineProperty(globalThis, name, old);
        else Reflect.deleteProperty(globalThis, name);
      });
    },
  };
}

test("nonmodal notifications preserve commands and page Escape, but own focused Escape without closing the page", async () => {
  const f = fixture();
  const notices = createNotifications();
  const calls: string[] = [];
  let fromMenu = (_command: string) => {};
  const acted: string[] = [];
  let fromProgram = (_action: PageAction) => {};
  let escaped = 0;
  const router = {
    state: { location: { pathname: "/" } },
    navigate: ({ to }: { to: string }) => calls.push(to),
    history: {
      back: () => calls.push("back"),
      forward: () => {},
      push: (to: string) => acted.push(`push ${to}`),
    },
  };
  const { useCommands } = load<{ useCommands: () => void }>(
    "../shell/useCommands.ts",
    {
      useEffect: React.useEffect,
      useHotkeys,
      useRouter: () => router,
      desktop: {
        onCommand: (fn: typeof fromMenu) => {
          fromMenu = fn;
          return () => {};
        },
        answerWindowState: () => () => {},
        onAction: (fn: typeof fromProgram) => {
          fromProgram = fn;
          return () => {};
        },
      },
      platform: "linux",
      bindingsFor,
      shortcuts,
      runHandledCommand: (command: string) => calls.push(command),
      trashFocusedCard: () => false,
      modal,
      chooseMenuItem: (id: string) => acted.push(`choose ${id}`),
      answerConfirm: (yes: boolean) => acted.push(`answer ${yes}`),
      openSpaceDraft: () => acted.push("newSpace"),
      clickControl: (id: string) => acted.push(`click ${id}`),
      selectControl: (id: string, value: string) => acted.push(`select ${id} ${value}`),
    },
    "useCommands",
  );
  const program: PageAction[] = [
    { command: "navigate", to: "/archive" },
    { command: "newSpace" },
    { command: "openMenu", item: "missing" },
    { command: "choose", id: "archive" },
    { command: "answer", confirm: true },
  ];
  const { useEscape } = load<{ useEscape: (run: () => void) => void }>(
    "../item/useEscape.ts",
    { useHotkey },
    "useEscape",
  );
  // Root/events are real; StyleX and the SSR-safe Portal boundary are inert in JSDOM.
  const { Toaster } = load<{ Toaster: React.ComponentType }>(
    "./Toaster.tsx",
    {
      React,
      Toast: { ...Toast, Portal: ({ children }: { children: React.ReactNode }) => <>{children}</> },
      notifications: notices,
      Icon: () => null,
      XIcon: {},
      stylex: {
        create: (value: object) => value,
        props: () => ({}),
        keyframes: () => "",
        when: { ancestor: () => ":hover" },
      },
      useState: React.useState,
      useSyncExternalStore: React.useSyncExternalStore,
      KindIcon: () => null,
      SpaceCover: () => null,
      useSpaceThumbs: () => [],
      toastMarker: {},
      cardColor: {},
      color: {},
      font: {},
      motion: {},
      radius: {},
    },
    "Toaster",
  );
  function App() {
    useCommands();
    useEscape(() => {
      escaped++;
    });
    return <Toaster />;
  }
  const root = createRoot(document.getElementById("root")!);
  const page = document.getElementById("page")!;
  const escape = (target: Element) => {
    const e = new f.dom.window.KeyboardEvent("keydown", {
      key: "Escape",
      bubbles: true,
      cancelable: true,
    });
    target.dispatchEvent(e);
    return e;
  };
  const sideBack = () => {
    const e = new f.dom.window.MouseEvent("mouseup", {
      button: 3,
      bubbles: true,
      cancelable: true,
    });
    page.dispatchEvent(e);
    return e;
  };
  try {
    await act(async () => root.render(<App />));
    await act(async () =>
      notices.notify("Archived", { id: "archive", action: { label: "Undo", run: () => {} } }),
    );
    await act(async () => {
      fromMenu("search");
      fromMenu("openSettings");
      page.dispatchEvent(
        new f.dom.window.KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }),
      );
      expect(sideBack().defaultPrevented).toBe(true);
      escape(page);
    });
    expect(calls).toEqual(["search", ".", "search", "back"]);
    expect(escaped).toBe(1);
    // The "Archived" toast is a nonmodal dialog: a driver must not read it as one that blocks commands.
    expect(readWindowState("/")).toMatchObject({ dialogs: [], toasts: ["Archived"] });
    // A driver reads the open menu and confirm from their stores, before any popup mounts.
    const chosen = showContextMenu(
      [
        { type: "item", id: "open", label: "Open" },
        { type: "separator" },
        { type: "item", id: "off", label: "Off", enabled: false },
      ],
      { x: 0, y: 0 },
    );
    const asked = confirm({ message: "Delete?", confirmLabel: "Delete" });
    expect(readWindowState("/")).toMatchObject({
      menu: {
        label: "Item actions",
        items: [
          { id: "open", label: "Open", enabled: true },
          { id: "off", label: "Off", enabled: false },
        ],
      },
      confirm: { message: "Delete?", detail: null, confirmLabel: "Delete" },
    });
    chooseMenuItem("off");
    chooseMenuItem("missing");
    expect(readWindowState("/").menu).not.toBeNull();
    chooseMenuItem("open");
    answerConfirm(false);
    expect([await chosen, await asked]).toEqual(["open", false]);
    expect(readWindowState("/")).toMatchObject({ menu: null, confirm: null });
    const sheet = document.createElement("div");
    sheet.setAttribute("role", "dialog");
    sheet.setAttribute("aria-modal", "true");
    sheet.setAttribute("aria-label", "Settings");
    document.body.append(sheet);
    expect(readWindowState("/").dialogs).toEqual(["Settings"]);
    await act(async () => {
      fromMenu("search");
      page.dispatchEvent(
        new f.dom.window.KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }),
      );
      sideBack();
      escape(page);
    });
    expect(calls).toHaveLength(4);
    expect(escaped).toBe(1);
    // Under a dialog a program may only settle the menu or confirm it opened.
    await act(async () => program.forEach((action) => fromProgram(action)));
    expect(acted).toEqual(["choose archive", "answer true"]);
    sheet.id = "settings-sheet";
    await act(async () => {
      fromMenu("search");
      sideBack();
      program.slice(0, 3).forEach((action) => fromProgram(action));
    });
    expect(acted).toHaveLength(2);
    expect(calls.slice(4)).toEqual(["back"]);
    sheet.remove();
    // A bare key runs from the page but stays text in a field.
    const field = document.createElement("input");
    document.body.append(field);
    await act(async () => {
      page.dispatchEvent(new f.dom.window.KeyboardEvent("keydown", { key: "n", bubbles: true }));
      field.focus();
      field.dispatchEvent(new f.dom.window.KeyboardEvent("keydown", { key: "n", bubbles: true }));
    });
    expect(calls.slice(5)).toEqual(["/add/note"]);
    await act(async () => program.slice(0, 2).forEach((action) => fromProgram(action)));
    expect(acted.slice(2)).toEqual(["push /archive", "newSpace"]);
    field.remove();
    // The welcome demos these shortcuts; running one would leave onboarding unfinished.
    router.state.location.pathname = "/welcome";
    await act(async () => {
      fromMenu("search");
      page.dispatchEvent(
        new f.dom.window.KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }),
      );
      sideBack();
      fromProgram({ command: "newSpace" });
      // The welcome's own buttons are the controls a program reaches there.
      fromProgram({ command: "click", control: "welcome-next" });
      fromProgram({ command: "select", control: "appearance-grid-columns", value: "3" });
    });
    expect(calls).toHaveLength(6);
    expect(acted.slice(4)).toEqual(["click welcome-next", "select appearance-grid-columns 3"]);
    router.state.location.pathname = "/";
    for (const error of [false, true]) {
      await act(async () => {
        notices.dismiss("archive");
        if (error) notices.notifyError("Failed", undefined, "focused");
        else notices.notify("Saved", { id: "focused" });
      });
      const toast = [...document.querySelectorAll<HTMLElement>('[aria-modal="false"]')].find(
        (node) => node.textContent?.includes(error ? "Failed" : "Saved"),
      )!;
      expect(toast).toBeDefined();
      // An error toast is an alertdialog hidden from assistive tech, yet a driver must see it.
      expect(readWindowState("/").toasts).toContain(error ? "Failed" : "Saved");
      expect(readWindowState("/").controls.map(({ id }) => id)).toContain("dismiss-focused");
      await act(async () => toast.focus());
      await act(async () => expect(escape(toast).defaultPrevented).toBe(true));
      expect(escaped).toBe(1);
    }
    // A program reaches a control by its id only where a person could, and never one of a pair.
    const panel = document.createElement("div");
    panel.innerHTML = `
      <button data-control="go">Go</button>
      <button data-control="off" disabled>Off</button>
      <button data-control="twin">A</button><button data-control="twin">B</button>
      <div inert><button data-control="covered">Covered</button></div>
      <button data-control="gone" hidden>Gone</button>
      <div aria-hidden="true"><button data-control="behind">Behind</button></div>
      <div aria-modal="false" inert><button data-control="limited">Limited</button></div>
      <details><summary data-control="more">More</summary><button data-control="folded">Folded</button></details>
      <select data-control="face" aria-label="Typeface">
        <option value="a">A</option><option value="b">B</option><option value="c" disabled>C</option>
      </select>
      <fieldset data-control="cols"><legend>Grid columns</legend>
        <input type="radio" name="cols" value="3"><input type="radio" name="cols" value="4" checked>
      </fieldset>`;
    document.body.append(panel);
    const seen: string[] = [];
    for (const type of ["mousedown", "click", "change"])
      panel.addEventListener(type, (event) => {
        const target = event.target as HTMLElement;
        seen.push(`${type} ${target.dataset.control ?? (target as HTMLInputElement).value}`);
      });
    expect(readWindowState("/").controls).toEqual([
      { id: "go", label: "Go", enabled: true },
      { id: "off", label: "Off", enabled: false },
      { id: "twin", label: "A", enabled: true },
      { id: "twin", label: "B", enabled: true },
      { id: "more", label: "More", enabled: true },
      { id: "face", label: "Typeface", enabled: true, value: "a", options: ["a", "b"] },
      { id: "cols", label: "Grid columns", enabled: true, value: "4", options: ["3", "4"] },
    ]);
    for (const id of [
      "go",
      "off",
      "twin",
      "covered",
      "gone",
      "behind",
      "limited",
      "folded",
      "missing",
    ])
      clickControl(id);
    selectControl("face", "c");
    selectControl("face", "b");
    selectControl("cols", "9");
    selectControl("cols", "3");
    // Base UI menus open on mousedown, so a click arrives with the press before it.
    expect(seen).toEqual(["mousedown go", "click go", "change face", "click 3", "change 3"]);
    expect(document.activeElement?.getAttribute("data-control")).toBe("go");
    expect(readWindowState("/").controls.find(({ id }) => id === "face")?.value).toBe("b");
    panel.remove();
  } finally {
    await act(async () => root.unmount());
    f.restore();
  }
});

test("on macOS desktop, Cmd shortcuts reach commands only through the menu, but ⌘⌫ stays the renderer's and a field's", async () => {
  const f = fixture();
  const calls: string[] = [];
  const { useCommands } = load<{ useCommands: () => void }>(
    "../shell/useCommands.ts",
    {
      useEffect: React.useEffect,
      useHotkeys,
      useRouter: () => ({ state: { location: { pathname: "/" } } }),
      desktop: {
        onCommand: () => () => {},
        answerWindowState: () => () => {},
        onAction: () => () => {},
      },
      platform: "darwin",
      bindingsFor,
      shortcuts,
      runHandledCommand: (command: string) => calls.push(command),
      trashFocusedCard: () => false,
      modal,
      chooseMenuItem: () => {},
      answerConfirm: () => {},
      openSpaceDraft: () => {},
      clickControl: () => {},
      selectControl: () => {},
    },
    "useCommands",
  );
  function App() {
    useCommands();
    return null;
  }
  const root = createRoot(document.getElementById("root")!);
  const key = (init: KeyboardEventInit) =>
    document.body.dispatchEvent(
      new f.dom.window.KeyboardEvent("keydown", { ...init, bubbles: true }),
    );
  try {
    await act(async () => root.render(<App />));
    await act(async () => {
      key({ key: "k", metaKey: true });
      key({ key: "/" });
      // The menu has no ⌘⌫: an accelerator would take it from text fields too.
      key({ key: "Backspace", metaKey: true });
    });
    expect(calls).toEqual(["search", "moveToTrash"]);
    // In a field, ⌘⌫ and ⌫ still delete text.
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    await act(async () => {
      for (const metaKey of [true, false])
        field.dispatchEvent(
          new f.dom.window.KeyboardEvent("keydown", { key: "Backspace", metaKey, bubbles: true }),
        );
    });
    expect(calls).toEqual(["search", "moveToTrash"]);
    field.remove();
  } finally {
    await act(async () => root.unmount());
    f.restore();
  }
});

test("form failure replacing a paste failure releases capture ownership on close or eviction without clearing a newer error", async () => {
  const notices = createNotifications();
  const cap = load<{
    reportCaptureError: (message: string) => void;
    useCaptureState: (select: (value: { error: string | null }) => string | null) => string | null;
  }>(
    "../capture/capture.ts",
    {
      createAtom,
      useSelector: (store: { get: () => unknown }, select: (value: unknown) => unknown) =>
        select(store.get()),
      errorMessage: (e: Error) => e.message,
      notifications: notices,
      notify: notices.notify,
      notifyError: notices.notifyError,
    },
    "reportCaptureError,useCaptureState",
  );
  const { useAddPage } = load<{
    useAddPage: () => { save: (write: () => Promise<unknown>) => Promise<boolean> };
  }>(
    "../item/add/useAddPage.ts",
    {
      useNavigate: () => () => {},
      useStepBack: () => () => {},
      useState: () => [null, () => {}],
      useRef: (initial: unknown) => ({ current: initial }),
      captureDestination: () => null,
      reportCaptureError: cap.reportCaptureError,
      notifyError: notices.notifyError,
      useMounted: () => ({ current: true }),
      useEscape: () => {},
      saveCaptured: () => Promise.reject(new Error("Form failed")),
      errorMessage: (e: Error) => e.message,
    },
    "useAddPage",
  );
  const error = () => cap.useCaptureState((state) => state.error);
  cap.reportCaptureError("Paste failed");
  await expect(useAddPage().save(async () => {})).rejects.toThrow("Form failed");
  expect(error()).toBe("Form failed");
  notices.dismiss("capture-error");
  expect(error()).toBeNull();
  cap.reportCaptureError("Evicted form failure");
  for (let i = 0; i < 3; i++) notices.notify(`Other ${i}`);
  expect(error()).toBeNull();
  cap.reportCaptureError("Newer failure");
  notices.dismiss("unrelated");
  expect(error()).toBe("Newer failure");
});
