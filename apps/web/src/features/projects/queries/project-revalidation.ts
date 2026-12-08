import {
  type ActivityInvalidation,
  registerActivityRevalidator,
  revalidateActivityQueries,
} from '@queries/activity/push-registry';
import { queryClient } from '@queries/client';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import { createTrailingRefetch } from '@queries/trailing-refetch';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import type { QueryClient } from '@tanstack/solid-query';
import type { Client } from '@urql/core';
import { onCleanup } from 'solid-js';

/**
 * Refresh what the app's own project write changed, or an agent tool's.
 * The write's answer and its Soup patch update the lists the normalized cache
 * keeps, so only the others read again: those it doesn't keep, search, and
 * without the cache the TanStack Soup lists. The written projects' own reads
 * (detail, references, ProjectSoup rows) read again through the activity
 * registry, scoped to `projectIds`; `null` when the write cannot name them.
 */
export async function refreshProjectQueries(
  projectIds: Iterable<string> | null,
  client = getGraphqlSoupClient(),
  cache: QueryClient = queryClient,
  cacheHost = getGraphqlSoupCacheHost
) {
  const host = cacheHost();
  const entities = projectIds === null ? null : new Set(projectIds);
  await Promise.all([
    refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true }),
    refreshActiveGraphqlFoldersQueries(),
    entities?.size === 0
      ? undefined
      : revalidateActivityQueries(client, entities),
    !host || host.disabled
      ? cache.invalidateQueries({ queryKey: soupKeys._def })
      : cache.invalidateQueries({ queryKey: soupKeys.search._def }),
  ]);
}

const referenceReaders = new Set<() => Promise<unknown>>();

/** Read mounted project references again after a write that changes the rows
 * naming a project, such as a Projects cell. Only the references read lists
 * those rows, so nothing else reads again. */
export async function refreshProjectReferences() {
  await Promise.all([...referenceReaders].map((refresh) => refresh()));
}

/** Registers a mounted references read for `refreshProjectReferences`. */
export function registerProjectReferencesReader(
  refresh: () => Promise<unknown>
) {
  referenceReaders.add(refresh);
  onCleanup(() => referenceReaders.delete(refresh));
}

/** Whether no normalized cache applies Soup patches to this tab's reads. */
export function withoutLiveCache(): boolean {
  const host = getGraphqlSoupCacheHost();
  return !host || host.disabled === true;
}

/** Whether an activity revalidation names any of `ids`; `null` names all. */
export function namesAnyProject(
  entities: ActivityInvalidation,
  ids: Iterable<string>
): boolean {
  if (entities === null) return true;
  for (const id of ids) if (entities.has(id)) return true;
  return false;
}

/**
 * Reads mounted projects again when the activity registry names one of them:
 * an activity push about the project, the Soup websocket connecting or
 * reconnecting (`null`), or one of the app's own writes to it
 * (`refreshProjectQueries`). Activity about anything else reads nothing.
 * Nothing reads it on a timer or on focus, so a share, unshare or membership
 * change reaches an open project only with one of those or a reopen.
 */
export function registerProjectRevalidation(
  client: () => Client,
  enabled: () => boolean,
  /** The ids whose activity reads again; `undefined` while the reader cannot
   * tell yet, so any activity does. */
  projectIds: () => Iterable<string> | undefined,
  refetch: () => Promise<unknown>
) {
  let disposed = false;
  const refresh = createTrailingRefetch(() => !disposed && enabled(), refetch);
  onCleanup(
    registerActivityRevalidator({
      client,
      refresh: (entities) => {
        const ids = projectIds();
        return !ids || namesAnyProject(entities, ids) ? refresh() : undefined;
      },
    })
  );
  onCleanup(() => {
    disposed = true;
  });
}
