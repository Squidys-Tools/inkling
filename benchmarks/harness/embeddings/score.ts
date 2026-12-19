import type { EmbeddingDoc } from "./corpus";
import type { RunOutput } from "./run-model";

// search.ts's semanticMatchFloor: semantic-only hits below it never reach results.
export const appSemanticFloor = 0.55;

export interface Query {
  set: "term" | "item" | "text-to-image" | "must-not";
  text: string;
  relevant: string[];
}

export interface RetrievalScores {
  queries: number;
  recallAt1: number;
  recallAt5: number;
  mrr: number;
  ndcgAt10: number;
  relevantAboveFloor: number;
  irrelevantAboveFloor: number;
}

const normalize = (term: string) => term.trim().toLowerCase();
const sameGroup = (doc: EmbeddingDoc, other: EmbeddingDoc) =>
  doc.group !== undefined && doc.group !== "distractors" && doc.group === other.group;

/** Queries built from the manifest: every search term, every item's terms together, and photo descriptions. */
export function buildQueries(docs: EmbeddingDoc[]): Query[] {
  const byTerm = new Map<string, Set<string>>();
  for (const doc of docs)
    for (const term of doc.terms) {
      const ids = byTerm.get(normalize(term)) ?? new Set<string>();
      byTerm.set(normalize(term), ids.add(doc.id));
    }
  const queries: Query[] = [...byTerm].map(([text, ids]) => ({
    set: "term",
    text,
    relevant: [...ids],
  }));
  const related = (doc: EmbeddingDoc) =>
    docs.filter((other) => other === doc || sameGroup(doc, other)).map((other) => other.id);
  for (const doc of docs) {
    if (!doc.terms.length) continue;
    queries.push({ set: "item", text: doc.terms.join(" "), relevant: related(doc) });
    // Photos with no text: the only way to find them is what they show.
    if (doc.image && !doc.text)
      queries.push({ set: "text-to-image", text: doc.terms.join(" "), relevant: related(doc) });
    for (const term of doc.mustNot)
      queries.push({ set: "must-not", text: term, relevant: [doc.id] });
  }
  return queries;
}

const dot = (left: ArrayLike<number>, right: ArrayLike<number>) => {
  let score = 0;
  for (let index = 0; index < left.length; index += 1) score += left[index] * right[index];
  return score;
};

/** Item ids by score, best first. An item with text and image vectors scores its best one, as search does. */
function rank(query: ArrayLike<number>, pools: Record<string, number[]>[]) {
  const best = new Map<string, number>();
  for (const pool of pools)
    for (const [id, vector] of Object.entries(pool)) {
      const score = dot(query, vector);
      if (score > (best.get(id) ?? -Infinity)) best.set(id, score);
    }
  return [...best].sort((left, right) => right[1] - left[1]);
}

function score(ranked: [string, number][], relevant: Set<string>) {
  const position = ranked.findIndex(([id]) => relevant.has(id));
  const inTop = (k: number) => ranked.slice(0, k).filter(([id]) => relevant.has(id)).length;
  let dcg = 0;
  let ideal = 0;
  ranked.slice(0, 10).forEach(([id], index) => {
    if (relevant.has(id)) dcg += 1 / Math.log2(index + 2);
  });
  for (let index = 0; index < Math.min(10, relevant.size); index += 1)
    ideal += 1 / Math.log2(index + 2);
  return {
    recallAt1: inTop(1) / Math.min(1, relevant.size),
    recallAt5: inTop(5) / Math.min(5, relevant.size),
    mrr: position < 0 ? 0 : 1 / (position + 1),
    ndcgAt10: ideal ? dcg / ideal : 0,
  };
}

const mean = (values: number[]) =>
  values.length ? values.reduce((sum, value) => sum + value, 0) / values.length : 0;

function summarize(rows: { ranked: [string, number][]; relevant: Set<string> }[]): RetrievalScores {
  const scored = rows.map(({ ranked, relevant }) => score(ranked, relevant));
  const above = (keep: (id: string, relevant: Set<string>) => boolean) => {
    const scores = rows.flatMap(({ ranked, relevant }) =>
      ranked.filter(([id]) => keep(id, relevant)).map(([, value]) => value),
    );
    return mean(scores.map((value) => (value >= appSemanticFloor ? 1 : 0)));
  };
  return {
    queries: rows.length,
    recallAt1: mean(scored.map((row) => row.recallAt1)),
    recallAt5: mean(scored.map((row) => row.recallAt5)),
    mrr: mean(scored.map((row) => row.mrr)),
    ndcgAt10: mean(scored.map((row) => row.ndcgAt10)),
    relevantAboveFloor: above((id, relevant) => relevant.has(id)),
    irrelevantAboveFloor: above((id, relevant) => !relevant.has(id)),
  };
}

export function scoreRun(run: RunOutput, docs: EmbeddingDoc[], queries: Query[]) {
  const rowsFor = (set: Query["set"], pools: Record<string, number[]>[]) =>
    queries.flatMap((query, index) =>
      query.set === set
        ? [{ ranked: rank(run.queries[index], pools), relevant: new Set(query.relevant) }]
        : [],
    );
  const mixed = [run.text, run.image];
  const mustNot = rowsFor("must-not", mixed);
  const grouped = docs.filter((doc) => doc.image && doc.group && doc.group !== "distractors");
  const imageToImage = grouped.map((doc) => {
    const others = Object.fromEntries(Object.entries(run.image).filter(([id]) => id !== doc.id));
    return {
      ranked: rank(run.image[doc.id], [others]),
      relevant: new Set(
        docs.filter((other) => other !== doc && sameGroup(doc, other)).map((other) => other.id),
      ),
    };
  });
  return {
    term: summarize(rowsFor("term", mixed)),
    item: summarize(rowsFor("item", mixed)),
    textToImage: summarize(rowsFor("text-to-image", [run.image])),
    imageToImage: summarize(imageToImage),
    // Share of (item, must-not term) pairs where the item still ranks in the top 3 for that term.
    mustNotTop3: mean(
      mustNot.map(({ ranked, relevant }) =>
        ranked.slice(0, 3).some(([id]) => relevant.has(id)) ? 1 : 0,
      ),
    ),
    mustNotQueries: mustNot.length,
  };
}

export type RunScores = ReturnType<typeof scoreRun>;
