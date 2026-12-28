import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig, normalizePath, type Plugin } from "vite";
import { imagetools } from "vite-imagetools";
import { findSeedLeaks } from "../../tools/repo/assert-no-demo-seed.ts";
import { inklingBomPlugin } from "../../packages/inkling-bom/src/plugin.ts";
import { stylexPlugin } from "./stylexPlugin.ts";

const workspace = fileURLToPath(new URL("../..", import.meta.url));

// The app has no stylesheet of its own for StyleX to append to, so it writes
// stylex.css beside the bundle and the page links it here.
const linkStylexCss = (command: "build" | "serve"): Plugin => ({
  name: "inkling-link-stylex-css",
  transformIndexHtml: () => [
    {
      tag: "link",
      attrs: {
        rel: "stylesheet",
        href: command === "serve" ? "/virtual:stylex.css" : "./assets/stylex.css",
      },
      injectTo: "head",
    },
  ],
});

const siteSeed = normalizePath(
  fileURLToPath(new URL("./src/library/preview/site/seed.ts", import.meta.url)),
);
const siteConnection = normalizePath(
  fileURLToPath(new URL("./src/library/preview/site/connection.ts", import.meta.url)),
);

// The marketing site's /demo/: the web preview on a seed the site may publish,
// under a CSP of its own, since the desktop app's comes from the app:// protocol.
// A suffix match, because a resolved id can differ from fileURLToPath in case or
// symlinks; generateBundle fails the build if the dev seed still gets in.
const siteDemo = (): Plugin => ({
  name: "inkling-site-demo",
  // The demo only reaches the in-memory library, so it skips the RPC transport and Effect.
  load: (id) =>
    id.endsWith("/src/library/preview/seed.ts")
      ? `export * from ${JSON.stringify(siteSeed)};`
      : id.endsWith("/src/library/connection.ts")
        ? `export * from ${JSON.stringify(siteConnection)};`
        : null,
  transformIndexHtml: () => [
    {
      tag: "meta",
      attrs: {
        "http-equiv": "Content-Security-Policy",
        content:
          "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self'; connect-src 'self' blob:; frame-src 'none'; object-src 'none'; base-uri 'self'",
      },
      injectTo: "head-prepend",
    },
  ],
  generateBundle(_options, bundle) {
    const leaks = findSeedLeaks(Object.keys(bundle), (name) => {
      const output = bundle[name];
      return output.type === "chunk" ? output.code : String(output.source);
    });
    if (leaks.length > 0)
      this.error(
        `The dev seed reached the site's /demo/: ${leaks.map((leak) => `${leak.path} (${leak.reason})`).join(", ")}`,
      );
    const effect = Object.values(bundle).flatMap((output) =>
      output.type === "chunk" ? output.moduleIds.filter((id) => /[\\/]effect[\\/]/u.test(id)) : [],
    );
    if (effect.length > 0)
      this.error(
        `Effect reached the site's /demo/ (import the in-memory library, not the RPC client): ${effect.slice(0, 3).join(", ")}`,
      );
  },
});

const outDirs: Record<string, string> = {
  production: "dist/renderer",
  // app.getinkling.dev: the app without a library of its own, reaching one over WebRTC.
  hosted: "dist/hosted",
  // `build:web` carries the demo seed, so it never lands where the app is packed from.
  preview: "dist/web",
  site: "apps/site/public/demo",
};

export default defineConfig(({ command, mode }) => ({
  root: fileURLToPath(new URL(".", import.meta.url)),
  // app://local/ serves the build from its own folder, so asset URLs stay relative.
  base: "./",
  plugins: [
    stylexPlugin(command),
    react({ compiler: true }),
    linkStylexCss(command),
    inklingBomPlugin(workspace),
    mode === "site" && siteDemo(),
    // The site seed's photos are full camera files; the cards only show them at column width.
    mode === "site" &&
      imagetools({
        include: /\/preview\/site\/[^?]+\.jpg(\?.*)?$/u,
        defaultDirectives: () => new URLSearchParams({ w: "480", format: "webp", quality: "70" }),
      }),
  ],
  build: {
    outDir: `${workspace}/${outDirs[mode] ?? outDirs.production}`,
    emptyOutDir: true,
    target: ["es2022", "safari16", "chrome120"],
    // Fonts are tiny next to the bundle and must not turn into data: URLs.
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: {
        index: fileURLToPath(new URL("./index.html", import.meta.url)),
        // Web access serves the remote access page to the computer's own hidden window.
        ...(mode === "production" && {
          peer: fileURLToPath(new URL("./peer.html", import.meta.url)),
          // The desktop app's screenshot overlay, one window over each display.
          screenshot: fileURLToPath(new URL("./screenshot.html", import.meta.url)),
        }),
        // A service worker must sit at the root it controls, under a fixed name.
        ...(mode === "hosted" && {
          sw: fileURLToPath(new URL("./src/remote/sw.ts", import.meta.url)),
        }),
      },
      output: {
        entryFileNames: (chunk) => (chunk.name === "sw" ? "sw.js" : "assets/[name]-[hash].js"),
        codeSplitting: {
          groups: [
            { name: "vendor-react", test: /node_modules[\\/](react|react-dom|scheduler)[\\/]/, priority: 40 },
            { name: "vendor-tanstack", test: /node_modules[\\/]@tanstack[\\/]/, priority: 35 },
            { name: "vendor-tiptap", test: /node_modules[\\/](@tiptap|prosemirror-|orderedmap|rope-sequence|w3c-keyname|linkifyjs)[\\/]/, priority: 30 },
            { name: "vendor-pdf", test: /node_modules[\\/]pdfjs-dist[\\/]/, priority: 25 },
            { name: "vendor-dompurify", test: /node_modules[\\/]dompurify[\\/]/, priority: 22 },
            { name: "vendor-ui", test: /node_modules[\\/](@stylexjs|@base-ui|@floating-ui|lucide-react)[\\/]/, priority: 20 },
            { name: "inkling-wasm", test: /packages[\\/]inkling-wasm[\\/]/, priority: 18 },
            { name: "demo-seed", test: /src[\\/]library[\\/]preview[\\/]seed/, priority: 15 },
          ],
        },
      },
    },
  },
}));
