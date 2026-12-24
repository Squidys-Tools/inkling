// Stands in for `../http.ts` in the page reader: the service downloads, with the same limits and
// the same checks of every hop, and answers before the call returns.

import type * as http from "../http.ts";
import { UrlIngestionError } from "../errors.ts";

declare const download: (request: string) => string;

type Page = { fetchedUrl: string; contentType: string; html: string | null };
type Limits = {
  timeoutMs: number;
  maxBytes: number;
  userAgent?: string;
  allowedHosts?: ReadonlySet<string>;
};
type Answer = { page: Page } | { error: string; permanent: boolean };

function ask(kind: "page" | "json", url: string, limits: Limits) {
  const { timeoutMs, maxBytes, userAgent, allowedHosts } = limits;
  const request = {
    kind,
    url,
    timeoutMs,
    maxBytes,
    userAgent,
    hosts: allowedHosts && [...allowedHosts],
  };
  const answer = JSON.parse(download(JSON.stringify(request))) as Answer;
  if ("page" in answer) return answer.page;
  // Its code only says whether another try could end differently.
  throw new UrlIngestionError(answer.permanent ? "invalid-url" : "network-error", answer.error, {
    url,
  });
}

export const downloadPage = (url: string, limits: Limits) => () => ask("page", url, limits);

export const fetchJson = (url: string, limits: Limits) => () => {
  try {
    return JSON.parse(ask("json", url, limits).html ?? "null") as unknown;
  } catch {
    return null;
  }
};

export const runHttp = async <A>(run: () => A) => run();

// Fails to compile once the reader could call something only `../http.ts` has.
type Missing = Exclude<
  keyof typeof http,
  "downloadPage" | "fetchJson" | "runHttp" | "downloadImage"
>;
const nothingIsMissing: [Missing] extends [never] ? true : Missing = true;
void nothingIsMissing;
