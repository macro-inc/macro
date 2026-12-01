/** Tables kept in sync with Granola or Notion. */

import { analytics } from '@app/lib/analytics';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { invalidateDatabase } from '@queries/storage/databases';
import { databasesKeys } from '@queries/storage/keys';
import { databaseSyncsClient } from '@service-cognition/database-syncs';
import type { DatabaseSync } from '@service-cognition/generated/schemas/databaseSync';
import type { DatabaseSyncSource } from '@service-cognition/generated/schemas/databaseSyncSource';
import { databasesClient } from '@service-storage/databases';
import { getEntityGraphqlClient } from '@service-storage/graphql-soup';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { errAsync, okAsync, type ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { databaseSyncKeys } from './keys';
import { trashDatabase } from './trash-database';

/** How often a list with a sync that has not run yet is read again. */
const PENDING_POLL_MS = 3000;
/** How long a list keeps reading after a run request without seeing it finish. */
const RUN_WAIT_MS = 60_000;

/** A run asked for: the sync as it read before, and when to stop waiting. */
export type AwaitedRun = { before: string; until: number };

const awaitedRuns = new Map<string, AwaitedRun>();

function runState(sync: DatabaseSync) {
  return JSON.stringify([sync.lastSyncedAt, sync.status]);
}

/**
 * How soon to read the list again: while a sync has not run yet, or a run was
 * asked for and the sync still reads as it did before (until `RUN_WAIT_MS`).
 * Runs that finished or timed out are dropped from `awaited`.
 */
export function syncListPollInterval(
  syncs: DatabaseSync[] | undefined,
  awaited: Map<string, AwaitedRun>,
  now: number
): number | false {
  let waiting = false;
  for (const sync of syncs ?? []) {
    if (sync.status.state === 'pending') waiting = true;
    const run = awaited.get(sync.id);
    if (!run) continue;
    if (runState(sync) !== run.before || now >= run.until) {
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

function databaseSyncSourcesQueryOptions() {
  return queryOptions({
    queryKey: databaseSyncKeys.sources.queryKey,
    refetchOnMount: 'always',
    queryFn: () => throwOnErr(() => databaseSyncsClient.listSources()),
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
  source: DatabaseSyncSource
) {
  return databaseSyncsClient
    .create(databaseId, { id, source })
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
 * A synced database being made: its sync's id and, once made, the database
 * with its first table as read before the database was shown anywhere, so a
 * retry adds the sync to that database rather than making another.
 */
export type SyncedDatabaseAttempt = {
  syncId: string;
  made?: { databaseId: string; first?: { id: string; version: number } };
};

/**
 * Create a database named `name` whose table is synced with `source`: make
 * the database, add the sync, then drop the first table the database came
 * with, which the synced table stands in for, but only at the version read
 * when it was made: a table someone touched since stays.
 */
export function createSyncedDatabase(
  attempt: SyncedDatabaseAttempt,
  source: DatabaseSyncSource,
  name: string,
  createdFrom: string
): ResultAsync<DatabaseSync, 'failed'> {
  const made = attempt.made
    ? okAsync(attempt.made)
    : databasesClient
        .create({ name })
        .andThen(({ id }) => {
          analytics.track('create_entity', {
            entityType: 'database',
            entityId: id,
            source: createdFrom,
          });
          return databasesClient.get({ id }).map((detail) => {
            const first = detail.tables[0]?.table;
            attempt.made = {
              databaseId: id,
              first: first && { id: first.id, version: first.version },
            };
            return attempt.made;
          });
        })
        .mapErr(() => 'failed' as const);
  return made.andThen(({ databaseId, first }) =>
    databaseSyncsClient
      .create(databaseId, { id: attempt.syncId, source })
      // A database made for a sync that could not be added goes, unless
      // someone touched it meanwhile; a retry then makes a new one.
      .orElse(() =>
        discardUntouched(attempt).andThen(() => errAsync('failed' as const))
      )
      .andThen((sync) =>
        (first
          ? databasesClient
              .applyOps({
                id: databaseId,
                request: {
                  ops: [
                    {
                      kind: 'table',
                      table: first.id,
                      change: { kind: 'delete' },
                    },
                  ],
                  baseVersions: { [first.id]: first.version },
                },
              })
              .map(() => undefined)
              // Touched since it was made, so it stays; the sync is made.
              .orElse(() => okAsync(undefined))
          : okAsync(undefined)
        ).map(() => {
          queryClient.invalidateQueries({
            queryKey: databasesKeys.list.queryKey,
          });
          return sync;
        })
      )
  );
}

/**
 * Trash the database an attempt made if it is still as made: its one first
 * table at the version read when it was made. Anything else, or a failure
 * to read or trash it, keeps it for the attempt's retry.
 */
function discardUntouched(
  attempt: SyncedDatabaseAttempt
): ResultAsync<void, never> {
  const made = attempt.made;
  if (!made?.first) return okAsync(undefined);
  const first = made.first;
  return databasesClient
    .get({ id: made.databaseId })
    .andThen((detail) => {
      const [only, ...others] = detail.tables;
      const untouched =
        others.length === 0 &&
        only?.table.id === first.id &&
        only.table.version === first.version;
      if (!untouched) return okAsync(undefined);
      return trashDatabase(getEntityGraphqlClient(), made.databaseId).map(
        () => {
          attempt.made = undefined;
        }
      );
    })
    .orElse(() => okAsync(undefined));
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
  return databaseSyncsClient
    .delete(databaseId, syncId)
    .map(() =>
      updateList(databaseId, (syncs) =>
        syncs.filter((sync) => sync.id !== syncId)
      )
    );
}
