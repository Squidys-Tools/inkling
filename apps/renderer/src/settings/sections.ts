import {
  CameraIcon,
  DatabaseIcon,
  GlobeIcon,
  LinkIcon,
  PaletteIcon,
  RefreshIcon,
  SettingsIcon,
} from "../icons/lunicons/index.ts";

/** The rail, in order. Licenses opens from General and keeps General selected. */
export const railSections = [
  { id: "general", label: "General", icon: SettingsIcon },
  { id: "appearance", label: "Appearance", icon: PaletteIcon },
  { id: "library", label: "Library", icon: DatabaseIcon },
  { id: "extension", label: "Browser extension", icon: LinkIcon },
  { id: "web", label: "Web access", icon: GlobeIcon },
  { id: "screenshots", label: "Screenshots", icon: CameraIcon },
  { id: "updates", label: "Updates", icon: RefreshIcon },
] as const;

export type SettingsSection = (typeof railSections)[number]["id"] | "licenses";

const sections = new Set<unknown>([...railSections.map(({ id }) => id), "licenses"]);
export const isSettingsSection = (value: unknown): value is SettingsSection => sections.has(value);
