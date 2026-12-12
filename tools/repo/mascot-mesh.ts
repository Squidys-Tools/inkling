/**
 * The mascot's prototype seam: without `VITE_INKLING_MASCOT=mesh` the mesh
 * import resolves to a no-op module, so none of it enters the bundle graph.
 */
export const MESH_FLAG = "VITE_INKLING_MASCOT";

export function mascotMeshEnabled(env: Record<string, string | undefined> = process.env) {
  return env[MESH_FLAG] === "mesh";
}

/** Swaps each `from` import for its `to` module unless the mesh build is on. */
export function mascotMeshSwap(
  swaps: Record<string, string>,
  enabled = mascotMeshEnabled(),
): { name: string; enforce: "pre"; resolveId(source: string, importer?: string): string | null } {
  return {
    name: "inkling-mascot-mesh",
    enforce: "pre",
    resolveId(source, importer) {
      if (enabled || !importer) return null;
      const target = swaps[source];
      if (!target) return null;
      return new URL(target, `file://${importer}`).pathname;
    },
  };
}
