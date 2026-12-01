import {
  prForeignEntityQueryKey,
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import type { PrForeignEntityData } from '@app/features/block-pr/data/queries';
import type { QueryClient, QueryKey } from '@tanstack/solid-query';

type PrRefetch = { trailing: boolean };
const ACTIVE_PR_REFETCHES = new WeakMap<QueryClient, Map<string, PrRefetch>>();

export async function invalidateActivePrQuery(
  client: QueryClient,
  queryKey: QueryKey
): Promise<void> {
  let active = ACTIVE_PR_REFETCHES.get(client);
  if (!active) {
    active = new Map();
    ACTIVE_PR_REFETCHES.set(client, active);
  }
  const key = JSON.stringify(queryKey);
  const existing = active.get(key);
  if (existing) {
    existing.trailing = true;
    return;
  }
  const refetch = { trailing: false };
  active.set(key, refetch);
  try {
    // Drain reads before every invalidation, including a replacement read that
    // was still running when another push arrived.
    do {
      refetch.trailing = false;
      const earlierReads = client
        .getQueryCache()
        .findAll({ queryKey })
        .flatMap((query) =>
          query.state.fetchStatus === 'fetching' && query.promise
            ? [query.promise]
            : []
        );
      if (earlierReads.length > 0) await Promise.allSettled(earlierReads);

      await client.invalidateQueries(
        { queryKey, refetchType: 'active' },
        { cancelRefetch: false }
      );
    } while (refetch.trailing);
  } finally {
    active.delete(key);
    if (active.size === 0) ACTIVE_PR_REFETCHES.delete(client);
  }
}

/** Refresh independently so a slow GitHub mergeability read cannot hold up checks. */
export async function invalidateActivePrDetail(
  client: QueryClient,
  id: string,
  githubKey?: string
): Promise<void> {
  const cached = client.getQueriesData<PrForeignEntityData>({
    queryKey: prForeignEntityQueryKey(id).slice(0, 2),
  });
  const anchor = cached.find(([, data]) => data?.id === id)?.[1];
  const reference =
    githubKey ??
    (anchor?.prRef
      ? `${anchor.prRef.owner}/${anchor.prRef.repo}/pull/${anchor.prRef.number}`
      : undefined);
  const ids = new Set([id]);
  // A newly stacked member need not appear in an older stack snapshot. Match repository
  // identity instead, refetching only mounted details and leaving inactive readers stale.
  if (reference) {
    for (const [, data] of cached) {
      if (!data?.prRef) continue;
      const prefix =
        `${data.prRef.owner}/${data.prRef.repo}/pull/`.toLowerCase();
      if (reference.toLowerCase().startsWith(prefix)) ids.add(data.id);
    }
  }
  await Promise.all(
    [...ids].flatMap((memberId) => [
      invalidateActivePrQuery(client, prForeignEntityQueryKey(memberId)),
      invalidateActivePrQuery(client, prMergeabilityQueryKey(memberId)),
      invalidateActivePrQuery(client, prMergeOptionsQueryKey(memberId)),
    ])
  );
}
