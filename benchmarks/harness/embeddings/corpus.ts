import { readFileSync } from "node:fs";
import { embeddingText } from "../../../packages/library/src/jobs/embedding-jobs.ts";
import { extractPdfTextByPages } from "../../../packages/jobs/src/pdf.ts";
import { extractFixture } from "../extract";
import { corpusPath, loadManifest, type ManifestItem } from "../manifest";
import { startCorpusServer } from "../server";

/** One library item as the embedding jobs see it: the text the app embeds, and the image file for photos. */
export interface EmbeddingDoc {
  id: string;
  type: string;
  group?: string;
  terms: string[];
  mustNot: string[];
  title?: string;
  /** What the app embeds for the item's text vector: title, body or OCR text. */
  text?: string;
  /** Body without the title, for models that take the title as its own field. */
  body?: string;
  image?: string;
}

const extractionTypes = new Set(["article", "recipe", "video"]);
const imageTypes = new Set(["image", "screenshot"]);

const asItem = (title: string, body: string) =>
  embeddingText({ title, description: null, body, bodyFormat: "md", ocrText: "", metadata: {} });

const textOf = (title: string | undefined, body: string) => {
  const text = asItem(title ?? "", body);
  if (!text) return {};
  return { title: title?.trim() || undefined, text, body: asItem("", body) ?? text };
};

async function docText(item: ManifestItem, baseUrl: string) {
  const path = corpusPath(item.path);
  const ocrFile = item.expected?.ocr_text_file;
  // Expected OCR stands in for engine output, so OCR errors do not count against an embedding model.
  const ocr = ocrFile ? readFileSync(corpusPath(ocrFile), "utf8") : "";
  if (extractionTypes.has(item.type)) {
    const outcome = await extractFixture(baseUrl, item.path);
    return outcome.ok ? textOf(outcome.title, outcome.text ?? "") : {};
  }
  if (item.type === "note" || item.type === "quote")
    return textOf(undefined, readFileSync(path, "utf8"));
  if (item.type === "pdf") {
    const { text } = await extractPdfTextByPages(readFileSync(path));
    return textOf(undefined, [text, ocr].filter(Boolean).join("\n\n"));
  }
  if (imageTypes.has(item.type) && ocr) return textOf(undefined, ocr);
  return {};
}

export async function loadEmbeddingDocs(): Promise<EmbeddingDoc[]> {
  const manifest = loadManifest();
  const server = startCorpusServer(corpusPath("."));
  try {
    const docs: EmbeddingDoc[] = [];
    for (const item of manifest.items) {
      docs.push({
        id: item.id,
        type: item.type,
        group: item.similarity_group,
        terms: item.expected?.search_terms ?? [],
        mustNot: item.expected?.must_not_match ?? [],
        ...(await docText(item, server.baseUrl)),
        image: imageTypes.has(item.type) ? corpusPath(item.path) : undefined,
      });
    }
    return docs;
  } finally {
    server.stop();
  }
}
