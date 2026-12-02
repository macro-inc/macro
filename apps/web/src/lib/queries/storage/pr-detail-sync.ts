import {
  prForeignEntityQueryKey,
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import type { QueryClient, QueryKey } from '@tanstack/solid-query';

export async function invalidateActivePrQuery(
  client: QueryClient,
  queryKey: QueryKey
): Promise<void> {
  // Include first loads and inactive reads, which invalidation alone cannot fence.
  await client.cancelQueries({ queryKey });
  await client.invalidateQueries({ queryKey, refetchType: 'active' });
}

/** Refresh independently so a slow GitHub mergeability read cannot hold up checks. */
export async function invalidateActivePrDetail(
  client: QueryClient,
  id: string
): Promise<void> {
  await Promise.all([
    invalidateActivePrQuery(client, prForeignEntityQueryKey(id)),
    invalidateActivePrQuery(client, prMergeabilityQueryKey(id)),
    invalidateActivePrQuery(client, prMergeOptionsQueryKey(id)),
  ]);
}
