/** Synced tables: database tables the cognition service keeps in sync with Granola or Notion. */

import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenErrorCode,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import { type SafeFetchTraceOptions, statusError } from '@core/util/safeFetch';
import { ResultAsync } from 'neverthrow';
import {
  getCreateDatabaseSyncUrl,
  getDeleteDatabaseSyncUrl,
  getListDatabaseSyncSourcesUrl,
  getListDatabaseSyncsUrl,
  getRunDatabaseSyncUrl,
} from './generated/client';
import type { CreateDatabaseSyncRequest } from './generated/schemas/createDatabaseSyncRequest';
import type { DatabaseSync } from './generated/schemas/databaseSync';
import type { DatabaseSyncSources } from './generated/schemas/databaseSyncSources';
import type { ListDatabaseSyncsResponse } from './generated/schemas/listDatabaseSyncsResponse';

/** Why a sync request failed. A rate limit says when to try again. */
export type DatabaseSyncError = ResultError<
  FetchWithTokenErrorCode | 'RATE_LIMITED' | 'SYNC_ID_TAKEN'
> & {
  /** Seconds the source asked to wait, from `Retry-After`. */
  retryAfterSeconds?: number;
};

type DatabaseSyncErrors = DatabaseSyncError[];

/** A rate limit among `errors`: how long to wait, when the server said. */
export function rateLimit(
  errors: readonly ResultError<string>[]
): { retryAfterSeconds: number | undefined } | undefined {
  const limited = errors.find((error) => error.code === 'RATE_LIMITED') as
    | DatabaseSyncError
    | undefined;
  return limited && { retryAfterSeconds: limited.retryAfterSeconds };
}

/** 429 keeps its `Retry-After`; anything else is classified by status. */
/**
 * The message cognition answers a create with when its id names another
 * sync, or a stopped one with no live replacement of its source
 * (`DatabaseSyncError::IdTaken`; a live one is answered instead): only a new
 * id can succeed, unlike its other 409s, which a retry may clear.
 */
const ID_TAKEN_MESSAGE = 'the id names another sync';

/** Whether a create was refused because its sync id is taken. */
export function isIdTaken(error: ResultError<string>): boolean {
  return error.code === 'SYNC_ID_TAKEN';
}

async function errorMessage(response: Response): Promise<unknown> {
  try {
    const body: unknown = await response.json();
    return body && typeof body === 'object' && 'message' in body
      ? body.message
      : undefined;
  } catch {
    return undefined;
  }
}

async function syncErrorResponse(
  response: Response
): Promise<DatabaseSyncError> {
  if (
    response.status === 409 &&
    (await errorMessage(response)) === ID_TAKEN_MESSAGE
  ) {
    return { code: 'SYNC_ID_TAKEN', message: 'The sync id is taken' };
  }
  if (response.status !== 429) return statusError(response.status);
  const seconds = Number(response.headers.get('Retry-After'));
  return {
    code: 'RATE_LIMITED',
    message: 'The source is busy; try again shortly',
    retryAfterSeconds:
      Number.isFinite(seconds) && seconds > 0 ? seconds : undefined,
  };
}

const cognitionHost: string = SERVER_HOSTS['cognition-service'];

function syncFetch<Response extends object>(
  path: string,
  init: RequestInit & { trace?: SafeFetchTraceOptions }
): ResultAsync<Response, DatabaseSyncErrors> {
  return new ResultAsync(
    fetchWithToken<Response, 'RATE_LIMITED' | 'SYNC_ID_TAKEN'>(
      `${cognitionHost}${path}`,
      {
        ...init,
        errorResponseHandler: syncErrorResponse,
      }
    )
  );
}

export const databaseSyncsClient = {
  /** Whether Granola is connected, and the Notion data sources the caller can read. */
  listSources() {
    return syncFetch<DatabaseSyncSources>(getListDatabaseSyncSourcesUrl(), {
      method: 'GET',
    });
  },

  /** A database's syncs, oldest first. */
  list(databaseId: string) {
    return syncFetch<ListDatabaseSyncsResponse>(
      getListDatabaseSyncsUrl(databaseId),
      { method: 'GET' }
    ).map(({ syncs }) => syncs);
  },

  /** Add a synced table to a database; retrying with the same `id` answers the same sync. */
  create(
    databaseId: string,
    request: CreateDatabaseSyncRequest,
    trace?: SafeFetchTraceOptions
  ) {
    return syncFetch<DatabaseSync>(getCreateDatabaseSyncUrl(databaseId), {
      method: 'POST',
      body: JSON.stringify(request),
      trace,
    });
  },

  /** Ask for a run now. */
  run(databaseId: string, syncId: string) {
    return syncFetch<object>(getRunDatabaseSyncUrl(databaseId, syncId), {
      method: 'POST',
    }).map(() => undefined);
  },

  /** Stop syncing; the table and its rows stay. */
  delete(databaseId: string, syncId: string) {
    return syncFetch<object>(getDeleteDatabaseSyncUrl(databaseId, syncId), {
      method: 'DELETE',
    }).map(() => undefined);
  },
};
