import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { expect, test } from "bun:test";
import { createServer } from "vite";
import { stylexPlugin } from "../renderer/stylexPlugin.ts";

const RENDERER_IMPORT = /from\s+["']([^"']*\/renderer\/src\/[^"']+\.tsx?)["']/g;

const rendererModules = () => {
  const src = join(import.meta.dir, "src");
  const modules = new Set<string>();
  for (const entry of readdirSync(src, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.tsx?$/.test(entry.name)) continue;
    const file = join(entry.parentPath, entry.name);
    for (const [, specifier] of readFileSync(file, "utf8").matchAll(RENDERER_IMPORT)) {
      modules.add(resolve(dirname(file), specifier!));
    }
  }
  return [...modules].sort();
};

test("renderer modules the site prerenders load without window or document", async () => {
  const modules = rendererModules();
  expect(modules.length).toBeGreaterThan(0);
  const server = await createServer({
    root: import.meta.dir,
    configFile: false,
    logLevel: "error",
    appType: "custom",
    server: { middlewareMode: true, hmr: false, ws: false },
    plugins: [stylexPlugin("serve")],
  });
  try {
    const failures: string[] = [];
    for (const module of modules) {
      await server.ssrLoadModule(module).catch((error: unknown) => {
        failures.push(`${module}: ${String(error).split("\n")[0]}`);
      });
    }
    expect(failures).toEqual([]);
  } finally {
    await server.close();
  }
}, 60_000);
