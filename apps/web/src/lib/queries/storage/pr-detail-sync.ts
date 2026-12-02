import {
  prForeignEntityQueryKey,
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import type { QueryClient, QueryKey } from '@tanstack/solid-query';

export async function invalidateActivePrQuery(
  client: QueryClient,
  queryKey: QueryKey,
  isCurrent: () => boolean = () => true
): Promise<void> {
  // Include first loads and inactive reads, which invalidation alone cannot fence.
  if (!isCurrent()) return;
  await client.cancelQueries({ queryKey });
  if (!isCurrent()) return;
  await client.invalidateQueries({ queryKey, refetchType: 'active' });
}

/** Refresh independently so a slow GitHub mergeability read cannot hold up checks. */
export async function invalidateActivePrDetail(
  client: QueryClient,
  id: string,
  isCurrent: () => boolean = () => true
): Promise<void> {
  await Promise.all([
    invalidateActivePrQuery(client, prForeignEntityQueryKey(id), isCurrent),
    invalidateActivePrQuery(client, prMergeabilityQueryKey(id), isCurrent),
    invalidateActivePrQuery(client, prMergeOptionsQueryKey(id), isCurrent),
  ]);
}
