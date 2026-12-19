import { applyTheme } from "@inkling/ui";
import { createAtom, useSelector } from "@tanstack/react-store";
import { desktop } from "../desktop.ts";
import { appearance } from "./appearance.ts";
import { resolveTheme } from "./appearanceModel.ts";

// Dark until followTheme runs: the site's demo of the app stays on the site's dark page.
const system = createAtom({ dark: true, moreContrast: false });
const resolved = createAtom(() => resolveTheme(appearance.get(), system.get()));
const scheme = createAtom(() => resolved.get().scheme);

/** "dark" or "light", for the few things that paint on a canvas and cannot read a variable. */
export const useScheme = () => useSelector(scheme);

/**
 * Paints the chosen palette now, before the first frame, and again whenever the choice or
 * the system's setting changes. The desktop app also tells Electron, so the title bar,
 * native dialogs and the window's ground before the next launch's first frame match.
 */
export function followTheme() {
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const moreContrast = matchMedia("(prefers-contrast: more)");
  const readSystem = () => system.set({ dark: dark.matches, moreContrast: moreContrast.matches });
  readSystem();
  dark.addEventListener("change", readSystem);
  moreContrast.addEventListener("change", readSystem);

  let painted = "";
  const paint = ({ scheme, highContrast }: ReturnType<typeof resolveTheme>) => {
    const key = `${scheme}:${highContrast}`;
    if (key === painted) return;
    painted = key;
    applyTheme({ scheme, highContrast });
  };
  paint(resolved.get());
  resolved.subscribe(paint);

  let told: string | undefined;
  const tell = ({ theme }: { theme: "system" | "light" | "dark" }) => {
    if (theme === told) return;
    told = theme;
    void desktop?.window.setTheme(theme);
  };
  tell(appearance.get());
  appearance.subscribe(tell);
}
