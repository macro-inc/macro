import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import {
  compileToAst,
  defineQueryFilters,
  queryStateFrom,
} from '@app/features/next-soup/filters/filter-store';
import type { Query } from '@app/features/next-soup/filters/filter-store/types';
import {
  compileClause,
  compileFacets,
  confine,
  type Facet,
  type FacetClause,
  mergeAst,
} from '@app/features/soup/filters';
import { describe, expect, it } from 'vitest';
import type { GroupByField } from '../grouped/types';
import type { SoupAstBody, SoupParams } from '../items';
import { makeGraphqlGroupedSoupInput, makeGraphqlSoupInput } from './ast';

/**
 * The exact JSON of the Soup inputs the client sends today. Live lists key
 * their freshness and the persisted normalized cache on these variables, so a
 * compiler that builds GraphQL input directly must reproduce them byte for
 * byte, key order and OR-tree shape included.
 *
 * Entries come from three sources:
 * - `ast.test.ts`: every input that test translates.
 * - `query`: filter-store `Query` states, compiled with `compileToAst`: id
 *   lists of 0 to 64 and 500 values (around the depth-62 rebalance), then a
 *   seeded fast-check sample over every field.
 * - `facets`: facet clauses through `compileClause` (with and without
 *   `confine`), and facet selections through `compileFacets` and `mergeAst`,
 *   also seeded.
 *
 * Each entry stores its JSON, or its length and SHA-256 when longer than
 * 2 KiB. States a translation rejects are left out.
 */
type CorpusEntry = {
  source: 'ast.test.ts' | 'query' | 'facets';
  name?: string;
  kind: 'flat' | 'grouped';
  args?: {
    params: SoupParams;
    body: SoupAstBody;
    cursor?: string | null;
    groupBy?: GroupByField;
  };
  query?: Query;
  define?: Parameters<typeof defineQueryFilters>[1] | null;
  facet?: FacetCase;
  params?: SoupParams;
  groupBy?: GroupByField;
  json?: string;
  bytes?: number;
  sha256?: string;
};

type FacetCase =
  | { clause: FacetClause; confine: boolean }
  | {
      facets: {
        mode: 'and' | 'or';
        restrict: boolean;
        options: FacetClause[];
        pick: number[];
      }[];
      merge?: FacetClause;
    };

const corpus: { seed: number; runs: number; entries: CorpusEntry[] } =
  JSON.parse(
    readFileSync(
      createRequire(import.meta.url).resolve('./input-corpus.fixtures.json'),
      { encoding: 'utf8' }
    )
  );

function facetBody(facetCase: FacetCase): SoupAstBody {
  if ('clause' in facetCase) {
    return compileClause(
      facetCase.confine ? confine(facetCase.clause) : facetCase.clause
    );
  }

  const facets: Facet[] = facetCase.facets.map((facet, index) => ({
    id: `facet-${index}`,
    mode: facet.mode,
    restrict: facet.restrict,
    options: facet.options.map((clause, option) => ({
      id: `option-${option}`,
      clause,
    })),
  }));
  const selection = Object.fromEntries(
    facetCase.facets.map((facet, index) => [
      `facet-${index}`,
      facet.pick.map((option) => `option-${option}`),
    ])
  );
  const compiled = compileFacets(selection, facets, undefined);
  return facetCase.merge
    ? mergeAst(compiled, compileClause(facetCase.merge))
    : compiled;
}

function request(entry: CorpusEntry) {
  if (entry.args) return entry.args;

  const params = entry.params!;
  if (entry.facet) {
    return { params, body: facetBody(entry.facet), groupBy: entry.groupBy };
  }

  const query = entry.define
    ? defineQueryFilters(entry.query!, entry.define)
    : entry.query!;
  return {
    params,
    body: compileToAst(queryStateFrom(query)),
    groupBy: entry.groupBy,
  };
}

function translate(entry: CorpusEntry): string {
  const { groupBy, ...args } = request(entry);
  return JSON.stringify(
    entry.kind === 'grouped'
      ? makeGraphqlGroupedSoupInput({ ...args, groupBy: groupBy! })
      : makeGraphqlSoupInput(args)
  );
}

// What an entry pins: the JSON itself, or its length and hash.
function pinned(json: string, entry: CorpusEntry) {
  return entry.json === undefined
    ? {
        bytes: json.length,
        sha256: createHash('sha256').update(json).digest('hex'),
      }
    : { json };
}

describe('Soup input JSON corpus', () => {
  it.each(['ast.test.ts', 'query', 'facets'] as const)(
    '%s inputs translate to their recorded JSON',
    (source) => {
      const entries = corpus.entries.filter((entry) => entry.source === source);
      expect(entries.length).toBeGreaterThan(50);

      const changed = entries.flatMap((entry, index) => {
        const actual = pinned(translate(entry), entry);
        const expected =
          entry.json === undefined
            ? { bytes: entry.bytes, sha256: entry.sha256 }
            : { json: entry.json };
        return JSON.stringify(actual) === JSON.stringify(expected)
          ? []
          : [{ index, name: entry.name, actual, expected }];
      });
      expect(changed).toEqual([]);
    }
  );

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
});
