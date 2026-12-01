import { describe, expect, it } from 'vitest';
import { readInputCorpus } from './input-corpus.fixtures';

const corpus = readInputCorpus();

describe('Soup input JSON corpus', () => {
  it('covers both sides of the depth-62 rebalance and both input shapes', () => {
    const sizes = new Set(
      corpus.entries.flatMap((entry) => {
        const match = entry.name?.match(/ x(\d+)$/);
        return match ? [Number(match[1])] : [];
      })
    );
    expect([...sizes].sort((a, b) => a - b)).toEqual([
      0, 1, 2, 29, 30, 31, 32, 61, 62, 63, 64, 500,
    ]);

    for (const source of ['query', 'facets'] as const) {
      const kinds = new Set(
        corpus.entries
          .filter((entry) => entry.source === source)
          .map((entry) => entry.kind)
      );
      expect(kinds).toEqual(new Set(['flat', 'grouped']));
    }
  });

  it('holds every entry whole or by length and hash', () => {
    expect(corpus.entries.length).toBeGreaterThan(300);
    for (const entry of corpus.entries)
      expect(
        entry.json !== undefined ||
          (entry.bytes !== undefined && entry.sha256 !== undefined)
      ).toBe(true);
  });
});
