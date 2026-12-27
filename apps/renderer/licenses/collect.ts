import { existsSync, readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import type { ThirdPartyLicense } from "../src/settings/licenseList.ts";

type Manifest = {
  name?: string;
  version?: string;
  license?: string | { type?: string };
  licenses?: ({ type?: string } | string)[];
  repository?: string | { url?: string };
  homepage?: string;
  dependencies?: Record<string, string>;
  optionalDependencies?: Record<string, string>;
  peerDependencies?: Record<string, string>;
};

type UpstreamNotice = { names: RegExp; noticeFile: string; license?: string };

/** Code and models inkling ships that no package manifest describes. Paths are from the workspace root. */
const vendoredNotices = [
  {
    name: "bloub",
    license: "MIT",
    sourceUrl: "https://github.com/jeremy-prt/bloub",
    description:
      "The mascot's eye model, faces and blink timing, kept in apps/renderer/src/mascot/figure.",
    noticeFile: "apps/renderer/src/mascot/figure/LICENSE.md",
  },
  {
    name: "Rare UI Grid Reveal",
    license: "MIT + Commons Clause + Attribution",
    sourceUrl: "https://rareui.com/components/gridreveal",
    description: "The photo that splits out of a grid on the welcome screens.",
    noticeFile: "apps/renderer/licenses/LICENSE-rare-ui.md",
  },
  {
    name: "border-beam",
    license: "MIT",
    sourceUrl: "https://github.com/Jakubantalik/Libraries.dev/tree/main/packages/border-beam",
    description:
      "The light that travels a card's edge while it loads, in apps/renderer/src/cards/beamGradients.ts.",
    noticeFile: "apps/renderer/licenses/LICENSE-border-beam.md",
  },
  {
    name: "React Bits Gradual Blur",
    license: "MIT + Commons Clause",
    sourceUrl: "https://reactbits.dev/animations/gradual-blur",
    description: "The blur at the top and bottom edges of the library.",
    noticeFile: "apps/renderer/licenses/LICENSE-react-bits.md",
  },
  {
    name: "Lobe Icons",
    license: "MIT",
    sourceUrl: "https://github.com/lobehub/lobe-icons",
    description:
      "The AI apps' logos in Settings → AI tools, in apps/renderer/src/settings/app-icons. The logos belong to their owners.",
    noticeFile: "apps/renderer/licenses/LICENSE-lobe-icons.md",
  },
  {
    name: "Devicon",
    license: "MIT",
    sourceUrl: "https://github.com/devicons/devicon",
    description:
      "The VS Code logo in Settings → AI tools, in apps/renderer/src/settings/app-icons. The logo belongs to Microsoft.",
    noticeFile: "apps/renderer/licenses/LICENSE-devicon.md",
  },
  {
    name: "xeet",
    license: "Apache-2.0",
    sourceUrl: "https://github.com/rauchg/xeet",
    description:
      "How a saved X post is read from its page, adapted in packages/ingestion/src/x-post-page.ts.",
    noticeFile: "apps/renderer/licenses/Apache-2.0.txt",
  },
  {
    name: "nomic-embed-text-v1.5",
    license: "Apache-2.0",
    sourceUrl: "https://huggingface.co/nomic-ai/nomic-embed-text-v1.5",
    description: "The text model behind search. Copyright Nomic AI.",
    noticeFile: "apps/renderer/licenses/Apache-2.0.txt",
  },
  {
    name: "nomic-embed-vision-v1.5",
    license: "Apache-2.0",
    sourceUrl: "https://huggingface.co/nomic-ai/nomic-embed-vision-v1.5",
    description: "The image model behind search. Copyright Nomic AI.",
    noticeFile: "apps/renderer/licenses/Apache-2.0.txt",
  },
];

/**
 * Packages whose npm tarball leaves the license file out. Each text is the
 * LICENSE of the repository the package's manifest names, copied unchanged,
 * unless its line says otherwise. `license` replaces what the manifest declares.
 */
const upstreamNotices: UpstreamNotice[] = [
  {
    names: /^onnxruntime-(node|common)$/,
    noticeFile: "apps/renderer/licenses/upstream/onnxruntime.txt",
  },
  { names: /^@stylexjs\/stylex$/, noticeFile: "apps/renderer/licenses/upstream/stylex.txt" },
  { names: /^@napi-rs\/canvas-/, noticeFile: "apps/renderer/licenses/upstream/napi-rs-canvas.txt" },
  { names: /^tr46$/, noticeFile: "apps/renderer/licenses/upstream/tr46.txt" },
  // Its repository has no license file either: this is the MIT text its manifest declares,
  // under its author's name.
  { names: /^lazy-val$/, noticeFile: "apps/renderer/licenses/upstream/lazy-val.txt" },
  // The manifest says MIT, but the package is only Tesseract's trained data, which Tesseract
  // and this package's own repository license as Apache-2.0.
  {
    names: /^@tesseract\.js-data\//,
    noticeFile: "apps/renderer/licenses/Apache-2.0.txt",
    license: "Apache-2.0",
  },
];

// electron-builder ships the `dependencies` closure; Electron itself is a dev
// dependency to the package manager but ships as the runtime.
const SHIPPED_DEV_DEPENDENCIES: readonly string[] = [];
const NOTICE_FILE = /^(licen[cs]e|copying|notice)([.-].*)?$/i;

const readManifest = (dir: string): Manifest =>
  JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));

