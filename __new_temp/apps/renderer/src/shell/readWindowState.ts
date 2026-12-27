import type { WindowState } from "inkling-library-core/desktop";
import { commandList } from "../libraryView/commandMode.ts";
import { currentMenu } from "../menu/contextMenu.tsx";
import { modal } from "./commands.ts";
import { enabled, radiosOf, reachableControls } from "./controls.ts";
import { confirmRequests } from "./confirm.ts";

const implicitRoles: Record<string, string> = {
  A: "link",
  BUTTON: "button",
  INPUT: "textbox",
  TEXTAREA: "textbox",
  SELECT: "combobox",
};

const inputRoles: Record<string, string> = {
  checkbox: "checkbox",
  radio: "radio",
  range: "slider",
};

const roleOf = (element: HTMLElement) =>
  element.getAttribute("role") ??
  (element instanceof HTMLInputElement ? inputRoles[element.type] : undefined) ??
  (element.isContentEditable ? "textbox" : implicitRoles[element.tagName]) ??
  element.tagName.toLowerCase();

const text = (value: string | null | undefined) =>
  (value ?? "").replace(/\s+/gu, " ").trim().slice(0, 120);

function nameOf(element: HTMLElement) {
  if (element instanceof HTMLFieldSetElement)
    return text(element.querySelector("legend")?.textContent);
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
  const menu = currentMenu();
  const commands = commandList.get();
  const confirm = confirmRequests.get();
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
    menu: menu
      ? {
          label: menu.label,
          items: menu.items.flatMap((item) =>
            item.type === "item"
              ? [
                  {
                    id: item.id,
                    label: item.label,
                    enabled: item.enabled !== false,
                    ...(item.checked !== undefined && { checked: item.checked }),
                  },
                ]
              : [],
          ),
        }
      : commands && {
          label: "Commands",
          items: commands.rows.map(({ id, phrase }) => ({ id, label: phrase, enabled: true })),
        },
    confirm: confirm && {
      message: confirm.message,
      detail: confirm.detail ?? null,
      confirmLabel: confirm.confirmLabel,
    },
    // Error toasts are alertdialogs, hidden from assistive tech until focused, yet on screen.
    // Base UI links the title only after a render, so read its title element (an h2) itself.
    toasts: [...document.querySelectorAll<HTMLElement>('[aria-modal="false"]')].map((toast) =>
      text(toast.querySelector("h2")?.textContent),
    ),
    controls: reachableControls().map((control) => {
      const listed = {
        id: control.dataset.control ?? "",
        label: nameOf(control),
        enabled: enabled(control),
      };
      if (control instanceof HTMLSelectElement) {
        const options = [...control.options]
          .filter((option) => !option.disabled)
          .map((option) => option.value);
        return { ...listed, value: control.value, options };
      }
      const radios = radiosOf(control);
      if (radios.length === 0) return listed;
      const value = radios.find((radio) => radio.checked)?.value;
      return {
        ...listed,
        ...(value && { value }),
        options: radios.filter((radio) => !radio.disabled).map((radio) => radio.value),
      };
    }),
  };
}
