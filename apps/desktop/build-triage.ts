import { chmod, cp, rm } from "node:fs/promises";

// The npm package behind `npx inkling-app@latest triage`: the app's own triage command, bundled to run
// on the user's Node.js without the app. The Release workflow publishes it after each nightly.
const { version, homepage, license } = (await Bun.file("package.json").json()) as Record<
  "version" | "homepage" | "license",
  string
>;
const outdir = ".artifacts/inkling-app";
await rm(outdir, { recursive: true, force: true });

const commit = Bun.spawnSync(["git", "rev-parse", "--short=9", "HEAD"]).stdout.toString().trim();
const built = await Bun.build({
  entrypoints: ["apps/desktop/src/triage/cli.ts"],
  outdir,
  target: "node",
  format: "esm",
  // The library check is a chunk of its own, so a Node.js without SQLite runs everything else.
  splitting: true,
  naming: { entry: "cli.mjs", chunk: "[name]-[hash].mjs" },
  banner: "#!/usr/bin/env node",
  metafile: true,
  define: {
    "process.env.INKLING_COMMIT": JSON.stringify(commit || "unknown"),
    "process.env.INKLING_VERSION": JSON.stringify(version),
    "process.env.INKLING_LAUNCHED_AS": JSON.stringify("npx inkling-app@latest"),
  },
});
// It is published under inkling's own license, so it holds nobody else's code.
const others = Object.keys(built.metafile!.inputs).filter((path) => path.includes("node_modules"));
if (others.length > 0) throw new Error(`The package would hold other packages: ${others}`);
await chmod(`${outdir}/cli.mjs`, 0o755);
await cp(".github/triage/PLAYBOOK.md", `${outdir}/triage-playbook.md`);
await cp("LICENSE", `${outdir}/LICENSE`);
await cp("apps/desktop/src/triage/README.npm.md", `${outdir}/README.md`);
await Bun.write(
  `${outdir}/package.json`,
  `${JSON.stringify(
    {
      name: "inkling-app",
      version,
      description:
        "Finds out what is wrong with inkling on this computer, with your own coding agent",
      homepage,
      bugs: `${homepage}/issues`,
      // npm accepts a build from the Release workflow only when this names its repository.
      repository: { type: "git", url: `git+${homepage}.git` },
      license,
      type: "module",
      bin: { "inkling-app": "cli.mjs" },
      engines: { node: ">=20" },
    },
    null,
    2,
  )}\n`,
);
console.log(`Built inkling-app ${version} in ${outdir}.`);
