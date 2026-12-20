import type { Platform, ThemeSource, WindowChrome } from "@inkling/contracts/desktop";
import type { BrowserWindowConstructorOptions } from "electron";

// Same values as color.window in each scheme (packages/ui/src/themes.ts); the window paints
// it before the renderer's first frame, so a launch in either theme opens without a flash.
export const windowBackgrounds = { dark: "#000000", light: "#e9e4dc" } as const;
export const windowBackground = (dark: boolean) => windowBackgrounds[dark ? "dark" : "light"];

/** The page's theme choice, or Dark, the default, for anything else; also reads the stored file's text. */
export function themeSourceOf(value: unknown): ThemeSource {
  return value === "light" || value === "system" ? value : "dark";
}

export function readThemeSource(text: string | null): ThemeSource {
  try {
    const stored: unknown = JSON.parse(text ?? "null");
    return themeSourceOf(stored && typeof stored === "object" && "theme" in stored && stored.theme);
  } catch {
    return "dark";
  }
}
const titlebarHeight = 32;

/** macOS keeps its traffic lights; Windows and Linux draw their own controls. */
export function windowChrome(platform: Platform): {
  chrome: WindowChrome;
  options: BrowserWindowConstructorOptions;
} {
  if (platform === "darwin")
    return {
      chrome: { controls: "native-left", titlebarHeight, controlsInset: 76 },
      options: { titleBarStyle: "hidden", trafficLightPosition: { x: 12, y: 10 } },
    };
  return {
    chrome: { controls: "custom-right", titlebarHeight, controlsInset: 138 },
    options: { frame: false },
  };
}
