import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// The preview is its own page, so it never ships with the app or the site.
export default defineConfig({
  root: fileURLToPath(new URL(".", import.meta.url)),
  server: { port: 5199, strictPort: true, host: "127.0.0.1" },
  build: { target: "chrome140" },
});
