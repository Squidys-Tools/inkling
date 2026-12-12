/**
 * Prototype seam. The `#mesh` specifier in vite.config resolves to this module's
 * surface or to `absent.tsx`, so a default build's module graph never contains
 * the mesh renderer at all — not merely a folded branch around it.
 */
export const MESH_ENABLED = import.meta.env.VITE_INKLING_MASCOT === "mesh";

/**
 * Product option, off by default: keep the sidebar figure moving at rest
 * instead of settling on its last frame after the wake window. Measured cost
 * is in the synthesis report; the decision is a product one.
 */
export const ALWAYS_ALIVE = import.meta.env.VITE_INKLING_MASCOT_ALIVE === "1";

/** Experiment, off by default: draw the sidebar figure in a worker on a transferred canvas. */
export const MESH_WORKER = import.meta.env.VITE_INKLING_MASCOT_WORKER === "1";
