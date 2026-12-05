/** Controls a program reaches by name: each carries a `data-control` id a person never sees. */
export const reachableControls = () =>
  [...document.querySelectorAll<HTMLElement>("[data-control]")].filter((element) => {
    if (element.closest("[inert], [hidden], details:not([open]) > :not(summary)")) return false;
    // Base UI hides a toast's close button, and an error toast, from assistive tech, yet both
    // are on screen and clickable, so inside a toast only what covers the toast itself counts.
    const from = element.closest('[aria-modal="false"]')?.parentElement ?? element;
    return !from.closest('[aria-hidden="true"]');
  });

export const enabled = (element: HTMLElement) =>
  !element.matches(":disabled") && element.getAttribute("aria-disabled") !== "true";

/** The one reachable control with this id; two on screen at once is a naming bug, so neither runs. */
function only(id: string) {
  const found = reachableControls().filter((element) => element.dataset.control === id);
  return found.length === 1 && enabled(found[0]!) ? found[0]! : null;
}

export const radiosOf = (group: HTMLElement) => [
  ...group.querySelectorAll<HTMLInputElement>('input[type="radio"]'),
];

/** Clicks the control as a pointer would, so handlers that open on mousedown (Base UI menus) run too. */
export function clickControl(id: string) {
  const control = only(id);
  if (!control) return;
  control.focus({ preventScroll: true });
  const press = { bubbles: true, cancelable: true, button: 0, view: window };
  control.dispatchEvent(new PointerEvent("pointerdown", { ...press, pointerType: "mouse" }));
  control.dispatchEvent(new MouseEvent("mousedown", press));
  control.dispatchEvent(new PointerEvent("pointerup", { ...press, pointerType: "mouse" }));
  control.dispatchEvent(new MouseEvent("mouseup", press));
  control.click();
}

/** Picks a value of a `<select>` or a radio group, as choosing it would. */
export function selectControl(id: string, value: string) {
  const control = only(id);
  if (control instanceof HTMLSelectElement) {
    if (![...control.options].some((option) => option.value === value && !option.disabled)) return;
    control.value = value;
    // React's onChange for a select listens to the native change event.
    control.dispatchEvent(new Event("change", { bubbles: true }));
    return;
  }
  const radio = control && radiosOf(control).find((input) => input.value === value);
  if (radio && !radio.disabled && !radio.checked) radio.click();
}
