export const appearanceOptions = {
  // System follows the operating system's light or dark setting as it changes.
  theme: [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ],
  // System follows the operating system's request for more contrast.
  contrast: [
    { value: "system", label: "System" },
    { value: "standard", label: "Standard" },
    { value: "high", label: "High" },
  ],
  // The compact rail is the same in both: Cover and Strip are looks of the expanded sidebar.
  sidebar: [
    { value: "cover", label: "Cover" },
    { value: "strip", label: "Strip" },
  ],
  gridColumns: [
    { value: "3", label: "3" },
    { value: "4", label: "4" },
    { value: "5", label: "5" },
    { value: "6", label: "6" },
  ],
  // Windows and Linux only: macOS keeps its traffic lights and has no caption pill.
  windowControlsAtRest: [
    { value: "hover", label: "On hover" },
    { value: "always", label: "Always" },
  ],
} as const;

export type Appearance = {
  [Key in keyof typeof appearanceOptions]: (typeof appearanceOptions)[Key][number]["value"];
};

// Earlier builds stored `sidebarStyle` and `sidebarToggle`; neither is read, so an old choice picks no sidebar.
export function parseAppearance(raw: string | null): Appearance {
  let stored: Record<string, unknown> = {};
  try {
    const parsed: unknown = JSON.parse(raw ?? "{}");
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed))
      stored = parsed as Record<string, unknown>;
  } catch {}
  return {
    theme:
      appearanceOptions.theme.find((option) => option.value === stored.theme)?.value ?? "system",
    contrast:
      appearanceOptions.contrast.find((option) => option.value === stored.contrast)?.value ??
      "system",
    // Strip replaced Shelf, so a stored Shelf choice keeps the picture-led sidebar.
    sidebar: stored.sidebar === "strip" || stored.sidebar === "shelf" ? "strip" : "cover",
    gridColumns:
      appearanceOptions.gridColumns.find((option) => option.value === stored.gridColumns)?.value ??
      "4",
    windowControlsAtRest: stored.windowControlsAtRest === "always" ? "always" : "hover",
  };
}

/** The palette the window paints: a choice wins over the system's, and System takes the system's. */
export function resolveTheme(
  { theme, contrast }: Pick<Appearance, "theme" | "contrast">,
  system: { dark: boolean; moreContrast: boolean },
) {
  return {
    scheme: theme === "system" ? (system.dark ? "dark" : "light") : theme,
    highContrast: contrast === "system" ? system.moreContrast : contrast === "high",
  } as const;
}
