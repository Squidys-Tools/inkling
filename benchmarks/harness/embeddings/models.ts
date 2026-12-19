import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import nomicManifest from "../../../packages/jobs/src/model-manifest.json" with { type: "json" };
import { benchmarksRoot } from "../manifest";

type Vector = Float32Array;

const sizeOf = async (path: string) => ({ bytes: (await stat(path)).size });

/** One embedding model under test, used the way the app would use it. */
export interface EmbeddingModel {
  embedDocument(doc: { title?: string; text: string; body: string }): Promise<Vector>;
  embedQuery(query: string): Promise<Vector>;
  embedImage(path: string): Promise<Vector>;
  /** Files a first run downloads: name and bytes. */
  downloads(): Promise<{ file: string; bytes: number }[]>;
}

const artifacts = join(benchmarksRoot, "..", ".artifacts");
// Shares tools/models/prepare.ts's cache, so a machine that built the app downloads nothing.
const nomicCache = join(artifacts, "electron-model-cache", "models");
const benchModelCache = join(artifacts, "bench-models");

const gemmaModelId = "onnx-community/embeddinggemma-2-ONNX";
// Community ONNX conversion of google/embeddinggemma-2, pinned to the revision benchmarked.
const gemmaRevision = "daa72c51243991dfcaf9f9137d2c573d8f7790c0";
// Same cap as the Nomic window, where Electron's ONNX attention buffer stays under 1 GiB.
const gemmaMaxTokens = 2048;

// The vision budget is the processor's max_soft_tokens: 280 by default, down to 70.
const gemmaConfigs = {
  "embeddinggemma-2-q8": { dtype: "q8", visionTokens: 280 },
  "embeddinggemma-2-q4": { dtype: "q4", visionTokens: 280 },
  "embeddinggemma-2-q4-vision70": { dtype: "q4", visionTokens: 70 },
} as const;
export const modelConfigs = ["nomic-v1.5-int8", ...Object.keys(gemmaConfigs)] as ModelConfig[];
export type ModelConfig = "nomic-v1.5-int8" | keyof typeof gemmaConfigs;

async function nomicModel(): Promise<EmbeddingModel> {
  // Imported only here: transformers.js loads its own onnxruntime-node, and two in one process collide.
  const { createEmbeddingEngine } = await import("../../../packages/jobs/src/embeddings.ts");
  const engine = createEmbeddingEngine(nomicCache);
  return {
    embedDocument: async ({ text }) => (await engine.embedText(text)).vector,
    embedQuery: async (query) => (await engine.embedQuery(query)).vector,
    embedImage: async (path) => (await engine.embedImage(await readFile(path))).vector,
    downloads: () => {
      const { text, image } = nomicManifest;
      const assets = [
        { name: text.name, path: text.model.path },
        { name: text.name, path: text.tokenizer.path },
        { name: image.name, path: image.model.path },
      ];
      return Promise.all(
        assets.map(async ({ name, path }) => ({
          file: `${name}/${path}`,
          ...(await sizeOf(join(nomicCache, name, path))),
        })),
      );
    },
  };
}

async function gemmaModel({
  dtype,
  visionTokens,
}: (typeof gemmaConfigs)[keyof typeof gemmaConfigs]): Promise<EmbeddingModel> {
  const { AutoConfig, AutoModel, AutoProcessor, RawImage, env } =
    await import("@huggingface/transformers");
  env.cacheDir = benchModelCache;
  const options = { revision: gemmaRevision };
  const config = await AutoConfig.from_pretrained(gemmaModelId, options);
  // inkling has no audio, so its 340 MB (q8) encoder is never downloaded or loaded.
  Object.assign(config, { audio_config: null });
  const processor = await AutoProcessor.from_pretrained(gemmaModelId, options);
  Object.assign(processor.image_processor!, { max_soft_tokens: visionTokens });
  let modelPromise: ReturnType<typeof AutoModel.from_pretrained> | undefined;
  const model = () =>
    (modelPromise ??= AutoModel.from_pretrained(gemmaModelId, {
      ...options,
      config,
      device: "cpu",
      dtype: { model: dtype, vision_encoder: dtype },
    }));
  const run = async (inputs: Record<string, unknown>) => {
    const output = await (await model())(inputs);
    const embedding = output.sentence_embedding;
    if (embedding.dims.at(-1) !== 768)
      throw new Error(
        `EmbeddingGemma 2 output has unexpected shape ${JSON.stringify(embedding.dims)}`,
      );
    return Float32Array.from(embedding.data as Float32Array);
  };
  const text = (value: string) =>
    run(processor.tokenizer!([value], { truncation: true, max_length: gemmaMaxTokens }));
  // transformers.js names the 8-bit files "quantized".
  const suffix = dtype === "q8" ? "quantized" : "q4";
  return {
    embedDocument: ({ title, body }) => text(`title: ${title ?? "none"} | text: ${body}`),
    embedQuery: (query) => text(`task: search result | query: ${query}`),
    embedImage: async (path) => run(await processor(null, await RawImage.read(path))),
    downloads: async () => {
      const files = [
        "config.json",
        "processor_config.json",
        "tokenizer.json",
        "tokenizer_config.json",
        `onnx/model_${suffix}.onnx`,
        `onnx/model_${suffix}.onnx_data`,
        `onnx/vision_encoder_${suffix}.onnx`,
        `onnx/vision_encoder_${suffix}.onnx_data`,
      ];
      return Promise.all(
        files.map(async (file) => ({
          file,
          ...(await sizeOf(join(benchModelCache, gemmaModelId, gemmaRevision, file))),
        })),
      );
    },
  };
}

export function openModel(config: ModelConfig) {
  return config === "nomic-v1.5-int8" ? nomicModel() : gemmaModel(gemmaConfigs[config]);
}
