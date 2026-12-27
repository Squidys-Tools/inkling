declare module "virtual:recent-history" {
  const changes: import("../recentHistory.ts").Change[];
  export default changes;
}
