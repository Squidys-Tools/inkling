export const appearanceOptions = {
  // The compact rail is the same in both: Cover and Strip are looks of the expanded sidebar.
  sidebar: [
    { value: "cover", label: "Cover" },
    { value: "strip", label: "Strip" },
  ],
  // A width the grid aims each card at: the window's width sets how many fit in a row.
  cardSize: [
    { value: "small", label: "Small" },
    { value: "medium", label: "Medium" },
    { value: "large", label: "Large" },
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

// Earlier builds stored a fixed column count; at the window most people use, 3 columns drew
// cards about as wide as Large, 4 as Medium, and 5 or 6 as Small.
const sizeForColumns: Record<string, Appearance["cardSize"]> = {
  "3": "large",
  "4": "medium",
  "5": "small",
  "6": "small",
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
    // Strip replaced Shelf, so a stored Shelf choice keeps the picture-led sidebar.
    sidebar: stored.sidebar === "strip" || stored.sidebar === "shelf" ? "strip" : "cover",
    cardSize:
      appearanceOptions.cardSize.find((option) => option.value === stored.cardSize)?.value ??
      (typeof stored.gridColumns === "string" ? sizeForColumns[stored.gridColumns] : undefined) ??
      "medium",
    windowControlsAtRest: stored.windowControlsAtRest === "always" ? "always" : "hover",
  };
}
