import type { Plugin } from "vite";

/**
 * Rewrites `/demo/` requests to `/demo/index.html` while preserving any query
 * string or fragment suffix untouched.
 */
export function rewriteDemoUrl(url: string | undefined): string | undefined {
  if (!url) return url;
  const queryIndex = url.indexOf("?");
  const hashIndex = url.indexOf("#");
  const splitAt =
    queryIndex === -1
      ? hashIndex
      : hashIndex === -1
        ? queryIndex
        : Math.min(queryIndex, hashIndex);
  const pathname = splitAt === -1 ? url : url.slice(0, splitAt);
  if (pathname !== "/demo/") return url;
  const suffix = splitAt === -1 ? "" : url.slice(splitAt);
  return `/demo/index.html${suffix}`;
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
