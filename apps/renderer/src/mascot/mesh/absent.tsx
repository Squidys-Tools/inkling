/**
 * What `#mesh` resolves to in a default build: the same surface, rendering
 * nothing. The real module (and its geometry, data and players) is not in the
 * graph, so nothing of the prototype ships or parses.
 */
import type * as Mesh from "./MascotMesh.tsx";

export const MeshMascot: typeof Mesh.MeshMascot = () => <></>;
export const MeshStill: typeof Mesh.MeshStill = () => <></>;
export const MeshEyes: typeof Mesh.MeshEyes = () => <></>;
export const MeshPortrait: typeof Mesh.MeshPortrait = () => <></>;
