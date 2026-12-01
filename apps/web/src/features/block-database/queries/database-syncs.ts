/** Tables kept in sync with Granola or Notion. */

import { analytics } from '@app/lib/analytics';
import type { ResultError } from '@core/util/result';
import {
  ThrownResultError,
  thrownResultErrorHasCode,
  throwOnErr,
} from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { invalidateDatabase } from '@queries/storage/databases';
import { databasesKeys } from '@queries/storage/keys';
import {
  databaseSyncsClient,
  rateLimit,
} from '@service-cognition/database-syncs';
import type { DatabaseSync } from '@service-cognition/generated/schemas/databaseSync';
import type { DatabaseSyncSource } from '@service-cognition/generated/schemas/databaseSyncSource';
import { databasesClient } from '@service-storage/databases';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { err, ok, ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { v7 as uuidv7 } from 'uuid';
import { databaseSyncKeys } from './keys';

/** How often a list with a sync that has not run yet is read again. */
const PENDING_POLL_MS = 3000;
/**
 * How long a list keeps reading after a run request without seeing it
 * finish: a little over the longest a run may take (the server's run budget,
 * half its 15-minute lease).
 */
const RUN_WAIT_MS = 8 * 60_000;

/** A run asked for: the sync as it read before, and when to stop waiting. */
export type AwaitedRun = { before: string; until: number };

const awaitedRuns = new Map<string, AwaitedRun>();

function runState(sync: DatabaseSync) {
  return JSON.stringify([sync.lastSyncedAt, sync.status]);
}

/**
 * How soon to read the list again: while a sync has not run yet, or a run was
 * asked for and the sync still reads as it did before (until `RUN_WAIT_MS`).
 * Runs that finished or timed out, listed or not, are dropped from `awaited`.
 */
export function syncListPollInterval(
  syncs: DatabaseSync[] | undefined,
  awaited: Map<string, AwaitedRun>,
  now: number
): number | false {
  for (const [id, run] of awaited) {
    if (now >= run.until) awaited.delete(id);
  }
  let waiting = false;
  for (const sync of syncs ?? []) {
    if (sync.status.state === 'pending') waiting = true;
    const run = awaited.get(sync.id);
    if (!run) continue;
    if (runState(sync) !== run.before) {
      awaited.delete(sync.id);
    } else {
      waiting = true;
    }
  }
  return waiting ? PENDING_POLL_MS : false;
}

function pollSyncList(query: { state: { data?: DatabaseSync[] } }) {
  return syncListPollInterval(query.state.data, awaitedRuns, Date.now());
}

/** How long to wait before asking for the sources again: what a rate limit named, else a short backoff. */
export function sourcesRetryDelay(attempt: number, error: unknown): number {
  const limited =
    error instanceof ThrownResultError ? rateLimit(error.errors) : undefined;
  return (limited?.retryAfterSeconds ?? 2 ** attempt) * 1000;
}

function databaseSyncSourcesQueryOptions() {
  return queryOptions({
    queryKey: databaseSyncKeys.sources.queryKey,
    refetchOnMount: 'always',
    queryFn: () => throwOnErr(() => databaseSyncsClient.listSources()),
    // A source that asks to slow down is asked again once, after the wait
    // it named.
    retry: (failureCount, error) =>
      failureCount < 1 &&
      !thrownResultErrorHasCode(error, 'UNAUTHORIZED') &&
      !thrownResultErrorHasCode(error, 'FORBIDDEN'),
    retryDelay: sourcesRetryDelay,
  });
}

function databaseSyncsQueryOptions(databaseId: string) {
  return queryOptions({
    queryKey: databaseSyncKeys.list(databaseId).queryKey,
    refetchOnMount: 'always',
    refetchInterval: pollSyncList,
    reconcile: 'id',
    queryFn: () => throwOnErr(() => databaseSyncsClient.list(databaseId)),
  });
}

/** Whether Granola is connected and which Notion data sources the viewer can read. */
export function useDatabaseSyncSources() {
  return useQuery(() => databaseSyncSourcesQueryOptions());
}

/** A database's syncs; polled while one has not run yet. */
export function useDatabaseSyncs(databaseId: Accessor<string>) {
  return useQuery(() => databaseSyncsQueryOptions(databaseId()));
}

function updateList(
  databaseId: string,
  update: (syncs: DatabaseSync[]) => DatabaseSync[]
) {
  queryClient.setQueryData<DatabaseSync[]>(
    databaseSyncKeys.list(databaseId).queryKey,
    (current) => current && update(current)
  );
}

/**
 * Add a synced table to the database. `id` is minted by the caller and reused
 * on a retry, so a retried request answers the sync the first one made.
 */
export function createTableSync(
  databaseId: string,
  id: string,
  source: DatabaseSyncSource,
  parent?: Span
) {
  return databaseSyncsClient
    .create(databaseId, { id, source }, parent && { parentSpan: parent })
    .map(async (sync) => {
      updateList(databaseId, (syncs) => [
        ...syncs.filter((existing) => existing.id !== sync.id),
        sync,
      ]);
      await invalidateDatabase(databaseId);
      return sync;
    });
}

/**
 * A synced database being made: the ids the client chose for the database
 * and its sync, kept for every retry so the server answers the first
 * attempt's database and sync instead of making more.
 */
export type SyncedDatabaseAttempt = {
  databaseId: string;
  syncId: string;
  /** Whether the database is known to exist. */
  databaseMade?: boolean;
};

const ATTEMPT_STORAGE_PREFIX = 'macro.synced-database-attempt.';

/**
 * The attempt for creating a synced database from the source keyed `key`:
 * one left unfinished in this tab (kept in session storage, so a reload
 * retries it), or new ids.
 */
export function syncedDatabaseAttempt(key: string): SyncedDatabaseAttempt {
  try {
    const stored = sessionStorage.getItem(ATTEMPT_STORAGE_PREFIX + key);
    const parsed: unknown = stored ? JSON.parse(stored) : undefined;
    if (
      parsed &&
      typeof parsed === 'object' &&
      'databaseId' in parsed &&
      'syncId' in parsed &&
      typeof parsed.databaseId === 'string' &&
      typeof parsed.syncId === 'string'
    ) {
      return {
        databaseId: parsed.databaseId,
        syncId: parsed.syncId,
        databaseMade: 'databaseMade' in parsed && parsed.databaseMade === true,
      };
    }
  } catch {
    // No storage: the attempt lasts as long as the dialog.
  }
  return { databaseId: uuidv7(), syncId: uuidv7() };
}

/** Keep an unfinished attempt for its retry, or forget a finished one. */
export function keepSyncedDatabaseAttempt(
  key: string,
  attempt: SyncedDatabaseAttempt | undefined
) {
  try {
    if (attempt) {
      sessionStorage.setItem(
        ATTEMPT_STORAGE_PREFIX + key,
        JSON.stringify(attempt)
      );
    } else {
      sessionStorage.removeItem(ATTEMPT_STORAGE_PREFIX + key);
    }
  } catch {
    // No storage: nothing to keep.
  }
}

/** Why a synced database was not finished. */
export type SyncedDatabaseFailure = {
  /** The step that failed: making the database, or adding its sync. */
  step: 'database' | 'sync';
  /** Seconds to wait when the source asked to slow down. */
  retryAfterSeconds?: number;
  /** Whether the source asked to slow down. */
  rateLimited: boolean;
};

function failure(
  step: SyncedDatabaseFailure['step'],
  errors: readonly ResultError<string>[]
): SyncedDatabaseFailure {
  const limited = rateLimit(errors);
  return {
    step,
    rateLimited: limited !== undefined,
    retryAfterSeconds: limited?.retryAfterSeconds,
  };
}

/**
 * Create a database named `name` whose table is synced with `source`, under
 * the attempt's ids: make the database, then add the sync, each a child of
 * `parent`. Both requests are safe to repeat, so a retry after any failure,
 * or a lost response, finishes the same database and sync. Nothing is
 * deleted: the database keeps the first table it came with.
 */
export function createSyncedDatabase(
  attempt: SyncedDatabaseAttempt,
  source: DatabaseSyncSource,
  name: string,
  createdFrom: string,
  parent: Span
): ResultAsync<DatabaseSync, SyncedDatabaseFailure> {
  const database = new ResultAsync(
    parent.span('database.sync.create_database.database', async (span) => {
      span.setAttr('database.id', attempt.databaseId);
      const made = await databasesClient.create(
        { name, id: attempt.databaseId },
        { parentSpan: span }
      );
      span.setAttr('outcome', made.isOk() ? 'created' : 'failed');
      if (made.isErr()) {
        span.error('Could not create the database');
        return err(failure('database', made.error));
      }
      if (!attempt.databaseMade) {
        analytics.track('create_entity', {
          entityType: 'database',
          entityId: made.value.id,
          source: createdFrom,
        });
      }
      attempt.databaseMade = true;
      queryClient.invalidateQueries({ queryKey: databasesKeys.list.queryKey });
      return ok(made.value.id);
    })
  );
  return database.andThen(
    (databaseId) =>
      new ResultAsync(
        parent.span('database.sync.create_database.sync', async (span) => {
          span.setAttr('database_sync.id', attempt.syncId);
          const added = await databaseSyncsClient.create(
            databaseId,
            { id: attempt.syncId, source },
            { parentSpan: span }
          );
          span.setAttr('outcome', added.isOk() ? 'created' : 'failed');
          if (added.isErr()) {
            span.error('Could not add the sync');
            return err(failure('sync', added.error));
          }
          return ok(added.value);
        })
      )
  );
}

/** Ask for a run now; the list reads again until it shows the run's outcome. */
export function runTableSync(databaseId: string, syncId: string) {
  const listKey = databaseSyncKeys.list(databaseId).queryKey;
  const before = queryClient
    .getQueryData<DatabaseSync[]>(listKey)
    ?.find((sync) => sync.id === syncId);
  return databaseSyncsClient.run(databaseId, syncId).map(() => {
    if (before) {
      awaitedRuns.set(syncId, {
        before: runState(before),
        until: Date.now() + RUN_WAIT_MS,
      });
    }
    queryClient.invalidateQueries({ queryKey: listKey });
  });
}

/** Stop syncing a table; the table and its rows stay. */
export function deleteTableSync(databaseId: string, syncId: string) {
  return databaseSyncsClient.delete(databaseId, syncId).map(() => {
    awaitedRuns.delete(syncId);
    updateList(databaseId, (syncs) =>
      syncs.filter((sync) => sync.id !== syncId)
    );
  });
}
