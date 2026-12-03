import {
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import type { QueryClient, QueryKey } from '@tanstack/solid-query';

export async function invalidateActivePrQuery(
  client: QueryClient,
  queryKey: QueryKey,
  isCurrent: () => boolean = () => true
): Promise<void> {
  if (!isCurrent()) return;
  // Include first loads and inactive reads, which invalidation alone cannot fence.
  await client.cancelQueries({ queryKey });
  if (!isCurrent()) return;
  await client.invalidateQueries({ queryKey, refetchType: 'active' });
}

/** Revalidate live GitHub facts; the PR record itself belongs to Soup. */
export async function invalidateActivePrGithubQueries(
  client: QueryClient,
  id: string,
  isCurrent: () => boolean = () => true
): Promise<void> {
  await Promise.all([
    invalidateActivePrQuery(client, prMergeabilityQueryKey(id), isCurrent),
    invalidateActivePrQuery(client, prMergeOptionsQueryKey(id), isCurrent),
  ]);
}
