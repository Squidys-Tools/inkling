// Compiles the app's StyleX sources into elyx-build/ for Elyx to render: the same
// Babel transform the Vite build runs, but per file, so TypeScript types survive
// for Elyx's props analyzer. Elyx never compiles anything itself, so rerun after
// tokens or components change; --watch does it on save.

import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  watch,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve, sep } from "node:path";
import { cachedResolution } from "../../apps/renderer/stylexPlugin.ts";
import { emitTokenFiles } from "./tokens.ts";

const root = resolve(import.meta.dir, "../..");

// The packages Elyx renders. Widening this list widens what a design can place;
// everything under each root mirrors into elyx-build/ with its repo-relative path.
// Each is a package's src folder: the package's package.json mirrors too, so the
// mirrored modules keep their nearest-package.json, and with it their elyx.root.
const ROOTS = ["packages/ui/src"];
const OUT_DIR = "elyx-build";

const SOURCE = /\.[jt]sx?$/;
const TEST_OR_STORY = /\.(?:test|spec|stories)\.[jt]sx?$/;
// The same gate the unplugin's transform filter uses: files that never mention
// StyleX copy across verbatim, so their imports keep resolving inside the mirror.
const STYLEX_IMPORT =
  /(?:from\s*['"]@stylexjs\/stylex['"]|import\s*\(\s*['"]@stylexjs\/stylex['"]\s*\)|require\(\s*['"]@stylexjs\/stylex['"]\s*\))/m;

// @babel/core and the StyleX plugin resolve through @stylexjs/unplugin's own
// dependency tree, so this pipeline can never drift from the versions the app
// build uses. The hoist at the repo root carries a different @babel/core major.
type TransformResult = { code?: string | null; metadata?: { stylex?: unknown[] } } | null;
type BabelCore = {
  transformAsync: (code: string, options: unknown) => Promise<TransformResult>;
};
type StylexPluginFactory = {
  withOptions: (options: unknown) => unknown;
  processStylexRules: (rules: unknown[], options: { useLayers: boolean }) => string;
};

const requireFromRoot = createRequire(join(root, "package.json"));
const requireFromUnplugin = createRequire(
  requireFromRoot.resolve("@stylexjs/unplugin/package.json"),
);
const babel = requireFromUnplugin("@babel/core") as BabelCore;
const stylexPluginModule = requireFromUnplugin("@stylexjs/babel-plugin") as StylexPluginFactory;
const syntaxTypeScript = requireFromUnplugin("@babel/plugin-syntax-typescript");
const syntaxJsx = requireFromUnplugin("@babel/plugin-syntax-jsx");
const compileOptions = {
  babelrc: false,
  plugins: [
    [syntaxTypeScript, { isTSX: true }],
    syntaxJsx,
    stylexPluginModule.withOptions({
      importSources: ["stylex", "@stylexjs/stylex"],
      // The Vite build compiles with treeshakeCompensation and without dev: the
      // mirror matches what ships, not what the dev server serves.
      treeshakeCompensation: true,
      dev: false,
      unstable_moduleResolution: cachedResolution(),
    }),
  ],
  caller: {
    name: "inkling-elyx-compile",
    supportsStaticESM: true,
    supportsDynamicImport: true,
    supportsTopLevelAwait: true,
    supportsExportNamespaceFrom: true,
  },
};

function sourceFiles(dir: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) files.push(...sourceFiles(path));
    else if (SOURCE.test(entry.name) && !TEST_OR_STORY.test(entry.name)) files.push(path);
  }
  return files;
}

function outPath(file: string) {
  return join(root, OUT_DIR, file);
}

function writeOut(file: string, contents: string) {
  const path = outPath(file);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, contents);
}

async function compileFile(file: string, rules: Map<string, unknown[]>) {
  const path = join(root, file);
  const source = readFileSync(path, "utf8");
  if (!STYLEX_IMPORT.test(source)) {
    writeOut(file, source);
    return "copied";
  }
  const result = await babel.transformAsync(source, { ...compileOptions, filename: path });
  if (!result || result.code == null) {
    writeOut(file, source);
    return "copied";
  }
  if (Array.isArray(result.metadata?.stylex) && result.metadata.stylex.length > 0) {
    rules.set(file, result.metadata.stylex);
  } else {
    rules.delete(file);
  }
  writeOut(file, result.code);
  return "compiled";
}

