import { pageReaderBuild } from "@inkling/ingestion/page-reader/build";
import { rm } from "node:fs/promises";

// `dependencies` stay external and ship in node_modules; native ones cannot be bundled. Everything
// else is bundled, Effect and `@effect/*` included: loading Effect's thousand-plus files took
// seconds before each process could start, and an external `@effect/*` would load a second Effect.
const { dependencies, version } = (await Bun.file("package.json").json()) as {
  dependencies: Record<string, string>;
  version: string;
};
const external = ["electron", ...Object.keys(dependencies).flatMap((name) => [name, `${name}/*`])];
const outdir = "dist/desktop";
await rm(outdir, { recursive: true, force: true });
// Apart from the rest, because it is unpacked from app.asar: only Electron can read inside that.
const readerDirectory = "dist/page-reader";
await rm(readerDirectory, { recursive: true, force: true });

// The log names the exact build; a source archive has no commit to name.
const commit = Bun.spawnSync(["git", "rev-parse", "--short=9", "HEAD"]).stdout.toString().trim();

const results = await Promise.all([
  ...Object.entries({
    main: "apps/desktop/src/main.ts",
    // The library's background service and the worker it runs, both under Electron as Node.
    service: "apps/desktop/src/service/service.ts",
    worker: "packages/jobs/src/serve-worker.ts",
    // What the Rust library service runs in the same way: its worker, and the migrations.
    "library-worker": "apps/desktop/src/service/worker.ts",
    migrate: "packages/library/src/migrate.ts",
    // `inkling triage`, which runs without the app: see build/bin/inkling.cmd.
    cli: "apps/desktop/src/triage/cli.ts",
    // `inkling search`, `add`, `mcp` and the rest, which ask the service.
    agent: "apps/desktop/src/agent/cli.ts",
    // The packaged smokes in tools/smoke import these two; the app bundles them inline.
    updates: "apps/desktop/src/updates/controller.ts",
    "video-poster": "packages/jobs/src/video-poster.ts",
  }).map(([name, entry]) =>
    Bun.build({
      entrypoints: [entry],
      outdir,
      target: "node",
      format: "esm",
      // Lazy imports (PDF, thumbnails) become chunks loaded on first use.
      // The module's name stays in the chunk's, so the packaged smokes find `worker-pdf-*.mjs`.
      splitting: true,
      naming: { entry: `${name}.mjs`, chunk: `${name}-[name]-[hash].mjs` },
      external,
      define: {
        "process.env.INKLING_COMMIT": JSON.stringify(commit || "unknown"),
        "process.env.INKLING_VERSION": JSON.stringify(version),
      },
    }),
  ),
  // Each process starts its threads beside its own bundle: export snapshots, text embeddings
  // and page extraction.
  Bun.build({
    entrypoints: [
      "packages/library/src/storage/sqlite-snapshot-worker.ts",
      "packages/jobs/src/text-inference-thread.ts",
      "packages/jobs/src/extract-url-thread.ts",
    ],
    outdir,
    target: "node",
    format: "esm",
    naming: "[name].mjs",
    external,
  }),
  // What the Rust library service reads saved pages with.
  Bun.build(pageReaderBuild(readerDirectory)),
  // A sandboxed preload must be one CommonJS file that requires only electron.
  Bun.build({
    entrypoints: ["apps/desktop/src/preload.ts", "apps/desktop/src/screenshot-preload.ts"],
    outdir,
    target: "node",
    format: "cjs",
    naming: "[name].cjs",
    external: ["electron"],
  }),
]);
for (const result of results) {
  if (result.success) continue;
  for (const message of result.logs) console.error(message);
  process.exit(1);
}
await Bun.write(`${outdir}/triage-playbook.md`, Bun.file(".github/triage/PLAYBOOK.md"));
