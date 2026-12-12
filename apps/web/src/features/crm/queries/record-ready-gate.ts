import { fireAndForget } from '@core/util/fireAndForget';
import { isAccessRequestError } from '@core/util/request-error';
import { queryReadyGate } from '@queries/gate';
import {
  hashKey,
  type QueryClient,
  type QueryKey,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createComputed,
  createMemo,
  on,
  untrack,
} from 'solid-js';
import { $RAW } from 'solid-js/store';
import type { CrmQuery } from '../context/crm-sources';

type RecordQueryLike<T> = {
  readonly isPending: boolean;
  readonly isLoadingError?: boolean;
  readonly isError: boolean;
  readonly error?: unknown;
  readonly dataUpdatedAt?: number;
  readonly data: T | undefined;
};

/**
 * Cached record snapshots invalidated by an access/not-found refetch error
 * (401/403/404/410), mapped to the `dataUpdatedAt` timestamp of the rejected
 * snapshot. Keying by snapshot + timestamp keeps a rejected snapshot hidden
 * across follow-up transient retry errors (5xx/network) on every observer,
 * while any later successful read (even one where structural sharing reuses the
 * same object reference) advances `dataUpdatedAt` and clears the rejection.
 */
const rejectedSnapshots = new WeakMap<object, number>();

/** Views read a record through solid-query's store proxy, the cache holds it raw. */
function snapshotOf(data: object): object {
  return (
    ((data as Record<symbol, unknown>)[$RAW] as object | undefined) ?? data
  );
}

/**
 * Whether a single CRM record query has data that may be rendered.
 * Keeps retained data across transient background refetch failures (network,
 * 5xx, timeout), drops it when a refetch fails with an access/not-found error
 * (401/403/404/410), and keeps that rejected snapshot hidden through later
 * transient retry errors until a read succeeds.
 */
export function hasRecordData<T>(
  query: RecordQueryLike<T>
): query is RecordQueryLike<T> & { readonly data: T } {
  if (!queryReadyGate(query)) return false;
  const data = query.data;
  const updatedAt = query.dataUpdatedAt ?? 0;
  if (!query.isError) {
    if (data != null && typeof data === 'object') {
      rejectedSnapshots.delete(snapshotOf(data));
    }
    return true;
  }
  if (query.error instanceof Error && isAccessRequestError(query.error)) {
    if (data != null && typeof data === 'object') {
      rejectedSnapshots.set(snapshotOf(data), updatedAt);
    }
    return false;
  }
  if (
    data != null &&
    typeof data === 'object' &&
    rejectedSnapshots.get(snapshotOf(data)) === updatedAt
  ) {
    return false;
  }
  return true;
}

/**
 * Opens a record over an earlier failed read as a first load. The failure
 * outlives its view in the cache, and a new read keeps it, with the snapshot it
 * rejected, until that read answers, so a record shared again since would open
 * on its old failure. Dropping it first shows loading while the record is read
 * again. Run it before the record's query so the view never sees the failure.
 */
export function readFailedRecordAgainOnOpen(
  client: QueryClient,
  queryKey: Accessor<QueryKey>
) {
  const hash = createMemo(() => hashKey(queryKey()));
  createComputed(
    on(hash, () => {
      const key = untrack(queryKey);
      const state = client.getQueryState(key);
      if (state?.status !== 'error') return;
      const shown = hasRecordData({
        isPending: false,
        isLoadingError: state.data === undefined,
        isError: true,
        error: state.error,
        dataUpdatedAt: state.dataUpdatedAt,
        data: state.data,
      });
      if (!shown)
        fireAndForget(
          client.resetQueries({ queryKey: key, exact: true }),
          'crm'
        );
    })
  );
}

/**
 * A query contract whose `data` reads as `undefined` until the query is ready
 * (retaining loaded data across transient refetch errors, dropping it on
 * access/not-found refetch errors, and keeping rejected snapshots hidden until
 * a read succeeds), so views can read it eagerly without suspending.
 */
export function withReadyGate<T>(
  query: CrmQuery<T> & {
    readonly isLoadingError?: boolean;
    readonly error?: unknown;
    readonly dataUpdatedAt?: number;
  }
): CrmQuery<T> {
  const data = createMemo(() =>
    hasRecordData(query) ? query.data : undefined
  );
  return {
    get data() {
      return data();
    },
    get isPending() {
      return query.isPending;
    },
    get isSuccess() {
      return query.isSuccess;
    },
    get isLoading() {
      return query.isLoading;
    },
    get isError() {
      return query.isError;
    },
    refetch: () => query.refetch(),
  };
}
