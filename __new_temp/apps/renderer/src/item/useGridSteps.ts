import { useEffect, useEffectEvent } from "react";
import { stepFrom } from "../libraryView/gridSequence.ts";
import { handleCommand, modal } from "../shell/commands.ts";

// Where Left and Right already mean something: text, a slider, a player, a menu.
const keepsArrows = [
  "input",
  "textarea",
  "select",
  "video",
  "audio",
  '[contenteditable]:not([contenteditable="false"])',
  '[role="slider"]',
  '[role="menu"]',
  '[role="listbox"]',
  '[role="tablist"]',
].join(", ");

/**
 * Left and Right, and the previousItem and nextItem commands, step to the neighbouring item in
 * the grid under the view: Everything, a Space or search results, in their order. Alt with them
 * still walks history. `keys` turns the keys off while something else in the view owns them.
 */
export function useGridSteps(id: string, keys: boolean, onStep: (id: string) => void) {
  const step = useEffectEvent((by: 1 | -1) => {
    const next = stepFrom(id, by);
    if (next) onStep(next);
    return next !== null;
  });

  useEffect(() => {
    const stops = [
      handleCommand("previousItem", () => void step(-1)),
      handleCommand("nextItem", () => void step(1)),
    ];
    return () => {
      for (const stop of stops) stop();
    };
  }, []);

  useEffect(() => {
    if (!keys) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.shiftKey || document.querySelector(modal)) return;
      if (event.target instanceof Element && event.target.closest(keepsArrows)) return;
      if (step(event.key === "ArrowLeft" ? -1 : 1)) event.preventDefault();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [keys]);
}
