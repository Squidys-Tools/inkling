import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

const RUNE_WEB_FONTS = ["Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf"] as const;
const demoDir = fileURLToPath(new URL("../../packages/inkling-wasm/demo/", import.meta.url));

/**
 * Emits Rune's on-demand full Inter font faces (`Inter-Regular.ttf`, `Inter-Medium.ttf`,
 * `Inter-SemiBold.ttf`) into `assets/` beside the built `inkling-demo-wasm-*.js` bundle so
 * Rune's `new URL("Inter-Regular.ttf", import.meta.url)` fetches resolve with HTTP 200 in
 * both dev and production builds.
 */
export function runeDemoFonts(): Plugin {
  return {
    name: "inkling-rune-demo-fonts",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const urlPath = req.url?.split("?")[0] ?? "";
        const face = RUNE_WEB_FONTS.find((name) => urlPath === `/assets/${name}`);
        if (!face) {
          next();
          return;
        }
        const filePath = join(demoDir, face);
        if (!existsSync(filePath)) {
          next();
          return;
        }
        res.setHeader("Content-Type", "font/ttf");
        res.setHeader("Cache-Control", "public, max-age=31536000, immutable");
        res.end(readFileSync(filePath));
      });
    },
    generateBundle() {
      if (this.environment.name !== "client") return;
      for (const face of RUNE_WEB_FONTS) {
        const filePath = join(demoDir, face);
        if (!existsSync(filePath)) {
          this.error(
            `Missing Rune web font ${filePath}. Run 'cargo run -p inkling-xtask -- build-wasm' first.`,
          );
        }
        this.emitFile({
          type: "asset",
          fileName: `assets/${face}`,
          source: readFileSync(filePath),
        });
      }
    },
  };
}
