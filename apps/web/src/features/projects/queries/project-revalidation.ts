import {
  registerActivityRevalidator,
  revalidateActivityQueries,
} from '@queries/activity/push-registry';
import { queryClient } from '@queries/client';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import {
  refreshInitiativePatchReaders,
  registerInitiativePatchReader,
} from '@queries/soup/graphql/initiative-patch-revalidation';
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
    refreshInitiativePatchReaders(client, null),
    !host || host.disabled
      ? cache.invalidateQueries({ queryKey: soupKeys._def })
      : cache.invalidateQueries({ queryKey: soupKeys.search._def }),
  ]);
}

/** Read mounted projects again after a write that changes the rows naming
 * them, such as a Projects cell; their lists keep their own reads. */
export function refreshProjectReferences(client = getGraphqlSoupClient()) {
  return Promise.all([
    revalidateActivityQueries(client, null),
    refreshInitiativePatchReaders(client, null),
  ]);
}

/**
 * Detail, references and list reads fill their extra edges from an authorized
 * query when an Initiative Soup patch names them. Clients without the Soup
 * stream still follow activity. Identity can use the normalized row directly.
 */
export function registerProjectRevalidation(
  client: () => Client,
  enabled: () => boolean,
  refetch: () => Promise<unknown>,
  matchesPatch?: Parameters<typeof registerInitiativePatchReader>[0]['matches']
) {
  let disposed = false;
  const refresh = createTrailingRefetch(() => !disposed && enabled(), refetch);
  const hasSoup = () => {
    const host = getGraphqlSoupCacheHost();
    return Boolean(host && !host.disabled);
  };
  onCleanup(
    registerActivityRevalidator({
      client,
      refresh: () => {
        if (!matchesPatch || !hasSoup()) return refresh();
      },
    })
  );
  if (matchesPatch) {
    onCleanup(
      registerInitiativePatchReader({
        client,
        matches: matchesPatch,
        refresh: () => {
          if (hasSoup()) return refresh();
        },
      })
    );
  }
  onCleanup(() => {
    disposed = true;
  });
}
