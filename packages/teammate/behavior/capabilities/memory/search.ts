/**
 * Keyword search over the index: BM25 with the title and tags weighing more
 * than the body. The ranker is a seam (`Ranker`): an embedding ranker can be
 * handed to the capability later without touching the store or the tools.
 */
export type Terms = Readonly<Record<string, number>>;

/** What a ranker sees of one entry: its terms (weighted counts) and their total. */
export type Candidate = {
  readonly key: string;
  readonly terms: Terms;
  readonly length: number;
};

export type Ranked = { readonly key: string; readonly score: number };

export type Ranker = (
  query: string,
  candidates: readonly Candidate[]
) => readonly Ranked[];

const weights = { title: 3, tags: 2, body: 1 } as const;
const k1 = 1.2;
const b = 0.75;

/** Lowercase words of two letters or more, with a plural `s` dropped. */
export const tokens = (text: string): readonly string[] =>
  (text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [])
    .filter((word) => word.length >= 2)
    .map((word) =>
      word.length > 3 && word.endsWith('s') ? word.slice(0, -1) : word
    );

export const termsOf = (parts: {
  readonly title: string;
  readonly tags: readonly string[];
  readonly body: string;
}): { readonly terms: Terms; readonly length: number } => {
  const terms: Record<string, number> = {};
  let length = 0;
  const add = (text: string, weight: number) => {
    for (const word of tokens(text)) {
      terms[word] = (terms[word] ?? 0) + weight;
      length += weight;
    }
  };
  add(parts.title, weights.title);
  add(parts.tags.join(' '), weights.tags);
  add(parts.body, weights.body);
  return { terms, length };
};

export const keywordRanker: Ranker = (query, candidates) => {
  const wanted = [...new Set(tokens(query))];
  if (wanted.length === 0 || candidates.length === 0) return [];
  const average =
    candidates.reduce((sum, { length }) => sum + length, 0) / candidates.length;
  const idf = new Map(
    wanted.map((word) => {
      const containing = candidates.filter(({ terms }) => word in terms).length;
      return [
        word,
        Math.log(
          1 + (candidates.length - containing + 0.5) / (containing + 0.5)
        ),
      ] as const;
    })
  );
  return candidates
    .map(({ key, terms, length }) => ({
      key,
      score: wanted.reduce((sum, word) => {
        const count = terms[word] ?? 0;
        if (count === 0) return sum;
        const norm = count + k1 * (1 - b + (b * length) / (average || 1));
        return sum + (idf.get(word) ?? 0) * ((count * (k1 + 1)) / norm);
      }, 0),
    }))
    .filter(({ score }) => score > 0)
    .sort((a, c) => c.score - a.score || a.key.localeCompare(c.key));
};

const snippetLength = 160;

/** A line of the body that has a query word, or its start. */
export const snippet = (body: string, query: string): string => {
  const wanted = new Set(tokens(query));
  const lines = body
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '');
  const line =
    lines.find((text) => tokens(text).some((word) => wanted.has(word))) ??
    lines[0] ??
    '';
  return line.length > snippetLength
    ? `${line.slice(0, snippetLength - 1)}…`
    : line;
};
