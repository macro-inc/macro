import { isAccessRequestError } from '@core/util/request-error';
import { queryReadyGate } from '@queries/gate';
import type { CrmQuery } from '../context/crm-sources';

type RecordQueryLike<T> = {
  readonly isPending: boolean;
  readonly isLoadingError?: boolean;
  readonly isError: boolean;
  readonly error?: unknown;
  readonly data: T | undefined;
};

/**
 * Whether a single CRM record query has data that may be rendered.
 * Keeps retained data across transient background refetch failures (network,
 * 5xx, timeout), but drops it when a refetch fails with an access/not-found
 * error (401/403/404/410) so the page switches to `RecordDetailError`.
 */
export function hasRecordData<T>(
  query: RecordQueryLike<T>
): query is RecordQueryLike<T> & { readonly data: T } {
  if (!queryReadyGate(query)) return false;
  if (
    query.isError &&
    query.error instanceof Error &&
    isAccessRequestError(query.error)
  ) {
    return false;
  }
  return true;
}

/**
 * A query contract whose `data` reads as `undefined` until the query is ready
 * (retaining loaded data across transient refetch errors and dropping it on
 * access/not-found refetch errors), so views can read it eagerly without
 * suspending.
 */
export function withReadyGate<T>(
  query: CrmQuery<T> & {
    readonly isLoadingError?: boolean;
    readonly error?: unknown;
  }
): CrmQuery<T> {
  return {
    get data() {
      return hasRecordData(query) ? query.data : undefined;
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