// Node's lookup, which also finds Bun's isolated layout: a package's
// dependencies sit beside it in node_modules/.bun/<name>@<version>/node_modules.
function findPackage(name: string, fromDir: string) {
  for (let dir = fromDir; ; dir = dirname(dir)) {
    const manifest = join(dir, "node_modules", name, "package.json");
    if (existsSync(manifest)) return dirname(realpathSync(manifest));
    if (dirname(dir) === dir) return null;
  }
}

function packagePathOf(moduleId: string) {
  // Vite writes module ids with forward slashes on every system, Windows included.
  const path = moduleId.replace(/^\0/, "").replace(/\?.*$/, "").replaceAll("\\", "/");
  const marker = "/node_modules/";
  const at = path.lastIndexOf(marker);
  if (at < 0) return null;
  const [scopeOrName = "", name] = path.slice(at + marker.length).split("/");
  const packagePath = scopeOrName.startsWith("@") ? `${scopeOrName}/${name}` : scopeOrName;
  return path.slice(0, at + marker.length) + packagePath;
}

/** The package folders bundled modules came from, without the app's own code. */
export function packageDirsOf(moduleIds: Iterable<string>) {
  const paths = new Set<string>();
  for (const moduleId of moduleIds) {
    const path = packagePathOf(moduleId);
    if (path) paths.add(path);
  }
  // Realpath once per package, not per module id: per id it cost seconds per build.
  return new Set([...paths].map((path) => realpathSync(path)));
}

function licenseOf(manifest: Manifest) {
  if (typeof manifest.license === "string") return manifest.license;
  if (typeof manifest.license?.type === "string") return manifest.license.type;
  if (Array.isArray(manifest.licenses)) {
    return manifest.licenses
      .map((entry) => (typeof entry === "string" ? entry : entry.type))
      .join(" OR ");
  }
  return null;
}

