import {
  type EntityAppearance,
  readEntityAppearance,
} from '@app/features/entity-appearance/core/appearance';
import { useUserId } from '@core/context/user';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { SearchDatabaseRowsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';

export type DatabaseRowSearchHit = {
  id: string;
  tableId: string;
  databaseId: string;
  title: string;
  tableName: string;
  databaseName: string;
  databaseAppearance?: EntityAppearance;
  updatedAt: string;
};

export type DatabaseRowSearchFetcher = (args: {
  query: string;
  limit: number;
  signal: AbortSignal;
}) => Promise<DatabaseRowSearchHit[]>;

const DEFAULT_SEARCH_LIMIT = 20;
const DEFAULT_DEBOUNCE_MS = 200;

/**
 * Execute `searchDatabaseRows` over GraphQL (network-only so search results
 * reflect current database access and row titles without polluting the
 * normalized entity cache).
 */
export async function fetchDatabaseRowSearch(args: {
  query: string;
  limit: number;
  signal: AbortSignal;
}): Promise<DatabaseRowSearchHit[]> {
  const client = getGraphqlSoupClient();
  const result = await client
    .query(
      SearchDatabaseRowsDocument,
      { query: args.query, limit: args.limit },
      {
        requestPolicy: 'network-only',
        fetchOptions: { signal: args.signal },
      }
    )
    .toPromise();

  if (args.signal.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
  if (result.error) {
    throw result.error;
  }

  const hits = result.data?.user.searchDatabaseRows ?? [];
  return hits.map((hit) => ({
    id: hit.id,
    tableId: hit.tableId,
    databaseId: hit.databaseId,
    title: hit.title?.trim() || '',
    tableName: hit.tableName,
    databaseName: hit.databaseName,
    databaseAppearance:
      readEntityAppearance(hit.databaseAppearance) ?? undefined,
    updatedAt: hit.updatedAt,
  }));
}

export type DatabaseRowSearchSourceOptions = {
  limit?: number;
  debounceMs?: number;
  viewerId?: Accessor<string | undefined>;
  fetcher?: DatabaseRowSearchFetcher;
};

export type DatabaseRowSearchSource = {
  rows: Accessor<DatabaseRowSearchHit[]>;
  isLoading: Accessor<boolean>;
  error: Accessor<Error | undefined>;
  retry: () => Promise<void>;
};

/**
 * Pure DI-injectable reactive search source for cross-database row search.
 * Debounces typed queries, aborts superseded requests on change/cleanup, and
 * generation-fences responses against viewer changes and out-of-order answers.
 */
export function createDatabaseRowSearchSource(
  searchTerm: Accessor<string>,
  enabled: Accessor<boolean>,
  options: DatabaseRowSearchSourceOptions = {}
): DatabaseRowSearchSource {
  const limit = options.limit ?? DEFAULT_SEARCH_LIMIT;
  const debounceMs = options.debounceMs ?? DEFAULT_DEBOUNCE_MS;
  const fetcher = options.fetcher ?? fetchDatabaseRowSearch;
  const viewerId = options.viewerId;

  const trimmed = () => searchTerm().trim();
  const settledTerm =
    debounceMs > 0 ? debouncedDependent(trimmed, debounceMs) : trimmed;

  const [rows, setRows] = createSignal<DatabaseRowSearchHit[]>([]);
  const [isLoading, setIsLoading] = createSignal(false);
  const [error, setError] = createSignal<Error | undefined>(undefined);
  const [retryTick, setRetryTick] = createSignal(0);

  let generation = 0;
  let activeController: AbortController | undefined;
  let lastViewer = viewerId?.();

  const abortActive = () => {
    activeController?.abort();
    activeController = undefined;
  };

  onCleanup(() => {
    generation += 1;
    abortActive();
  });

  createEffect(() => {
    const active = enabled();
    const query = settledTerm();
    const currentViewer = viewerId?.();
    // Subscribe to manual retry triggers.
    void retryTick();

    generation += 1;
    const requestGeneration = generation;
    abortActive();

    if (viewerId && currentViewer !== lastViewer) {
      lastViewer = currentViewer;
      setRows([]);
    }

    if (!active || (viewerId && !currentViewer)) {
      setRows([]);
      setIsLoading(false);
      setError(undefined);
      return;
    }

    const controller = new AbortController();
    activeController = controller;
    setIsLoading(true);
    setError(undefined);

    const run = async () => {
      try {
        const result = await fetcher({
          query,
          limit,
          signal: controller.signal,
        });
        if (
          requestGeneration !== generation ||
          controller.signal.aborted ||
          (viewerId && viewerId() !== currentViewer)
        ) {
          return;
        }
        setRows(result);
        setIsLoading(false);
      } catch (err) {
        if (
          requestGeneration !== generation ||
          controller.signal.aborted ||
          (viewerId && viewerId() !== currentViewer)
        ) {
          return;
        }
        setError(err instanceof Error ? err : new Error(String(err)));
        setIsLoading(false);
      }
    };

    fireAndForget(run(), 'database-row-search');
  });

  const settling = () =>
    enabled() &&
    (!viewerId || Boolean(viewerId())) &&
    trimmed() !== settledTerm();

  return {
    rows,
    isLoading: () => settling() || isLoading(),
    error,
    retry: async () => {
      if (!enabled()) return;
      setRetryTick((tick) => tick + 1);
    },
  };
}

/** Reactive server-backed cross-database row search scoped to the signed-in viewer. */
export function useDatabaseRowSearchSource(
  searchTerm: Accessor<string>,
  enabled: Accessor<boolean>,
  options: Omit<DatabaseRowSearchSourceOptions, 'viewerId' | 'fetcher'> = {}
): DatabaseRowSearchSource {
  const viewerId = useUserId();
  return createDatabaseRowSearchSource(searchTerm, enabled, {
    ...options,
    viewerId,
    fetcher: fetchDatabaseRowSearch,
  });
}
