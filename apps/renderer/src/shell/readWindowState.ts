import type { WindowState } from "@inkling/contracts/desktop";
import { modal } from "./commands.ts";

const implicitRoles: Record<string, string> = {
  A: "link",
  BUTTON: "button",
  INPUT: "textbox",
  TEXTAREA: "textbox",
  SELECT: "combobox",
};

const roleOf = (element: HTMLElement) =>
  element.getAttribute("role") ??
  (element.isContentEditable ? "textbox" : implicitRoles[element.tagName]) ??
  element.tagName.toLowerCase();

const text = (value: string | null | undefined) =>
  (value ?? "").replace(/\s+/gu, " ").trim().slice(0, 120);

function nameOf(element: HTMLElement) {
  const label = element.getAttribute("aria-label");
  if (label) return text(label);
  const labelledBy = element.getAttribute("aria-labelledby");
  if (labelledBy) {
    return text(
      labelledBy
        .split(/\s+/u)
        .map((id) => document.getElementById(id)?.textContent)
        .join(" "),
    );
  }
  if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) {
    return text(element.labels?.[0]?.textContent ?? element.placeholder);
  }
  return text(element.textContent);
}

/** What the window shows now, for programs that drive it instead of reading the accessibility tree. */
export function readWindowState(route: string): WindowState {
  const focused = document.activeElement;
  return {
    route,
    dialogs: [...document.querySelectorAll<HTMLElement>(modal)].map(nameOf),
    focus:
      focused instanceof HTMLElement && focused !== document.body
        ? { role: roleOf(focused), name: nameOf(focused) }
        : null,
    // The grid stays mounted under the item view and editors (inert) and under modals (aria-hidden).
    cards: [...document.querySelectorAll<HTMLElement>("[data-item-id]")].flatMap((card) =>
      card.dataset.itemId && !card.closest('[inert], [aria-hidden="true"]')
        ? [card.dataset.itemId]
        : [],
    ),
  };
}
