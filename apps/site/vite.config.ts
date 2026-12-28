import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import { imagetools } from "vite-imagetools";
import { stylexPlugin } from "../renderer/stylexPlugin.ts";
import { bomVirtual } from "./bomVirtual.ts";
import { demoIndex } from "./demoIndex.ts";
import { latestRelease } from "./latestRelease.ts";
import { readFileSync } from "node:fs";
import { parseChangelog, recentHistory } from "./recentHistory.ts";
import { siteMedia } from "./siteMedia.ts";
import { tunnel } from "./tunnel.ts";

const changelogPages = (() => {
  try {
    const raw = readFileSync(fileURLToPath(new URL("../../CHANGELOG.md", import.meta.url)), "utf8");
    return parseChangelog(raw).map((release) => ({ path: `/changelog/${release.version}` }));
  } catch {
    return [];
  }
})();
const production = process.env.VERCEL_PROJECT_PRODUCTION_URL;
const siteUrl = production ? `https://${production}` : "";

export default defineConfig(({ command }) => ({
  root: fileURLToPath(new URL(".", import.meta.url)),
  // The renderer modules the site imports read MODE: in "production" they take a browser for a
  // computer serving its library (`webHost.ts`) and refuse the demo's own image URLs.
  mode: "site",
  define: { "import.meta.env.VITE_SITE_URL": JSON.stringify(siteUrl) },
  plugins: [
    // The demo seed's photos are full camera files; the cards only ever show them at column width.
    imagetools({
      include: /\/(?:seed-demo|preview\/site)\/[^?]+\.jpg(\?.*)?$/u,
      defaultDirectives: () => new URLSearchParams({ w: "480", format: "webp", quality: "70" }),
    }),
    siteMedia(),
    bomVirtual(),
    demoIndex(),
    latestRelease(),
    recentHistory(),
    tunnel(),
    stylexPlugin(command),
    tanstackStart({
      // The homepage links public images; crawling them as pages corrupts binary copies.
      prerender: { enabled: true, crawlLinks: false },
      pages: [
        { path: "/" },
        { path: "/download" },
        { path: "/changelog" },
        ...changelogPages,
        { path: "/about" },
        { path: "/cloud", sitemap: { exclude: true } },
        { path: "/pricing", sitemap: { exclude: true } },
        { path: "/security", sitemap: { exclude: true } },
        { path: "/legal", sitemap: { exclude: true } },
        { path: "/legal/privacy", sitemap: { exclude: true } },
        { path: "/legal/terms", sitemap: { exclude: true } },
        { path: "/legal/acceptable-use", sitemap: { exclude: true } },
        { path: "/legal/copyright", sitemap: { exclude: true } },
        { path: "/legal/refunds", sitemap: { exclude: true } },
        { path: "/legal/trademarks", sitemap: { exclude: true } },
        { path: "/legal/cookies", sitemap: { exclude: true } },
        { path: "/legal/subprocessors", sitemap: { exclude: true } },
        { path: "/legal/open-source", sitemap: { exclude: true } },
        { path: "/404", prerender: { outputPath: "/404.html" }, sitemap: { exclude: true } },
      ],
      sitemap: { enabled: siteUrl !== "", host: siteUrl },
    }),
    react({ compiler: true }),
  ],
  environments: {
    client: {
      build: {
        rolldownOptions: {
          output: {
            codeSplitting: {
              groups: [
                { name: "vendor-react", test: /react-dom|scheduler|[\\/]react[\\/@]/, priority: 40 },
                { name: "vendor-tanstack", test: /tanstack/i, priority: 35, minShareCount: 1 },
                { name: "vendor-motion", test: /gsap|lenis/i, priority: 30, minShareCount: 1 },
                { name: "vendor-stylex", test: /stylex/i, priority: 25 },
                { name: "site-legal", test: /apps[\\/]site[\\/]src[\\/]legal[\\/]/, priority: 22 },
                { name: "inkling-wasm", test: /inkling-wasm/, priority: 20, minShareCount: 1 },
              ],
            },
          },
        },
      },
    },
  },
}));