export function sourceUrlOf(manifest: Manifest) {
  const repository =
    typeof manifest.repository === "string" ? manifest.repository : manifest.repository?.url;
  if (typeof repository === "string" && repository) {
    const shorthand = /^(?:github:)?([\w.-]+\/[\w.-]+)$/.exec(repository);
    if (shorthand) return `https://github.com/${shorthand[1]}`;
    const url = repository
      .replace(/^git\+/, "")
      .replace(/^git:\/\//, "https://")
      .replace(/^(?:ssh:\/\/)?git@([^:/]+)[:/]/, "https://$1/")
      .replace(/\.git$/, "");
    if (/^https?:\/\//.test(url)) return url;
  }
  return typeof manifest.homepage === "string" && /^https?:\/\//.test(manifest.homepage)
    ? manifest.homepage
    : null;
}

function noticeTextIn(dir: string) {
  return readdirSync(dir)
    .filter((file) => NOTICE_FILE.test(file) && statSync(join(dir, file)).isFile())
    .sort()
    .map((file) => readFileSync(join(dir, file), "utf8").trim())
    .join("\n\n");
}

/**
 * Everything inkling ships from someone else: the workspace's production
 * dependency closure and Electron, the packages the renderer bundle took
 * modules from (`bundledPackageDirs`), and the vendored notices. A package with
 * no license or no license text still gets a row, plus a warning for the build.
 */
export function collectThirdPartyLicenses(
  workspaceDir: string,
  bundledPackageDirs: Iterable<string> = [],
  notices = vendoredNotices,
  upstream = upstreamNotices,
) {
  const root = readManifest(workspaceDir);
  const queue = [
    ...Object.keys(root.dependencies ?? {}).map((name) => ({ name, optional: false })),
    ...Object.keys(root.optionalDependencies ?? {}).map((name) => ({ name, optional: true })),
    ...SHIPPED_DEV_DEPENDENCIES.map((name) => ({ name, optional: false })),
  ].map((dependency) => ({ ...dependency, fromDir: workspaceDir }));
  const seen = new Set<string>();
  const listed = new Set<string>();
  const packages: ThirdPartyLicense[] = [];
  const warnings: string[] = [];

  const add = (dir: string) => {
    const manifest = readManifest(dir);
    if (manifest.name?.startsWith("inkling-")) return manifest;
    const fallback = upstream.find(({ names }) => names.test(manifest.name ?? ""));
    const entry = {
      name: manifest.name ?? dir,
      version: manifest.version ?? null,
      license: fallback?.license ?? licenseOf(manifest) ?? "Unknown",
      sourceUrl: sourceUrlOf(manifest),
      noticeText:
        noticeTextIn(dir) ||
        (fallback ? readFileSync(join(workspaceDir, fallback.noticeFile), "utf8").trim() : ""),
    };
    const id = `${entry.name}@${entry.version}`;
    // Bun keeps one folder per set of peer dependencies, so a version can sit in two.
    if (listed.has(id)) return manifest;
    listed.add(id);
    if (entry.license === "Unknown") warnings.push(`${id} declares no license.`);
    if (!entry.noticeText) warnings.push(`${id} has no license file.`);
    packages.push(entry);
    return manifest;
  };

  while (queue.length > 0) {
    const { name, fromDir, optional } = queue.shift()!;
    const dir = findPackage(name, fromDir);
    if (!dir) {
      // Optional and peer dependencies for other platforms are not installed,
      // so they do not ship either.
      if (!optional) warnings.push(`${name} is a dependency but is not installed.`);
      continue;
    }
    if (seen.has(dir)) continue;
    seen.add(dir);
    const manifest = add(dir);
    queue.push(
      ...Object.keys(manifest.dependencies ?? {}).map((dep) => ({
        name: dep,
        fromDir: dir,
        optional: false,
      })),
      ...Object.keys({ ...manifest.optionalDependencies, ...manifest.peerDependencies }).map(
        (dep) => ({
          name: dep,
          fromDir: dir,
          optional: true,
        }),
      ),
    );
  }

  for (const dir of bundledPackageDirs) {
    if (seen.has(dir)) continue;
    seen.add(dir);
    add(dir);
  }

  const vendored = notices.map(({ noticeFile, ...notice }) => ({
    version: null,
    ...notice,
    noticeText: readFileSync(join(workspaceDir, noticeFile), "utf8").trim(),
  }));
  const entries = [...packages, ...vendored].sort((a, b) =>
    a.name.localeCompare(b.name, "en", { sensitivity: "base" }),
  );
  return { entries, warnings };
}
