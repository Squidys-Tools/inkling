// Deploys the prebuilt marketing site with the Vercel CLI: `bun tools/ci/site-deploy.ts preview|production`.
// Expects `bun run build:wasm && bun run build:site` to have produced `apps/site/dist/client`.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { env, gh, summary, type GitHub } from "./github.ts";

const DOMAIN = "getinkling.dev";
const VERCEL_API = "https://api.vercel.com";
const PREVIEW_MARKER = "<!-- inkling-site-preview -->";

interface SiteVercelJson {
  headers?: Array<{ source: string; headers: Array<{ key: string; value: string }> }>;
  rewrites?: Array<{ source: string; destination: string }>;
  redirects?: Array<{ source: string; destination: string; permanent?: boolean }>;
}

// The CLI can print warnings to stdout ahead of the deployment URL.
export function deploymentUrl(output: string) {
  const urls = output
    .split(/\r?\n/)
    .filter((line) => /^https:\/\/[\w.-]+\.vercel\.app$/.test(line));
  if (urls.length !== 1)
    throw new Error(`Expected one deployment URL from Vercel, got ${urls.length}.`);
  return urls[0]!;
}

/**
 * Packages `apps/site/dist/client` into Vercel Build Output API v3 (`apps/site/.vercel/output`)
 * so `vercel deploy --prebuilt` uploads static assets + WASM directly without a remote build.
 */
export function preparePrebuiltSite(root: string, orgId: string, projectId: string): string {
  const siteDir = resolve(root, "apps/site");
  const distClient = resolve(siteDir, "dist/client");
  const vercelDir = resolve(siteDir, ".vercel");
  const outputDir = resolve(vercelDir, "output");
  const staticDir = resolve(outputDir, "static");
  const siteConfig = JSON.parse(
    readFileSync(resolve(siteDir, "vercel.json"), "utf8"),
  ) as SiteVercelJson;

  rmSync(outputDir, { recursive: true, force: true });
  mkdirSync(staticDir, { recursive: true });
  cpSync(distClient, staticDir, { recursive: true });

  const projectJson = JSON.stringify({ projectId, orgId }, null, 2) + "\n";
  writeFileSync(resolve(vercelDir, "project.json"), projectJson);
  mkdirSync(resolve(root, ".vercel"), { recursive: true });
  writeFileSync(resolve(root, ".vercel/project.json"), projectJson);

  const routes: Array<Record<string, unknown>> = [];

  for (const r of siteConfig.redirects ?? []) {
    routes.push({
      src: `^${r.source}$`,
      status: r.permanent === false ? 307 : 308,
      headers: { Location: r.destination },
    });
  }

  // Immutable long-term cache headers for content-hashed JS/CSS/font/WASM assets.
  routes.push(
    {
      src: "^/assets/([^/]+-[A-Za-z0-9_-]{8}\\.[a-z0-9]+)$",
      headers: { "Cache-Control": "public, max-age=31536000, immutable" },
      continue: true,
    },
    {
      src: "^/demo/assets/([^/]+-[A-Za-z0-9_-]{8}\\.[a-z0-9]+)$",
      headers: { "Cache-Control": "public, max-age=31536000, immutable" },
      continue: true,
    },
  );

  for (const r of siteConfig.rewrites ?? []) {
    routes.push({ src: `^${r.source}$`, dest: r.destination });
  }

  routes.push({ handle: "filesystem" });

  // Clean URLs: serve `/foo.html` or `/foo/index.html` for extensionless paths, fallback to `/404.html`.
  routes.push(
    { src: "^/(.+)/$", dest: "/$1/index.html" },
    { src: "^/(.*)", status: 404, dest: "/404.html" },
  );

  writeFileSync(
    resolve(outputDir, "config.json"),
    JSON.stringify({ version: 3, routes }, null, 2) + "\n",
  );

  return siteDir;
}

/** Deploys `directory` (or the prebuilt marketing site when omitted) to VERCEL_PROJECT_ID. */
export async function deploy(production: boolean, sha: string, directory?: string) {
  const orgId = env("VERCEL_ORG_ID");
  const projectId = env("VERCEL_PROJECT_ID");
  const token = env("VERCEL_TOKEN");

  const prebuilt = !directory;
  if (prebuilt) preparePrebuiltSite(process.cwd(), orgId, projectId);
  const cwd = process.cwd();
  const args = [
    "deploy",
    ...(prebuilt ? ["--prebuilt"] : [directory!]),
    "--archive=tgz",
    "--yes",
    "--token",
    token,
  ];
  if (production) args.push("--prod", "--skip-domain");
  const vercel = Bun.spawn(["bunx", "vercel@65.9.0", ...args, "--meta", `githubSha=${sha}`], {
    cwd,
    stdout: "pipe",
    stderr: "inherit",
  });
  const [output, code] = await Promise.all([new Response(vercel.stdout).text(), vercel.exited]);
  console.log(output);
  if (code !== 0) throw new Error(`vercel deploy exited ${code}.`);
  return deploymentUrl(output);
}

export async function vercel<T>(method: string, path: string) {
  const url = `${VERCEL_API}${path}${path.includes("?") ? "&" : "?"}teamId=${env("VERCEL_ORG_ID")}`;
  const response = await fetch(url, {
    method,
    headers: { Authorization: `Bearer ${env("VERCEL_TOKEN")}` },
  });
  const body = await response.text();
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${body}`);
  return (body ? JSON.parse(body) : undefined) as T;
}

export async function promote(url: string, domain = DOMAIN) {
  const { id } = await vercel<{ id: string }>("GET", `/v13/deployments/${new URL(url).host}`);
  await vercel("POST", `/v10/projects/${env("VERCEL_PROJECT_ID")}/promote/${id}`);
  for (let attempt = 0; attempt < 30; attempt++) {
    const { deploymentId } = await vercel<{ deploymentId: string }>("GET", `/v4/aliases/${domain}`);
    if (deploymentId === id) return summary(`${domain} serves ${url}`);
    await Bun.sleep(10_000);
  }
  throw new Error(`${domain} still does not point at ${id}.`);
}

export async function upsertComment(api: GitHub, pr: number, marker: string, body: string) {
  const comments = await api.list<{ id: number; body?: string }>(
    `repos/{owner}/{repo}/issues/${pr}/comments?per_page=100`,
  );
  const existing = comments.find((comment) => comment.body?.includes(marker));
  const text = `${marker}\n${body}`;
  if (existing)
    await api.send("PATCH", `repos/{owner}/{repo}/issues/comments/${existing.id}`, { body: text });
  else await api.send("POST", `repos/{owner}/{repo}/issues/${pr}/comments`, { body: text });
}

if (import.meta.main) {
  const target = process.argv[2];
  if (target === "production") {
    await promote(await deploy(true, env("GITHUB_SHA")));
  } else if (target === "preview") {
    const sha = env("PR_HEAD_SHA");
    const url = await deploy(false, sha);
    const run = `${env("GITHUB_SERVER_URL")}/${env("GITHUB_REPOSITORY")}/actions/runs/${env("GITHUB_RUN_ID")}`;
    await summary(`### Marketing site preview\n\n${url}`);
    await upsertComment(
      gh,
      Number(env("PR_NUMBER")),
      PREVIEW_MARKER,
      `### Marketing site preview\n\n[Open preview](${url}) for commit \`${sha}\`.\n\n[Build details](${run})`,
    );
  } else {
    console.error("usage: bun tools/ci/site-deploy.ts preview|production");
    process.exit(64);
  }
}
