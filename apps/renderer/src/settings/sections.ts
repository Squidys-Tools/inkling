import {
  CodeIcon,
  DatabaseIcon,
  DownloadIcon,
  GlobeIcon,
  LinkIcon,
  PaletteIcon,
  RefreshIcon,
  SettingsIcon,
} from "@inkling/ui/icons";

/** The rail, in order. Licenses opens from General and keeps General selected. */
export const railSections = [
  { id: "general", label: "General", icon: SettingsIcon },
  { id: "appearance", label: "Appearance", icon: PaletteIcon },
  { id: "library", label: "Storage & backups", icon: DatabaseIcon },
  { id: "extension", label: "Browser extension", icon: LinkIcon },
  { id: "web", label: "Web access", icon: GlobeIcon },
  { id: "ai", label: "AI tools", icon: CodeIcon },
  { id: "auto-import", label: "Auto-import", icon: DownloadIcon },
  { id: "updates", label: "Updates", icon: RefreshIcon },
] as const;

export type SettingsSection = (typeof railSections)[number]["id"] | "licenses";

const sections = new Set<unknown>([...railSections.map(({ id }) => id), "licenses"]);
export const isSettingsSection = (value: unknown): value is SettingsSection => sections.has(value);
