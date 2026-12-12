/** What `#mesh` resolves to in a default site build: the same surface, rendering nothing. */
import type * as Mesh from "./LiveBlotMesh.tsx";

export const LiveBlotMesh: typeof Mesh.LiveBlotMesh = () => <></>;
