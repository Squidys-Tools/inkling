#!/usr/bin/env bun
// Embeds the corpus with one model in its own process, so load time and peak memory are that model's alone.
import { readFileSync, writeFileSync } from "node:fs";
import type { EmbeddingDoc } from "./corpus";
import { modelConfigs, openModel, type ModelConfig } from "./models";

export interface RunInput {
  docs: EmbeddingDoc[];
  queries: string[];
}

export interface RunOutput {
  config: ModelConfig;
  downloads: { file: string; bytes: number }[];
  coldTextMs: number;
  coldImageMs: number;
  documentMs: number[];
  imageMs: number[];
  queryMs: number[];
  corpusMs: number;
  peakRssBytes: number;
  text: Record<string, number[]>;
  image: Record<string, number[]>;
  queries: number[][];
}

function peakRssBytes() {
  try {
    const line = readFileSync("/proc/self/status", "utf8").match(/^VmHWM:\s+(\d+)\s+kB/m);
    if (line) return Number(line[1]) * 1024;
  } catch {}
  // maxRSS is kilobytes on every platform Node and Bun report it for.
  return process.resourceUsage().maxRSS * 1024;
}

async function timed<T>(work: () => Promise<T>) {
  const startedAt = performance.now();
  const value = await work();
  return { value, ms: performance.now() - startedAt };
}

async function main() {
  const [config, inputPath, outputPath, mode] = process.argv.slice(2);
  if (!modelConfigs.includes(config as ModelConfig) || !inputPath || !outputPath)
    throw new Error(
      `usage: run-model.ts <${modelConfigs.join("|")}> <input.json> <output.json> [prepare]`,
    );
  const input = JSON.parse(readFileSync(inputPath, "utf8")) as RunInput;
  const textDocs = input.docs.filter((doc) => doc.text && doc.body);
  const imageDocs = input.docs.filter((doc) => doc.image);
  const startedAt = performance.now();
  const model = await openModel(config as ModelConfig);

  // A prepare run only fills the model cache, so the measured run times loading, not downloading.
  if (mode === "prepare") {
    await model.embedDocument({ text: "warm up", body: "warm up" });
    await model.embedImage(imageDocs[0].image!);
    writeFileSync(outputPath, JSON.stringify({ downloads: await model.downloads() }));
    return;
  }

  const output: RunOutput = {
    config: config as ModelConfig,
    downloads: [],
    coldTextMs: 0,
    coldImageMs: 0,
    documentMs: [],
    imageMs: [],
    queryMs: [],
    corpusMs: 0,
    peakRssBytes: 0,
    text: {},
    image: {},
    queries: [],
  };
  for (const [index, doc] of textDocs.entries()) {
    const { value, ms } = await timed(() =>
      model.embedDocument({ title: doc.title, text: doc.text!, body: doc.body! }),
    );
    if (index === 0) output.coldTextMs = performance.now() - startedAt;
    else output.documentMs.push(ms);
    output.text[doc.id] = Array.from(value);
  }
  for (const [index, doc] of imageDocs.entries()) {
    const { value, ms } = await timed(() => model.embedImage(doc.image!));
    if (index === 0) output.coldImageMs = ms;
    else output.imageMs.push(ms);
    output.image[doc.id] = Array.from(value);
  }
  output.corpusMs = performance.now() - startedAt;
  for (const query of input.queries) {
    const { value, ms } = await timed(() => model.embedQuery(query));
    output.queryMs.push(ms);
    output.queries.push(Array.from(value));
  }
  output.peakRssBytes = peakRssBytes();
  output.downloads = await model.downloads();
  writeFileSync(outputPath, JSON.stringify(output));
  // The Nomic text lanes hold worker threads open; the measurement is done.
  process.exit(0);
}

await main();