// The mirrored root component imports ./stylex.css, so the bundle lands beside
// it: the one relative path is right in the mirror whatever else the mirror
// holds. Its directory comes from the package's own elyx.root, not a hardcoded
// layout, so a package that keeps its root elsewhere still works.
function cssTargets() {
  const targets: string[] = [];
  for (const rootDir of ROOTS) {
    const manifestPath = join(dirname(rootDir), "package.json");
    if (!existsSync(join(root, manifestPath))) continue;
    const manifest = JSON.parse(readFileSync(join(root, manifestPath), "utf8")) as {
      elyx?: { root?: string };
    };
    const rootModule = manifest.elyx?.root?.split("#")[0];
    if (!rootModule) {
      console.error(`${manifestPath} names no elyx.root: components render without it.`);
      continue;
    }
    targets.push(
      join(dirname(join(dirname(rootDir), rootModule)), "stylex.css")
        .split(sep)
        .join("/"),
    );
  }
  return targets;
}

function writeCss(rules: Map<string, unknown[]>) {
  const allRules = [...rules.values()].flat();
  // No layers: nothing but StyleX CSS renders in Elyx, so the cascade the app's
  // layers mediate never happens, and the plainer output gives Elyx's CSS engine
  // less to implement.
  const css = stylexPluginModule.processStylexRules(allRules, { useLayers: false });
  for (const target of cssTargets()) writeOut(target, css);
  return allRules.length;
}

async function compileAll() {
  rmSync(join(root, OUT_DIR), { recursive: true, force: true });
  const rules = new Map<string, unknown[]>();
  let compiled = 0;
  let copied = 0;
  const files = ROOTS.flatMap(sourceFiles);
  for (const file of files) {
    const outcome = await compileFile(file, rules);
    if (outcome === "compiled") compiled++;
    else copied++;
  }
  // The package.json mirrors with everything else: Elyx reads elyx.root (and
  // elyx.adapters) from the nearest package.json above the module it renders,
  // which is this copy once a component is in the mirror.
  for (const rootDir of ROOTS) {
    const manifestPath = join(dirname(rootDir), "package.json").split(sep).join("/");
    if (existsSync(join(root, manifestPath))) {
      writeOut(manifestPath, readFileSync(join(root, manifestPath), "utf8"));
    }
  }
  const ruleCount = writeCss(rules);
  copyFonts();
  // The token projection regenerates with the mirror: design/tokens never drifts
  // from tokens.stylex.ts while this is the command that runs after editing it.
  const tokenCount = await emitTokenFiles(
    root,
    `${OUT_DIR}/packages/ui/src/tokens.stylex.ts`,
    `${OUT_DIR}/packages/ui/src/elyx/stylex.css`,
  );
  console.log(
    `elyx-build: ${compiled} compiled, ${copied} copied, ${ruleCount} rules in stylex.css, ${tokenCount} tokens in design/tokens.`,
  );
}

// Native Elyx text layers can't read fonts.include inside node_modules: bun's
// isolated layout symlinks every package, and discovery doesn't follow. The
// faces a design composes with copy here as plain files. Component renders don't
// need them — they load the same faces through the fontsource CSS in RenderRoot.
const FONT_FILES = [
  "@fontsource-variable/dm-sans/files/dm-sans-latin-wght-normal.woff2",
  "@fontsource/dm-mono/files/dm-mono-latin-400-normal.woff2",
  "@fontsource/dm-mono/files/dm-mono-latin-500-normal.woff2",
  "@fontsource/libre-baskerville/files/libre-baskerville-latin-400-normal.woff2",
  "@fontsource/libre-baskerville/files/libre-baskerville-latin-400-italic.woff2",
  "@fontsource/source-serif-4/files/source-serif-4-latin-400-normal.woff2",
  "@fontsource/source-serif-4/files/source-serif-4-latin-400-italic.woff2",
];

function copyFonts() {
  const outDir = join(root, OUT_DIR, "fonts");
  mkdirSync(outDir, { recursive: true });
  for (const font of FONT_FILES) {
    const source = join(root, "node_modules", font);
    if (existsSync(source)) copyFileSync(source, join(outDir, font.split("/").pop() ?? font));
  }
}

async function watchAll() {
  await compileAll();
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  for (const rootDir of ROOTS) {
    watch(join(root, rootDir), { recursive: true }, (_event, name) => {
      if (!name) return;
      const file = `${rootDir}/${name.split(sep).join("/")}`;
      if (!SOURCE.test(file) || TEST_OR_STORY.test(file)) return;
      // Editors write in bursts; one compile per quiet moment keeps the mirror whole.
      clearTimeout(timers.get(file));
      timers.set(
        file,
        setTimeout(() => {
          void compileAll();
        }, 150),
      );
    });
  }
  console.log("Watching for changes; leave this running while you design.");
}

if (import.meta.main) {
  if (!existsSync(join(root, "node_modules"))) {
    console.error("Run bun install first: node_modules is missing.");
    process.exit(1);
  }
  if (process.argv.includes("--watch")) await watchAll();
  else await compileAll();
}
