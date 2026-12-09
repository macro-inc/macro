import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type {
  defineQueryFilters,
  SoupInputOptions,
} from '@app/features/next-soup/filters/filter-store';
import type { Query } from '@app/features/next-soup/filters/filter-store/types';
import type { FacetClause } from '@app/features/soup/filters';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { GroupByField } from '../grouped/types';

/**
 * The exact JSON of the Soup inputs the client sent, recorded from the
 * compilers and translation it used before it built GraphQL input directly
 * (`input-corpus.fixtures.json`). Live lists key their freshness and the
 * persisted normalized cache on these variables, so the compilers rebuild
 * them byte for byte, key order and OR-tree shape included.
 *
 * Entries come from three sources:
 * - `ast.test.ts`: hand-built inputs from the tests of the removed
 *   REST-to-GraphQL translation (the label is historical), kept as JSON for
 *   the input readers.
 * - `query`: filter-store `Query` states, with id lists of 0 to 64 and 500
 *   values (around the depth-62 rebalance), then a seeded sample over every
 *   field.
 * - `facets`: facet clauses (with and without `confine`) and facet
 *   selections, some merged with a clause, also seeded.
 *
 * Each entry stores its JSON, or its length and SHA-256 when longer than
 * 2 KiB.
 */
export type CorpusEntry = {
  source: 'ast.test.ts' | 'query' | 'facets';
  name?: string;
  kind: 'flat' | 'grouped';
  query?: Query;
  define?: Parameters<typeof defineQueryFilters>[1] | null;
  facet?: CorpusFacetCase;
  params?: CorpusParams;
  groupBy?: GroupByField;
  json?: string;
  bytes?: number;
  sha256?: string;
};

export type CorpusFacetCase =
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

/** The page size and sort an entry was recorded with. */
export type CorpusParams = {
  limit?: number | null;
  sort_method?: keyof typeof SORT_METHODS;
  sort_direction?: 'asc' | 'desc' | null;
  sort_property_definition_id?: string | null;
};

export const SORT_METHODS = {
  viewed_at: 'VIEWED_AT',
  created_at: 'CREATED_AT',
  updated_at: 'UPDATED_AT',
  viewed_updated: 'VIEWED_UPDATED',
  touched_by_me: 'TOUCHED_BY_ME',
  notified_at: 'NOTIFIED_AT',
  property: 'PROPERTY',
  name: 'NAME',
} as const satisfies Record<string, SoupInitialInput['sortMethod']>;

const SORT_DIRECTIONS = { asc: 'ASC', desc: 'DESC', none: undefined } as const;

/** An entry's params as the options the input builders take. */
export function corpusInputOptions(params: CorpusParams): SoupInputOptions {
  const method = params.sort_method;
  return {
    limit: params.limit ?? undefined,
    sort: {
      method: method && SORT_METHODS[method],
      direction: SORT_DIRECTIONS[params.sort_direction ?? 'none'],
      propertyDefinitionId: params.sort_property_definition_id ?? undefined,
    },
  };
}

export function readInputCorpus(): {
  seed: number;
  runs: number;
  entries: CorpusEntry[];
} {
  // Read from disk: the JSON nests too deep for the bundler's JSON import.
  return JSON.parse(
    readFileSync(
      resolve(
        process.cwd(),
        'src/lib/queries/soup/graphql/input-corpus.fixtures.json'
      ),
      'utf8'
    )
  );
}
