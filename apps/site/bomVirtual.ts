import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";
import { collectBom } from "../../packages/inkling-bom/src/collect.ts";

const VIRTUAL_ID = "virtual:inkling-bom";
const RESOLVED_ID = `\0${VIRTUAL_ID}`;

export function bomVirtual(): Plugin {
  const workspace = fileURLToPath(new URL("../..", import.meta.url));
  return {
    name: "inkling-site-bom",
    resolveId(id) {
      if (id === VIRTUAL_ID) return RESOLVED_ID;
      return undefined;
    },
    load(id) {
      if (id !== RESOLVED_ID) return undefined;
      const doc = collectBom(workspace);
      const compact = {
        appVersion: doc.appVersion,
        summary: {
          total: doc.components.length,
          rust: doc.ecosystems.rust,
          javascript: doc.ecosystems.javascript,
          asset: doc.ecosystems.asset,
        },
        components: doc.components.map((c) => ({
          name: c.name,
          version: c.version ?? "",
          ecosystem: c.ecosystem,
          license: c.license,
          url: c.sourceUrl,
        })),
      };
      return `export default ${JSON.stringify(compact)};`;
    },
  };
}
