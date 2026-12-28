declare module "virtual:recent-history" {
  // Mirrors ChangelogRelease in ../recentHistory.ts: one stable version and its notes.
  type ReleaseEntry = {
    version: string;
    items: { kind: "New" | "Fixed" | "Faster"; text: string }[];
  };
  const releases: ReleaseEntry[];
  export default releases;
}
