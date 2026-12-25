import type { BuildConfig } from "bun";
import { fileURLToPath } from "node:url";

const here = (name: string) => fileURLToPath(new URL(name, import.meta.url));

/**
 * `ingestUrl` as one script for the Rust library service, which runs it in a JavaScript engine of
 * its own: there is no Node there, and what it downloads the service downloads for it.
 */
export const pageReaderBuild = (outdir: string): BuildConfig => ({
  entrypoints: [here("./page-reader.ts")],
  outdir,
  target: "browser",
  format: "iife",
  minify: true,
  naming: "[name].js",
  plugins: [
    {
      name: "the service's own downloads",
      setup(build) {
        build.onResolve({ filter: /^\.\/http\.ts$/u }, () => ({ path: here("./downloads.ts") }));
      },
    },
  ],
});
