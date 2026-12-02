import {
  prForeignEntityQueryKey,
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import type { PrForeignEntityData } from '@app/features/block-pr/data/queries';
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
  isCurrent: () => boolean = () => true,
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
      invalidateActivePrQuery(
        client,
        prForeignEntityQueryKey(memberId),
        isCurrent
      ),
      invalidateActivePrQuery(
        client,
        prMergeabilityQueryKey(memberId),
        isCurrent
      ),
      invalidateActivePrQuery(
        client,
        prMergeOptionsQueryKey(memberId),
        isCurrent
      ),
    ])
  );
}
