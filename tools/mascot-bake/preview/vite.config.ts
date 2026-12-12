import { defineConfig } from "vite";
import { dirname, resolve } from "node:path";

// Dev-only: the mascot authoring preview. `bun run mascot:preview`.
export default defineConfig({
  root: dirname(new URL(import.meta.url).pathname),
  server: {
    port: 5273,
    strictPort: false,
    fs: { allow: [resolve(dirname(new URL(import.meta.url).pathname), "../../..")] },
  },
  resolve: {
    alias: {
      stylex: resolve(
        dirname(new URL(import.meta.url).pathname),
        "../../../node_modules/@stylexjs/stylex",
      ),
    },
  },
});
