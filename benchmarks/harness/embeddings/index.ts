#!/usr/bin/env bun
// `bun run bench embeddings [config...]`: semantic retrieval quality, size, load time, latency
// and memory for the app's Nomic pair and the candidates in models.ts.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cpus, tmpdir, totalmem } from "node:os";
import { join } from "node:path";
import { benchmarksRoot } from "../manifest";
import { loadEmbeddingDocs } from "./corpus";
import { modelConfigs, type ModelConfig } from "./models";
import type { RunInput, RunOutput } from "./run-model";
import { appSemanticFloor, buildQueries, scoreRun, type RunScores } from "./score";
import { writeEmbeddingsSection } from "./report";

const median = (values: number[]) => {
  if (!values.length) return 0;
  const sorted = [...values].sort((left, right) => left - right);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};

function runModel(config: ModelConfig, inputPath: string, outputPath: string, mode?: string) {
  const script = join(import.meta.dir, "run-model.ts");
  const result = Bun.spawnSync(
    ["bun", script, config, inputPath, outputPath, ...(mode ? [mode] : [])],
    {
      stdio: ["inherit", "inherit", "inherit"],
    },
  );
  if (result.exitCode !== 0)
    throw new Error(`${config} ${mode ?? "run"} exited with ${result.exitCode}`);
  return JSON.parse(readFileSync(outputPath, "utf8"));
}

// Node reports no model name for Arm cores on Linux.
function cpuModelFromLscpu() {
  if (process.platform !== "linux") return "unknown";
  const output = Bun.spawnSync(["lscpu"]).stdout.toString();
  return output.match(/^Model name:\s+(.+)$/m)?.[1]?.trim() ?? "unknown";
}

interface ModelResult {
  config: ModelConfig;
  downloadBytes: number;
  downloads: RunOutput["downloads"];
  coldTextMs: number;
  coldImageMs: number;
  coldQueryMs: number;
  documentMedianMs: number;
  imageMedianMs: number;
  queryMedianMs: number;
  corpusMs: number;
  peakRssBytes: number;
  scores: RunScores;
}

async function main() {
  const requested = process.argv.slice(2);
  const configs = requested.length ? (requested as ModelConfig[]) : [...modelConfigs];
  const unknown = configs.filter((config) => !modelConfigs.includes(config));
  if (unknown.length)
    throw new Error(`Unknown model ${unknown.join(", ")}; expected ${modelConfigs.join(", ")}`);

  const docs = await loadEmbeddingDocs();
  const queries = buildQueries(docs);
  const scratch = mkdtempSync(join(tmpdir(), "inkling-embeddings-"));
  const inputPath = join(scratch, "input.json");
  writeFileSync(
    inputPath,
    JSON.stringify({ docs, queries: queries.map((query) => query.text) } satisfies RunInput),
  );
  console.log(
    `${docs.filter((doc) => doc.text).length} text and ${docs.filter((doc) => doc.image).length} image items, ${queries.length} queries`,
  );

  const results: ModelResult[] = [];
  try {
    for (const config of configs) {
      console.log(`\n${config}: preparing model files`);
      runModel(config, inputPath, join(scratch, `${config}-prepare.json`), "prepare");
      console.log(`${config}: embedding corpus`);
      const run = runModel(config, inputPath, join(scratch, `${config}.json`)) as RunOutput;
      const scores = scoreRun(run, docs, queries);
      results.push({
        config,
        downloadBytes: run.downloads.reduce((sum, file) => sum + file.bytes, 0),
        downloads: run.downloads,
        coldTextMs: run.coldTextMs,
        coldImageMs: run.coldImageMs,
        coldQueryMs: run.queryMs[0] ?? 0,
        documentMedianMs: median(run.documentMs),
        imageMedianMs: median(run.imageMs),
        queryMedianMs: median(run.queryMs.slice(1)),
        corpusMs: run.corpusMs,
        peakRssBytes: run.peakRssBytes,
        scores,
      });
      console.log(
        `${config}: term MRR ${scores.term.mrr.toFixed(3)}, item MRR ${scores.item.mrr.toFixed(3)}, text-to-image MRR ${scores.textToImage.mrr.toFixed(3)}, image-to-image MRR ${scores.imageToImage.mrr.toFixed(3)}`,
      );
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }

  const model = cpus()[0]?.model;
  const cpu = model && model !== "unknown" ? model : cpuModelFromLscpu();
  const report = {
    generatedAt: new Date().toISOString(),
    machine: {
      platform: process.platform,
      arch: process.arch,
      cpu,
      cores: cpus().length,
      memoryGb: Math.round(totalmem() / 1024 ** 3),
      bun: Bun.version,
    },
    appSemanticFloor,
    corpus: {
      textItems: docs.filter((doc) => doc.text).length,
      imageItems: docs.filter((doc) => doc.image).length,
      queries: Object.fromEntries(
        ["term", "item", "text-to-image", "must-not"].map((set) => [
          set,
          queries.filter((query) => query.set === set).length,
        ]),
      ),
    },
    results,
  };
  writeEmbeddingsSection(join(benchmarksRoot, "results"), report);
  console.log("\nResults written to benchmarks/results/ (embeddings section)");
}

export type EmbeddingsReport = {
  generatedAt: string;
  machine: {
    platform: string;
    arch: string;
    cpu: string;
    cores: number;
    memoryGb: number;
    bun: string;
  };
  appSemanticFloor: number;
  corpus: { textItems: number; imageItems: number; queries: Record<string, number> };
  results: ModelResult[];
};

if (import.meta.main) await main();
