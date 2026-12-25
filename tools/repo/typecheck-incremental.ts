// check:changed's local-only typecheck: same projects as `bun run typecheck`, with the
// compiler's incremental state kept in ignored `.artifacts` files. CI still uses the cold script.
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

export const TYPECHECK_PROJECTS = [
  "apps/renderer",
  "apps/desktop",
  "apps/site",
  "packages/library",
  "packages/jobs",
  "packages/ingestion",
  "packages/signal",
  "tools",
  "extension",
  "benchmarks",
] as const;

export const TYPECHECK_BUILD_INFO_DIRECTORY = join(".artifacts", "typecheck");

export function compilerBinary(workspace: string, platform = process.platform) {
  return join(workspace, "node_modules", ".bin", platform === "win32" ? "tsc-rs.exe" : "tsc-rs");
}

export function incrementalTypecheckArguments(project: string, buildInfoDirectory: string) {
  return [
    "-p",
    project,
    "--noEmit",
    "--incremental",
    "--tsBuildInfoFile",
    join(buildInfoDirectory, `${project.replaceAll("/", "-")}.tsbuildinfo`),
  ];
}

export async function typecheckProject({
  workspace,
  project,
  buildInfoDirectory,
  binary = compilerBinary(workspace),
}: {
  workspace: string;
  project: string;
  buildInfoDirectory: string;
  binary?: string;
}) {
  const proc = Bun.spawn([binary, ...incrementalTypecheckArguments(project, buildInfoDirectory)], {
    cwd: workspace,
    stdout: "pipe",
    stderr: "pipe",
  });
  const [stdout, stderr, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  return { code, output: stdout + stderr };
}

export async function typecheckProjects({
  workspace,
  projects = TYPECHECK_PROJECTS,
  buildInfoDirectory = join(workspace, TYPECHECK_BUILD_INFO_DIRECTORY),
  binary = compilerBinary(workspace),
}: {
  workspace: string;
  projects?: readonly string[];
  buildInfoDirectory?: string;
  binary?: string;
}) {
  mkdirSync(buildInfoDirectory, { recursive: true });
  let output = "";
  for (const project of projects) {
    const result = await typecheckProject({ workspace, project, buildInfoDirectory, binary });
    output += result.output;
    if (result.code !== 0) return { code: result.code, output };
  }
  return { code: 0, output };
}

if (import.meta.main) {
  const result = await typecheckProjects({ workspace: resolve(import.meta.dir, "..", "..") });
  if (result.output) process.stdout.write(result.output);
  process.exitCode = result.code;
}
