import type { Plugin } from "vite";
import { collectBom, packageDirsOf } from "./collect.ts";

export const BOM_FILE = "bom.json";

/**
 * Vite plugin that generates and emits `bom.json` at build time (and serves it
 * during `vite dev`), keeping the unified Rust + JavaScript + Asset Bill of
 * Materials offline and out of the main JS bundle.
 */
export function inklingBomPlugin(workspaceRoot: string): Plugin {
  return {
    name: "inkling-bom",
    configureServer(server) {
      server.middlewares.use(`/${BOM_FILE}`, (_req, res) => {
        const doc = collectBom(workspaceRoot);
        res.setHeader("Content-Type", "application/json; charset=utf-8");
        res.end(JSON.stringify(doc));
      });
    },
    generateBundle() {
      const bundledPackageDirs = packageDirsOf(this.getModuleIds());
      const doc = collectBom(workspaceRoot, { bundledPackageDirs });
      this.emitFile({
        type: "asset",
        fileName: BOM_FILE,
        source: JSON.stringify(doc),
      });
    },
  };
}
