import {
  type ActivityInvalidation,
  registerActivityRevalidator,
  revalidateActivityQueries,
} from '@queries/activity/push-registry';
import { queryClient } from '@queries/client';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import { createTrailingRefetch } from '@queries/trailing-refetch';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import type { QueryClient } from '@tanstack/solid-query';
import type { Client } from '@urql/core';
import { onCleanup } from 'solid-js';

/** Refresh live project details and collections after UI or agent-tool writes.
 * Search is always a plain Soup query, and without the normalized cache so are
 * the other shared lists that show projects as rows (Home), so those are read
 * again too. */
export async function refreshProjectQueries(
  client = getGraphqlSoupClient(),
  cache: QueryClient = queryClient,
  cacheHost = getGraphqlSoupCacheHost
) {
  const host = cacheHost();
  await Promise.all([
    refreshActiveGraphqlSoupQueries(),
    revalidateActivityQueries(client, null),
    !host || host.disabled
      ? cache.invalidateQueries({ queryKey: soupKeys._def })
      : cache.invalidateQueries({ queryKey: soupKeys.search._def }),
  ]);
}

/** Read mounted projects again after a write that changes the rows naming
 * them, such as a Projects cell; their lists keep their own reads. */
export function refreshProjectReferences(client = getGraphqlSoupClient()) {
  return revalidateActivityQueries(client, null);
}

/**
 * Reads a mounted project again whenever the activity registry revalidates:
 * an activity push, the Soup websocket connecting or reconnecting, or one of
 * the app's own project writes (`refreshProjectQueries`). Nothing reads it on
 * a timer or on focus, so a share, unshare or membership change reaches an
 * open project only with one of those or a reopen. With `entityId`, a push
 * that names other entities skips this read; reconnects still run it.
 */
export function registerProjectRevalidation(
  client: () => Client,
  enabled: () => boolean,
  refetch: () => Promise<unknown>,
  entityId?: () => string
) {
  let disposed = false;
  const run = createTrailingRefetch(() => !disposed && enabled(), refetch);
  const refresh = (entities: ActivityInvalidation) =>
    entities && entityId && !entities.has(entityId()) ? undefined : run();
  onCleanup(registerActivityRevalidator({ client, refresh }));
  onCleanup(() => {
    disposed = true;
  });
}
