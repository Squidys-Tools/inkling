import type { Plugin } from "vite";

const DEMO_PREFIX = "/demo/";
const DEMO_INDEX = "/demo/index.html";
const QUESTION_CODE = 63;
const HASH_CODE = 35;

/**
 * Rewrites `/demo/` requests to `/demo/index.html` while preserving any query
 * string or fragment suffix untouched.
 */
export function rewriteDemoUrl(url: string | undefined): string | undefined {
  if (!url || !url.startsWith(DEMO_PREFIX)) return url;
  if (url.length === DEMO_PREFIX.length) return DEMO_INDEX;
  const next = url.charCodeAt(DEMO_PREFIX.length);
  if (next === QUESTION_CODE || next === HASH_CODE) {
    return `${DEMO_INDEX}${url.slice(DEMO_PREFIX.length)}`;
  }
  return url;
}

/**
 * Serves `/demo/` from the dev server as production does. Vite's public folder
 * only matches exact files, so without this the request reaches the site's
 * router, which redirects it to `/demo` and answers 404.
 */
export function demoIndex(): Plugin {
  return {
    name: "inkling-demo-index",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        req.url = rewriteDemoUrl(req.url);
        next();
      });
    },
  };
}
