import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { EmbeddingsReport } from "./index";
import type { RetrievalScores } from "./score";

// Both benches share the two tracked result files; each rewrites only its own part.
const start = "<!-- embeddings:start -->";
const end = "<!-- embeddings:end -->";

const mb = (bytes: number) => `${Math.round(bytes / 1e6)} MB`;
const ms = (value: number) => `${Math.round(value).toLocaleString("en-US")} ms`;
const f3 = (value: number) => value.toFixed(3);
const pct = (value: number) => `${Math.round(value * 100)}%`;

function retrievalTable(
  report: EmbeddingsReport,
  pick: (scores: EmbeddingsReport["results"][number]["scores"]) => RetrievalScores,
  floor = true,
) {
  const rows = report.results.map((result) => {
    const scores = pick(result.scores);
    const cells = [scores.recallAt1, scores.recallAt5, scores.mrr, scores.ndcgAt10].map(f3);
    if (floor) cells.push(pct(scores.relevantAboveFloor), pct(scores.irrelevantAboveFloor));
    return `| ${result.config} | ${cells.join(" | ")} |`;
  });
  const floorHeads = floor
    ? ` Relevant ≥ ${report.appSemanticFloor} | Irrelevant ≥ ${report.appSemanticFloor} |`
    : "";
  return [
    `| Model | Recall@1 | Recall@5 | MRR | nDCG@10 |${floorHeads}`,
    `| --- | --- | --- | --- | --- |${floor ? " --- | --- |" : ""}`,
    ...rows,
  ].join("\n");
}

function embeddingsMarkdown(report: EmbeddingsReport) {
  const { machine, corpus } = report;
  const cost = report.results.map(
    (result) =>
      `| ${result.config} | ${mb(result.downloadBytes)} | ${ms(result.coldTextMs)} | ${ms(result.coldImageMs)} | ${ms(result.documentMedianMs)} | ${ms(result.imageMedianMs)} | ${ms(result.queryMedianMs)} | ${ms(result.corpusMs)} | ${mb(result.peakRssBytes)} |`,
  );
  const mustNot = report.results.map(
    (result) => `${result.config} ${pct(result.scores.mustNotTop3)}`,
  );
  return [
    start,
    "## Embeddings",
    `Generated: ${report.generatedAt}`,
    `Machine: ${machine.platform} ${machine.arch}, ${machine.cpu}, ${machine.cores} cores, ${machine.memoryGb} GB RAM, Bun ${machine.bun}, CPU only`,
    "",
    `Semantic-only retrieval over ${corpus.textItems} text and ${corpus.imageItems} image items from the manifest: no FTS, no lexical boost. Text is what the embedding job embeds (title and body; expected OCR text for images and scanned PDFs). An item with text and image vectors scores its better one, as search does. The floor columns give the share of query-item scores at or above search's semantic floor.`,
    "",
    `### Term queries (${corpus.queries.term}): each search term; relevant = every item listing it`,
    retrievalTable(report, (scores) => scores.term),
    "",
    `### Item queries (${corpus.queries.item}): an item's search terms together; relevant = it and its similarity group`,
    retrievalTable(report, (scores) => scores.item),
    "",
    `### Text to image (${corpus.queries["text-to-image"]}): photo search terms against image vectors only`,
    retrievalTable(report, (scores) => scores.textToImage),
    "",
    "### Image to image: each similarity-group photo against the other image vectors (similar-item search has no floor)",
    retrievalTable(report, (scores) => scores.imageToImage, false),
    "",
    `Must-not terms (${corpus.queries["must-not"]} pairs) where the item still ranks top 3 (lower is better): ${mustNot.join(", ")}.`,
    "",
    "### Cost",
    "| Model | Download | Cold start to first text vector | First image | Text per item (median) | Image per item (median) | Query (median) | Whole corpus | Peak RSS |",
    "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ...cost,
    "",
    "Cold start runs in a fresh process after a prepare run has cached the files, so it times loading, not downloading, with the files likely in the OS page cache.",
    end,
  ].join("\n");
}

/** Replaces the embeddings part of summary.md and results-latest.json, keeping the rest. */
export function writeEmbeddingsSection(resultsDir: string, report: EmbeddingsReport) {
  mkdirSync(resultsDir, { recursive: true });
  const jsonPath = join(resultsDir, "results-latest.json");
  const json = existsSync(jsonPath) ? JSON.parse(readFileSync(jsonPath, "utf8")) : {};
  writeFileSync(jsonPath, JSON.stringify({ ...json, embeddings: report }, null, 2));
  const summaryPath = join(resultsDir, "summary.md");
  const summary = existsSync(summaryPath) ? readFileSync(summaryPath, "utf8") : "";
  writeFileSync(summaryPath, withSection(summary, embeddingsMarkdown(report)));
}

export function withSection(summary: string, section: string) {
  const from = summary.indexOf(start);
  const to = summary.indexOf(end);
  if (from >= 0 && to > from)
    return summary.slice(0, from) + section + summary.slice(to + end.length);
  return `${summary.trimEnd()}\n\n${section}\n`;
}

/** The embeddings part of an existing summary.md, for the quality bench to carry over. */
export function existingSection(summary: string) {
  const from = summary.indexOf(start);
  const to = summary.indexOf(end);
  return from >= 0 && to > from ? summary.slice(from, to + end.length) : null;
}
