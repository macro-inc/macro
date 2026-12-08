import type { TraceContext } from '@macro-inc/observability';
import type { RequestPolicy } from '@urql/core';
import { match } from 'ts-pattern';
import { deepEqual } from '../../../core/util/compareUtils';
import type { SoupInitialInput } from '../../../service-clients/service-storage/graphql/generated/graphql';
import type { GraphqlSoupInput } from '../../../service-clients/service-storage/graphql-soup';
import type { ReadSource } from '../../cache-read';
import type { PredicateQueryStatus } from './create-predicate-query';
import {
  buildGraphqlEntitiesSoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
} from './entity-input';

declare module '@urql/core' {
  interface OperationContext {
    /**
     * The cache generation that decided a by-ID read's page chain. The
     * infinite query compares context, so a chain a new generation decided
     * starts from its own first page, never from an old chain's cursor.
     */
    soupChainGeneration?: number;
  }
}

/** A Soup first page; every chain of server pages starts from one. */
export type FirstPageInput = { initial: SoupInitialInput };

/**
 * One chain of server pages: its first page's input, and whether it reads the
 * server directly instead of through the cache. The observer builds variables
 * from the chain it was given, never from live state, so a chain whose input
 * is gone can't build a page.
 */
export type ReadChain = {
  input: FirstPageInput;
  direct: boolean;
  /** For a by-ID read through the cache: the generation that decided it. */
  generation?: number;
};

/** What the cache answered for a by-ID read: the records it still needs. */
export type EntityHydration = {
  scope: FirstPageInput;
  generation: number;
  entities: readonly SoupEntityRef[];
  /** None when the cache holds every record. */
  chain: ReadChain | undefined;
  via: ReadSource;
  /** An explicit refresh's trace, which the chain's first request joins. */
  trace?: TraceContext;
};

export const sameChain = (
  a: ReadChain | undefined,
  b: ReadChain | undefined
): boolean =>
  a === b ||
  (a !== undefined &&
    b !== undefined &&
    a.direct === b.direct &&
    a.generation === b.generation &&
    (a.input === b.input || deepEqual(a.input, b.input)));

export const inputForCursor = (
  input: FirstPageInput,
  cursor: string | null
): GraphqlSoupInput =>
  cursor === null
    ? input
    : {
        continuation: {
          cursor,
          expand: true,
          emailView: input.initial.emailView,
          sortDirection: input.initial.sortDirection,
          ...(input.initial.timeZone && { timeZone: input.initial.timeZone }),
        },
      };

export function requestPolicyFor(
  chain: ReadChain | undefined,
  networkPaused: boolean | undefined,
  fresh: boolean
): RequestPolicy {
  // A direct read has no cache to answer from.
  if (chain?.direct) return 'network-only';
  if (networkPaused) return 'cache-only';
  return fresh ? 'cache-first' : 'cache-and-network';
}

/** Where the records a by-ID read lacks were decided. */
export function hydrationSource(
  cacheReadable: boolean,
  status: PredicateQueryStatus
): ReadSource {
  if (!cacheReadable) return 'no-cache';
  return (
    match(status)
      .returnType<ReadSource>()
      .with('ready', () => 'cache')
      .with('error', () => 'cache-error')
      // The cache could not decide.
      .with('idle', 'loading', 'unsupported', () => 'no-cache')
      .exhaustive(() => 'no-cache')
  );
}

/**
 * The hydration a by-ID scope moves to once the cache has decided which of
 * its records it holds, or undefined to keep `current`. Records already
 * requested stay requested, so a chain only ever grows.
 */
export function nextEntityHydration({
  scope,
  generation,
  entities,
  current,
  known,
  via,
}: {
  scope: FirstPageInput;
  generation: number;
  entities: readonly SoupEntityRef[];
  /** The scope's current hydration in this generation, if any. */
  current: EntityHydration | undefined;
  /** Keys of the records on screen. */
  known: ReadonlySet<string>;
  via: ReadSource;
}): EntityHydration | undefined {
  const requested = current?.entities ?? [];
  const requestedKeys = new Set(requested.map(soupEntityRefKey));
  const missing = entities.filter((entity) => {
    const key = soupEntityRefKey(entity);
    return key !== undefined && !known.has(key) && !requestedKeys.has(key);
  });
  if (current && missing.length === 0) return;
  const nextEntities = [...requested, ...missing];
  const lookup = buildGraphqlEntitiesSoupInput(nextEntities);
  return {
    scope,
    generation,
    entities: nextEntities,
    chain: lookup?.initial
      ? {
          input: {
            initial: { ...scope.initial, filters: lookup.initial.filters },
          },
          direct: false,
          generation,
        }
      : undefined,
    via: current?.via ?? via,
  };
}
